//! `net=A+B+…` leaf average for H0.

use std::time::Instant;

use arena_engine::{
    apply, legal_actions, new_game, play_game, policy_rng, AnyPolicy, First, GameConfig, Phase,
    PlayerId, Policy, Random, H0, MAX_ACTIONS, MAX_TURNS,
};

mod common;
use common::*;

fn parse_h0(spec: &str) -> H0 {
    match AnyPolicy::parse_spec(spec).unwrap_or_else(|e| panic!("{spec}: {e}")) {
        AnyPolicy::H0(h) => h,
        other => panic!("{spec} parsed as {other:?}"),
    }
}

fn collect_states(db: &arena_engine::CardDb, n: usize) -> Vec<(arena_engine::State, u64)> {
    let decks = load_pinned_corpus_decks_sorted(db);
    let mut out = Vec::with_capacity(n);
    let mut seed = 9_001u64;
    while out.len() < n {
        let da = &decks[seed as usize % decks.len()];
        let dbk = &decks[(seed as usize / 3) % decks.len()];
        let Ok(mut state) = new_game(
            db,
            GameConfig {
                seed,
                deck_a: da.clone(),
                deck_b: dbk.clone(),
                first: First::A,
                opening_hands: None,
            },
        ) else {
            seed += 1;
            continue;
        };
        let mut rng = policy_rng(seed);
        let mut nact = 0u32;
        while state.winner.is_none() && !matches!(state.phase, Phase::Terminal) {
            if state.turn >= 3 && matches!(state.phase, Phase::Main) {
                out.push((state.clone(), seed));
                if out.len() >= n {
                    break;
                }
            }
            if state.turn > MAX_TURNS || nact >= MAX_ACTIONS {
                break;
            }
            let legal = legal_actions(db, &state);
            if legal.is_empty() {
                break;
            }
            let idx = rng.gen_range(legal.len() as u32) as usize;
            if apply(db, &mut state, legal[idx].clone()).is_err() {
                break;
            }
            nact += 1;
        }
        seed += 1;
        if seed > 60_000 {
            break;
        }
    }
    out
}

const CHEAP: &str = "h0:nodes=2000,horizon=3,k=2,net=h0-value-v106";
const V97: &str = "h0-value-v97";
const V92: &str = "h0-value-v92";
const V106: &str = "h0-value-v106";

#[test]
fn single_net_unchanged_evaluate_and_choose() {
    let db = load_db();
    let states = collect_states(&db, 24);
    assert!(
        states.len() >= 12,
        "need mid-game states, got {}",
        states.len()
    );
    let single = parse_h0(&format!("h0:net={V106}"));
    assert!(single.leaf_avg.is_none());
    assert!(single.net.is_some());
    let cheap_a = parse_h0(CHEAP);
    let cheap_b = parse_h0(CHEAP);
    for (i, (state, seed)) in states.iter().enumerate() {
        let legal = legal_actions(&db, state);
        if legal.is_empty() {
            continue;
        }
        for me in [PlayerId::A, PlayerId::B] {
            let ev = single.evaluate(&db, state, me);
            let ev2 = parse_h0(&format!("h0:net={V106}")).evaluate(&db, state, me);
            assert_eq!(
                ev.to_bits(),
                ev2.to_bits(),
                "evaluate bits state {i} {me:?}"
            );
        }
        let mut a = cheap_a.clone();
        let mut b = cheap_b.clone();
        let mut ra = policy_rng(*seed);
        let mut rb = policy_rng(*seed);
        let ia = a.choose(&db, state, &legal, &mut ra);
        let ib = b.choose(&db, state, &legal, &mut rb);
        assert_eq!(ia, ib, "choose state {i}");
    }
}

#[test]
fn duplicate_member_matches_single() {
    let db = load_db();
    let states = collect_states(&db, 16);
    let single = parse_h0(&format!("h0:net={V106}"));
    let dup = parse_h0(&format!("h0:net={V106}+{V106}"));
    for (i, (state, _)) in states.iter().enumerate() {
        for me in [PlayerId::A, PlayerId::B] {
            let a = single.evaluate(&db, state, me);
            let b = dup.evaluate(&db, state, me);
            assert_eq!(a.to_bits(), b.to_bits(), "dup member state {i} {me:?}");
        }
    }
}

#[test]
fn two_member_mean_matches_components() {
    let db = load_db();
    let states = collect_states(&db, 20);
    let vx = parse_h0(&format!("h0:net={V97}"));
    let vy = parse_h0(&format!("h0:net={V106}"));
    let pair = parse_h0(&format!("h0:net={V97}+{V106}"));
    for (i, (state, _)) in states.iter().enumerate() {
        for me in [PlayerId::A, PlayerId::B] {
            let expected = (vx.evaluate(&db, state, me) + vy.evaluate(&db, state, me)) * 0.5;
            let got = pair.evaluate(&db, state, me);
            assert!(
                (got - expected).abs() < 1e-5,
                "mean state {i} {me:?}: got {got} expected {expected}"
            );
        }
    }
}

#[test]
fn triple_net_search_and_canonical_spec() {
    let db = load_db();
    let decks = load_pinned_corpus_decks_sorted(&db);
    let spec = format!("h0:nodes=800,horizon=2,k=2,net={V97}+{V92}+{V106}");
    let parsed = AnyPolicy::parse_spec(&spec).expect("parse triple");
    let printed = parsed.spec();
    assert!(
        printed.contains(&format!("net={V97}+{V92}+{V106}")),
        "canonical spec {printed}"
    );
    let da = decks[0].clone();
    let dbk = decks[1].clone();
    let mut state = new_game(
        &db,
        GameConfig {
            seed: 42,
            deck_a: da,
            deck_b: dbk,
            first: First::A,
            opening_hands: None,
        },
    )
    .expect("game");
    let mut pol = parse_h0(&spec);
    let mut opp = Random;
    let mut rng = policy_rng(42);
    let _out = play_game(&db, &mut state, &mut pol, &mut opp, &mut rng);
}

#[test]
fn bad_net_specs_error() {
    for bad in [
        "h0:net=+h0-value-v106",
        "h0:net=h0-value-v106+",
        "h0:net=h0-value-v97++h0-value-v106",
        "h0:net=not-a-real-net-name",
    ] {
        let err = AnyPolicy::parse_spec(bad).unwrap_err();
        assert!(!err.is_empty(), "bad spec {bad}");
    }
}

#[test]
#[cfg_attr(debug_assertions, ignore)]
fn leaf_avg_timing_smoke() {
    let db = load_db();
    let decks = load_pinned_corpus_decks_sorted(&db);
    let mut state = new_game(
        &db,
        GameConfig {
            seed: 777,
            deck_a: decks[0].clone(),
            deck_b: decks[2].clone(),
            first: First::A,
            opening_hands: None,
        },
    )
    .expect("game");
    let cheap_base = "h0:nodes=2000,horizon=3,k=2";
    let single_spec = format!("{cheap_base},net={V106}");
    let triple_spec = format!("{cheap_base},net={V97}+{V92}+{V106}");
    let mut decisions = 0u32;
    let mut t_single = 0.0f64;
    let mut t_triple = 0.0f64;
    let mut seed = 1u64;
    while state.winner.is_none() && !matches!(state.phase, Phase::Terminal) && decisions < 30 {
        if matches!(
            state.phase,
            Phase::Main | Phase::Combat | Phase::Choice { .. }
        ) {
            let legal = legal_actions(&db, &state);
            if !legal.is_empty() {
                let mut h1 = parse_h0(&single_spec);
                let mut h2 = parse_h0(&triple_spec);
                let mut r1 = policy_rng(seed);
                let mut r2 = policy_rng(seed);
                let s0 = Instant::now();
                let _ = h1.choose(&db, &state, &legal, &mut r1);
                t_single += s0.elapsed().as_secs_f64();
                let s1 = Instant::now();
                let _ = h2.choose(&db, &state, &legal, &mut r2);
                t_triple += s1.elapsed().as_secs_f64();
                decisions += 1;
            }
        }
        let legal = legal_actions(&db, &state);
        if legal.is_empty() {
            break;
        }
        let idx = (seed % legal.len() as u64) as usize;
        apply(&db, &mut state, legal[idx].clone()).expect("apply");
        seed += 1;
    }
    let ratio = if t_single > 0.0 {
        t_triple / t_single
    } else {
        0.0
    };
    eprintln!(
        "leaf_avg timing: {decisions} decisions single={t_single:.3}s triple={t_triple:.3}s ratio={ratio:.2}"
    );
    assert_eq!(decisions, 30);
    assert!(
        t_triple > t_single,
        "ensemble should cost more than a single leaf"
    );
    assert!(
        t_triple < t_single * 3.0,
        "ensemble should cost less than 3× single-leaf work"
    );
}

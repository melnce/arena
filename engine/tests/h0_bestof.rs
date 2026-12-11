//! `bestof` whole-turn planning keys and behaviour.

use arena_engine::{
    apply, bot_plan_view_eq, legal_actions, new_game, play_game_record, policy_rng, AnyPolicy,
    CardDb, First, GameConfig, H0Job, Phase, PlayerId, Policy, H0, MAX_TURNS,
};

mod common;
use common::*;

fn parse_h0(spec: &str) -> H0 {
    match AnyPolicy::parse_spec(spec).unwrap_or_else(|e| panic!("{spec}: {e}")) {
        AnyPolicy::H0(h) => h,
        other => panic!("{spec} parsed as {other:?}"),
    }
}

#[test]
fn keys_parse_print_roundtrip() {
    let spec = "h0:nodes=100,bestof=2,bestofk=8,bestofre=0";
    let h = parse_h0(spec);
    assert_eq!(h.bestof, 2);
    assert_eq!(h.bestofk, 8);
    assert_eq!(h.bestofre, 0);
    let round = AnyPolicy::H0(h).spec();
    assert!(round.contains("bestof=2"));
    assert!(round.contains("bestofk=8"));
    assert!(round.contains("bestofre=0"));
    let h2 = parse_h0(&round);
    assert_eq!(h2.bestof, 2);
    assert_eq!(h2.bestofk, 8);
    assert_eq!(h2.bestofre, 0);
}

#[test]
fn parse_errors() {
    assert!(AnyPolicy::parse_spec("h0:bestof=0").is_err());
    assert!(AnyPolicy::parse_spec("h0:bestofk=0").is_err());
    assert!(AnyPolicy::parse_spec("h0:bestof=2,hread=on").is_err());
}

#[test]
fn view_eq_hidden_hand_only() {
    let db = load_db();
    let mut a = started(&db, 77);
    let mut b = a.clone();
    put_hand(&db, &mut a, PlayerId::B, "10451110");
    put_hand(&db, &mut b, PlayerId::B, "10461110");
    assert!(bot_plan_view_eq(&a, &b, PlayerId::A));
}

#[test]
fn view_neq_visible_hand_change() {
    let db = load_db();
    let a = started(&db, 78);
    let mut b = a.clone();
    put_hand(&db, &mut b, PlayerId::A, "10051120");
    assert!(!bot_plan_view_eq(&a, &b, PlayerId::A));
}

#[test]
fn job_refuses_bestof() {
    let db = load_db();
    let st = started(&db, 1);
    let err = match H0Job::start(&db, &st, "h0:bestof=2,nodes=100", 1) {
        Ok(_) => panic!("expected job start to fail"),
        Err(e) => e,
    };
    assert!(
        err.contains("bestof"),
        "expected refusal message, got {err}"
    );
}

#[test]
fn default_off_matches_baseline_spec() {
    let a = parse_h0("h0:nodes=200");
    let b = parse_h0("h0:nodes=200,bestof=1");
    assert_eq!(a.bestof, 1);
    assert_eq!(b.bestof, 1);
}

#[test]
fn threads_and_seed_determinism_small() {
    let db = load_db();
    let deck = load_pinned_corpus_decks_sorted(&db)[0].clone();
    let spec = with_v3_net("h0:nodes=400,k=2,threads=1,bestof=2,bestofk=4,bestofre=1,tt=0");
    let spec4 = spec.replace("threads=1", "threads=4");
    let cfg = GameConfig {
        seed: 4242,
        deck_a: deck.clone(),
        deck_b: deck.clone(),
        first: First::A,
        opening_hands: None,
    };
    let mut st1 = new_game(&db, cfg.clone()).unwrap();
    let mut st2 = st1.clone();
    let mut st3 = st1.clone();
    let mut p1a = AnyPolicy::parse_spec(&spec).unwrap();
    let mut p1b = AnyPolicy::parse_spec("first-legal").unwrap();
    let mut p4a = AnyPolicy::parse_spec(&spec4).unwrap();
    let mut p4b = AnyPolicy::parse_spec("first-legal").unwrap();
    let o1 = play_game_record(&db, &mut st1, &mut p1a, &mut p1b, &mut policy_rng(99), true);
    let o2 = play_game_record(&db, &mut st2, &mut p1a, &mut p1b, &mut policy_rng(99), true);
    let o3 = play_game_record(&db, &mut st3, &mut p4a, &mut p4b, &mut policy_rng(99), true);
    assert_eq!(o1.chosen, o2.chosen);
    assert_eq!(o1.chosen, o3.chosen);
}

fn play_turn_actions(
    db: &CardDb,
    mut state: arena_engine::State,
    spec: &str,
    seed: u64,
) -> (Vec<arena_engine::Action>, arena_engine::State, H0) {
    let mut h0 = parse_h0(spec);
    let me = state.active;
    let mut rng = policy_rng(seed);
    let mut actions = Vec::new();
    let turn = state.turn;
    while state.turn == turn && state.winner.is_none() && !matches!(state.phase, Phase::Terminal) {
        if state.turn > MAX_TURNS {
            break;
        }
        let legal = legal_actions(db, &state);
        if legal.is_empty() {
            break;
        }
        if arena_engine::acting_player(&state) != me {
            let idx = 0;
            if apply(db, &mut state, legal[idx].clone()).is_err() {
                break;
            }
            continue;
        }
        let idx = h0.choose(db, &state, &legal, &mut rng);
        let idx = idx.min(legal.len().saturating_sub(1));
        actions.push(legal[idx].clone());
        if apply(db, &mut state, legal[idx].clone()).is_err() {
            break;
        }
    }
    (actions, state, h0)
}

#[test]
fn no_peeking_same_first_action() {
    let db = load_db();
    let mut base = started(&db, 55);
    base.turn = 5;
    base.active = PlayerId::A;
    base.phase = Phase::Main;
    let mut a = base.clone();
    let mut b = base.clone();
    put_hand(&db, &mut a, PlayerId::B, "10451110");
    put_hand(&db, &mut b, PlayerId::B, "10461110");
    let spec = with_v3_net("h0:nodes=200,k=2,bestof=2,bestofk=2,tt=0,threads=1");
    let seed = 0xBE5F_000D_u64;
    let (act_a, _, _) = play_turn_actions(&db, a, &spec, seed);
    let (act_b, _, _) = play_turn_actions(&db, b, &spec, seed);
    assert_eq!(act_a.first(), act_b.first());
}

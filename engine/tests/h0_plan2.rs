//! `plan2` two-turn planning keys and behaviour.

use arena_engine::{
    action_plays_thestae, apply, legal_actions, new_game, play_game_record, policy_rng,
    thestae1_applies, AnyPolicy, CardDb, CardId, First, GameConfig, H0Job, Phase, PlayerId, Policy,
    State, H0, MAX_TURNS,
};

mod common;
use common::*;

fn parse_h0(spec: &str) -> H0 {
    match AnyPolicy::parse_spec(spec).unwrap_or_else(|e| panic!("{spec}: {e}")) {
        AnyPolicy::H0(h) => h,
        other => panic!("{spec} parsed as {other:?}"),
    }
}

fn play_turn_actions(
    db: &CardDb,
    mut state: State,
    spec: &str,
    seed: u64,
) -> (Vec<arena_engine::Action>, State, H0) {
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
            if apply(db, &mut state, legal[0].clone()).is_err() {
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

const META_LISTS: &[&str] = &[
    "meta-abyss-aggro",
    "meta-portal-cutthroat",
    "meta-sword-rally",
    "meta-haven-evo",
];

fn load_meta(stem: &str) -> Vec<CardId> {
    load_deck_file(repo_root().join(format!("oracle/decks/{stem}.json")))
}

fn seeded_turn_positions(db: &CardDb) -> Vec<(State, PlayerId, &'static str, u64)> {
    let mut out = Vec::new();
    let want_turns = [3u32, 6, 9];
    for (list_i, stem) in META_LISTS.iter().enumerate() {
        let da = load_meta(stem);
        let dbk = load_meta(META_LISTS[(list_i + 1) % META_LISTS.len()]);
        for seed in [11u64, 29, 47, 101] {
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
                continue;
            };
            let mut rng = policy_rng(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15));
            let mut captured: std::collections::BTreeSet<(u32, u8)> =
                std::collections::BTreeSet::new();
            while state.winner.is_none() && !matches!(state.phase, Phase::Terminal) {
                if state.turn > 10 {
                    break;
                }
                if matches!(state.phase, Phase::Main) && want_turns.contains(&state.turn) {
                    let seat = if state.active == PlayerId::A { 0u8 } else { 1 };
                    if captured.insert((state.turn, seat)) {
                        out.push((state.clone(), state.active, *stem, seed));
                    }
                }
                let legal = legal_actions(db, &state);
                if legal.is_empty() {
                    break;
                }
                let idx = rng.gen_range(legal.len() as u32) as usize;
                if apply(db, &mut state, legal[idx].clone()).is_err() {
                    break;
                }
            }
        }
    }
    out
}

#[test]
fn keys_parse_print_roundtrip() {
    let spec = "h0:nodes=100,plan2=1,plan2k=3,plan2v=4,plan2n=40,plan2se=0.5";
    let h = parse_h0(spec);
    assert_eq!(h.plan2, 1);
    assert_eq!(h.plan2k, 3);
    assert_eq!(h.plan2v, 4);
    assert_eq!(h.plan2n, 40);
    assert_eq!(h.plan2se, 0.5);
    let round = AnyPolicy::H0(h).spec();
    assert!(round.contains("plan2=1"));
    assert!(round.contains("plan2k=3"));
    assert!(round.contains("plan2v=4"));
    assert!(round.contains("plan2n=40"));
    assert!(round.contains("plan2se=0.5"));
    let h2 = parse_h0(&round);
    assert_eq!(h2.plan2, 1);
    assert_eq!(h2.plan2k, 3);
    assert_eq!(h2.plan2v, 4);
    assert_eq!(h2.plan2n, 40);
    assert_eq!(h2.plan2se, 0.5);
}

#[test]
fn parse_errors() {
    assert!(AnyPolicy::parse_spec("h0:plan2k=0").is_err());
    assert!(AnyPolicy::parse_spec("h0:plan2se=-1").is_err());
    assert!(AnyPolicy::parse_spec("h0:plan2=1,hread=on").is_err());
}

#[test]
fn default_off_matches_baseline_spec() {
    let a = parse_h0("h0:nodes=200");
    let b = parse_h0("h0:nodes=200,plan2=0");
    assert_eq!(a.plan2, 0);
    assert_eq!(b.plan2, 0);
    assert_eq!(a.plan2k, 8);
    assert_eq!(a.plan2se, 1.0);
    let printed = AnyPolicy::H0(a).spec();
    assert!(
        !printed.contains("plan2="),
        "plan2=0 must be omitted from spec, got {printed}"
    );
    assert!(
        !printed.contains("plan2k="),
        "default plan2k=8 must be omitted from spec, got {printed}"
    );
}

#[test]
fn job_refuses_plan2() {
    let db = load_db();
    let st = started(&db, 1);
    let err = match H0Job::start(&db, &st, "h0:plan2=1,nodes=100", 1) {
        Ok(_) => panic!("expected job start to fail"),
        Err(e) => e,
    };
    assert!(err.contains("plan2"), "expected refusal message, got {err}");
}

#[test]
fn threads_and_seed_determinism_small() {
    let db = load_db();
    let deck = load_pinned_corpus_decks_sorted(&db)[0].clone();
    let spec = with_v3_net("h0:nodes=120,k=2,threads=1,plan2=1,plan2k=1,plan2v=2,plan2n=40,tt=0");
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

#[test]
fn real_play_follows_plan() {
    let db = load_db();
    let positions = seeded_turn_positions(&db);
    let spec = with_v3_net(
        "h0:nodes=80,k=2,plan2=1,plan2k=1,plan2v=2,plan2n=40,bestofre=2,tt=0,threads=1",
    );
    let mut plans = 0u64;
    let mut followed = 0u64;
    let mut turns = 0u32;
    for (state, _me, _stem, game_seed) in positions
        .iter()
        .filter(|(s, ..)| s.turn >= 3 && s.turn <= 9 && matches!(s.phase, Phase::Main))
    {
        if turns >= 12 {
            break;
        }
        let (actions, _end, h0) =
            play_turn_actions(&db, state.clone(), &spec, game_seed.wrapping_add(3));
        turns += 1;
        plans += h0.stats.bestof_plans;
        followed += h0.stats.bestof_steps_followed;
        let _ = actions;
    }
    assert!(turns >= 8, "expected several real turns, got {turns}");
    assert!(plans > 0, "expected plans to be made");
    assert!(
        followed > 0,
        "expected some steps to be followed (plans are otherwise dropped at once)"
    );
}

#[test]
fn k1_keeps_base_plan() {
    let db = load_db();
    let spec = with_v3_net("h0:nodes=80,k=2,plan2=1,plan2k=1,plan2v=2,plan2n=40,tt=0,threads=1");
    let mut saw = false;
    for (state, me, _stem, game_seed) in seeded_turn_positions(&db) {
        if !matches!(state.phase, Phase::Main) || state.turn < 3 {
            continue;
        }
        let legal = legal_actions(&db, &state);
        if legal.len() < 2 || arena_engine::acting_player(&state) != me {
            continue;
        }
        let mut h0 = parse_h0(&spec);
        let mut rng = policy_rng(game_seed);
        let _idx = h0.choose(&db, &state, &legal, &mut rng);
        let values = h0.bestof_plan_values();
        if values.is_empty() {
            continue;
        }
        saw = true;
        assert_eq!(
            h0.bestof_kept_index(),
            0,
            "plan2k=1 cannot estimate SE; keep the base, values={values:?}"
        );
        break;
    }
    assert!(saw, "expected a plan with judged values");
}

/// First player, evolve next turn, one Thestae — `thestae1` applies.
fn thestae1_setup() -> (CardDb, State, PlayerId) {
    let db = load_db();
    let mut st = started(&db, 7);
    let me = PlayerId::A;
    skip_to_player_turn(&db, &mut st, me, 4);
    clear_hand(&mut st, me);
    put_hand(&db, &mut st, me, "10714110");
    put_hand(&db, &mut st, me, "88001110");
    give_pp(&mut st, me, 4, 4);
    st.player_mut(me).ep = 2;
    (db, st, me)
}

#[test]
fn plan2_rollouts_apply_xrules_thestae1() {
    let (db, st, me) = thestae1_setup();
    let legal = legal_actions(&db, &st);
    assert!(thestae1_applies(&st, me, &legal));
    assert!(legal.iter().any(|a| action_plays_thestae(&st, me, a)));
    let spec = with_v3_net(
        "h0:nodes=80,k=2,plan2=1,plan2k=1,plan2v=2,plan2n=40,tt=0,threads=1,xrules=thestae1",
    );
    let (actions, _end, h0) = play_turn_actions(&db, st.clone(), &spec, 9);
    let mut pos = st;
    for a in &actions {
        assert!(
            !action_plays_thestae(&pos, me, a),
            "plan2 followed a Thestae play while xrules=thestae1 applies: {a:?}"
        );
        let _ = apply(&db, &mut pos, a.clone());
    }
    assert!(
        h0.stats.xrules_thestae1 > 0,
        "plan2 base/variant/T1 rollouts must call filter_cand_xrules (drops={})",
        h0.stats.xrules_thestae1
    );
}

//! Early world stop (`kstop`, `kmin`, `kbatch`).

use arena_engine::{
    apply, legal_actions, new_game, policy_rng, AnyPolicy, CardDb, First, GameConfig, Phase,
    PlayerId, Policy, H0,
};
mod common;
use common::*;

const KSTOP_BASE: &str = "h0:value=v0,olethal=0,horizon=0,depth=4,k=8,nodes=32000,alloc=world,threads=1,info=all,hbcheck=0";

fn parse_h0(spec: &str) -> H0 {
    match AnyPolicy::parse_spec(spec).unwrap_or_else(|e| panic!("{spec}: {e}")) {
        AnyPolicy::H0(h) => h,
        other => panic!("{spec} parsed as {other:?}"),
    }
}

fn pick_with_threads(spec: &str, db: &CardDb, state: &arena_engine::State, seed: u64, threads: u32) -> (usize, u64) {
    let legal = legal_actions(db, state);
    let mut h0 = parse_h0(spec);
    h0.threads = threads;
    h0.arm_explain();
    let mut rng = policy_rng(seed);
    let idx = h0.choose(db, state, &legal, &mut rng);
    let worlds = h0.stats.worlds_scored;
    (idx, worlds)
}

/// One-line attack vs stall: attack dominates every world.
fn dominant_attack_state(db: &CardDb) -> arena_engine::State {
    let mut st = started(db, 88001);
    clear_hand(&mut st, PlayerId::A);
    clear_hand(&mut st, PlayerId::B);
    st.player_mut(PlayerId::A).leader_defense = 20;
    st.player_mut(PlayerId::B).leader_defense = 25;
    give_pp(&mut st, PlayerId::A, 10, 10);
    let slot = put_field(db, &mut st, PlayerId::A, "88001110");
    let f = st.field_inst_mut(PlayerId::A, slot).unwrap();
    f.attack = 5;
    f.defense = 5;
    f.max_defense = 5;
    f.flags.summoning_sick = false;
    f.flags.attacks_left = 1;
    assert_eq!(arena_engine::acting_player(&st), PlayerId::A);
    st
}

fn close_position_state(db: &CardDb) -> arena_engine::State {
    let text = std::fs::read_to_string(repo_root().join("oracle/decks/POOLS.json")).expect("POOLS");
    let pools: serde_json::Value = serde_json::from_str(&text).expect("json");
    let stem = pools["meta"]
        .as_array()
        .expect("meta")
        .iter()
        .find(|v| v.as_str() != Some("meta-rune-test-subject"))
        .and_then(|v| v.as_str())
        .expect("stem");
    let deck = load_deck_file(repo_root().join(format!("oracle/decks/{stem}.json")));
    let seed = 20261107u64;
    let mut state = new_game(
        db,
        GameConfig {
            seed,
            deck_a: deck.clone(),
            deck_b: deck,
            first: First::A,
            opening_hands: None,
        },
    )
    .expect("new_game");
    let mut pol = parse_h0("h0");
    let mut rng = policy_rng(seed);
    while state.winner.is_none() && !matches!(state.phase, Phase::Terminal) {
        let legal = legal_actions(db, &state);
        if legal.is_empty() {
            break;
        }
        if state.active == PlayerId::A
            && state.turn >= 5
            && matches!(state.phase, Phase::Main)
            && legal.len() >= 3
        {
            return state;
        }
        let idx = pol.choose(db, &state, &legal, &mut rng);
        if apply(db, &mut state, legal[idx].clone()).is_err() {
            break;
        }
    }
    panic!("no close main-turn position found");
}

#[test]
fn kstop_spec_round_trip() {
    assert_eq!(
        AnyPolicy::parse_spec("h0:kstop=1").unwrap().spec(),
        "h0:kstop=1"
    );
    assert_eq!(
        AnyPolicy::parse_spec("h0:kstop=1.5,kmin=4,kbatch=4").unwrap().spec(),
        "h0:kstop=1.5"
    );
    let both = AnyPolicy::parse_spec("h0:kstop=2,kmin=6,kbatch=2").unwrap();
    assert_eq!(AnyPolicy::parse_spec(&both.spec()).unwrap(), both);
    assert!(AnyPolicy::parse_spec("h0:kstop=-1").is_err());
    assert!(AnyPolicy::parse_spec("h0:kmin=0").is_err());
}

#[test]
#[cfg_attr(debug_assertions, ignore)]
fn kstop_stops_early_on_clear_decision() {
    let db = load_db();
    let st = dominant_attack_state(&db);
    let off = format!("{KSTOP_BASE},kstop=0");
    let on = format!("{KSTOP_BASE},kstop=1,kmin=4,kbatch=4");
    let (_, worlds_off) = pick_with_threads(&off, &db, &st, 99, 1);
    let (idx_on, worlds_on) = pick_with_threads(&on, &db, &st, 99, 1);
    assert_eq!(worlds_off, 0, "kstop=0 must not record worlds_scored");
    assert_eq!(
        worlds_on, 4,
        "clear attack line should stop after kmin worlds with kstop=1"
    );
    let legal = legal_actions(&db, &st);
    let attack_idx = legal
        .iter()
        .position(|a| matches!(a, arena_engine::Action::Attack { .. }))
        .expect("attack legal");
    assert_eq!(idx_on, attack_idx);
}

#[test]
#[cfg_attr(debug_assertions, ignore)]
fn kstop_runs_all_worlds_on_close_decision() {
    let db = load_db();
    let st = close_position_state(&db);
    let spec = format!("{KSTOP_BASE},kstop=1,kmin=8,kbatch=4");
    let (_, worlds) = pick_with_threads(&spec, &db, &st, 7, 1);
    assert_eq!(
        worlds, 8,
        "kmin=k forces all worlds before any kstop check on close decisions"
    );
}

#[test]
#[cfg_attr(debug_assertions, ignore)]
fn kstop_same_pick_threads_one_and_four() {
    let db = load_db();
    let st = dominant_attack_state(&db);
    let spec = format!("{KSTOP_BASE},kstop=1,kmin=4,kbatch=4");
    let (i1, w1) = pick_with_threads(&spec, &db, &st, 42, 1);
    let (i4, w4) = pick_with_threads(&spec, &db, &st, 42, 4);
    assert_eq!(i1, i4);
    assert_eq!(w1, w4);
    assert_eq!(w1, 4);
}
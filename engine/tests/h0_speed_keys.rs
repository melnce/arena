//! Default-off speed keys: `oopenmax`, `okillcap`, `okillskip`, `oppick=greedy`.

use arena_engine::{apply, legal_actions, new_game, policy_rng, AnyPolicy, First, GameConfig, Policy};

mod common;
use common::*;

fn parse_h0(spec: &str) -> arena_engine::H0 {
    match AnyPolicy::parse_spec(spec).unwrap_or_else(|e| panic!("{spec}: {e}")) {
        AnyPolicy::H0(h) => h,
        other => panic!("{spec} parsed as {other:?}"),
    }
}

#[test]
fn speed_keys_spec_round_trip_and_errors() {
    let p = AnyPolicy::parse_spec("h0:oopenmax=40,okillcap=80,okillskip=3,oppick=greedy").unwrap();
    assert_eq!(
        p.spec(),
        "h0:oopenmax=40,okillcap=80,okillskip=3,oppick=greedy"
    );
    assert_eq!(AnyPolicy::parse_spec(&p.spec()).unwrap(), p);
    assert!(AnyPolicy::parse_spec("h0:oopenmax=x").is_err());
    assert!(AnyPolicy::parse_spec("h0:okillcap=x").is_err());
    assert!(AnyPolicy::parse_spec("h0:okillskip=x").is_err());
    assert!(AnyPolicy::parse_spec("h0:oppick=leaf").is_err());
}

#[test]
fn speed_keys_off_match_default_h0_on_toy() {
    let db = load_recorded_db();
    let deck = load_deck_file(repo_root().join("oracle/decks/meta-sword-rally.json"));
    let mut state = new_game(
        &db,
        GameConfig {
            seed: 42,
            deck_a: deck.clone(),
            deck_b: deck,
            first: First::A,
            opening_hands: None,
        },
    )
    .expect("new_game");
    while state.turn < 6 {
        let legal = legal_actions(&db, &state);
        let idx = parse_h0("h0")
            .choose(&db, &state, &legal, &mut policy_rng(1))
            .min(legal.len().saturating_sub(1));
        apply(&db, &mut state, legal[idx].clone()).expect("apply");
    }
    let legal = legal_actions(&db, &state);
    let seed = 99u64;
    let base = {
        let mut h = parse_h0("h0:nodes=4000,k=4,horizon=3");
        let mut rng = policy_rng(seed);
        h.choose(&db, &state, &legal, &mut rng)
    };
    let off = {
        let mut h = parse_h0(
            "h0:nodes=4000,k=4,horizon=3,oopenmax=0,okillcap=0,okillskip=0,oppick=net",
        );
        let mut rng = policy_rng(seed);
        h.choose(&db, &state, &legal, &mut rng)
    };
    assert_eq!(base, off, "explicit off values must match omitted keys");
}
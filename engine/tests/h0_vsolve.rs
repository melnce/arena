//! H0 root `vsolve`: spec keys, pick change when exact kill beats greedy reply.

use arena_engine::policy::ChoosePath;
use arena_engine::{
    build_vsolve_smoke_state, legal_actions, policy_rng, Action, AnyPolicy, CardDb, Policy, H0,
    vsolve_leader_switch_smoke,
};

mod common;
use common::*;

fn parse_h0(spec: &str) -> H0 {
    match AnyPolicy::parse_spec(spec).unwrap_or_else(|e| panic!("{spec}: {e}")) {
        AnyPolicy::H0(h) => h,
        other => panic!("{spec} parsed as {other:?}"),
    }
}

fn choose_action(spec: &str, db: &CardDb, st: &arena_engine::State) -> Action {
    let legal = legal_actions(db, st);
    let mut h = parse_h0(spec);
    let mut rng = policy_rng(901);
    let idx = h.choose(db, st, &legal, &mut rng);
    legal[idx].clone()
}

fn smoke_fixture(db: &CardDb) -> (arena_engine::State, Action, Action) {
    let st = build_vsolve_smoke_state(db);
    let legal = legal_actions(db, &st);
    let play = legal
        .iter()
        .find(|a| matches!(a, Action::Play { .. }))
        .cloned()
        .expect("Play");
    let end = legal
        .iter()
        .find(|a| matches!(a, Action::EndTurn))
        .cloned()
        .expect("EndTurn");
    (st, play, end)
}

#[test]
fn spec_vsolve_round_trip() {
    assert_eq!(AnyPolicy::parse_spec("h0").unwrap().spec(), "h0");
    assert_eq!(
        AnyPolicy::parse_spec("h0:vsolve=3000").unwrap().spec(),
        "h0:vsolve=3000"
    );
    let both = AnyPolicy::parse_spec("h0:vsolve=20000,vsolvemax=5").unwrap();
    assert_eq!(both.spec(), "h0:vsolve=20000,vsolvemax=5");
    assert_eq!(AnyPolicy::parse_spec(&both.spec()).unwrap(), both);
    let e = AnyPolicy::parse_spec("h0:vsolve=x").unwrap_err();
    assert!(e.contains("x"), "{e}");
}

#[test]
fn vsolve_zero_same_as_absent() {
    let db = load_db();
    let (st, _, _) = smoke_fixture(&db);
    let base =
        "h0:depth=4,beam=1,k=1,nodes=300,value=v0,olethal=0,osteps=1,tt=0,alloc=fair,info=all,wv=300";
    let absent = choose_action(base, &db, &st);
    let zero = choose_action(&format!("{base},vsolve=0"), &db, &st);
    assert_eq!(absent, zero, "vsolve=0 must match key absent");
}

/// Fails before `vsolve` when `apply_vsolve` is not wired (both leaders stay equal).
#[test]
fn vsolve_leader_switch_on_missed_kill() {
    let db = load_db();
    let (switches, pre, post) = vsolve_leader_switch_smoke(&db);
    assert_eq!(pre, 1, "pre leader must be EndTurn index");
    assert_eq!(post, 0, "post leader must switch to Play index");
    assert!(
        switches >= 1,
        "expected vsolve_leader_switches >= 1, got {switches}"
    );
}

#[test]
fn vsolve_adjusts_end_turn_aggregate_on_choose() {
    let db = load_db();
    let (st, _play, end) = smoke_fixture(&db);
    let base =
        "h0:depth=4,beam=1,k=1,nodes=500,value=v0,olethal=0,osteps=1,tt=0,alloc=fair,info=all,wv=300";
    let mut h = parse_h0(&format!("{base},vsolve=3000"));
    h.arm_explain();
    let legal = legal_actions(&db, &st);
    let end_idx = legal.iter().position(|a| a == &end).expect("end idx");
    let _ = h.choose(&db, &st, &legal, &mut policy_rng(17));
    let rec = h.take_explain().expect("explain");
    assert_eq!(rec.path, ChoosePath::Search);
    let vs = rec.vsolve.expect("vsolve block");
    assert!(vs.calls >= 1);
    assert!(vs.found >= 1);
    let end_cand = rec
        .candidates
        .iter()
        .find(|c| c.legal_index == end_idx)
        .expect("end candidate");
    assert!(
        end_cand.worst <= -299.0,
        "EndTurn line must be floored to -wv after vsolve, worst={}",
        end_cand.worst
    );
}

#[test]
fn vsolve_threads_pick_agree() {
    let db = load_db();
    let (st, _, _) = smoke_fixture(&db);
    let base = "h0:depth=4,beam=1,k=4,nodes=800,value=v0,olethal=0,osteps=1,tt=0,alloc=world,vsolve=3000,info=all,threads=1,wv=300";
    let t1 = choose_action(base, &db, &st);
    let t4 = choose_action(&base.replace("threads=1", "threads=4"), &db, &st);
    assert_eq!(t1, t4, "threads=1 and threads=4 must agree under vsolve");
}
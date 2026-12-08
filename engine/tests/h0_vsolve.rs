//! H0 root `vsolve`: spec keys, pick change when exact kill beats greedy reply.

use arena_engine::policy::ChoosePath;
use arena_engine::{
    build_vsolve_beam_fork_state, build_vsolve_smoke_state, forced_lethal, legal_actions,
    policy_rng, vsolve_beam_fork_pv_probe, vsolve_fork_path_probe, vsolve_replay_opponent_turn,
    Action, AnyPolicy, CardDb, LethalVerdict, NeutralAction, PlayerId, Policy, PvEnd, H0,
    vsolve_leader_switch_smoke,
};

fn own_neutral_pv(pv: &[NeutralAction], me: &str) -> Vec<NeutralAction> {
    pv.iter()
        .filter(|a| {
            let player = match a {
                NeutralAction::Mulligan { player, .. }
                | NeutralAction::Play { player, .. }
                | NeutralAction::Attack { player, .. }
                | NeutralAction::Evolve { player, .. }
                | NeutralAction::Engage { player, .. }
                | NeutralAction::Fuse { player, .. }
                | NeutralAction::BonusPp { player }
                | NeutralAction::Choose { player, .. }
                | NeutralAction::Confirm { player }
                | NeutralAction::EndTurn { player } => player,
            };
            player == me
        })
        .cloned()
        .collect()
}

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

/// Fails when `vsolve` re-searches and uses the last visited beam line: the stored PV
/// must be the scored best line (one Storm + `EndTurn`), not a second-Storm continuation
/// that hands the opponent a kill.
#[test]
fn vsolve_world_search_pv_matches_explain_principal_line() {
    let db = load_db();
    let with_rec = vsolve_beam_fork_pv_probe(&db, true);
    let no_rec = vsolve_beam_fork_pv_probe(&db, false);
    assert!(
        with_rec.snap_len >= 2,
        "principal own PV must include more than the first candidate action, got {}",
        with_rec.snap_len
    );
    assert_eq!(no_rec.snap_len, with_rec.snap_len);
    assert_eq!(no_rec.snap_neutral, with_rec.snap_neutral);
    let explain_pv = with_rec.explain_pv.expect("explain pv with recording");
    let explain_own = own_neutral_pv(&explain_pv, "a");
    assert_eq!(with_rec.snap_neutral, explain_own);
    assert!(with_rec.replay_ok, "replay must reach opponent turn on best line");
    assert!(no_rec.replay_ok);
}

#[test]
fn vsolve_replay_uses_best_own_line_not_last_beam_visit() {
    let db = load_db();
    let (stored_ok, _) = vsolve_fork_path_probe(&db);
    assert!(
        stored_ok,
        "world search PV replay must not see opponent kill on the best own line"
    );
    let (fork_st, fork_play) = build_vsolve_beam_fork_state(&db);
    let me = PlayerId::A;
    let h = parse_h0(
        "h0:depth=2,beam=2,horizon=2,osteps=3,value=v0,info=all,tt=0,olethal=0",
    );
    let mut after_one = fork_st.clone();
    arena_engine::apply(&db, &mut after_one, fork_play.clone()).expect("first storm");
    let end_best = legal_actions(&db, &after_one)
        .into_iter()
        .find(|a| matches!(a, Action::EndTurn))
        .expect("end after one storm");
    let best_actions = vec![fork_play, end_best];
    let best_opp = vsolve_replay_opponent_turn(
        &db,
        &fork_st,
        &best_actions,
        PvEnd::DepthReply,
        me,
        h.horizon,
        &h,
    )
    .expect("replay best fork line");
    assert!(
        !matches!(forced_lethal(&db, &best_opp, 5_000), LethalVerdict::Lethal { .. }),
        "best beam line must not hand opponent a kill"
    );
    let smoke = build_vsolve_smoke_state(&db);
    let end_smoke = legal_actions(&db, &smoke)
        .into_iter()
        .find(|a| matches!(a, Action::EndTurn))
        .expect("end on smoke");
    let worse_actions = vec![end_smoke];
    assert_ne!(best_actions, worse_actions);
    let worse_opp = vsolve_replay_opponent_turn(
        &db,
        &smoke,
        &worse_actions,
        PvEnd::DepthReply,
        me,
        h.horizon,
        &h,
    )
    .expect("replay smoke EndTurn line");
    assert!(
        matches!(forced_lethal(&db, &worse_opp, 5_000), LethalVerdict::Lethal { .. }),
        "control: smoke EndTurn line must show opponent kill"
    );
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
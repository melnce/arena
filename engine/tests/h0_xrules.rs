//! H0 `xrules=thestae1`: hold a lone Thestae until the evolve-unlock turn.

use arena_engine::{
    acting_player, action_plays_thestae, filter_cand_xrules, legal_actions, policy_rng,
    thestae1_applies, Action, AnyPolicy, CardDb, H0Job, JobStep, PlayerId, Policy, XRules, H0,
    THESTAE,
};

mod common;
use common::{
    cid, clear_hand, give_pp, load_db, put_field, put_hand, skip_to_player_turn, started,
};

const THESTAE_STR: &str = "10714110";
const CHEAP: &str = "88001110";

fn parse_h0(spec: &str) -> H0 {
    match AnyPolicy::parse_spec(spec).unwrap_or_else(|e| panic!("{spec}: {e}")) {
        AnyPolicy::H0(h) => h,
        other => panic!("{spec} parsed as {other:?}"),
    }
}

fn xrules_on() -> XRules {
    XRules { thestae1: true }
}

/// First player, `turns_taken` set, hand = `copies` Thestae + one cheap follower.
fn setup(
    copies: usize,
    turns: u32,
    pp: i32,
    field_follower: bool,
) -> (CardDb, arena_engine::State, PlayerId) {
    let db = load_db();
    let mut st = started(&db, 7);
    let me = PlayerId::A;
    skip_to_player_turn(&db, &mut st, me, turns);
    clear_hand(&mut st, me);
    for _ in 0..copies {
        put_hand(&db, &mut st, me, THESTAE_STR);
    }
    put_hand(&db, &mut st, me, CHEAP);
    if field_follower {
        put_field(&db, &mut st, me, CHEAP);
    }
    give_pp(&mut st, me, pp, pp.max(4));
    st.player_mut(me).ep = 2;
    (db, st, me)
}

fn all_idx(legal: &[Action]) -> Vec<usize> {
    (0..legal.len()).collect()
}

fn thestae_play_indices(state: &arena_engine::State, me: PlayerId, legal: &[Action]) -> Vec<usize> {
    legal
        .iter()
        .enumerate()
        .filter(|(_, a)| action_plays_thestae(state, me, a))
        .map(|(i, _)| i)
        .collect()
}

#[test]
fn xrules_parses_and_round_trips() {
    let h = parse_h0("h0:xrules=thestae1");
    assert!(h.xrules.thestae1);
    assert_eq!(AnyPolicy::H0(h).spec(), "h0:xrules=thestae1");
    assert!(!parse_h0("h0").xrules.thestae1);
    assert!(!parse_h0("h0:xrules=").xrules.thestae1);
    assert!(parse_h0("h0:xrules=thestae1+thestae1").xrules.thestae1);
    let err = AnyPolicy::parse_spec("h0:xrules=nope").unwrap_err();
    assert!(err.contains("unknown xrules 'nope'"), "{err}");
    let err = AnyPolicy::parse_spec("h0:xrules=thestae1+bonuspp").unwrap_err();
    assert!(err.contains("unknown xrules 'bonuspp'"), "{err}");
    assert_eq!(THESTAE, cid(THESTAE_STR));
}

#[test]
fn one_copy_evolve_next_turn_removes_thestae_plays() {
    let (db, st, me) = setup(1, 4, 4, false);
    let legal = legal_actions(&db, &st);
    assert_eq!(acting_player(&st), me);
    assert!(
        thestae1_applies(&st, me, &legal),
        "one copy + evolve next turn must apply"
    );
    let plays = thestae_play_indices(&st, me, &legal);
    assert!(!plays.is_empty(), "Thestae must be playable");
    let filtered = filter_cand_xrules(&st, me, xrules_on(), &legal, all_idx(&legal));
    assert!(
        filtered
            .iter()
            .all(|&i| !action_plays_thestae(&st, me, &legal[i])),
        "Thestae plays must be removed"
    );
    assert!(!filtered.is_empty());
    let off = filter_cand_xrules(&st, me, XRules::default(), &legal, all_idx(&legal));
    assert_eq!(off, all_idx(&legal));
}

#[test]
fn two_copies_unchanged() {
    let (db, st, me) = setup(2, 4, 4, false);
    let legal = legal_actions(&db, &st);
    assert!(!thestae1_applies(&st, me, &legal));
    assert!(!thestae_play_indices(&st, me, &legal).is_empty());
    let on = filter_cand_xrules(&st, me, xrules_on(), &legal, all_idx(&legal));
    let off = filter_cand_xrules(&st, me, XRules::default(), &legal, all_idx(&legal));
    assert_eq!(on, off);
    assert_eq!(on, all_idx(&legal));
}

#[test]
fn three_copies_unchanged() {
    let (db, st, me) = setup(3, 4, 4, false);
    let legal = legal_actions(&db, &st);
    assert!(!thestae1_applies(&st, me, &legal));
    let on = filter_cand_xrules(&st, me, xrules_on(), &legal, all_idx(&legal));
    assert_eq!(on, all_idx(&legal));
}

#[test]
fn evolve_legal_now_unchanged() {
    let (db, st, me) = setup(1, 5, 4, true);
    let legal = legal_actions(&db, &st);
    assert!(
        legal.iter().any(|a| matches!(a, Action::Evolve { .. })),
        "evolve must be legal on unlock turn"
    );
    assert!(!thestae_play_indices(&st, me, &legal).is_empty());
    assert!(!thestae1_applies(&st, me, &legal));
    let on = filter_cand_xrules(&st, me, xrules_on(), &legal, all_idx(&legal));
    assert_eq!(on, all_idx(&legal));
}

#[test]
fn no_evolve_next_turn_unchanged() {
    let (db, st, me) = setup(1, 3, 4, false);
    let legal = legal_actions(&db, &st);
    assert_eq!(st.player(me).turns_taken, 3);
    assert!(!thestae_play_indices(&st, me, &legal).is_empty());
    assert!(!thestae1_applies(&st, me, &legal));
    let on = filter_cand_xrules(&st, me, xrules_on(), &legal, all_idx(&legal));
    assert_eq!(on, all_idx(&legal));
}

#[test]
fn thestae_not_playable_unchanged() {
    let (db, st, me) = setup(1, 4, 0, false);
    let legal = legal_actions(&db, &st);
    assert!(thestae_play_indices(&st, me, &legal).is_empty());
    assert!(!thestae1_applies(&st, me, &legal));
    let on = filter_cand_xrules(&st, me, xrules_on(), &legal, all_idx(&legal));
    assert_eq!(on, all_idx(&legal));
}

#[test]
fn other_cards_never_removed() {
    let (db, st, me) = setup(1, 4, 4, false);
    let legal = legal_actions(&db, &st);
    let cheap = cid(CHEAP);
    let cheap_idx: Vec<usize> = legal
        .iter()
        .enumerate()
        .filter(|(_, a)| match a {
            Action::Play { hand } => st
                .player(me)
                .hand
                .get(*hand as usize)
                .is_some_and(|c| c.card == cheap),
            _ => false,
        })
        .map(|(i, _)| i)
        .collect();
    assert!(!cheap_idx.is_empty(), "cheap follower must be playable");
    let filtered = filter_cand_xrules(&st, me, xrules_on(), &legal, all_idx(&legal));
    for i in cheap_idx {
        assert!(filtered.contains(&i), "other-card play {i} was removed");
    }
    assert!(filtered
        .iter()
        .any(|&i| matches!(legal[i], Action::EndTurn)));
}

#[test]
fn never_empty_candidate_set() {
    let (db, st, me) = setup(1, 4, 4, false);
    let legal = legal_actions(&db, &st);
    let plays = thestae_play_indices(&st, me, &legal);
    assert!(!plays.is_empty());
    let filtered = filter_cand_xrules(&st, me, xrules_on(), &legal, plays.clone());
    assert_eq!(filtered, plays, "must keep the last remaining candidates");
}

#[test]
fn evolve_conditions_match_probe_formula() {
    let (db, st, me) = setup(1, 4, 4, false);
    let p = st.player(me);
    assert!(!p.is_second);
    assert_eq!(p.turns_taken, 4);
    assert!(p.ep > 0);
    let legal = legal_actions(&db, &st);
    assert!(!legal.iter().any(|a| matches!(a, Action::Evolve { .. })));
    // Probe: evolve_next_turn = !unlocked && (turns_taken+1 >= 5) && ep > 0.
    let unlocked = p.turns_taken >= 5;
    let next_unlocked = p.turns_taken + 1 >= 5;
    assert!(!unlocked && next_unlocked);
    assert!(thestae1_applies(&st, me, &legal));

    let (db, st, me) = setup(1, 5, 4, true);
    let p = st.player(me);
    assert!(p.turns_taken >= 5);
    let legal = legal_actions(&db, &st);
    assert!(!thestae1_applies(&st, me, &legal));
}

#[test]
fn native_choose_and_job_never_play_lone_thestae() {
    let (db, st, me) = setup(1, 4, 4, false);
    let legal = legal_actions(&db, &st);
    assert!(thestae1_applies(&st, me, &legal));
    // Tiny search: the filter runs in `prepare_roots` before expansion.
    let spec = "h0:value=v0,nodes=8,k=1,xrules=thestae1";
    let mut h = parse_h0(spec);
    let mut rng = policy_rng(1);
    let idx = h.choose(&db, &st, &legal, &mut rng);
    assert!(
        !action_plays_thestae(&st, me, &legal[idx]),
        "native choose played Thestae: {:?}",
        legal[idx]
    );

    let (mut job, mut step) = H0Job::start(&db, &st, spec, 1).expect("job start");
    loop {
        match step {
            JobStep::Done { index, .. } => {
                assert!(
                    !action_plays_thestae(&st, me, &legal[index as usize]),
                    "job played Thestae"
                );
                break;
            }
            JobStep::Kill { roll: false } => {
                let out = arena_engine::kill_det(&db, &st, spec, 1).expect("kill_det");
                step = job.provide_kill_det(&db, out).expect("provide_kill_det");
            }
            JobStep::Kill { roll: true } | JobStep::AwaitRoll => {
                let out = arena_engine::kill_roll(&db, &st, spec, 1).expect("kill_roll");
                step = job.provide_kill_roll(&db, out).expect("provide_kill_roll");
            }
            JobStep::Worlds { budgets } => {
                let mut outs = Vec::new();
                for (r, budget) in budgets.iter().enumerate() {
                    outs.push(arena_engine::world(&db, &st, spec, 1, r, *budget).expect("world"));
                }
                step = job.finish(&db, &outs).expect("finish");
            }
        }
    }
}

#[test]
fn native_threads_and_job_identity_with_xrules() {
    let (db, st, me) = setup(1, 4, 4, false);
    let legal = legal_actions(&db, &st);
    assert!(thestae1_applies(&st, me, &legal));
    let mut seen: Option<usize> = None;
    for threads in [1u32, 4, 8] {
        let spec = format!("h0:value=v0,nodes=8,k=1,alloc=world,xrules=thestae1,threads={threads}");
        let mut h = parse_h0(&spec);
        let mut rng = policy_rng(1);
        let idx = h.choose(&db, &st, &legal, &mut rng);
        assert!(
            !action_plays_thestae(&st, me, &legal[idx]),
            "threads={threads} played Thestae"
        );
        match seen {
            None => seen = Some(idx),
            Some(prev) => assert_eq!(idx, prev, "threads={threads} vs 1"),
        }

        let (mut job, mut step) = H0Job::start(&db, &st, &spec, 1).expect("job start");
        let job_idx = loop {
            match step {
                JobStep::Done { index, .. } => break index as usize,
                JobStep::Kill { roll: false } => {
                    let out = arena_engine::kill_det(&db, &st, &spec, 1).expect("kill_det");
                    step = job.provide_kill_det(&db, out).expect("provide_kill_det");
                }
                JobStep::Kill { roll: true } | JobStep::AwaitRoll => {
                    let out = arena_engine::kill_roll(&db, &st, &spec, 1).expect("kill_roll");
                    step = job.provide_kill_roll(&db, out).expect("provide_kill_roll");
                }
                JobStep::Worlds { budgets } => {
                    let mut outs = Vec::new();
                    for (r, budget) in budgets.iter().enumerate() {
                        outs.push(
                            arena_engine::world(&db, &st, &spec, 1, r, *budget).expect("world"),
                        );
                    }
                    step = job.finish(&db, &outs).expect("finish");
                }
            }
        };
        assert_eq!(job_idx, idx, "job vs choose threads={threads}");
    }
}

#[test]
fn default_off_does_not_filter() {
    let (db, st, me) = setup(1, 4, 4, false);
    let legal = legal_actions(&db, &st);
    assert!(thestae1_applies(&st, me, &legal));
    let h = parse_h0("h0");
    assert!(h.xrules.is_empty());
    let filtered = filter_cand_xrules(&st, me, h.xrules, &legal, all_idx(&legal));
    assert_eq!(filtered, all_idx(&legal));
}

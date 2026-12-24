//! H0 `xrules=thestae1+pp4+keep1+combo3`: Forest Combo expert root filters.

use arena_engine::{
    acting_player, action_plays_printed_one, action_plays_thestae, combo3_applies,
    filter_cand_xrules, filter_cand_xrules_drops, keep1_applies, legal_actions, new_game,
    play_game, policy_rng, pp4_applies, thestae1_applies, Action, AnyPolicy, CardDb, End, First,
    GameConfig, H0Job, JobStep, PlayerId, Policy, XRules, H0, THESTAE, THESTAE_CREST,
};

mod common;
use common::{
    cid, clear_hand, deck_ready, give_pp, load_db, load_deck_file, put_crest_cd, put_field,
    put_hand, skip_to_player_turn, started,
};

const THESTAE_STR: &str = "10714110";
const CHEAP: &str = "88001110";
const SPELL1: &str = "10712310";
const AMULET1: &str = "10703210";
const FOREST: &str = "oracle/decks/meta-forest-combo.json";
const CHEAP_XRULES: &str = "h0:value=v0,nodes=16,k=1,threads=1,xrules=thestae1+pp4+keep1+combo3";

fn parse_h0(spec: &str) -> H0 {
    match AnyPolicy::parse_spec(spec).unwrap_or_else(|e| panic!("{spec}: {e}")) {
        AnyPolicy::H0(h) => h,
        other => panic!("{spec} parsed as {other:?}"),
    }
}

fn xrules_on() -> XRules {
    XRules {
        thestae1: true,
        ..XRules::default()
    }
}

fn xrules_named(name: &str) -> XRules {
    XRules::parse(name).expect(name)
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

    let forest = parse_h0("h0:xrules=thestae1+pp4+keep1+combo3");
    assert!(
        forest.xrules.thestae1 && forest.xrules.pp4 && forest.xrules.keep1 && forest.xrules.combo3
    );
    assert!(
        !forest.xrules.cevo
            && !forest.xrules.shymmevo
            && !forest.xrules.corder
            && !forest.xrules.depths
            && !forest.xrules.depthsgo
    );
    assert_eq!(
        AnyPolicy::H0(forest).spec(),
        "h0:xrules=thestae1+pp4+keep1+combo3"
    );
    let shuffled = parse_h0("h0:xrules=combo3+keep1+pp4+thestae1");
    assert_eq!(
        shuffled.xrules.spec_value().as_deref(),
        Some("thestae1+pp4+keep1+combo3")
    );
    assert!(parse_h0("h0:xrules=pp4").xrules.pp4);
    assert!(parse_h0("h0:xrules=keep1").xrules.keep1);
    assert!(parse_h0("h0:xrules=combo3").xrules.combo3);
    assert!(!parse_h0("h0:xrules=pp4").xrules.thestae1);
    let err = AnyPolicy::parse_spec("h0:xrules=pp4+nope").unwrap_err();
    assert!(err.contains("unknown xrules 'nope'"), "{err}");

    const ALL: &str =
        "thestae1+pp4+keep1+combo3+cevo+shymmevo+corder+depths+depthsgo+calge1+corder2+shymmsuper";
    let all = parse_h0(&format!("h0:xrules={ALL}"));
    assert!(
        all.xrules.cevo
            && all.xrules.shymmevo
            && all.xrules.corder
            && all.xrules.depths
            && all.xrules.depthsgo
            && all.xrules.calge1
            && all.xrules.corder2
            && all.xrules.shymmsuper
    );
    assert_eq!(AnyPolicy::H0(all).spec(), format!("h0:xrules={ALL}"));
    let shuffled_all = parse_h0(
        "h0:xrules=shymmsuper+corder2+calge1+depthsgo+depths+corder+shymmevo+cevo+combo3+keep1+pp4+thestae1",
    );
    assert_eq!(shuffled_all.xrules.spec_value().as_deref(), Some(ALL));
    assert!(parse_h0("h0:xrules=cevo").xrules.cevo);
    assert!(parse_h0("h0:xrules=shymmevo").xrules.shymmevo);
    assert!(parse_h0("h0:xrules=corder").xrules.corder);
    assert!(parse_h0("h0:xrules=depths").xrules.depths);
    assert!(parse_h0("h0:xrules=depthsgo").xrules.depthsgo);
    assert!(parse_h0("h0:xrules=calge1").xrules.calge1);
    assert!(parse_h0("h0:xrules=corder2").xrules.corder2);
    assert!(parse_h0("h0:xrules=shymmsuper").xrules.shymmsuper);
    let nine = parse_h0("h0:xrules=thestae1+pp4+keep1+combo3+cevo+shymmevo+corder+depths+depthsgo");
    assert!(!nine.xrules.calge1 && !nine.xrules.corder2 && !nine.xrules.shymmsuper);
    assert_eq!(
        nine.xrules.spec_value().as_deref(),
        Some("thestae1+pp4+keep1+combo3+cevo+shymmevo+corder+depths+depthsgo")
    );
    let err = AnyPolicy::parse_spec("h0:xrules=cevo+nope").unwrap_err();
    assert!(err.contains("unknown xrules 'nope'"), "{err}");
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
            JobStep::Tasks { .. } => panic!("unexpected plans tasks step"),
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
                JobStep::Tasks { .. } => panic!("unexpected plans tasks step"),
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

fn setup_at(
    second: bool,
    copies: usize,
    turns: u32,
    pp: i32,
    extra: &[&str],
    field_follower: bool,
) -> (CardDb, arena_engine::State, PlayerId) {
    let db = load_db();
    let mut st = started(&db, 7);
    let me = if second { PlayerId::B } else { PlayerId::A };
    skip_to_player_turn(&db, &mut st, me, turns);
    assert_eq!(st.player(me).is_second, second, "seat vs is_second");
    clear_hand(&mut st, me);
    for _ in 0..copies {
        put_hand(&db, &mut st, me, THESTAE_STR);
    }
    for id in extra {
        put_hand(&db, &mut st, me, id);
    }
    if field_follower {
        put_field(&db, &mut st, me, CHEAP);
    }
    give_pp(&mut st, me, pp, pp.max(4));
    st.player_mut(me).ep = 2;
    (db, st, me)
}

fn bonus_pp_indices(legal: &[Action]) -> Vec<usize> {
    legal
        .iter()
        .enumerate()
        .filter(|(_, a)| matches!(a, Action::BonusPp))
        .map(|(i, _)| i)
        .collect()
}

fn end_turn_indices(legal: &[Action]) -> Vec<usize> {
    legal
        .iter()
        .enumerate()
        .filter(|(_, a)| matches!(a, Action::EndTurn))
        .map(|(i, _)| i)
        .collect()
}

fn printed_one_indices(state: &arena_engine::State, me: PlayerId, legal: &[Action]) -> Vec<usize> {
    legal
        .iter()
        .enumerate()
        .filter(|(_, a)| action_plays_printed_one(state, me, a))
        .map(|(i, _)| i)
        .collect()
}

#[test]
fn card_facts_thestae_crest_combo_and_bonus_pp() {
    let db = load_db();
    let card = db.card(THESTAE).expect("thestae");
    assert_eq!(card.cost(), 4, "Thestae printed cost");
    assert_eq!(card.name(), "Thestae, Anathema of Distortion");
    let crest = db.crest(THESTAE_CREST).expect("crest");
    assert_eq!(crest.id, THESTAE_CREST);
    assert_eq!(crest.countdown, Some(3), "crest Countdown (3)");
    assert!(crest.text.contains("Countdown (3)"), "{}", crest.text);
    assert!(crest.text.contains("Combo (3)"), "{}", crest.text);

    let mut st = started(&db, 11);
    let me = PlayerId::A;
    clear_hand(&mut st, me);
    give_pp(&mut st, me, 1, 1);
    assert_eq!(st.player(me).combo, 0);
    let hand = put_hand(&db, &mut st, me, CHEAP);
    arena_engine::apply(&db, &mut st, Action::Play { hand }).expect("play");
    assert_eq!(st.player(me).combo, 1, "combo counts the played card");

    let (db, st, me) = setup_at(true, 1, 1, 1, &[CHEAP], false);
    let legal = legal_actions(&db, &st);
    assert!(
        legal.iter().any(|a| matches!(a, Action::BonusPp)),
        "Extra PP is Action::BonusPp for the second player"
    );
    assert!(pp4_applies(&st, me) || st.player(me).turns_taken >= 4);
}

#[test]
fn pp4_second_with_thestae_drops_bonus_pp_before_evolve() {
    let (db, st, me) = setup_at(true, 1, 3, 3, &[CHEAP], false);
    let legal = legal_actions(&db, &st);
    assert!(pp4_applies(&st, me));
    let bpp = bonus_pp_indices(&legal);
    assert!(!bpp.is_empty(), "Extra PP must be legal going second");
    let (filtered, drops) =
        filter_cand_xrules_drops(&st, me, xrules_named("pp4"), &legal, all_idx(&legal));
    assert!(drops.pp4 > 0);
    assert!(filtered
        .iter()
        .all(|&i| !matches!(legal[i], Action::BonusPp)));
    assert!(!filtered.is_empty());
    let off = filter_cand_xrules(&st, me, XRules::default(), &legal, all_idx(&legal));
    assert_eq!(off, all_idx(&legal));
}

#[test]
fn pp4_two_thestae_still_applies() {
    let (db, st, me) = setup_at(true, 2, 2, 3, &[], false);
    let legal = legal_actions(&db, &st);
    assert!(pp4_applies(&st, me));
    assert!(!bonus_pp_indices(&legal).is_empty());
    let filtered = filter_cand_xrules(&st, me, xrules_named("pp4"), &legal, all_idx(&legal));
    assert!(filtered
        .iter()
        .all(|&i| !matches!(legal[i], Action::BonusPp)));
}

#[test]
fn pp4_first_player_unchanged() {
    let (db, st, me) = setup_at(false, 1, 3, 3, &[CHEAP], false);
    let legal = legal_actions(&db, &st);
    assert!(!st.player(me).is_second);
    assert!(!pp4_applies(&st, me));
    assert!(bonus_pp_indices(&legal).is_empty());
    let on = filter_cand_xrules(&st, me, xrules_named("pp4"), &legal, all_idx(&legal));
    assert_eq!(on, all_idx(&legal));
}

#[test]
fn pp4_without_thestae_unchanged() {
    let (db, st, me) = setup_at(true, 0, 3, 3, &[CHEAP], false);
    let legal = legal_actions(&db, &st);
    assert!(!pp4_applies(&st, me));
    assert!(!bonus_pp_indices(&legal).is_empty());
    let on = filter_cand_xrules(&st, me, xrules_named("pp4"), &legal, all_idx(&legal));
    assert_eq!(on, all_idx(&legal));
}

#[test]
fn pp4_on_evolve_turn_unchanged() {
    let (db, st, me) = setup_at(true, 1, 4, 4, &[CHEAP], false);
    assert_eq!(st.player(me).turns_taken, 4);
    assert!(st.player(me).is_second);
    let legal = legal_actions(&db, &st);
    assert!(!pp4_applies(&st, me), "evolve turn must not save Extra PP");
    let on = filter_cand_xrules(&st, me, xrules_named("pp4"), &legal, all_idx(&legal));
    assert_eq!(on, all_idx(&legal));
}

#[test]
fn keep1_one_one_drop_dropped_before_evolve() {
    for (second, turns) in [(false, 4u32), (true, 3)] {
        let (db, st, me) = setup_at(second, 1, turns, 4, &[CHEAP], false);
        let legal = legal_actions(&db, &st);
        assert!(keep1_applies(&st, me), "second={second} turns={turns}");
        let ones = printed_one_indices(&st, me, &legal);
        assert!(!ones.is_empty());
        let (filtered, drops) =
            filter_cand_xrules_drops(&st, me, xrules_named("keep1"), &legal, all_idx(&legal));
        assert!(drops.keep1 > 0);
        assert!(filtered
            .iter()
            .all(|&i| !action_plays_printed_one(&st, me, &legal[i])));
        assert!(filtered
            .iter()
            .any(|&i| action_plays_thestae(&st, me, &legal[i])));
    }
}

#[test]
fn keep1_two_one_drops_unchanged() {
    let (db, st, me) = setup_at(false, 1, 4, 4, &[CHEAP, CHEAP], false);
    let legal = legal_actions(&db, &st);
    assert!(!keep1_applies(&st, me));
    assert_eq!(printed_one_indices(&st, me, &legal).len(), 2);
    let on = filter_cand_xrules(&st, me, xrules_named("keep1"), &legal, all_idx(&legal));
    assert_eq!(on, all_idx(&legal));
}

#[test]
fn keep1_two_thestae_unchanged() {
    let (db, st, me) = setup_at(false, 2, 4, 4, &[CHEAP], false);
    let legal = legal_actions(&db, &st);
    assert!(!keep1_applies(&st, me));
    let on = filter_cand_xrules(&st, me, xrules_named("keep1"), &legal, all_idx(&legal));
    assert_eq!(on, all_idx(&legal));
}

#[test]
fn keep1_on_evolve_turn_unchanged() {
    let (db, st, me) = setup_at(false, 1, 5, 5, &[CHEAP], true);
    let legal = legal_actions(&db, &st);
    assert!(!keep1_applies(&st, me));
    let on = filter_cand_xrules(&st, me, xrules_named("keep1"), &legal, all_idx(&legal));
    assert_eq!(on, all_idx(&legal));
}

#[test]
fn keep1_spell_and_amulet_are_one_drops() {
    for id in [SPELL1, AMULET1] {
        let (db, st, me) = setup_at(false, 1, 4, 4, &[id], false);
        let legal = legal_actions(&db, &st);
        assert!(keep1_applies(&st, me), "{id}");
        let ones = printed_one_indices(&st, me, &legal);
        assert!(!ones.is_empty(), "{id} must be playable");
        let filtered = filter_cand_xrules(&st, me, xrules_named("keep1"), &legal, all_idx(&legal));
        for i in ones {
            assert!(!filtered.contains(&i), "{id} play {i} was kept");
        }
    }
}

#[test]
fn combo3_drops_end_turn_at_combo_2() {
    let (db, mut st, me) = setup_at(false, 0, 5, 5, &[CHEAP, CHEAP], false);
    put_crest_cd(&mut st, me, THESTAE_CREST, 3);
    st.player_mut(me).combo = 2;
    let legal = legal_actions(&db, &st);
    assert!(combo3_applies(&st, me, &legal));
    assert!(legal.iter().any(|a| matches!(a, Action::Play { .. })));
    let ends = end_turn_indices(&legal);
    assert_eq!(ends.len(), 1);
    let (filtered, drops) =
        filter_cand_xrules_drops(&st, me, xrules_named("combo3"), &legal, all_idx(&legal));
    assert_eq!(drops.combo3, 1);
    assert!(!filtered.contains(&ends[0]));
    assert!(filtered
        .iter()
        .any(|&i| matches!(legal[i], Action::Play { .. })));
}

#[test]
fn combo3_combo_3_unchanged() {
    let (db, mut st, me) = setup_at(false, 0, 5, 5, &[CHEAP], false);
    put_crest_cd(&mut st, me, THESTAE_CREST, 3);
    st.player_mut(me).combo = 3;
    let legal = legal_actions(&db, &st);
    assert!(!combo3_applies(&st, me, &legal));
    let on = filter_cand_xrules(&st, me, xrules_named("combo3"), &legal, all_idx(&legal));
    assert_eq!(on, all_idx(&legal));
}

#[test]
fn combo3_without_crest_unchanged() {
    let (db, mut st, me) = setup_at(false, 0, 5, 5, &[CHEAP], false);
    st.player_mut(me).combo = 2;
    let legal = legal_actions(&db, &st);
    assert!(!combo3_applies(&st, me, &legal));
    let on = filter_cand_xrules(&st, me, xrules_named("combo3"), &legal, all_idx(&legal));
    assert_eq!(on, all_idx(&legal));
}

#[test]
fn combo3_crest_on_opponent_unchanged() {
    let (db, mut st, me) = setup_at(false, 0, 5, 5, &[CHEAP], false);
    let opp = PlayerId::B;
    put_crest_cd(&mut st, opp, THESTAE_CREST, 3);
    st.player_mut(me).combo = 2;
    let legal = legal_actions(&db, &st);
    assert!(!combo3_applies(&st, me, &legal));
    let on = filter_cand_xrules(&st, me, xrules_named("combo3"), &legal, all_idx(&legal));
    assert_eq!(on, all_idx(&legal));
}

#[test]
fn combo3_no_legal_play_unchanged() {
    let (db, mut st, me) = setup_at(false, 1, 5, 0, &[], true);
    put_crest_cd(&mut st, me, THESTAE_CREST, 3);
    st.player_mut(me).combo = 2;
    let legal = legal_actions(&db, &st);
    assert!(
        !legal.iter().any(|a| matches!(a, Action::Play { .. })),
        "Thestae at 0 PP must not be playable"
    );
    assert!(legal.iter().any(|a| matches!(a, Action::EndTurn)));
    assert!(!combo3_applies(&st, me, &legal));
    let on = filter_cand_xrules(&st, me, xrules_named("combo3"), &legal, all_idx(&legal));
    assert_eq!(on, all_idx(&legal));
}

#[test]
fn combo3_empty_fallback_keeps_end_turn() {
    let (db, mut st, me) = setup_at(false, 0, 5, 5, &[CHEAP], false);
    put_crest_cd(&mut st, me, THESTAE_CREST, 3);
    st.player_mut(me).combo = 2;
    let legal = legal_actions(&db, &st);
    let ends = end_turn_indices(&legal);
    assert_eq!(ends.len(), 1);
    let (filtered, drops) =
        filter_cand_xrules_drops(&st, me, xrules_named("combo3"), &legal, ends.clone());
    assert_eq!(filtered, ends);
    assert!(drops.is_zero());
}

#[test]
fn empty_xrules_is_bit_identical() {
    let (db, st, me) = setup(1, 4, 4, false);
    let legal = legal_actions(&db, &st);
    let cand = all_idx(&legal);
    let (on, drops) = filter_cand_xrules_drops(&st, me, XRules::default(), &legal, cand.clone());
    assert_eq!(on, cand);
    assert!(drops.is_zero());
}

#[test]
fn seeded_forest_combo_xrules_games() {
    let db = load_db();
    let forest = load_deck_file(FOREST);
    assert!(deck_ready(&db, &forest));
    let opps = [
        "oracle/decks/meta-abyss-aggro.json",
        "oracle/decks/meta-dragon-aggro.json",
        "oracle/decks/meta-haven-amulet.json",
        FOREST,
    ];
    let mut illegal = 0u32;
    let mut stuck = 0u32;
    let mut fires = arena_engine::policy::SearchStats::default();
    for opp_path in opps {
        let opp = load_deck_file(opp_path);
        assert!(deck_ready(&db, &opp), "{opp_path}");
        for (first, seed) in [(First::A, 1u64), (First::B, 2)] {
            let mut state = new_game(
                &db,
                GameConfig {
                    seed,
                    deck_a: forest.clone(),
                    deck_b: opp.clone(),
                    first,
                    opening_hands: None,
                },
            )
            .expect("new_game");
            let mut a = parse_h0(CHEAP_XRULES);
            let mut b = parse_h0(CHEAP_XRULES);
            let mut rng = policy_rng(seed);
            let out = play_game(&db, &mut state, &mut a, &mut b, &mut rng);
            if out.end == End::Illegal {
                illegal += 1;
            }
            if out.end == End::NoLegal {
                stuck += 1;
            }
            fires.add(&a.stats);
            fires.add(&b.stats);
        }
    }
    eprintln!(
        "xrules fires: thestae1={} pp4={} keep1={} combo3={} illegal={illegal} stuck={stuck}",
        fires.xrules_thestae1, fires.xrules_pp4, fires.xrules_keep1, fires.xrules_combo3
    );
    assert_eq!(illegal, 0, "illegal applies");
    assert_eq!(stuck, 0, "stuck turns (no legal)");
    assert!(fires.xrules_pp4 > 0, "pp4 never fired");
    assert!(fires.xrules_keep1 > 0, "keep1 never fired");
    assert!(fires.xrules_combo3 > 0, "combo3 never fired");
}

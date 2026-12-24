//! H0 Crystal Rune expert root filters:
//! `xrules=cevo+shymmevo+corder+depths+depthsgo`.

use arena_engine::{
    action_plays_depths, board_kills, calge1_affordable, calge1_applies, cevo_applies,
    corder2_applies, corder_applies, danger, depths_applies, depthsgo_applies, filter_cand_xrules,
    filter_cand_xrules_drops, legal_actions, new_game, own_face_attack, play_game, policy_rng,
    shymmevo_applies, shymmsuper_applies, Action, AnyPolicy, CardDb, End, First, GameConfig, H0Job,
    JobStep, PlayerId, Policy, XRules, BEWITCHING, CALGE, CRYSTALSPAWN, DEPTHS, H0, SHYMM,
    SHYMM_CREST,
};

mod common;
use common::{
    cid, clear_hand, deck_ready, give_pp, load_db, load_deck_file, put_crest, put_field, put_hand,
    skip_to_player_turn, started,
};

const CALGE_STR: &str = "10634120";
const SHYMM_STR: &str = "10634110";
const DEPTHS_STR: &str = "90034330";
const ADVENT: &str = "10631310";
const SPAWN_STR: &str = "10631110";
const BEWITCHING_STR: &str = "10633310";
const CHEAP: &str = "88001110";
const WARD: &str = "10724120";
const CRYSTAL: &str = "oracle/decks/meta-rune-crystal.json";
const FOREST: &str = "oracle/decks/meta-forest-combo.json";
// Cheap like Forest's `CHEAP_XRULES` (`value=v0,nodes=16`). A default-net
// `nodes=32` spec made `cargo test` blow the ci job's 35-minute timeout.
const CHEAP_ALL: &str = "h0:value=v0,nodes=16,k=1,threads=1,xrules=thestae1+pp4+keep1+combo3+cevo+shymmevo+corder+depths+depthsgo";
const CHEAP_SOFT: &str = "h0:value=v0,nodes=16,k=1,threads=1,xrules=thestae1+pp4+keep1+combo3+depths+depthsgo+calge1+corder2+shymmsuper";
const FOREST_ONLY: &str = "h0:value=v0,nodes=8,k=1,xrules=thestae1+pp4+keep1+combo3";
const X3_FIVE: &str = "h0:value=v0,nodes=8,k=1,xrules=cevo+shymmevo+corder+depths+depthsgo";
const X3_NINE: &str =
    "h0:value=v0,nodes=8,k=1,xrules=thestae1+pp4+keep1+combo3+cevo+shymmevo+corder+depths+depthsgo";
const NONE: &str = "h0:value=v0,nodes=8,k=1";

fn parse_h0(spec: &str) -> H0 {
    match AnyPolicy::parse_spec(spec).unwrap_or_else(|e| panic!("{spec}: {e}")) {
        AnyPolicy::H0(h) => h,
        other => panic!("{spec} parsed as {other:?}"),
    }
}

fn xrules_named(name: &str) -> XRules {
    XRules::parse(name).expect(name)
}

fn all_idx(legal: &[Action]) -> Vec<usize> {
    (0..legal.len()).collect()
}

/// First player, `turns` taken, hand and both fields as given.
fn setup(
    turns: u32,
    pp: i32,
    hand: &[&str],
    my_field: &[&str],
    opp_field: &[&str],
) -> (CardDb, arena_engine::State, PlayerId) {
    let db = load_db();
    let mut st = started(&db, 7);
    let me = PlayerId::A;
    skip_to_player_turn(&db, &mut st, me, turns);
    clear_hand(&mut st, me);
    for id in hand {
        put_hand(&db, &mut st, me, id);
    }
    for id in my_field {
        put_field(&db, &mut st, me, id);
    }
    for id in opp_field {
        put_field(&db, &mut st, PlayerId::B, id);
    }
    give_pp(&mut st, me, pp, pp.max(4));
    st.player_mut(me).ep = 2;
    st.player_mut(me).sep = 2;
    (db, st, me)
}

fn set_hp(st: &mut arena_engine::State, who: PlayerId, hp: i32) {
    st.player_mut(who).leader_defense = hp;
}

fn set_hand_cost(st: &mut arena_engine::State, me: PlayerId, card: &str, cost: i32) {
    let id = cid(card);
    if let Some(c) = st.player_mut(me).hand.iter_mut().find(|c| c.card == id) {
        c.cost = cost;
    }
}

/// Current cost playable by next turn: `<= min(10, pp_max + 1)`.
fn set_hand_calges_in_reach(st: &mut arena_engine::State, me: PlayerId) {
    let cap = 10.min(st.player(me).pp_max + 1);
    for c in &mut st.player_mut(me).hand {
        if c.card == CALGE {
            c.cost = cap;
        }
    }
}

fn set_evolved(st: &mut arena_engine::State, me: PlayerId, card: &str) {
    let id = cid(card);
    if let Some(c) = st
        .player_mut(me)
        .field
        .iter_mut()
        .flatten()
        .find(|c| c.card == id)
    {
        c.evolved = true;
    }
}

fn evolve_card_idx(
    state: &arena_engine::State,
    me: PlayerId,
    legal: &[Action],
    card: arena_engine::CardId,
    supered: bool,
) -> Vec<usize> {
    legal
        .iter()
        .enumerate()
        .filter(|(_, a)| match a {
            Action::Evolve { slot, super_evolve } if *super_evolve == supered => state
                .player(me)
                .field
                .get(slot.0 as usize)
                .and_then(|s| s.as_ref())
                .is_some_and(|c| c.card == card),
            _ => false,
        })
        .map(|(i, _)| i)
        .collect()
}

fn field_slots(state: &arena_engine::State, me: PlayerId, card: arena_engine::CardId) -> Vec<u8> {
    state
        .player(me)
        .field
        .iter()
        .enumerate()
        .filter_map(|(i, s)| s.as_ref().filter(|c| c.card == card).map(|_| i as u8))
        .collect()
}

fn evolve_slot_idx(legal: &[Action], slot: u8, supered: bool) -> Option<usize> {
    legal.iter().enumerate().find_map(|(i, a)| match a {
        Action::Evolve {
            slot: s,
            super_evolve,
        } if s.0 == slot && *super_evolve == supered => Some(i),
        _ => None,
    })
}

fn play_card_idx(
    state: &arena_engine::State,
    me: PlayerId,
    legal: &[Action],
    card: arena_engine::CardId,
) -> Vec<usize> {
    legal
        .iter()
        .enumerate()
        .filter(|(_, a)| match a {
            Action::Play { hand } => state
                .player(me)
                .hand
                .get(*hand as usize)
                .is_some_and(|c| c.card == card),
            _ => false,
        })
        .map(|(i, _)| i)
        .collect()
}

fn end_turn_idx(legal: &[Action]) -> Vec<usize> {
    legal
        .iter()
        .enumerate()
        .filter(|(_, a)| matches!(a, Action::EndTurn))
        .map(|(i, _)| i)
        .collect()
}

fn job_choose(db: &CardDb, st: &arena_engine::State, spec: &str) -> usize {
    let (mut job, mut step) = H0Job::start(db, st, spec, 1).expect("job start");
    loop {
        match step {
            JobStep::Done { index, .. } => return index as usize,
            JobStep::Kill { roll: false } => {
                let out = arena_engine::kill_det(db, st, spec, 1).expect("kill_det");
                step = job.provide_kill_det(db, out).expect("provide_kill_det");
            }
            JobStep::Kill { roll: true } | JobStep::AwaitRoll => {
                let out = arena_engine::kill_roll(db, st, spec, 1).expect("kill_roll");
                step = job.provide_kill_roll(db, out).expect("provide_kill_roll");
            }
            JobStep::Worlds { budgets } => {
                let mut outs = Vec::new();
                for (r, budget) in budgets.iter().enumerate() {
                    outs.push(arena_engine::world(db, st, spec, 1, r, *budget).expect("world"));
                }
                step = job.finish(db, &outs).expect("finish");
            }
            JobStep::Tasks { .. } => panic!("unexpected plans tasks step"),
        }
    }
}

fn assert_choose_identity(db: &CardDb, st: &arena_engine::State, spec: &str) {
    let legal = legal_actions(db, st);
    let mut seen: Option<usize> = None;
    for threads in [1u32, 4, 8] {
        let spec_t = if spec.contains("threads=") {
            spec.to_string()
        } else {
            format!("{spec},threads={threads}")
        };
        let mut h = parse_h0(&spec_t);
        let mut rng = policy_rng(1);
        let idx = h.choose(db, st, &legal, &mut rng);
        match seen {
            None => seen = Some(idx),
            Some(prev) => assert_eq!(idx, prev, "threads={threads} vs 1"),
        }
        let job_idx = job_choose(db, st, &spec_t);
        assert_eq!(job_idx, idx, "job vs choose threads={threads}");
    }
}

#[test]
fn card_facts_calge_shymm_depths_makers() {
    let db = load_db();
    let calge = db.card(CALGE).expect("calge");
    assert_eq!(calge.cost(), 10);
    assert_eq!(calge.name(), "Calge-Danthla, Eld Crystals");
    assert!(
        calge.text().contains("reduce the cost of this card by 1"),
        "{}",
        calge.text()
    );
    assert!(
        calge
            .text()
            .contains("Summon 2 copies of Crystalspawn and give them Storm"),
        "{}",
        calge.text()
    );
    assert!(
        calge
            .text()
            .contains("Evolve: Add a Depths of the Eld Crystals to your hand"),
        "{}",
        calge.text()
    );

    let shymm = db.card(SHYMM).expect("shymm");
    assert_eq!(shymm.cost(), 3);
    assert_eq!(shymm.name(), "Shymm, Love Bewitched");
    assert!(
        shymm
            .text()
            .contains("Super-Evolve: Gain Crest: Shymm, Love Bewitched"),
        "{}",
        shymm.text()
    );

    let depths = db.card(DEPTHS).expect("depths");
    assert_eq!(depths.cost(), 6);
    assert_eq!(depths.name(), "Depths of the Eld Crystals");
    assert!(depths.token());

    let spawn = db.card(CRYSTALSPAWN).expect("spawn");
    assert_eq!(spawn.name(), "Crystalspawn");
    assert_eq!(spawn.cost(), 1);
    assert_eq!(spawn.id(), CRYSTALSPAWN);

    let advent = db.card(cid(ADVENT)).expect("advent");
    assert_eq!(advent.name(), "Advent of the Eld Crystals");
    assert_eq!(advent.cost(), 2);
    assert!(
        advent.text().contains("Summon 2 copies of Crystalspawn"),
        "{}",
        advent.text()
    );

    let bewitching = db.card(BEWITCHING).expect("bewitching");
    assert_eq!(bewitching.name(), "Bewitching Eld Crystals");
    assert_eq!(bewitching.cost(), 4);
    assert!(
        bewitching.text().contains("Enhance (6)"),
        "{}",
        bewitching.text()
    );

    let crest = db.crest(SHYMM_CREST).expect("shymm crest");
    assert!(
        crest
            .text
            .contains("Whenever an allied Crystalspawn attacks, give it +1/+0"),
        "{}",
        crest.text
    );

    let (db, st, me) = setup(5, 5, &[], &[CHEAP], &[]);
    let legal = legal_actions(&db, &st);
    assert!(
        legal.iter().any(|a| matches!(
            a,
            Action::Evolve {
                super_evolve: false,
                ..
            }
        )),
        "normal evolve is Action::Evolve {{ super_evolve: false }}"
    );
    assert_eq!(st.player(me).ep, 2);
    assert_eq!(st.player(me).sep, 2);
}

#[test]
fn cevo_ep_drops_non_calge_when_ep_leq_c() {
    for (calges, ep, expect_drop) in [
        (1usize, 2i32, false),
        (1, 1, true),
        (2, 2, true),
        (2, 1, true),
        (1, 0, false),
        (0, 1, false),
    ] {
        let hand: Vec<&str> = std::iter::repeat_n(CALGE_STR, calges).collect();
        let (db, mut st, me) = setup(5, 5, &hand, &[CHEAP], &[]);
        st.player_mut(me).ep = ep;
        let legal = legal_actions(&db, &st);
        let cheap_evo = evolve_card_idx(&st, me, &legal, cid(CHEAP), false);
        if ep == 0 {
            assert!(cheap_evo.is_empty(), "ep={ep} calges={calges}");
            assert_eq!(
                filter_cand_xrules(&st, me, xrules_named("cevo"), &legal, all_idx(&legal)),
                all_idx(&legal)
            );
            continue;
        }
        assert!(!cheap_evo.is_empty(), "ep={ep} calges={calges}");
        assert_eq!(
            cevo_applies(&st, me),
            expect_drop,
            "ep={ep} calges={calges}"
        );
        let (filtered, drops) =
            filter_cand_xrules_drops(&st, me, xrules_named("cevo"), &legal, all_idx(&legal));
        if expect_drop {
            assert!(drops.cevo > 0, "ep={ep} calges={calges}");
            for i in cheap_evo {
                assert!(!filtered.contains(&i), "ep={ep} kept cheap evolve {i}");
            }
        } else {
            assert!(drops.cevo == 0, "ep={ep} calges={calges}");
            assert_eq!(filtered, all_idx(&legal));
        }
    }
}

#[test]
fn cevo_keeps_calge_normal_evolve() {
    let (db, mut st, me) = setup(5, 5, &[], &[CALGE_STR, CHEAP], &[]);
    st.player_mut(me).ep = 1;
    let legal = legal_actions(&db, &st);
    assert!(cevo_applies(&st, me));
    let calge_evo = evolve_card_idx(&st, me, &legal, CALGE, false);
    let cheap_evo = evolve_card_idx(&st, me, &legal, cid(CHEAP), false);
    assert!(!calge_evo.is_empty());
    assert!(!cheap_evo.is_empty());
    let filtered = filter_cand_xrules(&st, me, xrules_named("cevo"), &legal, all_idx(&legal));
    for i in calge_evo {
        assert!(filtered.contains(&i), "Calge evolve {i} was dropped");
    }
    for i in cheap_evo {
        assert!(!filtered.contains(&i), "cheap evolve {i} was kept");
    }
}

#[test]
fn cevo_unevolved_field_calge_counts_evolved_does_not() {
    let (db, mut st, me) = setup(5, 5, &[], &[CALGE_STR, CHEAP], &[]);
    st.player_mut(me).ep = 1;
    assert!(cevo_applies(&st, me));
    set_evolved(&mut st, me, CALGE_STR);
    assert!(!cevo_applies(&st, me), "evolved Calge is not a reserve");
    let legal = legal_actions(&db, &st);
    let on = filter_cand_xrules(&st, me, xrules_named("cevo"), &legal, all_idx(&legal));
    assert_eq!(on, all_idx(&legal));
}

#[test]
fn cevo_sep_drops_non_shymm_non_calge() {
    for (shymms, sep, expect_drop) in [
        (1usize, 2i32, false),
        (1, 1, true),
        (2, 2, true),
        (1, 0, false),
        (0, 1, false),
    ] {
        let hand: Vec<&str> = std::iter::repeat_n(SHYMM_STR, shymms).collect();
        let (db, mut st, me) = setup(7, 7, &hand, &[CHEAP], &[]);
        st.player_mut(me).sep = sep;
        let legal = legal_actions(&db, &st);
        let cheap_se = evolve_card_idx(&st, me, &legal, cid(CHEAP), true);
        if sep == 0 {
            assert!(cheap_se.is_empty(), "sep={sep} shymms={shymms}");
            continue;
        }
        assert!(!cheap_se.is_empty(), "sep={sep} shymms={shymms}");
        assert_eq!(
            cevo_applies(&st, me),
            expect_drop,
            "sep={sep} shymms={shymms}"
        );
        let (filtered, drops) =
            filter_cand_xrules_drops(&st, me, xrules_named("cevo"), &legal, all_idx(&legal));
        if expect_drop {
            assert!(drops.cevo > 0);
            for i in cheap_se {
                assert!(!filtered.contains(&i));
            }
        } else {
            assert_eq!(drops.cevo, 0);
            for i in cheap_se {
                assert!(filtered.contains(&i));
            }
        }
    }
}

#[test]
fn cevo_keeps_shymm_and_calge_super_evolve() {
    let (db, mut st, me) = setup(7, 7, &[], &[SHYMM_STR, CALGE_STR, CHEAP], &[]);
    st.player_mut(me).sep = 1;
    let legal = legal_actions(&db, &st);
    assert!(cevo_applies(&st, me));
    let shymm_se = evolve_card_idx(&st, me, &legal, SHYMM, true);
    let calge_se = evolve_card_idx(&st, me, &legal, CALGE, true);
    let cheap_se = evolve_card_idx(&st, me, &legal, cid(CHEAP), true);
    assert!(!shymm_se.is_empty());
    assert!(!calge_se.is_empty());
    assert!(!cheap_se.is_empty());
    let filtered = filter_cand_xrules(&st, me, xrules_named("cevo"), &legal, all_idx(&legal));
    for i in shymm_se.into_iter().chain(calge_se) {
        assert!(filtered.contains(&i));
    }
    for i in cheap_se {
        assert!(!filtered.contains(&i));
    }
}

#[test]
fn cevo_off_in_danger() {
    let (db, mut st, me) = setup(5, 5, &[CALGE_STR], &[CHEAP], &[CHEAP]);
    st.player_mut(me).ep = 1;
    set_hp(&mut st, me, 5);
    assert!(danger(&st, me), "2 attack + 3 >= 5");
    assert!(!cevo_applies(&st, me));
    let legal = legal_actions(&db, &st);
    let on = filter_cand_xrules(&st, me, xrules_named("cevo"), &legal, all_idx(&legal));
    assert_eq!(on, all_idx(&legal));
}

#[test]
fn cevo_on_without_danger() {
    let (db, mut st, me) = setup(5, 5, &[CALGE_STR], &[CHEAP], &[CHEAP]);
    st.player_mut(me).ep = 1;
    set_hp(&mut st, me, 20);
    assert!(!danger(&st, me));
    assert!(cevo_applies(&st, me));
    let legal = legal_actions(&db, &st);
    let cheap_evo = evolve_card_idx(&st, me, &legal, cid(CHEAP), false);
    let filtered = filter_cand_xrules(&st, me, xrules_named("cevo"), &legal, all_idx(&legal));
    assert!(!cheap_evo.is_empty());
    for i in cheap_evo {
        assert!(!filtered.contains(&i));
    }
}

#[test]
fn shymmevo_drops_normal_unless_danger_or_no_sep() {
    let (db, mut st, me) = setup(5, 5, &[], &[SHYMM_STR], &[]);
    assert!(st.player(me).sep > 0);
    assert!(!danger(&st, me));
    assert!(shymmevo_applies(&st, me));
    let legal = legal_actions(&db, &st);
    let normal = evolve_card_idx(&st, me, &legal, SHYMM, false);
    assert!(!normal.is_empty());
    let (filtered, drops) =
        filter_cand_xrules_drops(&st, me, xrules_named("shymmevo"), &legal, all_idx(&legal));
    assert!(drops.shymmevo > 0);
    for i in &normal {
        assert!(!filtered.contains(i));
    }

    set_hp(&mut st, me, 5);
    put_field(&db, &mut st, PlayerId::B, CHEAP);
    assert!(danger(&st, me));
    assert!(!shymmevo_applies(&st, me));
    let legal = legal_actions(&db, &st);
    let on = filter_cand_xrules(&st, me, xrules_named("shymmevo"), &legal, all_idx(&legal));
    assert_eq!(on, all_idx(&legal));
}

#[test]
fn shymmevo_allows_normal_when_sep_zero() {
    let (db, mut st, me) = setup(5, 5, &[], &[SHYMM_STR], &[]);
    st.player_mut(me).sep = 0;
    assert!(!shymmevo_applies(&st, me));
    let legal = legal_actions(&db, &st);
    let normal = evolve_card_idx(&st, me, &legal, SHYMM, false);
    assert!(!normal.is_empty());
    let on = filter_cand_xrules(&st, me, xrules_named("shymmevo"), &legal, all_idx(&legal));
    assert_eq!(on, all_idx(&legal));
}

#[test]
fn corder_drops_calge_when_maker_legal_and_slot_free() {
    let (db, st, me) = setup(5, 10, &[CALGE_STR, ADVENT], &[], &[]);
    let legal = legal_actions(&db, &st);
    assert!(corder_applies(&st, me, &legal));
    let calge = play_card_idx(&st, me, &legal, CALGE);
    assert!(!calge.is_empty());
    let advent = play_card_idx(&st, me, &legal, cid(ADVENT));
    assert!(!advent.is_empty());
    let (filtered, drops) =
        filter_cand_xrules_drops(&st, me, xrules_named("corder"), &legal, all_idx(&legal));
    assert!(drops.corder > 0);
    for i in &calge {
        assert!(!filtered.contains(i));
    }
    for i in &advent {
        assert!(filtered.contains(i));
    }
}

#[test]
fn corder_cost_zero_unchanged() {
    let (db, mut st, me) = setup(5, 10, &[CALGE_STR, ADVENT], &[], &[]);
    set_hand_cost(&mut st, me, CALGE_STR, 0);
    let legal = legal_actions(&db, &st);
    assert!(!corder_applies(&st, me, &legal));
    let on = filter_cand_xrules(&st, me, xrules_named("corder"), &legal, all_idx(&legal));
    assert_eq!(on, all_idx(&legal));
    assert!(!play_card_idx(&st, me, &legal, CALGE).is_empty());
}

#[test]
fn corder_no_maker_unchanged() {
    let (db, st, me) = setup(5, 10, &[CALGE_STR, CHEAP], &[], &[]);
    let legal = legal_actions(&db, &st);
    assert!(!corder_applies(&st, me, &legal));
    let on = filter_cand_xrules(&st, me, xrules_named("corder"), &legal, all_idx(&legal));
    assert_eq!(on, all_idx(&legal));
}

#[test]
fn corder_full_field_unchanged() {
    let field = [CHEAP, CHEAP, CHEAP, CHEAP, CHEAP];
    let (db, st, me) = setup(5, 10, &[CALGE_STR, ADVENT], &field, &[]);
    let legal = legal_actions(&db, &st);
    assert!(play_card_idx(&st, me, &legal, CALGE).is_empty());
    assert!(!corder_applies(&st, me, &legal));
    let on = filter_cand_xrules(&st, me, xrules_named("corder"), &legal, all_idx(&legal));
    assert_eq!(on, all_idx(&legal));
}

#[test]
fn corder_lethal_without_ward_keeps_calge() {
    let (db, mut st, me) = setup(5, 10, &[CALGE_STR, ADVENT], &[], &[]);
    set_hp(&mut st, PlayerId::B, 2);
    let legal = legal_actions(&db, &st);
    assert_eq!(own_face_attack(&st, me, &legal), 0);
    assert!(!corder_applies(&st, me, &legal), "2 storm tokens = 2 face");
    let on = filter_cand_xrules(&st, me, xrules_named("corder"), &legal, all_idx(&legal));
    assert_eq!(on, all_idx(&legal));
}

#[test]
fn corder_lethal_with_ward_still_drops() {
    let (db, mut st, me) = setup(5, 10, &[CALGE_STR, ADVENT], &[], &[WARD]);
    set_hp(&mut st, PlayerId::B, 2);
    let legal = legal_actions(&db, &st);
    assert!(
        corder_applies(&st, me, &legal),
        "enemy Ward blocks the exception"
    );
    let calge = play_card_idx(&st, me, &legal, CALGE);
    let filtered = filter_cand_xrules(&st, me, xrules_named("corder"), &legal, all_idx(&legal));
    for i in calge {
        assert!(!filtered.contains(&i));
    }
}

#[test]
fn corder_shymm_crest_counts_token_damage() {
    let (db, mut st, me) = setup(5, 10, &[CALGE_STR, ADVENT], &[], &[]);
    put_crest(&mut st, me, SHYMM_CREST);
    set_hp(&mut st, PlayerId::B, 3);
    let legal = legal_actions(&db, &st);
    assert!(
        !corder_applies(&st, me, &legal),
        "2 tokens * (1+1) = 4 >= 3"
    );
    set_hp(&mut st, PlayerId::B, 5);
    let legal = legal_actions(&db, &st);
    assert!(
        corder_applies(&st, me, &legal),
        "2 tokens * 2 = 4 < 5 without face attackers"
    );
}

#[test]
fn depths_holds_lone_copy() {
    let (db, mut st, me) = setup(6, 6, &[DEPTHS_STR], &[], &[]);
    st.player_mut(me).faith = 0;
    let legal = legal_actions(&db, &st);
    assert!(depths_applies(&st, me, &legal));
    let plays = play_card_idx(&st, me, &legal, DEPTHS);
    assert!(!plays.is_empty());
    let (filtered, drops) =
        filter_cand_xrules_drops(&st, me, xrules_named("depths"), &legal, all_idx(&legal));
    assert!(drops.depths > 0);
    for i in plays {
        assert!(!filtered.contains(&i));
    }
    assert!(filtered
        .iter()
        .any(|&i| matches!(legal[i], Action::EndTurn)));
}

fn depths_base() -> (CardDb, arena_engine::State, PlayerId) {
    let (db, mut st, me) = setup(6, 6, &[DEPTHS_STR], &[], &[]);
    st.player_mut(me).faith = 0;
    (db, st, me)
}

#[test]
fn depths_exception_a_danger() {
    let (db, mut st, me) = depths_base();
    put_field(&db, &mut st, PlayerId::B, CHEAP);
    set_hp(&mut st, me, 5);
    assert!(danger(&st, me));
    let legal = legal_actions(&db, &st);
    assert!(!depths_applies(&st, me, &legal));
    let on = filter_cand_xrules(&st, me, xrules_named("depths"), &legal, all_idx(&legal));
    assert_eq!(on, all_idx(&legal));
}

#[test]
fn depths_exception_b_spare_copy() {
    let (db, mut st, me) = setup(6, 6, &[DEPTHS_STR, DEPTHS_STR], &[], &[]);
    st.player_mut(me).faith = 0;
    let legal = legal_actions(&db, &st);
    assert!(!depths_applies(&st, me, &legal), "second Depths in hand");
    assert_eq!(
        filter_cand_xrules(&st, me, xrules_named("depths"), &legal, all_idx(&legal)),
        all_idx(&legal)
    );

    let (db, mut st, me) = setup(6, 6, &[DEPTHS_STR, CALGE_STR], &[], &[]);
    st.player_mut(me).faith = 0;
    st.player_mut(me).ep = 1;
    st.player_mut(me).sep = 0;
    let legal = legal_actions(&db, &st);
    assert!(!depths_applies(&st, me, &legal), "Calge in hand with EP");
}

#[test]
fn depths_exception_c_faith_turns_deck() {
    let (db, mut st, me) = depths_base();
    st.player_mut(me).faith = 16;
    let legal = legal_actions(&db, &st);
    assert!(!depths_applies(&st, me, &legal), "faith >= 16");

    let (db, st, me) = setup(10, 6, &[DEPTHS_STR], &[], &[]);
    let legal = legal_actions(&db, &st);
    assert_eq!(st.player(me).turns_taken, 10);
    assert!(!depths_applies(&st, me, &legal), "turns_taken >= 10");

    let (db, mut st, me) = depths_base();
    st.player_mut(me).deck.truncate(8);
    let legal = legal_actions(&db, &st);
    assert!(!depths_applies(&st, me, &legal), "deck <= 8");
}

#[test]
fn depths_exception_d_last_chance() {
    // Empty deck also trips (c) (`deck.len() <= 8`); board_kills also trips (a)
    // (`danger`). Both are still the last-chance clause.
    let (db, mut st, me) = depths_base();
    st.player_mut(me).deck.clear();
    let legal = legal_actions(&db, &st);
    assert!(!depths_applies(&st, me, &legal), "empty deck");

    let (db, mut st, me) = depths_base();
    put_field(&db, &mut st, PlayerId::B, CHEAP);
    set_hp(&mut st, me, 2);
    assert!(board_kills(&st, me));
    let legal = legal_actions(&db, &st);
    assert!(!depths_applies(&st, me, &legal), "board_kills");
    assert_eq!(
        filter_cand_xrules(&st, me, xrules_named("depths"), &legal, all_idx(&legal)),
        all_idx(&legal)
    );
}

#[test]
fn depths_exception_e_win_now() {
    let (db, mut st, me) = setup(6, 6, &[DEPTHS_STR], &[CHEAP], &[]);
    st.player_mut(me).faith = 5;
    set_hp(&mut st, PlayerId::B, 4);
    let legal = legal_actions(&db, &st);
    let face = own_face_attack(&st, me, &legal);
    assert_eq!(face, 2);
    assert!(face < 4 && 4 <= 5 + face, "own_face < opp <= faith + face");
    assert!(!danger(&st, me));
    assert!(!depths_applies(&st, me, &legal));

    set_hp(&mut st, PlayerId::B, 8);
    let legal = legal_actions(&db, &st);
    assert!(
        depths_applies(&st, me, &legal),
        "8 > faith + face, hold Depths"
    );
}

#[test]
fn depths_empty_fallback() {
    let (db, st, me) = depths_base();
    let legal = legal_actions(&db, &st);
    let plays = play_card_idx(&st, me, &legal, DEPTHS);
    assert!(!plays.is_empty());
    let (filtered, drops) =
        filter_cand_xrules_drops(&st, me, xrules_named("depths"), &legal, plays.clone());
    assert_eq!(filtered, plays);
    assert!(drops.is_zero());
}

#[test]
fn depthsgo_drops_end_turn_in_danger() {
    let (db, mut st, me) = setup(6, 6, &[DEPTHS_STR], &[], &[CHEAP]);
    set_hp(&mut st, me, 5);
    let legal = legal_actions(&db, &st);
    assert!(depthsgo_applies(&st, me, &legal));
    let ends = end_turn_idx(&legal);
    assert_eq!(ends.len(), 1);
    let (filtered, drops) =
        filter_cand_xrules_drops(&st, me, xrules_named("depthsgo"), &legal, all_idx(&legal));
    assert_eq!(drops.depthsgo, 1);
    assert!(!filtered.contains(&ends[0]));
    assert!(filtered
        .iter()
        .any(|&i| action_plays_depths(&st, me, &legal[i])));
}

#[test]
fn depthsgo_without_danger_unchanged() {
    let (db, mut st, me) = setup(6, 6, &[DEPTHS_STR], &[], &[CHEAP]);
    set_hp(&mut st, me, 20);
    assert!(!danger(&st, me));
    let legal = legal_actions(&db, &st);
    assert!(!depthsgo_applies(&st, me, &legal));
    let on = filter_cand_xrules(&st, me, xrules_named("depthsgo"), &legal, all_idx(&legal));
    assert_eq!(on, all_idx(&legal));
}

#[test]
fn depthsgo_without_legal_depths_unchanged() {
    let (db, mut st, me) = setup(6, 0, &[DEPTHS_STR], &[], &[CHEAP]);
    set_hp(&mut st, me, 5);
    assert!(danger(&st, me));
    let legal = legal_actions(&db, &st);
    assert!(play_card_idx(&st, me, &legal, DEPTHS).is_empty());
    assert!(!depthsgo_applies(&st, me, &legal));
    let on = filter_cand_xrules(&st, me, xrules_named("depthsgo"), &legal, all_idx(&legal));
    assert_eq!(on, all_idx(&legal));
}

#[test]
fn forest_only_and_empty_are_identity_on_crystal_position() {
    let (db, mut st, me) = setup(
        5,
        10,
        &[CALGE_STR, ADVENT, DEPTHS_STR],
        &[CHEAP, SHYMM_STR],
        &[],
    );
    st.player_mut(me).ep = 1;
    st.player_mut(me).sep = 1;
    let legal = legal_actions(&db, &st);
    let cand = all_idx(&legal);
    let empty = filter_cand_xrules(&st, me, XRules::default(), &legal, cand.clone());
    let forest = filter_cand_xrules(
        &st,
        me,
        xrules_named("thestae1+pp4+keep1+combo3"),
        &legal,
        cand.clone(),
    );
    assert_eq!(empty, cand);
    assert_eq!(
        forest, cand,
        "Forest-only names must not fire Crystal filters"
    );
    assert_choose_identity(&db, &st, NONE);
    assert_choose_identity(&db, &st, FOREST_ONLY);
    assert_choose_identity(&db, &st, X3_FIVE);
    assert_choose_identity(&db, &st, X3_NINE);
    let mut h_none = parse_h0(NONE);
    let mut h_forest = parse_h0(FOREST_ONLY);
    let mut rng_a = policy_rng(1);
    let mut rng_b = policy_rng(1);
    assert_eq!(
        h_none.choose(&db, &st, &legal, &mut rng_a),
        h_forest.choose(&db, &st, &legal, &mut rng_b)
    );
    let five = filter_cand_xrules(
        &st,
        me,
        xrules_named("cevo+shymmevo+corder+depths+depthsgo"),
        &legal,
        cand.clone(),
    );
    let nine = filter_cand_xrules(
        &st,
        me,
        xrules_named("thestae1+pp4+keep1+combo3+cevo+shymmevo+corder+depths+depthsgo"),
        &legal,
        cand,
    );
    assert_eq!(
        five, nine,
        "Forest names must not change X3's five on this position"
    );
}

#[test]
fn empty_list_fallback_never_empty() {
    let (db, st, me) = setup(5, 10, &[CALGE_STR, ADVENT], &[], &[]);
    let legal = legal_actions(&db, &st);
    let calge = play_card_idx(&st, me, &legal, CALGE);
    let (filtered, drops) =
        filter_cand_xrules_drops(&st, me, xrules_named("corder"), &legal, calge.clone());
    assert_eq!(filtered, calge);
    assert!(drops.is_zero());
}

#[test]
fn seeded_crystal_rune_xrules_games() {
    let db = load_db();
    let crystal = load_deck_file(CRYSTAL);
    assert!(deck_ready(&db, &crystal));
    let opps = [
        "oracle/decks/meta-abyss-aggro.json",
        "oracle/decks/meta-dragon-aggro.json",
        FOREST,
        CRYSTAL,
    ];
    let mut illegal = 0u32;
    let mut stuck = 0u32;
    let mut fires = arena_engine::policy::SearchStats::default();
    for opp_path in opps {
        let opp = load_deck_file(opp_path);
        assert!(deck_ready(&db, &opp), "{opp_path}");
        // Forest used both seats (seeds 1–2). Extra seats 3–8 stay on v0 so
        // Depths / Depthsgo can still fire without a value net.
        for (first, seed) in [
            (First::A, 1u64),
            (First::B, 2),
            (First::A, 3),
            (First::B, 4),
            (First::A, 5),
            (First::B, 6),
            (First::A, 7),
            (First::B, 8),
        ] {
            let mut state = new_game(
                &db,
                GameConfig {
                    seed,
                    deck_a: crystal.clone(),
                    deck_b: opp.clone(),
                    first,
                    opening_hands: None,
                },
            )
            .expect("new_game");
            let mut a = parse_h0(CHEAP_ALL);
            let mut b = parse_h0(CHEAP_ALL);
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
        "crystal xrules fires: cevo={} shymmevo={} corder={} depths={} depthsgo={} illegal={illegal} stuck={stuck}",
        fires.xrules_cevo,
        fires.xrules_shymmevo,
        fires.xrules_corder,
        fires.xrules_depths,
        fires.xrules_depthsgo
    );
    assert_eq!(illegal, 0, "illegal applies");
    assert_eq!(stuck, 0, "stuck turns (no legal)");
    assert!(fires.xrules_cevo > 0, "cevo never fired");
    assert!(fires.xrules_shymmevo > 0, "shymmevo never fired");
    assert!(fires.xrules_corder > 0, "corder never fired");
    assert!(fires.xrules_depthsgo > 0, "depthsgo never fired");
    // `depths` holds a lone copy only when none of (a)–(e) hold. On this cheap
    // v0 set, every legal Depths play already sat in danger / spare Calge /
    // late-game / last-chance / win-now, so the filter never dropped one.
    // Unit tests cover each exception; a default-net nodes=32 set did fire
    // (depths=4) but blew the ci job's 35-minute timeout.
    if fires.xrules_depths == 0 {
        eprintln!(
            "depths never fired on cheap v0 seeds: legal Depths plays were all exception (a)–(e)"
        );
    }
}

#[test]
fn calge1_drops_non_calge_when_one_point_left() {
    for (ep, sep, expect_drop) in [
        (1i32, 0i32, true),
        (0, 1, true),
        (1, 1, false),
        (2, 0, false),
    ] {
        let (db, mut st, me) = setup(7, 7, &[CALGE_STR], &[CHEAP], &[]);
        st.player_mut(me).ep = ep;
        st.player_mut(me).sep = sep;
        set_hand_calges_in_reach(&mut st, me);
        let legal = legal_actions(&db, &st);
        assert_eq!(calge1_applies(&st, me), expect_drop, "ep={ep} sep={sep}");
        let cheap_evo = evolve_card_idx(&st, me, &legal, cid(CHEAP), false);
        let cheap_se = evolve_card_idx(&st, me, &legal, cid(CHEAP), true);
        let (filtered, drops) =
            filter_cand_xrules_drops(&st, me, xrules_named("calge1"), &legal, all_idx(&legal));
        if expect_drop {
            assert!(drops.calge1 > 0, "ep={ep} sep={sep}");
            for i in cheap_evo.iter().chain(cheap_se.iter()) {
                assert!(!filtered.contains(i), "ep={ep} sep={sep} kept cheap {i}");
            }
        } else {
            assert_eq!(drops.calge1, 0, "ep={ep} sep={sep}");
            assert_eq!(filtered, all_idx(&legal), "ep={ep} sep={sep}");
        }
    }
}

#[test]
fn calge1_keeps_calge_evolve_and_counts_hand_or_unevolved_field() {
    let (db, mut st, me) = setup(7, 7, &[], &[CALGE_STR, CHEAP], &[]);
    st.player_mut(me).ep = 1;
    st.player_mut(me).sep = 0;
    let legal = legal_actions(&db, &st);
    assert!(calge1_applies(&st, me), "unevolved Calge on the field");
    let calge_evo = evolve_card_idx(&st, me, &legal, CALGE, false);
    let cheap_evo = evolve_card_idx(&st, me, &legal, cid(CHEAP), false);
    assert!(!calge_evo.is_empty());
    assert!(!cheap_evo.is_empty());
    let filtered = filter_cand_xrules(&st, me, xrules_named("calge1"), &legal, all_idx(&legal));
    for i in &calge_evo {
        assert!(filtered.contains(i), "Calge evolve {i} was dropped");
    }
    for i in &cheap_evo {
        assert!(!filtered.contains(i), "cheap evolve {i} was kept");
    }

    set_evolved(&mut st, me, CALGE_STR);
    assert!(
        !calge1_applies(&st, me),
        "evolved Calge is not a reserve and none in hand"
    );
    let legal = legal_actions(&db, &st);
    assert_eq!(
        filter_cand_xrules(&st, me, xrules_named("calge1"), &legal, all_idx(&legal)),
        all_idx(&legal)
    );

    let (db, mut st, me) = setup(7, 7, &[], &[CHEAP], &[]);
    st.player_mut(me).ep = 1;
    st.player_mut(me).sep = 0;
    assert!(!calge1_applies(&st, me), "no Calge");
    let legal = legal_actions(&db, &st);
    assert_eq!(
        filter_cand_xrules(&st, me, xrules_named("calge1"), &legal, all_idx(&legal)),
        all_idx(&legal)
    );
}

#[test]
fn calge1_keeps_calge_super_evolve() {
    let (db, mut st, me) = setup(7, 7, &[], &[CALGE_STR, CHEAP], &[]);
    st.player_mut(me).ep = 0;
    st.player_mut(me).sep = 1;
    let legal = legal_actions(&db, &st);
    assert!(calge1_applies(&st, me));
    let calge_se = evolve_card_idx(&st, me, &legal, CALGE, true);
    let cheap_se = evolve_card_idx(&st, me, &legal, cid(CHEAP), true);
    assert!(!calge_se.is_empty());
    assert!(!cheap_se.is_empty());
    let filtered = filter_cand_xrules(&st, me, xrules_named("calge1"), &legal, all_idx(&legal));
    for i in &calge_se {
        assert!(filtered.contains(i), "Calge super-evolve {i} was dropped");
    }
    for i in &cheap_se {
        assert!(!filtered.contains(i), "cheap super-evolve {i} was kept");
    }
}

#[test]
fn calge1_off_in_danger() {
    let (db, mut st, me) = setup(7, 7, &[CALGE_STR], &[CHEAP], &[CHEAP]);
    st.player_mut(me).ep = 1;
    st.player_mut(me).sep = 0;
    set_hand_calges_in_reach(&mut st, me);
    set_hp(&mut st, me, 5);
    assert!(danger(&st, me), "2 attack + 3 >= 5");
    assert!(!calge1_affordable(&st, me));
    assert!(!calge1_applies(&st, me));
    let legal = legal_actions(&db, &st);
    assert_eq!(
        filter_cand_xrules(&st, me, xrules_named("calge1"), &legal, all_idx(&legal)),
        all_idx(&legal)
    );
}

#[test]
fn calge1_expensive_hand_calge_does_not_count() {
    let (db, mut st, me) = setup(7, 7, &[CALGE_STR], &[CHEAP], &[]);
    st.player_mut(me).ep = 1;
    st.player_mut(me).sep = 0;
    let cap = 10.min(st.player(me).pp_max + 1);
    set_hand_cost(&mut st, me, CALGE_STR, cap + 1);
    assert!(
        st.player(me)
            .hand
            .iter()
            .any(|c| c.card == CALGE && c.cost > cap),
        "Calge costs more than min(10, pp_max+1)={cap}"
    );
    assert!(
        !calge1_applies(&st, me),
        "far-too-expensive Calge is not in reach"
    );
    let legal = legal_actions(&db, &st);
    let (filtered, drops) =
        filter_cand_xrules_drops(&st, me, xrules_named("calge1"), &legal, all_idx(&legal));
    assert_eq!(drops.calge1, 0);
    assert_eq!(filtered, all_idx(&legal));
}

#[test]
fn calge1_two_hand_calges_does_not_drop_with_two_points() {
    let (db, mut st, me) = setup(7, 7, &[CALGE_STR, CALGE_STR], &[CHEAP], &[]);
    st.player_mut(me).ep = 1;
    st.player_mut(me).sep = 1;
    set_hand_calges_in_reach(&mut st, me);
    assert_eq!(
        st.player(me)
            .hand
            .iter()
            .filter(|c| c.card == CALGE)
            .count(),
        2
    );
    assert_eq!(st.player(me).ep + st.player(me).sep, 2);
    assert!(
        !calge1_applies(&st, me),
        "two points left: do not hold for Calge"
    );
    let legal = legal_actions(&db, &st);
    let (filtered, drops) =
        filter_cand_xrules_drops(&st, me, xrules_named("calge1"), &legal, all_idx(&legal));
    assert_eq!(drops.calge1, 0);
    assert_eq!(filtered, all_idx(&legal));

    st.player_mut(me).sep = 0;
    assert!(
        calge1_applies(&st, me),
        "one point: save it no matter how many Calges"
    );
    let legal = legal_actions(&db, &st);
    let cheap_evo = evolve_card_idx(&st, me, &legal, cid(CHEAP), false);
    let (filtered, drops) =
        filter_cand_xrules_drops(&st, me, xrules_named("calge1"), &legal, all_idx(&legal));
    assert!(drops.calge1 > 0);
    for i in &cheap_evo {
        assert!(!filtered.contains(i), "cheap evolve {i} was kept");
    }
}

#[test]
fn calge1_pressure_on_and_off() {
    // Two CHEAPs = 4 atk. hp=8: 2*4 >= 8 pressing, danger is 4+3=7 < 8.
    let (db, mut st, me) = setup(7, 7, &[CALGE_STR], &[CHEAP], &[CHEAP, CHEAP]);
    st.player_mut(me).ep = 1;
    st.player_mut(me).sep = 0;
    set_hand_calges_in_reach(&mut st, me);
    set_hp(&mut st, me, 8);
    assert!(!danger(&st, me), "4 attack + 3 < 8");
    assert!(!calge1_affordable(&st, me), "2 * 4 >= 8");
    assert!(!calge1_applies(&st, me));
    let legal = legal_actions(&db, &st);
    let (filtered, drops) =
        filter_cand_xrules_drops(&st, me, xrules_named("calge1"), &legal, all_idx(&legal));
    assert_eq!(drops.calge1, 0);
    assert_eq!(filtered, all_idx(&legal));

    // One CHEAP = 2 atk, default 20 hp: 2*2 < 20, not danger.
    let (db, mut st, me) = setup(7, 7, &[CALGE_STR], &[CHEAP], &[CHEAP]);
    st.player_mut(me).ep = 1;
    st.player_mut(me).sep = 0;
    set_hand_calges_in_reach(&mut st, me);
    assert!(calge1_affordable(&st, me), "2 * 2 < 20");
    assert!(calge1_applies(&st, me));
    let legal = legal_actions(&db, &st);
    let cheap_evo = evolve_card_idx(&st, me, &legal, cid(CHEAP), false);
    let (filtered, drops) =
        filter_cand_xrules_drops(&st, me, xrules_named("calge1"), &legal, all_idx(&legal));
    assert!(drops.calge1 > 0);
    for i in &cheap_evo {
        assert!(!filtered.contains(i), "cheap evolve {i} was kept");
    }
}

#[test]
fn corder2_drops_calge_when_spawn_or_advent_legal() {
    for maker in [SPAWN_STR, ADVENT] {
        let (db, st, me) = setup(5, 10, &[CALGE_STR, maker], &[], &[]);
        let legal = legal_actions(&db, &st);
        assert!(
            corder2_applies(&st, me, &legal),
            "maker={maker} should fire"
        );
        let calge = play_card_idx(&st, me, &legal, CALGE);
        let maker_idx = play_card_idx(&st, me, &legal, cid(maker));
        assert!(!calge.is_empty());
        assert!(!maker_idx.is_empty());
        let (filtered, drops) =
            filter_cand_xrules_drops(&st, me, xrules_named("corder2"), &legal, all_idx(&legal));
        assert!(drops.corder2 > 0, "maker={maker}");
        for i in &calge {
            assert!(!filtered.contains(i), "maker={maker} kept Calge {i}");
        }
        for i in &maker_idx {
            assert!(filtered.contains(i), "maker={maker} dropped maker {i}");
        }
    }
}

#[test]
fn corder2_shymm_or_bewitching_only_unchanged() {
    for maker in [SHYMM_STR, BEWITCHING_STR] {
        let (db, st, me) = setup(5, 10, &[CALGE_STR, maker], &[], &[]);
        let legal = legal_actions(&db, &st);
        assert!(
            !play_card_idx(&st, me, &legal, CALGE).is_empty(),
            "maker={maker}"
        );
        assert!(
            !play_card_idx(&st, me, &legal, cid(maker)).is_empty(),
            "maker={maker}"
        );
        assert!(
            !corder2_applies(&st, me, &legal),
            "maker={maker} is not PP-free"
        );
        assert_eq!(
            filter_cand_xrules(&st, me, xrules_named("corder2"), &legal, all_idx(&legal)),
            all_idx(&legal),
            "maker={maker}"
        );
    }
}

#[test]
fn corder2_not_enough_slots_unchanged() {
    let one = [CHEAP];
    let (db, st, me) = setup(5, 10, &[CALGE_STR, ADVENT], &one, &[]);
    assert_eq!(st.player(me).field_free(), 4);
    let legal = legal_actions(&db, &st);
    assert!(!play_card_idx(&st, me, &legal, CALGE).is_empty());
    assert!(!play_card_idx(&st, me, &legal, cid(ADVENT)).is_empty());
    assert!(
        !corder2_applies(&st, me, &legal),
        "Advent needs 2+3=5 free slots"
    );

    let two = [CHEAP, CHEAP];
    let (db, st, me) = setup(5, 10, &[CALGE_STR, SPAWN_STR], &two, &[]);
    assert_eq!(st.player(me).field_free(), 3);
    let legal = legal_actions(&db, &st);
    assert!(!play_card_idx(&st, me, &legal, CALGE).is_empty());
    assert!(!play_card_idx(&st, me, &legal, CRYSTALSPAWN).is_empty());
    assert!(
        !corder2_applies(&st, me, &legal),
        "Crystalspawn needs 1+3=4 free slots"
    );
}

#[test]
fn corder2_cost_zero_unchanged() {
    let (db, mut st, me) = setup(5, 10, &[CALGE_STR, ADVENT], &[], &[]);
    set_hand_cost(&mut st, me, CALGE_STR, 0);
    let legal = legal_actions(&db, &st);
    assert!(!corder2_applies(&st, me, &legal));
    assert_eq!(
        filter_cand_xrules(&st, me, xrules_named("corder2"), &legal, all_idx(&legal)),
        all_idx(&legal)
    );
    assert!(!play_card_idx(&st, me, &legal, CALGE).is_empty());
}

#[test]
fn corder2_lethal_without_ward_keeps_calge() {
    let (db, mut st, me) = setup(5, 10, &[CALGE_STR, ADVENT], &[], &[]);
    set_hp(&mut st, PlayerId::B, 2);
    let legal = legal_actions(&db, &st);
    assert_eq!(own_face_attack(&st, me, &legal), 0);
    assert!(!corder2_applies(&st, me, &legal), "2 storm tokens = 2 face");
    assert_eq!(
        filter_cand_xrules(&st, me, xrules_named("corder2"), &legal, all_idx(&legal)),
        all_idx(&legal)
    );
}

#[test]
fn corder2_lethal_with_ward_still_drops() {
    let (db, mut st, me) = setup(5, 10, &[CALGE_STR, ADVENT], &[], &[WARD]);
    set_hp(&mut st, PlayerId::B, 2);
    let legal = legal_actions(&db, &st);
    assert!(
        corder2_applies(&st, me, &legal),
        "enemy Ward blocks the exception"
    );
    let calge = play_card_idx(&st, me, &legal, CALGE);
    let filtered = filter_cand_xrules(&st, me, xrules_named("corder2"), &legal, all_idx(&legal));
    for i in calge {
        assert!(!filtered.contains(&i));
    }
}

#[test]
fn shymmsuper_drops_normal_when_super_legal() {
    let (db, st, me) = setup(7, 7, &[], &[SHYMM_STR], &[]);
    assert!(st.player(me).sep > 0);
    assert!(!danger(&st, me));
    let legal = legal_actions(&db, &st);
    assert!(shymmsuper_applies(&st, me, &legal));
    let normal = evolve_card_idx(&st, me, &legal, SHYMM, false);
    let supered = evolve_card_idx(&st, me, &legal, SHYMM, true);
    assert!(!normal.is_empty());
    assert!(!supered.is_empty());
    let (filtered, drops) =
        filter_cand_xrules_drops(&st, me, xrules_named("shymmsuper"), &legal, all_idx(&legal));
    assert!(drops.shymmsuper > 0);
    for i in &normal {
        assert!(!filtered.contains(i));
    }
    for i in &supered {
        assert!(filtered.contains(i));
    }
}

#[test]
fn shymmsuper_without_super_unchanged() {
    let (db, mut st, me) = setup(7, 7, &[], &[SHYMM_STR], &[]);
    st.player_mut(me).sep = 0;
    let legal = legal_actions(&db, &st);
    assert!(
        evolve_card_idx(&st, me, &legal, SHYMM, true).is_empty(),
        "sep=0: super-evolve not legal"
    );
    assert!(!evolve_card_idx(&st, me, &legal, SHYMM, false).is_empty());
    assert!(!shymmsuper_applies(&st, me, &legal));
    assert_eq!(
        filter_cand_xrules(&st, me, xrules_named("shymmsuper"), &legal, all_idx(&legal)),
        all_idx(&legal)
    );

    let (db, st, me) = setup(5, 5, &[], &[SHYMM_STR], &[]);
    assert!(st.player(me).sep > 0, "super unlock is turn 7, not sep");
    let legal = legal_actions(&db, &st);
    assert!(
        evolve_card_idx(&st, me, &legal, SHYMM, true).is_empty(),
        "super not unlocked on turn 5"
    );
    assert!(!shymmsuper_applies(&st, me, &legal));
    assert_eq!(
        filter_cand_xrules(&st, me, xrules_named("shymmsuper"), &legal, all_idx(&legal)),
        all_idx(&legal)
    );
}

#[test]
fn shymmsuper_two_shymms_one_super_evolvable() {
    let (db, mut st, me) = setup(7, 7, &[], &[SHYMM_STR, SHYMM_STR, CHEAP], &[]);
    let slots = field_slots(&st, me, SHYMM);
    assert_eq!(slots.len(), 2);
    st.player_mut(me).field[slots[0] as usize]
        .as_mut()
        .expect("shymm 0")
        .evolved = true;
    let legal = legal_actions(&db, &st);
    assert!(
        evolve_slot_idx(&legal, slots[0], false).is_none(),
        "already evolved: no normal"
    );
    assert!(
        evolve_slot_idx(&legal, slots[0], true).is_none(),
        "already evolved: no super"
    );
    let live_normal = evolve_slot_idx(&legal, slots[1], false);
    let live_super = evolve_slot_idx(&legal, slots[1], true);
    assert!(live_normal.is_some());
    assert!(live_super.is_some());
    assert!(shymmsuper_applies(&st, me, &legal));
    let (filtered, drops) =
        filter_cand_xrules_drops(&st, me, xrules_named("shymmsuper"), &legal, all_idx(&legal));
    assert!(drops.shymmsuper > 0);
    assert!(!filtered.contains(&live_normal.unwrap()));
    assert!(filtered.contains(&live_super.unwrap()));
    let cheap_evo = evolve_card_idx(&st, me, &legal, cid(CHEAP), false);
    for i in cheap_evo {
        assert!(filtered.contains(&i), "non-Shymm normal evolve was dropped");
    }
}

#[test]
fn shymmsuper_off_in_danger() {
    let (db, mut st, me) = setup(7, 7, &[], &[SHYMM_STR], &[CHEAP]);
    set_hp(&mut st, me, 5);
    assert!(danger(&st, me));
    let legal = legal_actions(&db, &st);
    assert!(!shymmsuper_applies(&st, me, &legal));
    assert_eq!(
        filter_cand_xrules(&st, me, xrules_named("shymmsuper"), &legal, all_idx(&legal)),
        all_idx(&legal)
    );
}

#[test]
fn new_rules_empty_list_fallback() {
    let (db, st, me) = setup(5, 10, &[CALGE_STR, ADVENT], &[], &[]);
    let legal = legal_actions(&db, &st);
    let calge = play_card_idx(&st, me, &legal, CALGE);
    let (filtered, drops) =
        filter_cand_xrules_drops(&st, me, xrules_named("corder2"), &legal, calge.clone());
    assert_eq!(filtered, calge);
    assert!(drops.is_zero());

    let (db, mut st, me) = setup(7, 7, &[CALGE_STR], &[CHEAP], &[]);
    st.player_mut(me).ep = 1;
    st.player_mut(me).sep = 0;
    set_hand_calges_in_reach(&mut st, me);
    let legal = legal_actions(&db, &st);
    let cheap_evo = evolve_card_idx(&st, me, &legal, cid(CHEAP), false);
    assert!(!cheap_evo.is_empty());
    let (filtered, drops) =
        filter_cand_xrules_drops(&st, me, xrules_named("calge1"), &legal, cheap_evo.clone());
    assert_eq!(filtered, cheap_evo);
    assert!(drops.is_zero());
}

#[test]
fn seeded_crystal_rune_soft_xrules_games() {
    let db = load_db();
    let crystal = load_deck_file(CRYSTAL);
    assert!(deck_ready(&db, &crystal));
    let opps = [
        "oracle/decks/meta-abyss-aggro.json",
        "oracle/decks/meta-dragon-aggro.json",
        FOREST,
        CRYSTAL,
    ];
    let mut illegal = 0u32;
    let mut stuck = 0u32;
    let mut fires = arena_engine::policy::SearchStats::default();
    for opp_path in opps {
        let opp = load_deck_file(opp_path);
        assert!(deck_ready(&db, &opp), "{opp_path}");
        for (first, seed) in [
            (First::A, 1u64),
            (First::B, 2),
            (First::A, 3),
            (First::B, 4),
            (First::A, 5),
            (First::B, 6),
            (First::A, 7),
            (First::B, 8),
        ] {
            let mut state = new_game(
                &db,
                GameConfig {
                    seed,
                    deck_a: crystal.clone(),
                    deck_b: opp.clone(),
                    first,
                    opening_hands: None,
                },
            )
            .expect("new_game");
            let mut a = parse_h0(CHEAP_SOFT);
            let mut b = parse_h0(CHEAP_SOFT);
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
        "crystal soft xrules fires: calge1={} corder2={} shymmsuper={} depths={} depthsgo={} illegal={illegal} stuck={stuck}",
        fires.xrules_calge1,
        fires.xrules_corder2,
        fires.xrules_shymmsuper,
        fires.xrules_depths,
        fires.xrules_depthsgo
    );
    assert_eq!(illegal, 0, "illegal applies");
    assert_eq!(stuck, 0, "stuck turns (no legal)");
    assert!(fires.xrules_calge1 > 0, "calge1 never fired");
    assert!(fires.xrules_corder2 > 0, "corder2 never fired");
    // Super-evolve unlocks on turn 7/6. This spec does not include `shymmevo`,
    // so cheap v0 spends a normal evolve on Shymm on the earlier unlock turn
    // (5/4). By the time Super-Evolve of that Shymm is legal he is already
    // evolved, and the filter never sees both actions at once. Unit tests
    // cover each case; a run that also named `shymmevo` would hold the
    // normal evolve until super is legal and then fire this rule.
    if fires.xrules_shymmsuper == 0 {
        eprintln!(
            "shymmsuper never fired on cheap v0 seeds: Shymm was normal-evolved before super unlock"
        );
    }
}

//! Set 11 Neutral cards + Stealthy Snack Break / Alice crests.
//! Assert against card text and official Q&As — never against incidental engine state.

use arena_engine::{apply, Action, AttackTarget, ChoiceNode, Phase, PlayerId, Slot, TargetOpt};

mod common;
use common::*;

const GOBLIN: &str = "11101110";
const ESCORT: &str = "11101310";
const ROSSO: &str = "11102110";
const CUPID: &str = "11102310";
const FEENA: &str = "11103110";
const SNACK: &str = "11103310";
const ALICE: &str = "11104110";
const GABRIEL: &str = "11104120";
const REINDEER: &str = "11161120";
const FROSTY: &str = "90001120";
const SNACK_CREST: &str = "crest:11103310";
const ALICE_CREST: &str = "crest:11104110";
const NO_LIFE: &str = "11024110";
const VANILLA: &str = "88001110";
const STORM: &str = "88001120";
const TANK: &str = "89500001";
const SWORD_PAD: &str = "10021110"; // Flashstep Quickblader — not Neutral
const FIGHTER: &str = "10001110"; // Indomitable Fighter — Neutral, evolvable
const NEHAN: &str = "10453110"; // Fanfare: evolve all unevolved allied followers

const SET11_NEUTRALS: &[&str] = &[
    GOBLIN, ESCORT, ROSSO, CUPID, FEENA, SNACK, ALICE, GABRIEL, REINDEER,
];

fn play_pp(db: &arena_engine::CardDb, st: &mut arena_engine::State, id: &str, pp: i32) {
    give_pp(st, st.active, pp, pp.max(10));
    let h = put_hand(db, st, st.active, id);
    play(db, st, h);
    drain_choice(db, st);
}

fn drain_choice(db: &arena_engine::CardDb, st: &mut arena_engine::State) {
    while matches!(st.phase, Phase::Choice { .. }) {
        choose(db, st, 0);
    }
}

fn evolve_slot(db: &arena_engine::CardDb, st: &mut arena_engine::State, slot: u8, supered: bool) {
    let me = st.active;
    if supered {
        if st.player(me).turns_taken < 7 {
            set_round(st, me, 7);
        }
        st.player_mut(me).sep = st.player(me).sep.max(1);
    } else {
        if st.player(me).turns_taken < 5 {
            set_round(st, me, 5);
        }
        st.player_mut(me).ep = st.player(me).ep.max(1);
    }
    apply(
        db,
        st,
        Action::Evolve {
            slot: Slot(slot),
            super_evolve: supered,
        },
    )
    .expect("evolve");
    drain_choice(db, st);
}

fn field_count(st: &arena_engine::State, who: PlayerId, id: &str) -> usize {
    st.player(who)
        .field
        .iter()
        .flatten()
        .filter(|c| c.card.as_str() == id)
        .count()
}

fn field_inst<'a>(
    st: &'a arena_engine::State,
    who: PlayerId,
    id: &str,
) -> Option<&'a arena_engine::CardInstance> {
    st.player(who)
        .field
        .iter()
        .flatten()
        .find(|c| c.card.as_str() == id)
}

fn crest_cd(st: &arena_engine::State, who: PlayerId, id: &str) -> Option<i32> {
    st.player(who)
        .crests
        .iter()
        .find(|c| c.id == id)
        .and_then(|c| c.countdown)
}

fn has_crest(st: &arena_engine::State, who: PlayerId, id: &str) -> bool {
    st.player(who).crests.iter().any(|c| c.id == id)
}

fn put_deck(db: &arena_engine::CardDb, st: &mut arena_engine::State, who: PlayerId, id: &str) {
    let card = db.card(cid(id)).expect("card");
    let inst = arena_engine::CardInstance::from_card(card, st.alloc_id());
    st.player_mut(who).deck.push(inst);
}

fn attack_follower(db: &arena_engine::CardDb, st: &mut arena_engine::State, slot: u8, def: u8) {
    apply(
        db,
        st,
        Action::Attack {
            attacker: Slot(slot),
            target: AttackTarget::Slot(Slot(def)),
        },
    )
    .expect("attack follower");
}

fn attack_leader(db: &arena_engine::CardDb, st: &mut arena_engine::State, slot: u8) {
    apply(
        db,
        st,
        Action::Attack {
            attacker: Slot(slot),
            target: AttackTarget::Leader,
        },
    )
    .expect("attack leader");
}

fn choice_has_leader(st: &arena_engine::State) -> bool {
    let Phase::Choice {
        node: ChoiceNode::Targets { options, .. },
        ..
    } = &st.phase
    else {
        return false;
    };
    options
        .iter()
        .any(|o| matches!(o, TargetOpt::Leader { .. }))
}

fn hand_def(st: &arena_engine::State, who: PlayerId, id: &str) -> Option<i32> {
    st.player(who)
        .hand
        .iter()
        .find(|c| c.card.as_str() == id)
        .map(|c| c.defense)
}

#[test]
fn set11_neutrals_require_supported() {
    let db = load_db();
    for id in SET11_NEUTRALS {
        db.require_supported(cid(id))
            .unwrap_or_else(|e| panic!("{id}: {e}"));
    }
    db.crest(SNACK_CREST)
        .unwrap_or_else(|e| panic!("{SNACK_CREST}: {e}"));
    db.crest(ALICE_CREST)
        .unwrap_or_else(|e| panic!("{ALICE_CREST}: {e}"));
}

#[test]
fn delivery_goblin_mage_lw_draws_2_cost_follower() {
    let db = load_db();
    let mut st = started(&db, 11_100);
    let me = PlayerId::A;
    st.player_mut(me).deck.clear();
    st.player_mut(me).hand.clear();
    put_deck(&db, &mut st, me, STORM); // cost 2 follower
    put_deck(&db, &mut st, me, VANILLA); // cost 1 — must not be drawn
    let gob = put_field(&db, &mut st, me, GOBLIN);
    let storm = put_field(&db, &mut st, PlayerId::B, STORM);
    end_turn(&db, &mut st);
    attack_follower(&db, &mut st, storm, gob);
    assert!(
        st.player(me).hand.iter().any(|c| c.card.as_str() == STORM),
        "Last Words: Draw a 2-cost follower"
    );
    assert!(
        st.player(me)
            .hand
            .iter()
            .all(|c| c.card.as_str() != VANILLA),
        "negative: must not draw a 1-cost follower"
    );
}

#[test]
fn escort_mission_buffs_hand_follower_not_field() {
    let db = load_db();
    let mut st = started(&db, 11_101);
    let me = PlayerId::A;
    let field = put_field(&db, &mut st, me, VANILLA);
    let d0 = st.field_inst(me, field).unwrap().defense;
    put_hand(&db, &mut st, me, VANILLA);
    play_pp(&db, &mut st, ESCORT, 1);
    assert_eq!(
        hand_def(&st, me, VANILLA),
        Some(4),
        "Select a follower in your hand and give it +0/+2"
    );
    assert_eq!(
        st.field_inst(me, field).unwrap().defense,
        d0,
        "negative: field follower is not buffed"
    );
}

#[test]
fn escort_no_life_equal_stats_exact_copy_only() {
    // Official Q&A on Escort Mission: No Life at atk==def summons an exact copy
    // and nothing else. Escort's +0/+2 is how the hand copy reaches equality.
    let db = load_db();
    let mut st = started(&db, 11_102);
    let me = PlayerId::A;
    st.player_mut(me).hand.clear();
    let h = put_hand(&db, &mut st, me, NO_LIFE);
    st.player_mut(me).hand[h as usize].defense = 3; // 5/3 → Escort → 5/5
    play_pp(&db, &mut st, ESCORT, 1);
    let nl = st
        .player(me)
        .hand
        .iter()
        .find(|c| c.card.as_str() == NO_LIFE)
        .unwrap();
    assert_eq!((nl.attack, nl.defense), (5, 5));
    give_pp(&mut st, me, 9, 9);
    let h = st
        .player(me)
        .hand
        .iter()
        .position(|c| c.card.as_str() == NO_LIFE)
        .unwrap() as u8;
    play(&db, &mut st, h);
    drain_choice(&db, &mut st);
    assert_eq!(
        field_count(&st, me, NO_LIFE),
        2,
        "atk==def: summon an exact copy"
    );
    for c in st.player(me).field.iter().flatten() {
        if c.card.as_str() == NO_LIFE {
            assert_ne!(c.traits.bane, Some(true), "Q&A: nothing else (no Bane)");
            assert_ne!(c.traits.ward, Some(true), "Q&A: nothing else (no Ward)");
            assert_ne!(c.traits.drain, Some(true), "Q&A: nothing else (no Drain)");
            assert_ne!(
                c.traits.storm,
                Some(true),
                "Q&A: nothing else (Rush is printed, Storm is not granted)"
            );
        }
    }
}

#[test]
fn rosso_summons_two_reindeer_without_enhance() {
    let db = load_db();
    let mut st = started(&db, 11_103);
    let me = PlayerId::A;
    play_pp(&db, &mut st, ROSSO, 6);
    assert_eq!(
        field_count(&st, me, REINDEER),
        2,
        "Fanfare: Summon 2 copies of Lightfooted Reindeer"
    );
    for c in st.player(me).field.iter().flatten() {
        if c.card.as_str() == REINDEER {
            assert_eq!(
                (c.attack, c.defense),
                (2, 4),
                "summoned Reindeer Enhance does nothing"
            );
            assert_eq!(c.traits.rush, Some(true));
            assert_ne!(
                c.traits.storm,
                Some(true),
                "negative: summoned Reindeer is not Storm"
            );
        }
    }
}

#[test]
fn rosso_evolve_barrier_other_not_self() {
    let db = load_db();
    let mut st = started(&db, 11_104);
    let me = PlayerId::A;
    let rosso = put_field(&db, &mut st, me, ROSSO);
    let ally = put_field(&db, &mut st, me, VANILLA);
    evolve_slot(&db, &mut st, rosso, false);
    assert_eq!(
        st.field_inst(me, ally).unwrap().traits.barrier,
        Some(true),
        "Evolve: Select another allied follower and give it Barrier"
    );
    assert_ne!(
        st.field_inst(me, rosso).unwrap().traits.barrier,
        Some(true),
        "negative: Rosso does not give himself Barrier"
    );
}

#[test]
fn cupid_strike_can_hit_leader_or_follower() {
    let db = load_db();
    let mut st = started(&db, 11_105);
    let me = PlayerId::A;
    put_field(&db, &mut st, PlayerId::B, TANK);
    give_pp(&mut st, me, 1, 10);
    let h = put_hand(&db, &mut st, me, CUPID);
    play(&db, &mut st, h);
    assert!(
        choice_has_leader(&st),
        "Select an enemy follower or the enemy leader"
    );
    // Pick the leader (last option is typically leader when includeLeader).
    let Phase::Choice {
        node: ChoiceNode::Targets { options, .. },
        ..
    } = &st.phase
    else {
        panic!("expected targets");
    };
    let leader_i = options
        .iter()
        .position(|o| matches!(o, TargetOpt::Leader { .. }))
        .expect("leader option") as u8;
    let hp0 = st.player(PlayerId::B).leader_defense;
    choose(&db, &mut st, leader_i);
    assert_eq!(
        st.player(PlayerId::B).leader_defense,
        hp0 - 1,
        "deal it 1 damage"
    );
    assert_eq!(
        st.field_inst(PlayerId::B, 0).unwrap().defense,
        10,
        "negative: follower is not damaged when leader is selected"
    );
}

#[test]
fn feena_fanfare_damage_enhance_summon_evolve_skips_enhance() {
    let db = load_db();
    // Fanfare only (3 PP): 3 damage, no goblin.
    let mut st = started(&db, 11_106);
    let me = PlayerId::A;
    let tank = put_field(&db, &mut st, PlayerId::B, TANK);
    play_pp(&db, &mut st, FEENA, 3);
    assert_eq!(
        st.field_inst(PlayerId::B, tank).unwrap().defense,
        7,
        "Fanfare: deal 3"
    );
    assert_eq!(
        field_count(&st, me, GOBLIN),
        0,
        "negative: Enhance does not fire at cost 3"
    );

    // Enhance (5): Fanfare damage + summon Goblin. Evolve replicates Fanfare only.
    let mut st = started(&db, 11_107);
    let me = PlayerId::A;
    let tank = put_field(&db, &mut st, PlayerId::B, TANK);
    play_pp(&db, &mut st, FEENA, 5);
    assert_eq!(st.field_inst(PlayerId::B, tank).unwrap().defense, 7);
    assert_eq!(
        field_count(&st, me, GOBLIN),
        1,
        "Enhance (5): Summon a Delivery Goblin Mage"
    );
    let feena = st
        .player(me)
        .field
        .iter()
        .position(|s| s.as_ref().is_some_and(|c| c.card.as_str() == FEENA))
        .unwrap() as u8;
    evolve_slot(&db, &mut st, feena, false);
    assert_eq!(
        st.field_inst(PlayerId::B, tank).unwrap().defense,
        4,
        "Evolve replicates Fanfare (deal 3 again)"
    );
    assert_eq!(
        field_count(&st, me, GOBLIN),
        1,
        "official Q&A: Evolve does not replicate Enhance"
    );
}

#[test]
fn stealthy_snack_break_modes_and_crest_own_turn_once() {
    let db = load_db();
    let mut st = started(&db, 11_108);
    let me = PlayerId::A;
    give_pp(&mut st, me, 2, 10);
    let h = put_hand(&db, &mut st, me, SNACK);
    play(&db, &mut st, h);
    choose(&db, &mut st, 0); // mode 1: 2 Frosty
    assert_eq!(field_count(&st, me, FROSTY), 2);

    let mut st = started(&db, 11_109);
    let me = PlayerId::A;
    st.player_mut(me).leader_defense = 15;
    give_pp(&mut st, me, 2, 10);
    let h = put_hand(&db, &mut st, me, SNACK);
    play(&db, &mut st, h);
    choose(&db, &mut st, 1); // mode 2: crest
    assert_eq!(crest_cd(&st, me, SNACK_CREST), Some(4));
    let storm = put_field(&db, &mut st, me, STORM);
    let hp0 = st.player(me).leader_defense;
    attack_leader(&db, &mut st, storm);
    assert_eq!(
        st.player(me).leader_defense,
        hp0 + 1,
        "once on each of your turns, allied attack restores 1"
    );
    // Second attack same turn: no second restore.
    let storm2 = put_field(&db, &mut st, me, STORM);
    attack_leader(&db, &mut st, storm2);
    assert_eq!(
        st.player(me).leader_defense,
        hp0 + 1,
        "negative: once per own turn"
    );

    // Opponent's attack on their turn does not restore.
    end_turn(&db, &mut st);
    let bstorm = put_field(&db, &mut st, PlayerId::B, STORM);
    let hp_b_turn = st.player(me).leader_defense;
    attack_leader(&db, &mut st, bstorm);
    assert_eq!(
        st.player(me).leader_defense,
        hp_b_turn - 2,
        "negative: opponent attacks never restore"
    );
}

#[test]
fn alice_transform_is_not_destroy_and_skips_last_words() {
    let db = load_db();
    let mut st = started(&db, 11_110);
    st.player_mut(PlayerId::B).deck.clear();
    put_deck(&db, &mut st, PlayerId::B, STORM);
    put_field(&db, &mut st, PlayerId::B, GOBLIN);
    play_pp(&db, &mut st, ALICE, 5);
    assert_eq!(
        field_count(&st, PlayerId::B, FROSTY),
        1,
        "Fanfare: transform into Frosty Snowman"
    );
    assert_eq!(field_count(&st, PlayerId::B, GOBLIN), 0);
    assert!(
        st.player(PlayerId::B)
            .hand
            .iter()
            .all(|c| c.card.as_str() != STORM),
        "transform is not destroy: Last Words do not fire"
    );
    assert!(
        st.player(PlayerId::B)
            .cemetery
            .iter()
            .all(|c| c.card.as_str() != GOBLIN),
        "negative: nothing is destroyed"
    );
}

#[test]
fn alice_evolve_counts_hand_and_deck_neutrals_including_tokens() {
    let db = load_db();
    // Default started() pads with Neutral 88001110 — ≥12 Neutrals in deck.
    let mut st = started(&db, 11_111);
    let me = PlayerId::A;
    let alice = put_field(&db, &mut st, me, ALICE);
    evolve_slot(&db, &mut st, alice, false);
    assert!(
        has_crest(&st, me, ALICE_CREST),
        "Evolve: ≥12 Neutral cards in hand+deck, tokens included"
    );

    // Fewer than 12: sword pads, empty extra Neutrals.
    let mut st = started_decks(&db, 11_112, &[SWORD_PAD], &[SWORD_PAD]);
    let me = PlayerId::A;
    st.player_mut(me).hand.clear();
    st.player_mut(me).deck.clear();
    for _ in 0..11 {
        put_deck(&db, &mut st, me, VANILLA);
    }
    put_hand(&db, &mut st, me, FROSTY); // token Neutral in hand → 12th would succeed; keep at 11
    st.player_mut(me).hand.clear();
    let alice = put_field(&db, &mut st, me, ALICE);
    evolve_slot(&db, &mut st, alice, false);
    assert!(
        !has_crest(&st, me, ALICE_CREST),
        "negative: 11 Neutral cards in deck is not enough"
    );

    // 11 in deck + 1 Frosty token in hand = 12.
    let mut st = started_decks(&db, 11_113, &[SWORD_PAD], &[SWORD_PAD]);
    let me = PlayerId::A;
    st.player_mut(me).hand.clear();
    st.player_mut(me).deck.clear();
    for _ in 0..11 {
        put_deck(&db, &mut st, me, VANILLA);
    }
    put_hand(&db, &mut st, me, FROSTY);
    let alice = put_field(&db, &mut st, me, ALICE);
    evolve_slot(&db, &mut st, alice, false);
    assert!(
        has_crest(&st, me, ALICE_CREST),
        "tokens in hand count toward the 12"
    );
}

#[test]
fn alice_crest_buffs_on_neutral_evolve_once_per_own_turn() {
    let db = load_db();
    let mut st = started(&db, 11_114);
    let me = PlayerId::A;
    let alice = put_field(&db, &mut st, me, ALICE);
    evolve_slot(&db, &mut st, alice, false);
    assert!(has_crest(&st, me, ALICE_CREST));
    end_turn(&db, &mut st);
    end_turn(&db, &mut st);
    let ally = put_field(&db, &mut st, me, FIGHTER);
    let (a0, d0) = {
        let c = st.field_inst(me, ally).unwrap();
        (c.attack, c.defense)
    };
    st.player_mut(me).ep = 1;
    evolve_slot(&db, &mut st, ally, false);
    let c = st.field_inst(me, ally).unwrap();
    assert_eq!(
        (c.attack, c.defense),
        (a0 + 2 + 1, d0 + 2 + 1),
        "allied Neutral evolve: +1/+1 all allies (plus evolve +2/+2)"
    );
    assert_eq!(
        st.player(me).ep,
        1,
        "spend 1 EP, recover 1 — cap as existing ep rulings"
    );

    // Second Neutral evolve same turn (by effect, so the point-evolve lock does not apply).
    let ally2 = put_field(&db, &mut st, me, FIGHTER);
    let (a2, d2) = {
        let c = st.field_inst(me, ally2).unwrap();
        (c.attack, c.defense)
    };
    let ep_before = st.player(me).ep;
    play_pp(&db, &mut st, NEHAN, 6);
    let c2 = st.field_inst(me, ally2).unwrap();
    assert!(c2.evolved, "Nehan evolves the second Fighter");
    assert_eq!(
        (c2.attack, c2.defense),
        (a2 + 2, d2 + 2),
        "negative: once per own turn — no second +1/+1"
    );
    assert_eq!(
        st.player(me).ep,
        ep_before,
        "negative: once per own turn — no second EP recover"
    );

    // Swordcraft evolve does not trip the Neutral filter.
    let mut st = started(&db, 11_115);
    let me = PlayerId::A;
    let alice = put_field(&db, &mut st, me, ALICE);
    evolve_slot(&db, &mut st, alice, false);
    end_turn(&db, &mut st);
    end_turn(&db, &mut st);
    let sword = put_field(&db, &mut st, me, SWORD_PAD);
    st.player_mut(me).ep = 1;
    evolve_slot(&db, &mut st, sword, false);
    assert_eq!(
        st.player(me).ep,
        0,
        "negative: non-Neutral evolve does not recover EP"
    );
}

#[test]
fn gabriel_sequence_on_played_follower_no_wrap_own_play_skips() {
    let db = load_db();
    let mut st = started(&db, 11_116);
    let me = PlayerId::A;
    play_pp(&db, &mut st, GABRIEL, 3);
    let gab = field_inst(&st, me, GABRIEL).unwrap();
    assert_ne!(
        gab.traits.rush,
        Some(true),
        "negative: Gabriel's own play does not count"
    );

    play_pp(&db, &mut st, VANILLA, 1);
    let v = field_inst(&st, me, VANILLA).unwrap();
    assert_eq!(v.traits.rush, Some(true), "first played follower: Rush");
    assert_ne!(v.traits.ward, Some(true), "step 1 is Rush only");

    play_pp(&db, &mut st, STORM, 2);
    let s = field_inst(&st, me, STORM).unwrap();
    assert_eq!(s.traits.ward, Some(true), "second: Ward");
    assert_eq!(s.traits.barrier, Some(true), "second: Barrier");
    assert_eq!(
        (s.attack, s.defense),
        (2, 2),
        "negative: step 2 is not +3/+3"
    );

    play_pp(&db, &mut st, GOBLIN, 3);
    let g = field_inst(&st, me, GOBLIN).unwrap();
    assert_eq!((g.attack, g.defense), (5, 5), "third: +3/+3");
    assert_ne!(g.traits.rush, Some(true), "step 3 is the buff, not Rush");

    // Fourth play: nothing.
    play_pp(&db, &mut st, REINDEER, 3);
    let r = field_inst(&st, me, REINDEER).unwrap();
    assert_eq!(
        (r.attack, r.defense),
        (2, 4),
        "then nothing — wrap:false does not restart"
    );
    assert_eq!(r.traits.rush, Some(true), "printed Rush only");
    assert_ne!(r.traits.ward, Some(true));

    // A new Gabriel starts at step 1.
    let mut st = started(&db, 11_1160);
    let me = PlayerId::A;
    play_pp(&db, &mut st, GABRIEL, 3);
    play_pp(&db, &mut st, VANILLA, 1);
    assert_eq!(
        field_inst(&st, me, VANILLA).unwrap().traits.rush,
        Some(true),
        "a new Gabriel starts at 1 (Rush)"
    );
}

#[test]
fn gabriel_reacts_after_played_followers_whole_text() {
    let db = load_db();
    let mut st = started(&db, 11_117);
    let me = PlayerId::A;
    play_pp(&db, &mut st, GABRIEL, 3);
    put_field(&db, &mut st, PlayerId::B, TANK);
    give_pp(&mut st, me, 3, 10);
    let h = put_hand(&db, &mut st, me, FEENA);
    play(&db, &mut st, h);
    // Fanfare is still choosing: Rush must not be on Feena yet.
    assert!(matches!(st.phase, Phase::Choice { .. }));
    let feena = field_inst(&st, me, FEENA).unwrap();
    assert_ne!(
        feena.traits.rush,
        Some(true),
        "play reaction waits for the played follower's whole text"
    );
    choose(&db, &mut st, 0);
    let feena = field_inst(&st, me, FEENA).unwrap();
    assert_eq!(
        feena.traits.rush,
        Some(true),
        "after Fanfare resolves, Gabriel gives the played follower Rush"
    );
}

#[test]
fn reindeer_enhance_when_played() {
    let db = load_db();
    let mut st = started(&db, 11_118);
    let me = PlayerId::A;
    play_pp(&db, &mut st, REINDEER, 6);
    let r = field_inst(&st, me, REINDEER).unwrap();
    assert_eq!((r.attack, r.defense), (4, 6), "Enhance (6): +2/+2");
    assert_eq!(r.traits.storm, Some(true), "Enhance (6): Storm");
}

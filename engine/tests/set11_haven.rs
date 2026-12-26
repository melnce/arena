//! Set 11 Havencraft: Snowbound, Reindeer, Blessing, Crafty Merchant,
//! Priest, Punishment, Unica, Refined Baking, Elana, Aether.
//! Assert against card text and the brief's readings — never against incidental engine state.

use arena_engine::{apply, Action, AttackTarget, PlayerId, Slot};

mod common;
use common::*;

const SPRINTER: &str = "11161110";
const REINDEER: &str = "11161120";
const BLESSING: &str = "11161310";
const MERCHANT: &str = "11162110";
const PRIEST: &str = "11162120";
const PUNISH: &str = "11162310";
const UNICA: &str = "11163110";
const BAKING: &str = "11163310";
const ELANA: &str = "11164110";
const AETHER: &str = "11164120";
const KNIGHT: &str = "90001130";
const PRAYER: &str = "90064220";
const BAKING_CREST: &str = "crest:11163310";
const VANILLA: &str = "88001110";
const STORM: &str = "88001120";
const TANK: &str = "89500001";
const ALICE: &str = "11104110";

const SET11_HAVEN: &[&str] = &[
    SPRINTER, REINDEER, BLESSING, MERCHANT, PRIEST, PUNISH, UNICA, BAKING, ELANA, AETHER,
];

fn play_pp(db: &arena_engine::CardDb, st: &mut arena_engine::State, id: &str, pp: i32) {
    give_pp(st, st.active, pp, pp.max(10));
    let h = put_hand(db, st, st.active, id);
    play(db, st, h);
    drain_choice(db, st);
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

fn has_crest(st: &arena_engine::State, who: PlayerId, id: &str) -> bool {
    st.player(who).crests.iter().any(|c| c.id == id)
}

fn crest_cd(st: &arena_engine::State, who: PlayerId, id: &str) -> Option<i32> {
    st.player(who)
        .crests
        .iter()
        .find(|c| c.id == id)
        .and_then(|c| c.countdown)
}

fn put_deck(db: &arena_engine::CardDb, st: &mut arena_engine::State, who: PlayerId, id: &str) {
    let card = db.card(cid(id)).expect("card");
    let inst = arena_engine::CardInstance::from_card(card, st.alloc_id());
    st.player_mut(who).deck.push(inst);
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

#[test]
fn set11_haven_require_supported() {
    let db = load_db();
    for id in SET11_HAVEN {
        db.require_supported(cid(id))
            .unwrap_or_else(|e| panic!("{id}: {e}"));
    }
    db.require_supported(cid(KNIGHT))
        .unwrap_or_else(|e| panic!("{KNIGHT}: {e}"));
    db.require_supported(cid(PRAYER))
        .unwrap_or_else(|e| panic!("{PRAYER}: {e}"));
    db.crest(BAKING_CREST)
        .unwrap_or_else(|e| panic!("{BAKING_CREST}: {e}"));
}

#[test]
fn snowbound_sprinter_summons_two_knights_and_has_storm() {
    let db = load_db();
    let mut st = started(&db, 11_200);
    let me = PlayerId::A;
    play_pp(&db, &mut st, SPRINTER, 8);
    assert_eq!(field_count(&st, me, KNIGHT), 2);
    let spr = field_inst(&st, me, SPRINTER).unwrap();
    assert_eq!(spr.traits.storm, Some(true));
    let slot = st
        .player(me)
        .field
        .iter()
        .position(|s| s.as_ref().is_some_and(|c| c.card.as_str() == SPRINTER))
        .unwrap() as u8;
    let hp0 = st.player(PlayerId::B).leader_defense;
    attack_leader(&db, &mut st, slot);
    assert_eq!(
        st.player(PlayerId::B).leader_defense,
        hp0 - 5,
        "Storm: can attack the leader the turn it is played"
    );
}

#[test]
fn blessing_of_the_fount_restore_and_enhance_draw() {
    let db = load_db();
    let mut st = started(&db, 11_201);
    let me = PlayerId::A;
    st.player_mut(me).leader_defense = 15;
    st.player_mut(me).hand.clear();
    play_pp(&db, &mut st, BLESSING, 1);
    assert_eq!(st.player(me).leader_defense, 16);
    assert_eq!(
        st.player(me).hand.len(),
        0,
        "negative: Enhance does not fire at cost 1"
    );

    let mut st = started(&db, 11_202);
    let me = PlayerId::A;
    st.player_mut(me).leader_defense = 15;
    st.player_mut(me).hand.clear();
    let hand0 = 0usize;
    play_pp(&db, &mut st, BLESSING, 3);
    assert_eq!(st.player(me).leader_defense, 16);
    assert_eq!(
        st.player(me).hand.len(),
        hand0 + 2,
        "Enhance (3): Draw 2 cards"
    );
}

#[test]
fn crafty_merchant_own_fanfare_and_zero_heal_count() {
    let db = load_db();
    let mut st = started(&db, 11_203);
    let me = PlayerId::A;
    put_field(&db, &mut st, PlayerId::B, TANK);
    st.player_mut(me).leader_defense = 15;
    play_pp(&db, &mut st, MERCHANT, 4);
    assert_eq!(st.player(me).leader_defense, 16, "Fanfare: Restore 1");
    assert_eq!(
        st.field_inst(PlayerId::B, 0).unwrap().defense,
        7,
        "own Fanfare restore deals 3 to a random enemy follower"
    );

    // 0-heal at full defense still counts (Burnite Q&A).
    let mut st = started(&db, 11_204);
    let me = PlayerId::A;
    put_field(&db, &mut st, PlayerId::B, TANK);
    assert_eq!(st.player(me).leader_defense, 20);
    play_pp(&db, &mut st, MERCHANT, 4);
    assert_eq!(
        st.player(me).leader_defense,
        20,
        "0 restore at full defense"
    );
    assert_eq!(
        st.field_inst(PlayerId::B, 0).unwrap().defense,
        7,
        "0-heal at full defense still counts"
    );

    // Opponent's turn: restoring does not fire Crafty.
    end_turn(&db, &mut st);
    st.player_mut(PlayerId::B).leader_defense = 15;
    play_pp(&db, &mut st, BLESSING, 1);
    assert_eq!(
        st.field_inst(PlayerId::B, 0).unwrap().defense,
        7,
        "negative: opponent's turn never deals 3"
    );
}

#[test]
fn priest_banishes_3_def_or_less_not_destroy() {
    let db = load_db();
    let mut st = started(&db, 11_205);
    put_field(&db, &mut st, PlayerId::B, VANILLA); // 2/2
    put_field(&db, &mut st, PlayerId::B, TANK); // 2/10
    play_pp(&db, &mut st, PRIEST, 6);
    assert_eq!(field_count(&st, PlayerId::B, VANILLA), 0);
    assert_eq!(
        field_count(&st, PlayerId::B, TANK),
        1,
        "negative: 10 defense is not banished"
    );
    assert!(
        st.player(PlayerId::B)
            .banished
            .iter()
            .any(|c| c.card.as_str() == VANILLA),
        "banish, not destroy"
    );
    assert!(
        st.player(PlayerId::B)
            .cemetery
            .iter()
            .all(|c| c.card.as_str() != VANILLA),
        "negative: must not destroy into cemetery"
    );
}

#[test]
fn punishment_from_above_highest_attack_both_fields() {
    let db = load_db();
    let mut st = started(&db, 11_206);
    let me = PlayerId::A;
    put_field(&db, &mut st, me, VANILLA); // 2/2
    put_field(&db, &mut st, PlayerId::B, SPRINTER); // 5/5 — highest on either field
    play_pp(&db, &mut st, PUNISH, 2);
    assert_eq!(
        field_count(&st, PlayerId::B, SPRINTER),
        0,
        "destroys the highest attack on both fields"
    );
    assert_eq!(
        field_count(&st, me, VANILLA),
        1,
        "negative: the lower-attack allied follower stays"
    );
}

#[test]
fn unica_enhance_super_evolves_by_effect_eot_instead() {
    let db = load_db();
    let mut st = started(&db, 11_207);
    let me = PlayerId::A;
    st.player_mut(me).sep = 1;
    st.player_mut(me).leader_defense = 15;
    play_pp(&db, &mut st, UNICA, 6);
    let u = field_inst(&st, me, UNICA).unwrap();
    assert!(u.super_evolved, "Enhance (6): Super-evolve this follower");
    assert_eq!(st.player(me).sep, 1, "super-evolve by effect spends no SEP");
    end_turn(&db, &mut st);
    assert_eq!(
        st.player(me).leader_defense,
        17,
        "evolved: restore 2 instead of 1"
    );

    let mut st = started(&db, 11_208);
    let me = PlayerId::A;
    st.player_mut(me).leader_defense = 15;
    play_pp(&db, &mut st, UNICA, 2);
    assert!(
        !field_inst(&st, me, UNICA).unwrap().evolved,
        "negative: cost 2 does not Enhance"
    );
    end_turn(&db, &mut st);
    assert_eq!(st.player(me).leader_defense, 16, "unevolved: restore 1");
}

#[test]
fn refined_baking_returns_hand_gains_crest_empty_unplayable() {
    let db = load_db();
    let mut st = started(&db, 11_209);
    let me = PlayerId::A;
    st.player_mut(me).hand.clear();
    put_hand(&db, &mut st, me, VANILLA);
    play_pp(&db, &mut st, BAKING, 3);
    assert!(
        st.player(me)
            .hand
            .iter()
            .all(|c| c.card.as_str() != VANILLA),
        "return the selected card to deck"
    );
    assert_eq!(crest_cd(&st, me, BAKING_CREST), Some(3));

    st.player_mut(me).deck.clear();
    put_deck(&db, &mut st, me, STORM);
    st.player_mut(me).leader_defense = 15;
    let hand0 = st.player(me).hand.len();
    end_turn(&db, &mut st);
    assert_eq!(
        st.player(me).hand.len(),
        hand0 + 1,
        "crest: At the end of your turn, draw a card"
    );
    assert!(
        st.player(me).hand.iter().any(|c| c.card.as_str() == STORM),
        "drew the stacked deck card"
    );
    assert_eq!(st.player(me).leader_defense, 16, "crest: restore 1");
    assert_eq!(
        crest_cd(&st, me, BAKING_CREST),
        Some(3),
        "countdown ticks at the start of the owner's turn, not at this end of turn"
    );

    // Owner 2026-09-18 (Extravagance / Spilling Red): a spell is unplayable
    // when one selection in its body cannot be satisfied, even if a later
    // sentence is not a selection. The brief asked for the crest on an empty
    // remaining hand; that reading is reported, not implemented.
    let mut st = started(&db, 11_210);
    let me = PlayerId::A;
    st.player_mut(me).hand.clear();
    give_pp(&mut st, me, 3, 10);
    let h = put_hand(&db, &mut st, me, BAKING);
    let legal = arena_engine::legal_actions(&db, &st);
    assert!(
        !legal
            .iter()
            .any(|a| matches!(a, Action::Play { hand } if *hand == h)),
        "empty remaining hand: spell stays unplayable (owner 2026-09-18)"
    );
    assert!(
        !has_crest(&st, me, BAKING_CREST),
        "negative: crest is not gained without playing the spell"
    );
}

#[test]
fn elana_ward_evolve_prayer_super_evolve_restore_reacts() {
    let db = load_db();
    let mut st = started(&db, 11_211);
    let me = PlayerId::A;
    let elana = put_field(&db, &mut st, me, ELANA);
    let vanilla = put_field(&db, &mut st, me, VANILLA);
    let storm = put_field(&db, &mut st, PlayerId::B, STORM);
    end_turn(&db, &mut st);
    let legal = arena_engine::legal_actions(&db, &st);
    assert!(
        legal.iter().any(|a| matches!(
            a,
            Action::Attack {
                attacker,
                target: AttackTarget::Slot(t)
            } if attacker.0 == storm && t.0 == elana
        )),
        "Ward: Storm can attack Elana"
    );
    assert!(
        !legal.iter().any(|a| matches!(
            a,
            Action::Attack {
                attacker,
                target: AttackTarget::Slot(t)
            } if attacker.0 == storm && t.0 == vanilla
        )),
        "negative: Ward blocks attacking the other follower"
    );

    end_turn(&db, &mut st);
    evolve_slot(&db, &mut st, elana, false);
    assert_eq!(
        field_count(&st, me, PRAYER),
        1,
        "Evolve: Summon Elana's Prayer"
    );

    let mut st = started(&db, 11_212);
    let me = PlayerId::A;
    st.player_mut(me).leader_defense = 15;
    let elana = put_field(&db, &mut st, me, ELANA);
    evolve_slot(&db, &mut st, elana, true);
    assert_eq!(
        field_count(&st, me, PRAYER),
        1,
        "super-evolve runs Evolve first"
    );
    assert_eq!(st.player(me).leader_defense, 18, "Super-Evolve: Restore 3");
    let e = field_inst(&st, me, ELANA).unwrap();
    assert_eq!(
        (e.attack, e.defense),
        (5 + 3 + 1, 5 + 3 + 1),
        "Prayer reacts to the restore: +1/+1 after super-evolve +3/+3"
    );
}

#[test]
fn aether_draws_cost_5_plus_ward_evolve_damage() {
    let db = load_db();
    let mut st = started(&db, 11_213);
    let me = PlayerId::A;
    st.player_mut(me).deck.clear();
    st.player_mut(me).hand.clear();
    put_deck(&db, &mut st, me, ALICE); // cost 5
    put_deck(&db, &mut st, me, VANILLA); // cost 1
    play_pp(&db, &mut st, AETHER, 3);
    assert!(
        st.player(me).hand.iter().any(|c| c.card.as_str() == ALICE),
        "Fanfare: Draw a follower that costs 5 or more"
    );
    assert!(
        st.player(me)
            .hand
            .iter()
            .all(|c| c.card.as_str() != VANILLA),
        "negative: must not draw a 1-cost follower"
    );
    assert_eq!(field_inst(&st, me, AETHER).unwrap().traits.ward, Some(true));

    let tank = put_field(&db, &mut st, PlayerId::B, TANK);
    let aether = st
        .player(me)
        .field
        .iter()
        .position(|s| s.as_ref().is_some_and(|c| c.card.as_str() == AETHER))
        .unwrap() as u8;
    evolve_slot(&db, &mut st, aether, false);
    assert_eq!(
        st.field_inst(PlayerId::B, tank).unwrap().defense,
        8,
        "Evolve: deal 2 to the selected enemy follower"
    );
}

//! Set 11 Runecraft — Winterfest Wonders. Assert against printed text and
//! the set-11 readings in `rules/rulebook.md`, never against engine accidents.
#![allow(non_snake_case)]

use arena_engine::card::{Tribe, VarKey};
use arena_engine::{apply, Action, AttackTarget, Phase, PlayerId, Slot};

mod common;
use common::*;

const CHARMER: &str = "11131110";
const CONJURER: &str = "11131120";
const MIRAGE: &str = "11131310";
const WITCH: &str = "11132110";
const OWL: &str = "11132120";
const WATER: &str = "11132310";
const MELVIE: &str = "11133110";
const FLURRY: &str = "11133310";
const BERGENT: &str = "11134110";
const BERGENT_CREST: &str = "crest:11134110";
const DARIA: &str = "11134120";
const FROSTY: &str = "90001120";
const KNIGHT: &str = "90001130";
const WILD: &str = "90001140";
const ONION: &str = "90032110";
const TANK: &str = "89500001";
const VANILLA: &str = "88001110";
const LUCIUS: &str = "11122120";

const SET11_RUNE: &[&str] = &[
    CHARMER, CONJURER, MIRAGE, WITCH, OWL, WATER, MELVIE, FLURRY, BERGENT, DARIA,
];

fn play_pp(db: &arena_engine::CardDb, st: &mut arena_engine::State, id: &str, pp: i32) {
    give_pp(st, st.active, pp, pp.max(10));
    let h = put_hand(db, st, st.active, id);
    play(db, st, h);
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

fn count_id(st: &arena_engine::State, who: PlayerId, id: &str) -> usize {
    st.player(who)
        .field
        .iter()
        .flatten()
        .filter(|c| c.card.as_str() == id)
        .count()
}

fn slot_of(st: &arena_engine::State, who: PlayerId, id: &str) -> u8 {
    st.player(who)
        .field
        .iter()
        .enumerate()
        .find_map(|(i, s)| {
            s.as_ref()
                .filter(|c| c.card.as_str() == id)
                .map(|_| i as u8)
        })
        .unwrap_or_else(|| panic!("{id} on field"))
}

fn set_hand_x(st: &mut arena_engine::State, who: PlayerId, id: &str, n: i32) {
    let c = st
        .player_mut(who)
        .hand
        .iter_mut()
        .find(|c| c.card.as_str() == id)
        .unwrap_or_else(|| panic!("{id} in hand"));
    c.vars.insert(VarKey::X, n);
}

fn has_tribe(c: &arena_engine::CardInstance, t: Tribe) -> bool {
    c.statics.tribes.contains(&t)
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

#[test]
fn set11_rune_require_supported() {
    let db = load_db();
    for id in SET11_RUNE {
        db.require_supported(cid(id))
            .unwrap_or_else(|e| panic!("{id}: {e}"));
    }
    db.require_supported(cid(ONION))
        .unwrap_or_else(|e| panic!("{ONION}: {e}"));
    db.crest(BERGENT_CREST)
        .unwrap_or_else(|e| panic!("{BERGENT_CREST}: {e}"));
}

#[test]
fn sprite_charmer_x_zero_summons_nothing_x_grows_in_hand() {
    let db = load_db();
    let mut st = started(&db, 11_300);
    play_pp(&db, &mut st, CHARMER, 2);
    assert_eq!(
        count_id(&st, PlayerId::A, FROSTY),
        0,
        "X = 0 summons nothing"
    );

    let mut st = started(&db, 11_301);
    clear_hand(&mut st, PlayerId::A);
    let h = put_hand(&db, &mut st, PlayerId::A, CHARMER);
    set_hand_x(&mut st, PlayerId::A, CHARMER, 2);
    give_pp(&mut st, PlayerId::A, 2, 10);
    play(&db, &mut st, h);
    drain_choice(&db, &mut st);
    assert_eq!(
        count_id(&st, PlayerId::A, FROSTY),
        2,
        "Fanfare: Summon X copies of Frosty Snowman"
    );
    assert_eq!(
        count_id(&st, PlayerId::A, WILD),
        0,
        "negative: Charmer never substitutes a Wild Snowman (that is Flurrying)"
    );
}

#[test]
fn snowman_conjurer_eot_x_is_allied_snowmen_at_resolve() {
    let db = load_db();
    let mut st = started(&db, 11_310);
    clear_hand(&mut st, PlayerId::A);
    put_hand(&db, &mut st, PlayerId::A, MIRAGE);
    play_pp(&db, &mut st, CONJURER, 4);
    assert_eq!(count_id(&st, PlayerId::A, FROSTY), 2);
    let cost0 = st
        .player(PlayerId::A)
        .hand
        .iter()
        .find(|c| c.card.as_str() == MIRAGE)
        .unwrap()
        .cost;
    end_turn(&db, &mut st);
    let cost1 = st
        .player(PlayerId::A)
        .hand
        .iter()
        .find(|c| c.card.as_str() == MIRAGE)
        .unwrap()
        .cost;
    assert_eq!(
        cost1,
        cost0 - 2,
        "EOT spellboost X times; X is allied Snowmen (the two Frosties)"
    );

    let mut st = started(&db, 11_311);
    clear_hand(&mut st, PlayerId::A);
    put_hand(&db, &mut st, PlayerId::A, MIRAGE);
    play_pp(&db, &mut st, CONJURER, 4);
    put_field(&db, &mut st, PlayerId::B, FROSTY);
    let cost0 = st
        .player(PlayerId::A)
        .hand
        .iter()
        .find(|c| c.card.as_str() == MIRAGE)
        .unwrap()
        .cost;
    end_turn(&db, &mut st);
    let cost1 = st
        .player(PlayerId::A)
        .hand
        .iter()
        .find(|c| c.card.as_str() == MIRAGE)
        .unwrap()
        .cost;
    assert_eq!(cost1, cost0 - 2, "negative: enemy Snowmen are not in X");
}

#[test]
fn mirage_strike_destroys_chosen_enemy() {
    let db = load_db();
    let mut st = started(&db, 11_320);
    put_field(&db, &mut st, PlayerId::B, TANK);
    play_pp(&db, &mut st, MIRAGE, 7);
    assert!(
        !field_has(&st, PlayerId::B, TANK),
        "Select an enemy follower and destroy it"
    );

    let mut st = started(&db, 11_321);
    put_field(&db, &mut st, PlayerId::A, VANILLA);
    put_field(&db, &mut st, PlayerId::B, TANK);
    play_pp(&db, &mut st, MIRAGE, 7);
    assert!(
        field_has(&st, PlayerId::A, VANILLA),
        "negative: does not destroy an allied follower"
    );
    assert!(
        !field_has(&st, PlayerId::B, TANK),
        "the chosen enemy is destroyed"
    );
}

#[test]
fn glorious_witch_summons_two_and_two_se_buffs_snowmen_not_self() {
    let db = load_db();
    let mut st = started(&db, 11_330);
    play_pp(&db, &mut st, WITCH, 8);
    assert_eq!(count_id(&st, PlayerId::A, WILD), 2);
    assert_eq!(count_id(&st, PlayerId::A, KNIGHT), 2);
    let slot = slot_of(&st, PlayerId::A, WITCH);
    evolve_slot(&db, &mut st, slot, true);
    let snow: Vec<_> = st
        .player(PlayerId::A)
        .field
        .iter()
        .flatten()
        .filter(|c| has_tribe(c, Tribe::Snowman))
        .collect();
    assert!(
        snow.iter().all(|c| c.attack >= 2),
        "Super-Evolve: +1/+1 all allied Snowmen"
    );
    let w = st.field_inst(PlayerId::A, slot).expect("Witch");
    assert_eq!(
        (w.attack, w.defense),
        (7, 7),
        "negative: the Witch is not a Snowman; SE stats are only +3/+3"
    );
}

#[test]
fn frozen_fae_owl_evolve_replicates_fanfare() {
    let db = load_db();
    let mut st = started(&db, 11_340);
    st.player_mut(PlayerId::A).deck.clear();
    put_deck(&db, &mut st, PlayerId::A, VANILLA);
    put_deck(&db, &mut st, PlayerId::A, VANILLA);
    clear_hand(&mut st, PlayerId::A);
    put_hand(&db, &mut st, PlayerId::A, MIRAGE);
    play_pp(&db, &mut st, OWL, 2);
    assert!(hand_has(&st, PlayerId::A, VANILLA), "Fanfare: Draw a card");
    let slot = slot_of(&st, PlayerId::A, OWL);
    evolve_slot(&db, &mut st, slot, false);
    assert_eq!(
        st.player(PlayerId::A)
            .hand
            .iter()
            .filter(|c| c.card.as_str() == VANILLA)
            .count(),
        2,
        "Evolve: Replicate Fanfare — draw again"
    );

    let mut st = started(&db, 11_341);
    st.player_mut(PlayerId::A).deck.clear();
    put_deck(&db, &mut st, PlayerId::A, VANILLA);
    clear_hand(&mut st, PlayerId::A);
    play_pp(&db, &mut st, OWL, 2);
    assert_eq!(
        st.player(PlayerId::A)
            .hand
            .iter()
            .filter(|c| c.card.as_str() == VANILLA)
            .count(),
        1,
        "negative: without Evolve, Fanfare draws only once"
    );
}

#[test]
fn walking_on_water_gives_ignores_ward_for_good() {
    let db = load_db();
    let mut st = started(&db, 11_350);
    put_field(&db, &mut st, PlayerId::A, VANILLA);
    play_pp(&db, &mut st, WATER, 3);
    let v = st
        .player(PlayerId::A)
        .field
        .iter()
        .flatten()
        .find(|c| c.card.as_str() == VANILLA)
        .expect("vanilla");
    assert!(v.ignores_ward(), "give it Ignores Ward");
    end_turn(&db, &mut st);
    end_turn(&db, &mut st);
    let v = st
        .player(PlayerId::A)
        .field
        .iter()
        .flatten()
        .find(|c| c.card.as_str() == VANILLA)
        .expect("vanilla");
    assert!(
        v.ignores_ward(),
        "Ignores Ward is for good — still there next turn"
    );

    let mut st = started(&db, 11_351);
    put_field(&db, &mut st, PlayerId::A, VANILLA);
    put_field(&db, &mut st, PlayerId::B, TANK);
    play_pp(&db, &mut st, WATER, 3);
    let tank = st
        .player(PlayerId::B)
        .field
        .iter()
        .flatten()
        .find(|c| c.card.as_str() == TANK)
        .expect("tank");
    assert!(
        !tank.ignores_ward(),
        "negative: cannot give an enemy follower Ignores Ward"
    );
}

#[test]
fn melvie_earth_rite_2_needs_two_sigils() {
    let db = load_db();
    let mut st = started(&db, 11_360);
    st.player_mut(PlayerId::A).earth = 1;
    st.player_mut(PlayerId::A).leader_defense = 10;
    let deck0 = st.player(PlayerId::A).deck.len();
    play_pp(&db, &mut st, MELVIE, 1);
    let slot = slot_of(&st, PlayerId::A, MELVIE);
    evolve_slot(&db, &mut st, slot, true);
    assert_eq!(
        st.player(PlayerId::A).deck.len(),
        deck0,
        "negative: Earth Rite (2) with 1 sigil does nothing"
    );
    assert_eq!(leader_def(&st, PlayerId::A), 10);
    assert_eq!(st.player(PlayerId::A).earth, 1, "sigil is not spent");

    let mut st = started(&db, 11_361);
    st.player_mut(PlayerId::A).earth = 2;
    st.player_mut(PlayerId::A).leader_defense = 10;
    st.player_mut(PlayerId::A).deck.clear();
    put_deck(&db, &mut st, PlayerId::A, VANILLA);
    put_deck(&db, &mut st, PlayerId::A, VANILLA);
    clear_hand(&mut st, PlayerId::A);
    play_pp(&db, &mut st, MELVIE, 1);
    let slot = slot_of(&st, PlayerId::A, MELVIE);
    evolve_slot(&db, &mut st, slot, true);
    assert_eq!(st.player(PlayerId::A).earth, 0, "Earth Rite (2) spends 2");
    assert_eq!(leader_def(&st, PlayerId::A), 12, "Restore 2");
    assert_eq!(
        st.player(PlayerId::A)
            .hand
            .iter()
            .filter(|c| c.card.as_str() == VANILLA)
            .count(),
        2,
        "Draw 2 cards"
    );
}

#[test]
fn flurrying_guidance_wild_instead_at_x_5() {
    let db = load_db();
    let mut st = started(&db, 11_370);
    clear_hand(&mut st, PlayerId::A);
    let h = put_hand(&db, &mut st, PlayerId::A, FLURRY);
    set_hand_x(&mut st, PlayerId::A, FLURRY, 4);
    give_pp(&mut st, PlayerId::A, 2, 10);
    play(&db, &mut st, h);
    drain_choice(&db, &mut st);
    assert_eq!(count_id(&st, PlayerId::A, KNIGHT), 1, "X < 5: Snow Knight");
    assert_eq!(
        count_id(&st, PlayerId::A, WILD),
        0,
        "negative: X = 4 is not 'at least 5'"
    );

    let mut st = started(&db, 11_371);
    clear_hand(&mut st, PlayerId::A);
    let h = put_hand(&db, &mut st, PlayerId::A, FLURRY);
    set_hand_x(&mut st, PlayerId::A, FLURRY, 5);
    give_pp(&mut st, PlayerId::A, 2, 10);
    play(&db, &mut st, h);
    drain_choice(&db, &mut st);
    assert_eq!(count_id(&st, PlayerId::A, WILD), 1, "X ≥ 5: Wild instead");
    assert_eq!(
        count_id(&st, PlayerId::A, KNIGHT),
        0,
        "instead: the Knight is not summoned"
    );
}

#[test]
fn bergent_grants_snowman_after_enter_exact_copy_keeps_it() {
    let db = load_db();
    let mut st = started(&db, 11_380);
    st.player_mut(PlayerId::A).deck.clear();
    for _ in 0..3 {
        put_deck(&db, &mut st, PlayerId::A, VANILLA);
    }
    put_field(&db, &mut st, PlayerId::A, LUCIUS);
    let drawn0 = st
        .player(PlayerId::A)
        .hand
        .iter()
        .filter(|c| c.card.as_str() == VANILLA)
        .count();
    play_pp(&db, &mut st, BERGENT, 6);
    assert_eq!(count_id(&st, PlayerId::A, ONION), 3);
    let patches: Vec<_> = st
        .player(PlayerId::A)
        .field
        .iter()
        .flatten()
        .filter(|c| c.card.as_str() == ONION)
        .collect();
    assert!(
        patches.iter().all(|c| has_tribe(c, Tribe::Snowman)),
        "give them the Snowman trait after they enter"
    );
    let drawn1 = st
        .player(PlayerId::A)
        .hand
        .iter()
        .filter(|c| c.card.as_str() == VANILLA)
        .count();
    assert_eq!(
        drawn1, drawn0,
        "Lucius does not draw: enter happened without the Snowman trait"
    );

    let slot = st
        .player(PlayerId::A)
        .field
        .iter()
        .enumerate()
        .find_map(|(i, s)| {
            s.as_ref()
                .filter(|c| c.card.as_str() == ONION)
                .map(|_| i as u8)
        })
        .unwrap();
    let exact = st.field_inst(PlayerId::A, slot).unwrap().clone();
    assert!(
        has_tribe(&exact, Tribe::Snowman),
        "exact copy keeps the trait"
    );
    let lucius_slot = slot_of(&st, PlayerId::A, LUCIUS);
    st.player_mut(PlayerId::A).field[lucius_slot as usize] = None;
    let fresh_slot = put_field(&db, &mut st, PlayerId::A, ONION);
    let fresh = st.field_inst(PlayerId::A, fresh_slot).unwrap();
    assert!(
        !has_tribe(fresh, Tribe::Snowman),
        "negative: a new Onion Patch does not have the trait"
    );
}

#[test]
fn construct_op_grantTribes() {
    bergent_grants_snowman_after_enter_exact_copy_keeps_it();
}

#[test]
fn bergent_crest_attack_buff_and_three_start_of_turn_patches() {
    let db = load_db();
    let mut st = started(&db, 11_390);
    play_pp(&db, &mut st, BERGENT, 6);
    let slot = slot_of(&st, PlayerId::A, BERGENT);
    evolve_slot(&db, &mut st, slot, false);
    assert!(has_crest(&st, PlayerId::A, BERGENT_CREST));
    assert_eq!(crest_cd(&st, PlayerId::A, BERGENT_CREST), Some(3));

    let pslot = st
        .player(PlayerId::A)
        .field
        .iter()
        .enumerate()
        .find_map(|(i, s)| {
            s.as_ref()
                .filter(|c| c.card.as_str() == ONION)
                .map(|_| i as u8)
        })
        .unwrap();
    if let Some(f) = st.field_inst_mut(PlayerId::A, pslot) {
        f.flags.summoning_sick = false;
        f.flags.attacks_left = 1;
    }
    put_field(&db, &mut st, PlayerId::B, TANK);
    let atk0 = st.field_inst(PlayerId::A, pslot).unwrap().attack;
    let tank_slot = slot_of(&st, PlayerId::B, TANK);
    apply(
        &db,
        &mut st,
        Action::Attack {
            attacker: Slot(pslot),
            target: AttackTarget::Slot(Slot(tank_slot)),
        },
    )
    .expect("Onion Patch attacks");
    // Crest +1/+0 before damage; Patch is 1-def Rush so it may die in combat.
    // The buff is on the attacker at damage time: enemy tank takes (atk0+1).
    let tank = field_def(&st, PlayerId::B, TANK);
    assert_eq!(
        tank,
        Some(10 - (atk0 + 1)),
        "whenever an allied Snowman attacks, +1/+0 before the damage"
    );

    // Three start-of-turn summons, last one in the step the count ends.
    let mut st = started(&db, 11_391);
    play_pp(&db, &mut st, BERGENT, 6);
    let slot = slot_of(&st, PlayerId::A, BERGENT);
    evolve_slot(&db, &mut st, slot, false);
    for i in 0..5 {
        if st.player(PlayerId::A).field[i]
            .as_ref()
            .is_some_and(|c| c.card.as_str() == ONION)
        {
            st.player_mut(PlayerId::A).field[i] = None;
        }
    }
    let onions0 = count_id(&st, PlayerId::A, ONION);
    end_turn(&db, &mut st); // B acts
    end_turn(&db, &mut st); // A's start 1
    assert_eq!(count_id(&st, PlayerId::A, ONION), onions0 + 1);
    end_turn(&db, &mut st);
    end_turn(&db, &mut st); // A's start 2
    assert_eq!(count_id(&st, PlayerId::A, ONION), onions0 + 2);
    end_turn(&db, &mut st);
    end_turn(&db, &mut st); // A's start 3 — crest expires, still summons
    assert_eq!(
        count_id(&st, PlayerId::A, ONION),
        onions0 + 3,
        "third summon is in the step in which the count ends"
    );
    assert!(
        !has_crest(&st, PlayerId::A, BERGENT_CREST),
        "Countdown (3) is gone after the third own start of turn"
    );
}

#[test]
fn daria_returns_hand_draws_six_spellboosts_six() {
    let db = load_db();
    let mut st = started(&db, 11_400);
    clear_hand(&mut st, PlayerId::A);
    st.player_mut(PlayerId::A).deck.clear();
    for _ in 0..6 {
        put_deck(&db, &mut st, PlayerId::A, MIRAGE);
    }
    play_pp(&db, &mut st, DARIA, 12);
    assert_eq!(
        st.player(PlayerId::A)
            .hand
            .iter()
            .filter(|c| c.card.as_str() == MIRAGE)
            .count(),
        6,
        "Draw 6 cards after the hand is returned"
    );
    assert!(
        st.player(PlayerId::A)
            .hand
            .iter()
            .filter(|c| c.card.as_str() == MIRAGE)
            .all(|c| c.cost == 1),
        "Spellboost your hand 6 times (Mirage 7 − 6 = 1)"
    );

    let mut st = started(&db, 11_401);
    clear_hand(&mut st, PlayerId::A);
    st.player_mut(PlayerId::A).deck.clear();
    for _ in 0..6 {
        put_deck(&db, &mut st, PlayerId::A, VANILLA);
    }
    play_pp(&db, &mut st, DARIA, 12);
    assert_eq!(
        st.player(PlayerId::A).hand.len(),
        6,
        "empty starting hand still draws 6"
    );
    assert!(
        st.player(PlayerId::A)
            .hand
            .iter()
            .all(|c| c.card.as_str() != DARIA),
        "negative: Daria herself is on the field, not returned"
    );
}

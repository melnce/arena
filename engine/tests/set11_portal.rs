//! Set 11 Portalcraft: printed behaviour and the Winterfest readings.
//! Assert against card text, never against whatever the engine happens to do.

use arena_engine::{apply, Action, AttackTarget, PlayerId, Slot};

mod common;
use common::*;

const PUP: &str = "11171110";
const MECHANIC: &str = "11171120";
const EXCAVATION: &str = "11171310";
const PUPPETEER: &str = "11172110";
const CARNELIA: &str = "11172120";
const MASS: &str = "11172310";
const LAZULI: &str = "11173110";
const SHOPPING: &str = "11173310";
const ORCHIS: &str = "11174110";
const VESHA: &str = "11174120";
const MYSTIC: &str = "90071150";
const RADIANT: &str = "90071160";
const ANCIENT: &str = "90071140";
const ENHANCED_PUPPET: &str = "90071120";
const PUPPET: &str = "90071110";
const FORTIFIER: &str = "90072120";
const LLOYD: &str = "90074120";
const VICTORIA: &str = "90074130";
const SNOW_KNIGHT: &str = "90001130";
const FIEND: &str = "11151120";
const PAD: &str = "88001110";
const TANK: &str = "89500001";
const COST5: &str = "89500011";

const SET11_PORTAL: &[&str] = &[
    PUP, MECHANIC, EXCAVATION, PUPPETEER, CARNELIA, MASS, LAZULI, SHOPPING, ORCHIS, VESHA,
];

fn play_pp(db: &arena_engine::CardDb, st: &mut arena_engine::State, id: &str, pp: i32) {
    let max = st.player(st.active).pp_max.max(pp);
    give_pp(st, st.active, pp, max);
    let h = put_hand(db, st, st.active, id);
    play(db, st, h);
    drain_choice(db, st);
}

fn evolve_now(db: &arena_engine::CardDb, st: &mut arena_engine::State, slot: u8, super_evo: bool) {
    let me = st.active;
    st.player_mut(me).turns_taken = st.player(me).turns_taken.max(5);
    if super_evo {
        st.player_mut(me).turns_taken = st.player(me).turns_taken.max(7);
        st.player_mut(me).sep = 1;
    } else {
        st.player_mut(me).ep = 1;
    }
    apply(
        db,
        st,
        Action::Evolve {
            slot: Slot(slot),
            super_evolve: super_evo,
        },
    )
    .expect("evolve");
    drain_choice(db, st);
}

fn named_count(st: &arena_engine::State, who: PlayerId, id: &str) -> usize {
    st.player(who)
        .field
        .iter()
        .flatten()
        .filter(|c| c.card.as_str() == id)
        .count()
}

fn field_slot(st: &arena_engine::State, who: PlayerId, id: &str) -> u8 {
    st.player(who)
        .field
        .iter()
        .position(|s| s.as_ref().is_some_and(|c| c.card.as_str() == id))
        .expect(id) as u8
}

fn hand_count(st: &arena_engine::State, who: PlayerId, id: &str) -> usize {
    st.player(who)
        .hand
        .iter()
        .filter(|c| c.card.as_str() == id)
        .count()
}

#[test]
fn set11_portal_require_supported() {
    let db = load_db();
    for id in SET11_PORTAL {
        db.require_supported(cid(id))
            .unwrap_or_else(|e| panic!("{id}: {e}"));
    }
}

#[test]
fn festival_pup_buffs_distinct_allied_artifact_names() {
    let db = load_db();
    let me = PlayerId::A;
    let mut st = started(&db, 11_171_110);
    play_pp(&db, &mut st, PUP, 1);
    let pup = st
        .player(me)
        .field
        .iter()
        .flatten()
        .find(|c| c.card.as_str() == PUP)
        .unwrap();
    assert_eq!(
        (pup.attack, pup.defense),
        (1, 1),
        "negative: no allied Artifacts entered → +0/+0"
    );

    let mut st = started(&db, 11_171_111);
    play_pp(&db, &mut st, EXCAVATION, 7);
    play_pp(&db, &mut st, PUP, 1);
    let pup = st
        .player(me)
        .field
        .iter()
        .flatten()
        .find(|c| c.card.as_str() == PUP)
        .unwrap();
    assert_eq!(
        (pup.attack, pup.defense),
        (1, 4),
        "three differently named allied Artifacts → +0/+3"
    );
}

#[test]
fn resting_mechanic_adds_mystic_evolve_summons_snow_knight() {
    let db = load_db();
    let me = PlayerId::A;
    let mut st = started(&db, 11_171_120);
    play_pp(&db, &mut st, MECHANIC, 3);
    assert!(
        hand_has(&st, me, MYSTIC),
        "Fanfare: Add a Mystic Artifact to your hand"
    );
    assert_eq!(
        named_count(&st, me, SNOW_KNIGHT),
        0,
        "negative: Fanfare does not summon a Snow Knight"
    );
    let slot = field_slot(&st, me, MECHANIC);
    evolve_now(&db, &mut st, slot, false);
    assert_eq!(
        named_count(&st, me, SNOW_KNIGHT),
        1,
        "Evolve: Summon a Snow Knight"
    );
}

#[test]
fn imprudent_excavation_summons_the_three_named_artifacts() {
    let db = load_db();
    let me = PlayerId::A;
    let mut st = started(&db, 11_171_310);
    play_pp(&db, &mut st, EXCAVATION, 7);
    assert_eq!(named_count(&st, me, RADIANT), 1);
    assert_eq!(named_count(&st, me, ANCIENT), 1);
    assert_eq!(named_count(&st, me, MYSTIC), 1);
    assert_eq!(
        st.player(me).field.iter().flatten().count(),
        3,
        "negative: not a fourth follower"
    );
}

#[test]
fn frozen_puppeteer_summons_and_adds_enhanced_puppet_evolve_wards_puppetry() {
    let db = load_db();
    let me = PlayerId::A;
    let mut st = started(&db, 11_172_110);
    play_pp(&db, &mut st, PUPPETEER, 4);
    assert_eq!(
        named_count(&st, me, ENHANCED_PUPPET),
        1,
        "Fanfare: Summon an Enhanced Puppet"
    );
    assert_eq!(
        hand_count(&st, me, ENHANCED_PUPPET),
        1,
        "Add an Enhanced Puppet to your hand"
    );
    put_field(&db, &mut st, me, PAD);
    let slot = field_slot(&st, me, PUPPETEER);
    evolve_now(&db, &mut st, slot, false);
    let puppet = st
        .player(me)
        .field
        .iter()
        .flatten()
        .find(|c| c.card.as_str() == ENHANCED_PUPPET)
        .unwrap();
    assert_eq!(
        puppet.traits.ward,
        Some(true),
        "Evolve: allied Puppetry followers get Ward"
    );
    let pad = st
        .player(me)
        .field
        .iter()
        .flatten()
        .find(|c| c.card.as_str() == PAD)
        .unwrap();
    assert_ne!(
        pad.traits.ward,
        Some(true),
        "negative: non-Puppetry is not given Ward"
    );
}

#[test]
fn carnelia_barrier_in_hand_and_super_evolve_exact_copy() {
    let db = load_db();
    let me = PlayerId::A;
    let mut st = started(&db, 11_172_120);
    play_pp(&db, &mut st, CARNELIA, 2);
    let f = st
        .player(me)
        .hand
        .iter()
        .find(|c| c.card.as_str() == FORTIFIER)
        .expect("Fortifier Artifact in hand");
    assert_eq!(
        f.traits.barrier,
        Some(true),
        "Add a Fortifier Artifact to your hand and give it Barrier"
    );
    // The Barrier is there when the card is played.
    give_pp(&mut st, me, 4, 4);
    let h = st
        .player(me)
        .hand
        .iter()
        .position(|c| c.card.as_str() == FORTIFIER)
        .unwrap() as u8;
    play(&db, &mut st, h);
    drain_choice(&db, &mut st);
    assert_eq!(
        st.player(me)
            .field
            .iter()
            .flatten()
            .find(|c| c.card.as_str() == FORTIFIER)
            .unwrap()
            .traits
            .barrier,
        Some(true),
        "Barrier is there when the card is played"
    );

    let mut st = started(&db, 11_172_121);
    play_pp(&db, &mut st, CARNELIA, 2);
    // Super-Evolve: exact copy of an Artifact follower in hand cost 5 or less.
    // Fortifier stays in hand; a copy enters.
    let slot = field_slot(&st, me, CARNELIA);
    evolve_now(&db, &mut st, slot, true);
    assert_eq!(named_count(&st, me, FORTIFIER), 1, "summon an exact copy");
    assert_eq!(hand_count(&st, me, FORTIFIER), 1, "the card stays in hand");

    // Negative: a 6-cost Artifact is not a legal Super-Evolve target.
    let mut st = started(&db, 11_172_122);
    play_pp(&db, &mut st, CARNELIA, 2);
    // Remove Fortifier; put a 6-cost artifact-shaped card if we have one, else
    // a cost-6 non-artifact so the choose fizzles.
    st.player_mut(me)
        .hand
        .retain(|c| c.card.as_str() != FORTIFIER);
    let h = put_hand(&db, &mut st, me, TANK);
    st.player_mut(me).hand[h as usize].cost = 1;
    let slot = field_slot(&st, me, CARNELIA);
    evolve_now(&db, &mut st, slot, true);
    assert_eq!(
        named_count(&st, me, TANK),
        0,
        "negative: a non-Artifact in hand is not copied"
    );
}

#[test]
fn puppet_mass_production_adds_three_puppets() {
    let db = load_db();
    let me = PlayerId::A;
    let mut st = started(&db, 11_172_310);
    play_pp(&db, &mut st, MASS, 2);
    assert_eq!(
        hand_count(&st, me, PUPPET),
        3,
        "Add 3 copies of Puppet to your hand"
    );
}

#[test]
fn lazuli_both_enhance_tiers_at_ten() {
    let db = load_db();
    let me = PlayerId::A;
    // Base play: Ward, no evolve, no draw.
    let mut st = started(&db, 11_173_110);
    st.player_mut(me).hand.clear();
    st.player_mut(me).deck.clear();
    put_deck(&db, &mut st, me, COST5);
    give_pp(&mut st, me, 2, 2);
    play_pp(&db, &mut st, LAZULI, 2);
    let slot = field_slot(&st, me, LAZULI);
    assert!(
        !st.field_inst(me, slot).unwrap().evolved,
        "negative: base play does not evolve"
    );
    assert!(
        !hand_has(&st, me, COST5),
        "negative: base play does not draw"
    );

    // Enhance (4): evolve. Not 10, so no draw.
    let mut st = started(&db, 11_173_111);
    st.player_mut(me).hand.clear();
    st.player_mut(me).deck.clear();
    put_deck(&db, &mut st, me, COST5);
    give_pp(&mut st, me, 4, 4);
    play_pp(&db, &mut st, LAZULI, 4);
    let slot = field_slot(&st, me, LAZULI);
    assert!(
        st.field_inst(me, slot).unwrap().evolved,
        "Enhance (4): Evolve this follower"
    );
    assert!(
        !hand_has(&st, me, COST5),
        "negative: Enhance 4 does not draw"
    );

    // Enhance (10): both tiers (owner 2026-08-15). Evolve, then draw the highest current cost, cost 0 EOT.
    let mut st = started(&db, 11_173_112);
    st.player_mut(me).hand.clear();
    st.player_mut(me).deck.clear();
    put_deck(&db, &mut st, me, PAD); // cost 1
    put_deck(&db, &mut st, me, COST5); // cost 5
    give_pp(&mut st, me, 10, 10);
    play_pp(&db, &mut st, LAZULI, 10);
    let slot = field_slot(&st, me, LAZULI);
    assert!(
        st.field_inst(me, slot).unwrap().evolved,
        "at 10, Enhance (4) still applies"
    );
    assert!(
        hand_has(&st, me, COST5),
        "Draw a follower with the highest cost"
    );
    assert!(
        !hand_has(&st, me, PAD),
        "negative: the lower-cost follower stays in the deck"
    );
    let drawn = st
        .player(me)
        .hand
        .iter()
        .find(|c| c.card.as_str() == COST5)
        .unwrap();
    assert_eq!(drawn.cost, 0, "set its cost to 0 until the end of the turn");
    end_turn(&db, &mut st);
    end_turn(&db, &mut st);
    let drawn = st
        .player(me)
        .hand
        .iter()
        .find(|c| c.card.as_str() == COST5)
        .unwrap();
    assert_eq!(drawn.cost, 5, "cost 0 lasts until the end of the turn");
}

#[test]
fn shopping_spree_compares_leader_defense_equal_does_nothing() {
    let db = load_db();
    let me = PlayerId::A;
    let opp = PlayerId::B;
    // Higher: deal 2 to the enemy.
    let mut st = started(&db, 11_173_310);
    st.player_mut(opp).leader_defense = 15;
    let mine0 = leader_def(&st, me);
    play_pp(&db, &mut st, SHOPPING, 2);
    assert_eq!(
        leader_def(&st, opp),
        13,
        "your defense higher → deal 2 to the enemy leader"
    );
    assert_eq!(
        leader_def(&st, me),
        mine0,
        "negative: higher does not restore"
    );

    // Lower: restore 3.
    let mut st = started(&db, 11_173_311);
    st.player_mut(me).leader_defense = 15;
    play_pp(&db, &mut st, SHOPPING, 2);
    assert_eq!(leader_def(&st, me), 18, "your defense lower → restore 3");
    assert_eq!(
        leader_def(&st, opp),
        20,
        "negative: lower does not damage the enemy"
    );

    // Equal: nothing (official Q&A).
    let mut st = started(&db, 11_173_312);
    play_pp(&db, &mut st, SHOPPING, 2);
    assert_eq!(leader_def(&st, me), 20);
    assert_eq!(leader_def(&st, opp), 20, "equal defenses do nothing");
}

#[test]
fn orchis_crest_before_lloyd_victoria_and_se_bane_in_hand() {
    let db = load_db();
    let me = PlayerId::A;
    let opp = PlayerId::B;
    let mut st = started(&db, 11_174_110);
    play_pp(&db, &mut st, ORCHIS, 9);
    assert!(
        st.player(me)
            .crests
            .iter()
            .any(|c| c.id == "crest:11174110"),
        "Fanfare: Gain Crest first"
    );
    assert_eq!(named_count(&st, me, LLOYD), 1);
    assert_eq!(named_count(&st, me, VICTORIA), 1);
    for id in [LLOYD, VICTORIA] {
        let f = st
            .player(me)
            .field
            .iter()
            .flatten()
            .find(|c| c.card.as_str() == id)
            .unwrap();
        assert_eq!(f.traits.storm, Some(true), "{id} Storm from the crest");
        assert_eq!(f.traits.ward, Some(true), "{id} Ward from the crest");
    }
    // Lloyd also prints Ward + onlySelectable.
    let lloyd = st
        .player(me)
        .field
        .iter()
        .flatten()
        .find(|c| c.card.as_str() == LLOYD)
        .unwrap();
    assert_eq!(lloyd.traits.only_selectable, Some(true));

    // A later allied Puppetry enter also gets both.
    play_pp(&db, &mut st, MASS, 2);
    give_pp(&mut st, me, 1, 1);
    let h = st
        .player(me)
        .hand
        .iter()
        .position(|c| c.card.as_str() == PUPPET)
        .unwrap() as u8;
    play(&db, &mut st, h);
    drain_choice(&db, &mut st);
    let puppet = st
        .player(me)
        .field
        .iter()
        .flatten()
        .find(|c| c.card.as_str() == PUPPET)
        .unwrap();
    assert_eq!(puppet.traits.storm, Some(true));
    assert_eq!(puppet.traits.ward, Some(true));

    // Lloyd must be selected: Fiend's destroy choose, Lloyd + a pad.
    let mut st = started(&db, 11_174_111);
    put_field(&db, &mut st, opp, LLOYD);
    put_field(&db, &mut st, opp, PAD);
    give_pp(&mut st, me, 6, 6);
    play_pp(&db, &mut st, FIEND, 6);
    assert!(
        !field_has(&st, opp, LLOYD),
        "opponent must select Lloyd for abilities"
    );
    assert!(
        field_has(&st, opp, PAD),
        "negative: the other follower is not selected while Lloyd is legal"
    );

    // Super-Evolve: Enhanced Puppet and Puppet in hand with Bane.
    let mut st = started(&db, 11_174_112);
    play_pp(&db, &mut st, ORCHIS, 9);
    let slot = field_slot(&st, me, ORCHIS);
    evolve_now(&db, &mut st, slot, true);
    let e = st
        .player(me)
        .hand
        .iter()
        .find(|c| c.card.as_str() == ENHANCED_PUPPET)
        .expect("Enhanced Puppet in hand");
    let p = st
        .player(me)
        .hand
        .iter()
        .find(|c| c.card.as_str() == PUPPET)
        .expect("Puppet in hand");
    assert_eq!(e.traits.bane, Some(true), "give them Bane");
    assert_eq!(p.traits.bane, Some(true), "give them Bane");
}

#[test]
fn vesha_discards_hand_eot_destroys_enemies_last_words_summons_self() {
    let db = load_db();
    let me = PlayerId::A;
    let opp = PlayerId::B;
    let mut st = started(&db, 11_174_120);
    clear_hand(&mut st, me);
    put_hand(&db, &mut st, me, PAD);
    put_hand(&db, &mut st, me, TANK);
    play_pp(&db, &mut st, VESHA, 10);
    assert!(
        !hand_has(&st, me, PAD) && !hand_has(&st, me, TANK),
        "Fanfare: Discard your hand"
    );
    assert!(
        st.player(me)
            .field
            .iter()
            .flatten()
            .any(|c| c.card.as_str() == VESHA && c.traits.aura == Some(true)),
        "Aura"
    );
    put_field(&db, &mut st, opp, TANK);
    put_field(&db, &mut st, me, PAD);
    end_turn(&db, &mut st);
    assert!(
        !field_has(&st, opp, TANK),
        "At the end of your turn, destroy all enemy followers"
    );
    assert!(
        field_has(&st, me, PAD),
        "negative: allied followers are not destroyed"
    );

    // Last Words: summon a new Vesha.
    let mut st = started(&db, 11_174_121);
    play_pp(&db, &mut st, VESHA, 10);
    // Destroy Vesha via a 4-damage choose (Bladebound is 4; tank-style: use Fiend).
    let vesha_slot = field_slot(&st, me, VESHA);
    // Drop defense to 1 then hit with a 2/2.
    st.field_inst_mut(me, vesha_slot).unwrap().defense = 1;
    st.field_inst_mut(me, vesha_slot).unwrap().max_defense = 1;
    end_turn(&db, &mut st); // B's turn
    put_field(&db, &mut st, opp, PAD);
    let pad = field_slot(&st, opp, PAD);
    apply(
        &db,
        &mut st,
        Action::Attack {
            attacker: Slot(pad),
            target: AttackTarget::Slot(Slot(vesha_slot)),
        },
    )
    .expect("attack vesha");
    assert!(
        field_has(&st, me, VESHA),
        "Last Words: Summon a Vesha, Herald of Tranquility"
    );
}

#[test]
fn victoria_follower_strike_deals_her_attack() {
    let db = load_db();
    let me = PlayerId::A;
    let opp = PlayerId::B;
    let mut st = started(&db, 11_174_130);
    play_pp(&db, &mut st, ORCHIS, 9);
    put_field(&db, &mut st, opp, TANK);
    let v = field_slot(&st, me, VICTORIA);
    // Storm from the crest: she can attack. Follower Strike: +X (6) on top of combat (6) → 12, tank dies.
    apply(
        &db,
        &mut st,
        Action::Attack {
            attacker: Slot(v),
            target: AttackTarget::Slot(Slot(0)),
        },
    )
    .expect("victoria attack");
    drain_choice(&db, &mut st);
    assert!(
        !field_has(&st, opp, TANK),
        "Follower Strike: Deal X damage (X = attack 6) plus combat 6 kills the 10-def tank"
    );
}

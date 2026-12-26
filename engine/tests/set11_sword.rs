//! Set 11 Swordcraft — Winterfest Wonders. Assert against printed text and
//! the set-11 readings in `rules/rulebook.md`, never against engine accidents.
#![allow(non_snake_case)]

use arena_engine::{apply, legal_actions, Action, AttackTarget, Phase, PlayerId, Slot};

mod common;
use common::*;

const THIEF: &str = "11121110";
const PUGILIST: &str = "11121120";
const APPRAISAL: &str = "11121310";
const SCOUT: &str = "11122110";
const LUCIUS: &str = "11122120";
const SNEAKY: &str = "11122310";
const TEENA: &str = "11123110";
const MONIKA: &str = "11123310";
const ALBERT: &str = "11124110";
const LECIA: &str = "11124120";
const LECIA_CREST: &str = "crest:11124120";
const BOOTS: &str = "90021330";
const NECKLACE: &str = "90021340";
const GOLD: &str = "90021350";
const BLADE: &str = "90021310";
const FROSTY: &str = "90001120";
const KNIGHT: &str = "90001130";
const WILD: &str = "90001140";
const NIGHTSHADOW: &str = "10221120";
const TANK: &str = "89500001";
const VANILLA: &str = "88001110";
const WARD: &str = "89500003";

const SET11_SWORD: &[&str] = &[
    THIEF, PUGILIST, APPRAISAL, SCOUT, LUCIUS, SNEAKY, TEENA, MONIKA, ALBERT, LECIA,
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

fn fill_hand(db: &arena_engine::CardDb, st: &mut arena_engine::State, who: PlayerId) {
    while st.player(who).hand.len() < 9 {
        put_hand(db, st, who, VANILLA);
    }
}

#[test]
fn set11_sword_require_supported() {
    let db = load_db();
    for id in SET11_SWORD {
        db.require_supported(cid(id))
            .unwrap_or_else(|e| panic!("{id}: {e}"));
    }
    db.require_supported(cid(NIGHTSHADOW))
        .unwrap_or_else(|e| panic!("{NIGHTSHADOW}: {e}"));
    db.crest(LECIA_CREST)
        .unwrap_or_else(|e| panic!("{LECIA_CREST}: {e}"));
}

#[test]
fn charitable_thief_gold_goes_to_opponent_full_hand_burns() {
    let db = load_db();
    let mut st = started(&db, 11_200);
    clear_hand(&mut st, PlayerId::A);
    clear_hand(&mut st, PlayerId::B);
    play_pp(&db, &mut st, THIEF, 2);
    assert!(hand_has(&st, PlayerId::A, BOOTS), "Add a Gilded Boots");
    assert!(
        hand_has(&st, PlayerId::A, NECKLACE),
        "Add a Gilded Necklace"
    );
    assert!(
        hand_has(&st, PlayerId::B, GOLD),
        "Add a Glittering Gold to your opponent's hand"
    );
    assert!(
        !hand_has(&st, PlayerId::A, GOLD),
        "negative: Gold is not added to your own hand"
    );

    let mut st = started(&db, 11_201);
    clear_hand(&mut st, PlayerId::A);
    clear_hand(&mut st, PlayerId::B);
    fill_hand(&db, &mut st, PlayerId::B);
    let shadows0 = st.player(PlayerId::B).shadows;
    play_pp(&db, &mut st, THIEF, 2);
    assert!(
        !hand_has(&st, PlayerId::B, GOLD),
        "full opponent hand burns Gold like any other added card"
    );
    assert!(
        st.player(PlayerId::B).shadows > shadows0,
        "burned Gold becomes a shadow"
    );
}

#[test]
fn construct_op_addToHand_player_opponent() {
    charitable_thief_gold_goes_to_opponent_full_hand_burns();
}

#[test]
fn jolly_pugilist_draw_you_then_opponent_then_restore_both() {
    let db = load_db();
    let mut st = started(&db, 11_210);
    st.player_mut(PlayerId::A).leader_defense = 10;
    st.player_mut(PlayerId::B).leader_defense = 10;
    clear_hand(&mut st, PlayerId::A);
    let a0 = st.player(PlayerId::A).hand.len();
    let b0 = st.player(PlayerId::B).hand.len();
    let a_deck0 = st.player(PlayerId::A).deck.len();
    let b_deck0 = st.player(PlayerId::B).deck.len();
    play_pp(&db, &mut st, PUGILIST, 5);
    assert_eq!(
        st.player(PlayerId::A).deck.len(),
        a_deck0 - 1,
        "Draw a card (you first)"
    );
    assert_eq!(
        st.player(PlayerId::B).deck.len(),
        b_deck0 - 1,
        "Your opponent draws a card"
    );
    assert_eq!(st.player(PlayerId::A).hand.len(), a0 + 1);
    assert_eq!(st.player(PlayerId::B).hand.len(), b0 + 1);
    assert_eq!(
        leader_def(&st, PlayerId::A),
        12,
        "Restore 2 to both leaders"
    );
    assert_eq!(
        leader_def(&st, PlayerId::B),
        12,
        "Restore 2 to both leaders"
    );

    let mut st = started(&db, 11_211);
    st.player_mut(PlayerId::A).leader_defense = 20;
    st.player_mut(PlayerId::B).leader_defense = 20;
    play_pp(&db, &mut st, PUGILIST, 5);
    assert_eq!(
        leader_def(&st, PlayerId::A),
        20,
        "negative: restore does not exceed max defense"
    );
}

#[test]
fn weapon_appraisal_enhance_2_adds_blade() {
    let db = load_db();
    let mut st = started(&db, 11_220);
    st.player_mut(PlayerId::A).deck.clear();
    put_deck(&db, &mut st, PlayerId::A, VANILLA);
    clear_hand(&mut st, PlayerId::A);
    play_pp(&db, &mut st, APPRAISAL, 2);
    assert!(hand_has(&st, PlayerId::A, VANILLA), "Draw a card");
    assert!(
        hand_has(&st, PlayerId::A, BLADE),
        "Enhance (2): Add a Gilded Blade"
    );

    let mut st = started(&db, 11_221);
    st.player_mut(PlayerId::A).deck.clear();
    put_deck(&db, &mut st, PlayerId::A, VANILLA);
    clear_hand(&mut st, PlayerId::A);
    play_pp(&db, &mut st, APPRAISAL, 1);
    assert!(hand_has(&st, PlayerId::A, VANILLA), "base still draws");
    assert!(
        !hand_has(&st, PlayerId::A, BLADE),
        "negative: without Enhance (2) PP, no Blade"
    );
}

#[test]
fn floating_scout_enhance_3_summons_two_instead() {
    let db = load_db();
    let mut st = started(&db, 11_230);
    play_pp(&db, &mut st, SCOUT, 3);
    assert_eq!(
        count_id(&st, PlayerId::A, FROSTY),
        2,
        "Enhance (3): Summon 2 instead"
    );

    let mut st = started(&db, 11_231);
    play_pp(&db, &mut st, SCOUT, 2);
    assert_eq!(
        count_id(&st, PlayerId::A, FROSTY),
        1,
        "negative: base Fanfare summons one, not two"
    );
}

#[test]
fn lucius_enhance_7_two_knights_both_evolved_and_enter_draws() {
    let db = load_db();
    let mut st = started(&db, 11_240);
    st.player_mut(PlayerId::A).deck.clear();
    for _ in 0..4 {
        put_deck(&db, &mut st, PlayerId::A, VANILLA);
    }
    clear_hand(&mut st, PlayerId::A);
    play_pp(&db, &mut st, LUCIUS, 7);
    assert_eq!(
        count_id(&st, PlayerId::A, KNIGHT),
        2,
        "Enhance (7): Summon 2 instead"
    );
    let evolved = st
        .player(PlayerId::A)
        .field
        .iter()
        .flatten()
        .filter(|c| c.card.as_str() == KNIGHT && c.evolved)
        .count();
    assert_eq!(evolved, 2, "both summoned Knights are evolved");
    assert_eq!(
        st.player(PlayerId::A)
            .hand
            .iter()
            .filter(|c| c.card.as_str() == VANILLA)
            .count(),
        2,
        "whenever an allied Snowman enters, draw — both Knights count"
    );

    let mut st = started(&db, 11_241);
    st.player_mut(PlayerId::A).deck.clear();
    put_deck(&db, &mut st, PlayerId::A, VANILLA);
    clear_hand(&mut st, PlayerId::A);
    play_pp(&db, &mut st, LUCIUS, 5);
    assert_eq!(count_id(&st, PlayerId::A, KNIGHT), 1, "base summons one");
    assert_eq!(
        count_id(&st, PlayerId::A, KNIGHT),
        1,
        "negative: without Enhance (7), not two Knights"
    );
}

#[test]
fn sneaky_destroys_and_summons_nightshadow() {
    let db = load_db();
    let mut st = started(&db, 11_250);
    put_field(&db, &mut st, PlayerId::B, TANK);
    play_pp(&db, &mut st, SNEAKY, 7);
    assert!(
        !field_has(&st, PlayerId::B, TANK),
        "Select an enemy follower and destroy it"
    );
    assert!(
        field_has(&st, PlayerId::A, NIGHTSHADOW),
        "Summon a Nightshadow Ninja Master"
    );
    let n = st
        .player(PlayerId::A)
        .field
        .iter()
        .flatten()
        .find(|c| c.card.as_str() == NIGHTSHADOW)
        .expect("Nightshadow");
    assert_eq!(n.traits.ambush, Some(true), "Nightshadow prints Ambush");

    let mut st = started(&db, 11_251);
    put_field(&db, &mut st, PlayerId::B, TANK);
    play_pp(&db, &mut st, SNEAKY, 7);
    assert_eq!(
        count_id(&st, PlayerId::B, NIGHTSHADOW),
        0,
        "negative: Nightshadow is allied, not enemy"
    );
    assert_eq!(
        count_id(&st, PlayerId::A, NIGHTSHADOW),
        1,
        "Nightshadow enters on the caster's field"
    );
}

#[test]
fn teena_at_6_recover_3_knight_and_wild() {
    let db = load_db();
    let mut st = started(&db, 11_260);
    clear_hand(&mut st, PlayerId::A);
    give_pp(&mut st, PlayerId::A, 6, 10);
    let h = put_hand(&db, &mut st, PlayerId::A, TEENA);
    play(&db, &mut st, h);
    drain_choice(&db, &mut st);
    assert_eq!(
        st.player(PlayerId::A).pp,
        3,
        "Enhance (6): Recover 3 play points instead (not 1+3)"
    );
    assert!(
        hand_has(&st, PlayerId::A, KNIGHT),
        "Snow Knight still added"
    );
    assert!(
        hand_has(&st, PlayerId::A, WILD),
        "Enhance (6): Add a Wild Snowman"
    );

    let mut st = started(&db, 11_261);
    clear_hand(&mut st, PlayerId::A);
    give_pp(&mut st, PlayerId::A, 4, 10);
    let h = put_hand(&db, &mut st, PlayerId::A, TEENA);
    play(&db, &mut st, h);
    drain_choice(&db, &mut st);
    assert_eq!(st.player(PlayerId::A).pp, 1, "Enhance (4): Recover 1");
    assert!(hand_has(&st, PlayerId::A, KNIGHT));
    assert!(
        !hand_has(&st, PlayerId::A, WILD),
        "negative: Enhance (4) does not add a Wild Snowman"
    );
}

#[test]
fn monika_at_5_two_evolved_frosties_then_plus_one() {
    let db = load_db();
    let mut st = started(&db, 11_270);
    play_pp(&db, &mut st, MONIKA, 5);
    assert_eq!(
        count_id(&st, PlayerId::A, FROSTY),
        2,
        "Enhance (5): Summon 2 instead"
    );
    let frosties: Vec<_> = st
        .player(PlayerId::A)
        .field
        .iter()
        .flatten()
        .filter(|c| c.card.as_str() == FROSTY)
        .collect();
    assert!(
        frosties.iter().all(|c| c.evolved),
        "both evolved (Enhance 3 still applies)"
    );
    assert!(
        frosties.iter().all(|c| c.attack == 4 && c.defense == 4),
        "then +1/+1 for all allied Snowmen (evolved 3/3 + 1/1)"
    );

    let mut st = started(&db, 11_271);
    play_pp(&db, &mut st, MONIKA, 1);
    let f = st
        .player(PlayerId::A)
        .field
        .iter()
        .flatten()
        .find(|c| c.card.as_str() == FROSTY)
        .expect("base Frosty");
    assert_eq!(count_id(&st, PlayerId::A, FROSTY), 1);
    assert!(
        !f.evolved,
        "negative: without Enhance (3)/(5), the Frosty is not evolved"
    );
}

#[test]
fn albert_storm_ignores_ward_always_enhance_9_strike_x_is_attack() {
    let db = load_db();
    let mut st = started(&db, 11_280);
    put_field(&db, &mut st, PlayerId::B, WARD);
    play_pp(&db, &mut st, ALBERT, 5);
    let slot = slot_of(&st, PlayerId::A, ALBERT);
    let a = st.field_inst(PlayerId::A, slot).expect("Albert");
    assert_eq!(a.traits.storm, Some(true), "Storm always");
    assert!(a.ignores_ward(), "Ignores Ward always");
    assert_eq!(
        count_id(&st, PlayerId::A, WILD) + count_id(&st, PlayerId::A, KNIGHT),
        0,
        "negative: without Enhance (9), no summons"
    );
    let legal = legal_actions(&db, &st);
    assert!(
        legal.iter().any(|act| matches!(
            act,
            Action::Attack {
                attacker,
                target: AttackTarget::Leader,
            } if attacker.0 == slot
        )),
        "Ignores Ward: can attack the leader through an enemy Ward"
    );

    let mut st = started(&db, 11_281);
    put_field(&db, &mut st, PlayerId::B, TANK);
    put_field(&db, &mut st, PlayerId::B, VANILLA);
    play_pp(&db, &mut st, ALBERT, 9);
    assert_eq!(count_id(&st, PlayerId::A, WILD), 1, "Enhance (9): Wild");
    assert_eq!(count_id(&st, PlayerId::A, KNIGHT), 1, "Enhance (9): Knight");
    let slot = slot_of(&st, PlayerId::A, ALBERT);
    let atk = st.field_inst(PlayerId::A, slot).unwrap().attack;
    let tank0 = field_def(&st, PlayerId::B, TANK).unwrap();
    if let Some(f) = st.field_inst_mut(PlayerId::A, slot) {
        f.flags.summoning_sick = false;
        f.flags.attacks_left = 1;
    }
    apply(
        &db,
        &mut st,
        Action::Attack {
            attacker: Slot(slot),
            target: AttackTarget::Leader,
        },
    )
    .expect("Albert attacks leader");
    assert_eq!(
        field_def(&st, PlayerId::B, TANK),
        Some(tank0 - atk),
        "Strike: Deal X to all enemy followers; X is this follower's attack"
    );
    assert!(
        !field_has(&st, PlayerId::B, VANILLA),
        "Strike hits every enemy follower (vanilla 2/2 dies to Albert's attack)"
    );
}

#[test]
fn lecia_crest_x_is_count_at_eot_delay_on_allied_snowman_enter() {
    let db = load_db();
    let mut st = started(&db, 11_290);
    put_field(&db, &mut st, PlayerId::B, TANK);
    let tank0 = field_def(&st, PlayerId::B, TANK).unwrap();
    play_pp(&db, &mut st, LECIA, 4);
    assert!(
        has_crest(&st, PlayerId::A, LECIA_CREST),
        "Enhance (4): Gain Crest"
    );
    assert_eq!(crest_cd(&st, PlayerId::A, LECIA_CREST), Some(2));
    let slot = slot_of(&st, PlayerId::A, LECIA);
    evolve_slot(&db, &mut st, slot, false);
    assert_eq!(
        count_id(&st, PlayerId::A, FROSTY),
        1,
        "Evolve: Summon a Frosty Snowman"
    );
    assert_eq!(
        crest_cd(&st, PlayerId::A, LECIA_CREST),
        Some(3),
        "allied Snowman enter delays this crest by 1"
    );
    end_turn(&db, &mut st);
    assert_eq!(
        field_def(&st, PlayerId::B, TANK),
        Some(tank0 - 3),
        "EOT: X is this crest's count at that moment (3)"
    );

    let mut st = started(&db, 11_291);
    put_field(&db, &mut st, PlayerId::B, TANK);
    let tank0 = field_def(&st, PlayerId::B, TANK).unwrap();
    play_pp(&db, &mut st, LECIA, 4);
    put_field(&db, &mut st, PlayerId::B, FROSTY);
    end_turn(&db, &mut st);
    assert_eq!(
        field_def(&st, PlayerId::B, TANK),
        Some(tank0 - 2),
        "negative: an enemy Snowman enter does not delay this crest"
    );
}

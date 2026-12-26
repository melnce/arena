//! Set 11 tokens plus the unauthored cards they need: Snowmen, Elana's Prayer,
//! Onion Patch, Mimi/Coco, Lloyd/Victoria, Nightshadow Ninja Master.
//! Assert against card text and official Q&As — never against incidental engine state.

use arena_engine::card::{Tribe, VarKey};
use arena_engine::{
    apply, legal_actions, Action, AttackTarget, ChoiceNode, Phase, PlayerId, Slot, TargetOpt,
};

mod common;
use common::*;

const FROSTY: &str = "90001120";
const SNOW_KNIGHT: &str = "90001130";
const WILD: &str = "90001140";
const PRAYER: &str = "90064220";
const ONION: &str = "90032110";
const MIMI: &str = "90054110";
const COCO: &str = "90054120";
const LLOYD: &str = "90074120";
const VICTORIA: &str = "90074130";
const NIGHTSHADOW: &str = "10221120";
const VANILLA: &str = "88001110";
const TANK: &str = "89500001";
const STORM: &str = "88001120";
const RESTORE: &str = "88001640";
const BLAST: &str = "10131320"; // Stormy Blast: X starts at 2, On Spellboost +1
const CHOOSE_ENEMY: &str = "88001300";
const CHOOSE_ANY: &str = "89911003";
const CHOOSE_SUPER: &str = "89911004";
const CHOOSE_TWO: &str = "89911005";
const RANDOM_DESTROY: &str = "89911006";
const CHOOSE_ALLY: &str = "89911007";
const HAND_CHOOSE: &str = "89900110";

fn play_pp(db: &arena_engine::CardDb, st: &mut arena_engine::State, id: &str, pp: i32) {
    give_pp(st, st.active, pp, pp.max(10));
    let h = put_hand(db, st, st.active, id);
    play(db, st, h);
    drain_choice(db, st);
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

fn choice_ids(st: &arena_engine::State) -> Vec<String> {
    let Phase::Choice {
        node: ChoiceNode::Targets { options, .. },
        ..
    } = &st.phase
    else {
        panic!("expected choose targets, got {:?}", st.phase);
    };
    options
        .iter()
        .filter_map(|o| match o {
            TargetOpt::Slot { player, slot } => {
                st.field_inst(*player, *slot).map(|c| c.card.as_str())
            }
            _ => None,
        })
        .collect()
}

fn tribes_has(st: &arena_engine::State, who: PlayerId, id: &str, tribe: Tribe) -> bool {
    st.player(who)
        .field
        .iter()
        .flatten()
        .any(|c| c.card.as_str() == id && c.statics.tribes.contains(&tribe))
}

fn hand_x(st: &arena_engine::State, who: PlayerId, id: &str) -> i32 {
    st.player(who)
        .hand
        .iter()
        .find(|c| c.card.as_str() == id)
        .and_then(|c| c.vars.get(&VarKey::X).copied())
        .unwrap_or(0)
}

#[test]
fn frosty_snowman_is_1_1_snowman_with_no_keywords() {
    let db = load_db();
    let mut st = started(&db, 11_001);
    let slot = put_field(&db, &mut st, PlayerId::A, FROSTY);
    let c = st.field_inst(PlayerId::A, slot).unwrap();
    assert_eq!(c.attack, 1);
    assert_eq!(c.defense, 1);
    assert_eq!(c.cost, 1);
    assert!(tribes_has(&st, PlayerId::A, FROSTY, Tribe::Snowman));
    assert_ne!(c.traits.ward, Some(true), "negative: Frosty is not Ward");
    assert_ne!(c.traits.storm, Some(true), "negative: Frosty is not Storm");
}

#[test]
fn snow_knight_ward_gates_attacks_wild_snowman_does_not() {
    let db = load_db();
    let mut st = started(&db, 11_002);
    let knight = put_field(&db, &mut st, PlayerId::B, SNOW_KNIGHT);
    let vanilla = put_field(&db, &mut st, PlayerId::B, VANILLA);
    let storm = put_field(&db, &mut st, PlayerId::A, STORM);
    let legal = legal_actions(&db, &st);
    assert!(
        legal.iter().any(|a| matches!(
            a,
            Action::Attack { attacker: Slot(s), target: AttackTarget::Slot(Slot(t)) }
            if *s == storm && *t == knight
        )),
        "Ward Snow Knight is a legal attack"
    );
    assert!(
        !legal.iter().any(|a| matches!(
            a,
            Action::Attack { attacker: Slot(s), target: AttackTarget::Slot(Slot(t)) }
            if *s == storm && *t == vanilla
        )),
        "negative: cannot attack past Ward"
    );
    assert!(tribes_has(&st, PlayerId::B, SNOW_KNIGHT, Tribe::Snowman));
}

#[test]
fn wild_snowman_storm_can_attack_leader_the_turn_it_is_played() {
    let db = load_db();
    let mut st = started(&db, 11_003);
    play_pp(&db, &mut st, WILD, 2);
    let slot = st
        .player(PlayerId::A)
        .field
        .iter()
        .enumerate()
        .find_map(|(i, s)| {
            s.as_ref()
                .filter(|c| c.card.as_str() == WILD)
                .map(|_| i as u8)
        })
        .expect("wild");
    let legal = legal_actions(&db, &st);
    assert!(
        legal.iter().any(|a| matches!(
            a,
            Action::Attack { attacker: Slot(s), target: AttackTarget::Leader }
            if *s == slot
        )),
        "Storm attacks the leader the turn it is played"
    );
    // Negative: Frosty (no Storm) played this turn cannot.
    play_pp(&db, &mut st, FROSTY, 1);
    let frosty = st
        .player(PlayerId::A)
        .field
        .iter()
        .enumerate()
        .find_map(|(i, s)| {
            s.as_ref()
                .filter(|c| c.card.as_str() == FROSTY)
                .map(|_| i as u8)
        })
        .expect("frosty");
    let legal = legal_actions(&db, &st);
    assert!(
        !legal.iter().any(|a| matches!(
            a,
            Action::Attack { attacker: Slot(s), .. } if *s == frosty
        )),
        "negative: Frosty has summoning sickness"
    );
}

#[test]
fn elanas_prayer_buffs_on_your_turn_restore_not_opponents() {
    let db = load_db();
    let mut st = started(&db, 11_004);
    put_field(&db, &mut st, PlayerId::A, PRAYER);
    put_field(&db, &mut st, PlayerId::A, VANILLA);
    st.player_mut(PlayerId::A).leader_defense = 10;
    play_pp(&db, &mut st, RESTORE, 1);
    assert_eq!(
        field_atk(&st, PlayerId::A, VANILLA),
        Some(3),
        "+1/+1 on restore"
    );
    assert_eq!(field_def(&st, PlayerId::A, VANILLA), Some(3));

    // Negative: restore on the opponent's turn does not buff.
    let mut st = started(&db, 11_005);
    put_field(&db, &mut st, PlayerId::A, PRAYER);
    put_field(&db, &mut st, PlayerId::A, VANILLA);
    end_turn(&db, &mut st);
    st.player_mut(PlayerId::B).leader_defense = 10;
    play_pp(&db, &mut st, RESTORE, 1);
    assert_eq!(
        field_atk(&st, PlayerId::A, VANILLA),
        Some(2),
        "negative: opponent's turn restore does not buff"
    );
}

#[test]
fn onion_patch_strike_spellboosts_hand() {
    let db = load_db();
    let mut st = started(&db, 11_006);
    let onion = put_field(&db, &mut st, PlayerId::A, ONION);
    put_hand(&db, &mut st, PlayerId::A, BLAST);
    assert_eq!(hand_x(&st, PlayerId::A, BLAST), 2);
    attack_leader(&db, &mut st, onion);
    assert_eq!(
        hand_x(&st, PlayerId::A, BLAST),
        3,
        "Strike: Spellboost your hand"
    );

    // Negative: sitting on the field does not spellboost.
    let mut st = started(&db, 11_007);
    put_field(&db, &mut st, PlayerId::A, ONION);
    put_hand(&db, &mut st, PlayerId::A, BLAST);
    assert_eq!(
        hand_x(&st, PlayerId::A, BLAST),
        2,
        "negative: no Strike, no spellboost"
    );
}

#[test]
fn mimi_last_words_deals_2_to_enemy_leader() {
    let db = load_db();
    let mut st = started(&db, 11_008);
    let mimi = put_field(&db, &mut st, PlayerId::B, MIMI);
    let tank = put_field(&db, &mut st, PlayerId::A, TANK);
    let def0 = leader_def(&st, PlayerId::A);
    attack_follower(&db, &mut st, tank, mimi);
    assert_eq!(
        leader_def(&st, PlayerId::A),
        def0 - 2,
        "Last Words: Deal 2 damage to the enemy leader"
    );
    assert!(!field_has(&st, PlayerId::B, MIMI));

    // Negative: Mimi still on the field deals nothing.
    let mut st = started(&db, 11_009);
    put_field(&db, &mut st, PlayerId::B, MIMI);
    let def0 = leader_def(&st, PlayerId::A);
    assert_eq!(
        leader_def(&st, PlayerId::A),
        def0,
        "negative: living Mimi is silent"
    );
}

#[test]
fn mimi_super_evolve_knockback_wins_before_last_words() {
    // Official Q&A: super-evolved attacker, both leaders at 1, you win.
    let db = load_db();
    let mut st = started(&db, 11_010);
    let mimi = put_field(&db, &mut st, PlayerId::B, MIMI);
    let tank = put_field(&db, &mut st, PlayerId::A, TANK);
    evolve_slot(&db, &mut st, tank, true);
    st.player_mut(PlayerId::A).leader_defense = 1;
    st.player_mut(PlayerId::B).leader_defense = 1;
    attack_follower(&db, &mut st, tank, mimi);
    assert_eq!(st.winner, Some(PlayerId::A), "Q&A: you will win");
}

#[test]
fn coco_last_words_restores_2_to_her_leader() {
    let db = load_db();
    let mut st = started(&db, 11_011);
    let coco = put_field(&db, &mut st, PlayerId::B, COCO);
    let tank = put_field(&db, &mut st, PlayerId::A, TANK);
    st.player_mut(PlayerId::B).leader_defense = 10;
    attack_follower(&db, &mut st, tank, coco);
    assert_eq!(leader_def(&st, PlayerId::B), 12);
    assert!(!field_has(&st, PlayerId::B, COCO));

    // Negative: living Coco restores nothing.
    let mut st = started(&db, 11_012);
    put_field(&db, &mut st, PlayerId::B, COCO);
    st.player_mut(PlayerId::B).leader_defense = 10;
    assert_eq!(
        leader_def(&st, PlayerId::B),
        10,
        "negative: living Coco is silent"
    );
}

#[test]
fn coco_super_evolve_knockback_wins_before_last_words_heal() {
    // Official Q&A: super-evolved attacker, enemy at 1, you win (heal does not save them).
    let db = load_db();
    let mut st = started(&db, 11_013);
    let coco = put_field(&db, &mut st, PlayerId::B, COCO);
    let tank = put_field(&db, &mut st, PlayerId::A, TANK);
    evolve_slot(&db, &mut st, tank, true);
    st.player_mut(PlayerId::B).leader_defense = 1;
    attack_follower(&db, &mut st, tank, coco);
    assert_eq!(st.winner, Some(PlayerId::A), "Q&A: you will win");
}

#[test]
fn victoria_follower_strike_deals_this_attack_then_combat() {
    let db = load_db();
    let mut st = started(&db, 11_014);
    let v = put_field(&db, &mut st, PlayerId::A, VICTORIA);
    let tank = put_field(&db, &mut st, PlayerId::B, TANK);
    attack_follower(&db, &mut st, v, tank);
    // 6 FS + 6 combat into 10 def: dead. Combat alone would leave 4.
    assert!(
        !field_has(&st, PlayerId::B, TANK),
        "Follower Strike X (=6) plus combat kills 10 def"
    );

    // Negative: attacking the leader is not Follower Strike.
    let mut st = started(&db, 11_015);
    let v = put_field(&db, &mut st, PlayerId::A, VICTORIA);
    let def0 = leader_def(&st, PlayerId::B);
    attack_leader(&db, &mut st, v);
    assert_eq!(
        leader_def(&st, PlayerId::B),
        def0 - 6,
        "negative: leader attack deals combat only"
    );
}

#[test]
fn nightshadow_ambush_blocks_enemy_choose_not_random() {
    let db = load_db();
    let mut st = started(&db, 11_016);
    put_field(&db, &mut st, PlayerId::B, NIGHTSHADOW);
    put_field(&db, &mut st, PlayerId::B, VANILLA);
    give_pp(&mut st, PlayerId::A, 2, 2);
    let h = put_hand(&db, &mut st, PlayerId::A, CHOOSE_ENEMY);
    play(&db, &mut st, h);
    let ids = choice_ids(&st);
    assert_eq!(
        ids,
        vec![VANILLA.to_string()],
        "Ambush is not a legal choose"
    );
    choose(&db, &mut st, 0);
    assert!(
        field_has(&st, PlayerId::B, NIGHTSHADOW),
        "negative: choose missed Ambush"
    );
    assert!(!field_has(&st, PlayerId::B, VANILLA));

    let mut st = started(&db, 11_017);
    put_field(&db, &mut st, PlayerId::B, NIGHTSHADOW);
    play_pp(&db, &mut st, RANDOM_DESTROY, 0);
    assert!(
        !field_has(&st, PlayerId::B, NIGHTSHADOW),
        "random still hits Ambush"
    );
}

#[test]
fn lloyd_dark_side_cannot_select_allied_follower() {
    // Official Q&A Dark Side 10201310: allied follower is not selectable
    // while an enemy Lloyd is a legal choice.
    let db = load_db();
    let mut st = started(&db, 11_018);
    put_field(&db, &mut st, PlayerId::B, LLOYD);
    put_field(&db, &mut st, PlayerId::A, VANILLA);
    give_pp(&mut st, PlayerId::A, 0, 0);
    let h = put_hand(&db, &mut st, PlayerId::A, CHOOSE_ANY);
    play(&db, &mut st, h);
    let ids = choice_ids(&st);
    assert_eq!(
        ids,
        vec![LLOYD.to_string()],
        "Q&A: cannot select the allied follower"
    );
}

#[test]
fn lloyd_cleric_unevolved_does_not_block_super_evolved() {
    // Official Q&A Cleric of Crushing 10261110.
    let db = load_db();
    let mut st = started(&db, 11_019);
    let orchis = put_field(&db, &mut st, PlayerId::B, VANILLA);
    st.field_inst_mut(PlayerId::B, orchis)
        .unwrap()
        .super_evolved = true;
    put_field(&db, &mut st, PlayerId::B, LLOYD);
    give_pp(&mut st, PlayerId::A, 0, 0);
    let h = put_hand(&db, &mut st, PlayerId::A, CHOOSE_SUPER);
    play(&db, &mut st, h);
    let ids = choice_ids(&st);
    assert_eq!(
        ids,
        vec![VANILLA.to_string()],
        "Q&A: unevolved Lloyd is not a legal super-evolved choice"
    );
    choose(&db, &mut st, 0);
    assert!(!field_has(&st, PlayerId::B, VANILLA));
    assert!(
        field_has(&st, PlayerId::B, LLOYD),
        "negative: unevolved Lloyd stays"
    );

    let mut st = started(&db, 11_020);
    let orchis = put_field(&db, &mut st, PlayerId::B, VANILLA);
    st.field_inst_mut(PlayerId::B, orchis)
        .unwrap()
        .super_evolved = true;
    let lloyd = put_field(&db, &mut st, PlayerId::B, LLOYD);
    st.field_inst_mut(PlayerId::B, lloyd).unwrap().super_evolved = true;
    give_pp(&mut st, PlayerId::A, 0, 0);
    let h = put_hand(&db, &mut st, PlayerId::A, CHOOSE_SUPER);
    play(&db, &mut st, h);
    let ids = choice_ids(&st);
    assert_eq!(
        ids,
        vec![LLOYD.to_string()],
        "Q&A: super-evolved Lloyd must be selected"
    );
}

#[test]
fn lloyd_sylvia_selects_lloyd_first_then_the_other() {
    // Official Q&A Lloyd 90074120 / Sylvia: Lloyd first, then Orchis.
    let db = load_db();
    let mut st = started(&db, 11_021);
    put_field(&db, &mut st, PlayerId::B, VANILLA);
    put_field(&db, &mut st, PlayerId::B, LLOYD);
    give_pp(&mut st, PlayerId::A, 0, 0);
    let h = put_hand(&db, &mut st, PlayerId::A, CHOOSE_TWO);
    play(&db, &mut st, h);
    assert_eq!(
        choice_ids(&st),
        vec![LLOYD.to_string()],
        "select Lloyd first"
    );
    choose(&db, &mut st, 0);
    assert_eq!(
        choice_ids(&st),
        vec![VANILLA.to_string()],
        "then the other follower"
    );
    choose(&db, &mut st, 0);
    assert!(!field_has(&st, PlayerId::B, LLOYD));
    assert!(!field_has(&st, PlayerId::B, VANILLA));
}

#[test]
fn lloyd_does_not_constrain_allied_hand_or_random() {
    let db = load_db();
    // Allied-only choose: enemy Lloyd is not a candidate.
    let mut st = started(&db, 11_022);
    put_field(&db, &mut st, PlayerId::B, LLOYD);
    put_field(&db, &mut st, PlayerId::A, VANILLA);
    put_field(&db, &mut st, PlayerId::A, STORM);
    give_pp(&mut st, PlayerId::A, 0, 0);
    let h = put_hand(&db, &mut st, PlayerId::A, CHOOSE_ALLY);
    play(&db, &mut st, h);
    let ids = choice_ids(&st);
    assert!(ids.contains(&VANILLA.to_string()));
    assert!(ids.contains(&STORM.to_string()));
    assert!(
        !ids.contains(&LLOYD.to_string()),
        "negative: allied-only ignores enemy Lloyd"
    );
    choose(&db, &mut st, 0);

    // Random can hit the non-Lloyd.
    let mut st = started(&db, 11_023);
    put_field(&db, &mut st, PlayerId::B, LLOYD);
    put_field(&db, &mut st, PlayerId::B, VANILLA);
    play_pp(&db, &mut st, RANDOM_DESTROY, 0);
    let lloyd_left = field_has(&st, PlayerId::B, LLOYD);
    let vanilla_left = field_has(&st, PlayerId::B, VANILLA);
    assert!(
        lloyd_left != vanilla_left,
        "random destroys exactly one of the two"
    );

    // Hand selection is untouched.
    let mut st = started(&db, 11_024);
    put_field(&db, &mut st, PlayerId::B, LLOYD);
    put_hand(&db, &mut st, PlayerId::A, VANILLA);
    put_hand(&db, &mut st, PlayerId::A, STORM);
    give_pp(&mut st, PlayerId::A, 0, 0);
    let h = put_hand(&db, &mut st, PlayerId::A, HAND_CHOOSE);
    play(&db, &mut st, h);
    let Phase::Choice {
        node: ChoiceNode::Targets { options, .. },
        ..
    } = &st.phase
    else {
        panic!("expected hand choose, got {:?}", st.phase);
    };
    assert!(
        options.len() >= 2,
        "negative: enemy Lloyd does not shrink a hand selection ({options:?})"
    );
}

#[test]
fn lloyd_ambush_means_he_is_not_a_legal_choice() {
    let db = load_db();
    let mut st = started(&db, 11_025);
    let lloyd = put_field(&db, &mut st, PlayerId::B, LLOYD);
    if let Some(c) = st.field_inst_mut(PlayerId::B, lloyd) {
        c.traits.ambush = Some(true);
        c.flags.ambush_active = true;
    }
    put_field(&db, &mut st, PlayerId::B, VANILLA);
    give_pp(&mut st, PlayerId::A, 2, 2);
    let h = put_hand(&db, &mut st, PlayerId::A, CHOOSE_ENEMY);
    play(&db, &mut st, h);
    assert_eq!(
        choice_ids(&st),
        vec![VANILLA.to_string()],
        "Ambush Lloyd is not a legal choice, so he does not constrain others"
    );
}

//! Set 11 Abysscraft: printed behaviour and the Winterfest readings.
//! Assert against card text, never against whatever the engine happens to do.

use arena_engine::{apply, legal_actions, Action, AttackTarget, PlayerId, Slot};

mod common;
use common::*;

const SCAMPS: &str = "11151110";
const FIEND: &str = "11151120";
const BLADEBOUND: &str = "11151310";
const SPIDERESS: &str = "11152110";
const ALMINA: &str = "11152120";
const RESURRECTION: &str = "11152310";
const NHILM: &str = "11153110";
const SNOW_DAY: &str = "11153310";
const VANIA: &str = "11154110";
const CERBERUS: &str = "11154120";
const BAT: &str = "90051120";
const COCO: &str = "90054120";
const MIMI: &str = "90054110";
const SNOW_KNIGHT: &str = "90001130";
const WILD_SNOWMAN: &str = "90001140";
const REINDEER: &str = "11161120";
const NIGHT_FIEND: &str = "10051120";
const PAD: &str = "88001110";
const TANK: &str = "89500001"; // 2/10

const SET11_ABYSS: &[&str] = &[
    SCAMPS,
    FIEND,
    BLADEBOUND,
    SPIDERESS,
    RESURRECTION,
    NHILM,
    SNOW_DAY,
    VANIA,
    CERBERUS,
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

fn attack(db: &arena_engine::CardDb, st: &mut arena_engine::State, slot: u8, target: AttackTarget) {
    apply(
        db,
        st,
        Action::Attack {
            attacker: Slot(slot),
            target,
        },
    )
    .expect("attack");
    drain_choice(db, st);
}

fn attack_count(db: &arena_engine::CardDb, st: &arena_engine::State, slot: u8) -> usize {
    legal_actions(db, st)
        .into_iter()
        .filter(|a| matches!(a, Action::Attack { attacker, .. } if attacker.0 == slot))
        .count()
}

#[test]
fn set11_abyss_require_supported() {
    let db = load_db();
    for id in SET11_ABYSS {
        db.require_supported(cid(id))
            .unwrap_or_else(|e| panic!("{id}: {e}"));
    }
}

#[test]
fn scamps_self_damage_is_real_and_last_words_hits_enemy() {
    let db = load_db();
    let me = PlayerId::A;
    let opp = PlayerId::B;
    let mut st = started(&db, 11_151_110);
    let mine0 = leader_def(&st, me);
    let theirs0 = leader_def(&st, opp);
    play_pp(&db, &mut st, SCAMPS, 7);
    assert_eq!(
        leader_def(&st, me),
        mine0 - 1,
        "Fanfare: Deal 1 damage to your leader"
    );
    assert_eq!(
        leader_def(&st, opp),
        theirs0,
        "negative: Fanfare does not hit the enemy leader"
    );
    // Last Words: 5 to the enemy. Destroy Scamps.
    put_field(&db, &mut st, opp, TANK);
    let sc = field_slot(&st, me, SCAMPS);
    apply(
        &db,
        &mut st,
        Action::Attack {
            attacker: Slot(sc),
            target: AttackTarget::Slot(Slot(0)),
        },
    )
    .ok();
    // Scamps is 7/2 Rush; tank is 2/10 — Scamps dies, LW fires.
    assert_eq!(
        leader_def(&st, opp),
        theirs0 - 5,
        "Last Words: Deal 5 damage to the enemy leader"
    );
}

#[test]
fn fiend_destroys_one_enemy_not_allied() {
    let db = load_db();
    let me = PlayerId::A;
    let opp = PlayerId::B;
    let mut st = started(&db, 11_151_120);
    put_field(&db, &mut st, opp, TANK);
    put_field(&db, &mut st, me, PAD);
    play_pp(&db, &mut st, FIEND, 6);
    assert!(
        !field_has(&st, opp, TANK),
        "Fanfare: Select an enemy follower and destroy it"
    );
    assert!(
        field_has(&st, me, PAD),
        "negative: allied follower is not destroyed"
    );
}

#[test]
fn bladebound_hits_enemy_and_own_leader() {
    let db = load_db();
    let me = PlayerId::A;
    let opp = PlayerId::B;
    let mut st = started(&db, 11_151_310);
    put_field(&db, &mut st, opp, TANK);
    let mine0 = leader_def(&st, me);
    let theirs0 = leader_def(&st, opp);
    play_pp(&db, &mut st, BLADEBOUND, 1);
    assert_eq!(
        st.player(opp)
            .field
            .iter()
            .flatten()
            .next()
            .unwrap()
            .defense,
        6,
        "deal it 4 damage (10−4)"
    );
    assert_eq!(
        leader_def(&st, me),
        mine0 - 1,
        "Deal 1 damage to your leader"
    );
    assert_eq!(
        leader_def(&st, opp),
        theirs0,
        "negative: the enemy leader is not hit"
    );
}

#[test]
fn spideress_lock_lasts_through_opponent_turn_only() {
    let db = load_db();
    let me = PlayerId::A;
    let opp = PlayerId::B;
    let mut st = started(&db, 11_152_110);
    let mine0 = leader_def(&st, me);
    play_pp(&db, &mut st, SPIDERESS, 2);
    assert_eq!(
        leader_def(&st, me),
        mine0 - 1,
        "Fanfare: Deal 1 damage to your leader"
    );
    let tank = put_field(&db, &mut st, opp, TANK);
    let slot = field_slot(&st, me, SPIDERESS);
    evolve_now(&db, &mut st, slot, false);
    // choose the tank
    assert_eq!(
        st.field_inst(opp, tank)
            .unwrap()
            .traits
            .cant_attack_followers,
        Some(true)
    );
    assert_eq!(
        st.field_inst(opp, tank).unwrap().traits.cant_attack_leader,
        Some(true)
    );
    // Opponent's turn: still locked.
    end_turn(&db, &mut st);
    st.field_inst_mut(opp, tank).unwrap().flags.summoning_sick = false;
    st.field_inst_mut(opp, tank).unwrap().flags.attacks_left = 1;
    let legal = legal_actions(&db, &st);
    assert!(
        !legal.iter().any(|a| matches!(
            a,
            Action::Attack { attacker, .. } if attacker.0 == tank
        )),
        "Can't attack followers or leaders during the opponent's turn"
    );
    // After the opponent's turn ends, the lock is gone.
    end_turn(&db, &mut st);
    st.field_inst_mut(opp, tank).unwrap().flags.attacks_left = 1;
    // We are back on our turn; the tank belongs to B so it cannot attack now.
    // Advance to B's next turn to confirm the grant expired.
    end_turn(&db, &mut st);
    st.field_inst_mut(opp, tank).unwrap().flags.summoning_sick = false;
    st.field_inst_mut(opp, tank).unwrap().flags.attacks_left = 1;
    let legal = legal_actions(&db, &st);
    assert!(
        legal.iter().any(|a| matches!(
            a,
            Action::Attack { attacker, .. } if attacker.0 == tank
        )),
        "negative: the lock does not survive past the end of the opponent's turn"
    );
}

#[test]
#[ignore = "Almina last: needs Lightfooted Reindeer 11161120 from part 1"]
fn almina_draws_two_instead_when_leader_took_damage() {
    // Lightfooted Reindeer `11161120` is Haven (part 1). Almina is authored last.
    let db = load_db();
    let me = PlayerId::A;
    // Card must be in the starting deck so the history flag is tracked.
    let mut st = started_decks(&db, 11_152_120, &[ALMINA], &[PAD]);
    st.player_mut(me).deck.clear();
    for _ in 0..4 {
        put_deck(&db, &mut st, me, PAD);
    }
    clear_hand(&mut st, me);
    let hand0 = st.player(me).hand.len();
    play_pp(&db, &mut st, ALMINA, 3);
    assert_eq!(
        st.player(me).hand.len(),
        hand0 + 1,
        "Fanfare: Draw a card (no damage taken)"
    );

    let mut st = started_decks(&db, 11_152_121, &[ALMINA], &[PAD]);
    st.player_mut(me).deck.clear();
    for _ in 0..4 {
        put_deck(&db, &mut st, me, PAD);
    }
    clear_hand(&mut st, me);
    play_pp(&db, &mut st, NIGHT_FIEND, 3);
    let hand0 = st.player(me).hand.len();
    play_pp(&db, &mut st, ALMINA, 3);
    assert_eq!(
        st.player(me).hand.len(),
        hand0 + 2,
        "If your leader has taken damage this turn, draw 2 instead"
    );

    // Evolve: Lightfooted Reindeer. Negative: no Reindeer without Evolve.
    let mut st = started_decks(&db, 11_152_122, &[ALMINA], &[PAD]);
    play_pp(&db, &mut st, ALMINA, 3);
    assert_eq!(
        named_count(&st, me, REINDEER),
        0,
        "negative: Fanfare does not summon the Reindeer"
    );
    let slot = field_slot(&st, me, ALMINA);
    evolve_now(&db, &mut st, slot, false);
    assert_eq!(
        named_count(&st, me, REINDEER),
        1,
        "Evolve: Summon a Lightfooted Reindeer"
    );
}

#[test]
fn monstrous_resurrection_reanimates_then_self_damage_even_on_miss() {
    let db = load_db();
    let me = PlayerId::A;
    let mut st = started(&db, 11_152_310);
    let mine0 = leader_def(&st, me);
    play_pp(&db, &mut st, RESURRECTION, 3);
    assert_eq!(
        leader_def(&st, me),
        mine0 - 3,
        "Deal 3 damage to your leader even when nothing comes back"
    );
    assert_eq!(
        st.player(me).field.iter().flatten().count(),
        0,
        "negative: empty destroyed-history, no reanimate"
    );

    let mut st = started(&db, 11_152_311);
    st.player_mut(me)
        .destroyed_history
        .push(arena_engine::state::DestroyedRecord {
            card: cid(TANK),
            base_cost: 1,
            kind: arena_engine::CardKind::Follower,
            owner: me,
            from_field: true,
        });
    let mine0 = leader_def(&st, me);
    play_pp(&db, &mut st, RESURRECTION, 3);
    assert!(field_has(&st, me, TANK), "Reanimate (7) first");
    assert_eq!(leader_def(&st, me), mine0 - 3, "then 3 to your own leader");
}

#[test]
fn nhilm_strike_self_damage_and_two_attacks_is_a_maximum() {
    let db = load_db();
    let me = PlayerId::A;
    let opp = PlayerId::B;
    let mut st = started(&db, 11_153_110);
    put_field(&db, &mut st, opp, TANK);
    let mine0 = leader_def(&st, me);
    play_pp(&db, &mut st, NHILM, 4);
    let slot = field_slot(&st, me, NHILM);
    // Storm: can attack this turn. First attack a follower.
    attack(&db, &mut st, slot, AttackTarget::Slot(Slot(0)));
    assert_eq!(
        leader_def(&st, me),
        mine0 - 1,
        "Strike: Deal 1 damage to your leader"
    );
    assert_eq!(
        st.field_inst(me, slot).unwrap().traits.attacks_per_turn,
        Some(2),
        "If attacking a follower, Can attack 2 times per turn"
    );
    assert!(attack_count(&db, &st, slot) > 0, "may attack a second time");
    attack(&db, &mut st, slot, AttackTarget::Slot(Slot(0)));
    assert_eq!(
        leader_def(&st, me),
        mine0 - 2,
        "second Strike deals 1 more to your leader"
    );
    assert_eq!(
        attack_count(&db, &st, slot),
        0,
        "negative: at most two attacks in total (F15 / E52)"
    );

    // Attacking the leader does not grant the extra attack.
    let mut st = started(&db, 11_153_111);
    play_pp(&db, &mut st, NHILM, 4);
    let slot = field_slot(&st, me, NHILM);
    attack(&db, &mut st, slot, AttackTarget::Leader);
    assert_eq!(
        st.field_inst(me, slot).unwrap().traits.attacks_per_turn,
        None,
        "negative: attacking the leader does not grant 2 attacks"
    );
}

#[test]
fn snow_day_wild_snowman_instead_when_damaged() {
    let db = load_db();
    let me = PlayerId::A;
    let mut st = started_decks(&db, 11_153_310, &[SNOW_DAY], &[PAD]);
    play_pp(&db, &mut st, SNOW_DAY, 2);
    assert_eq!(named_count(&st, me, SNOW_KNIGHT), 1, "Summon a Snow Knight");
    assert_eq!(
        named_count(&st, me, WILD_SNOWMAN),
        0,
        "negative: no Wild Snowman without damage taken"
    );

    let mut st = started_decks(&db, 11_153_311, &[SNOW_DAY], &[PAD]);
    play_pp(&db, &mut st, NIGHT_FIEND, 3);
    play_pp(&db, &mut st, SNOW_DAY, 2);
    assert_eq!(
        named_count(&st, me, WILD_SNOWMAN),
        1,
        "If your leader has taken damage this turn, summon a Wild Snowman instead"
    );
    assert_eq!(
        named_count(&st, me, SNOW_KNIGHT),
        0,
        "instead: not the Snow Knight"
    );
}

#[test]
fn vania_crest_first_then_fanfare_damage_summons_bat_se_replaces() {
    let db = load_db();
    let me = PlayerId::A;
    let opp = PlayerId::B;
    let mut st = started(&db, 11_154_110);
    let mine0 = leader_def(&st, me);
    let theirs0 = leader_def(&st, opp);
    play_pp(&db, &mut st, VANIA, 5);
    assert!(
        st.player(me)
            .crests
            .iter()
            .any(|c| c.id == "crest:11154110"),
        "Fanfare: Gain Crest: Vania"
    );
    assert_eq!(leader_def(&st, me), mine0 - 1);
    assert_eq!(leader_def(&st, opp), theirs0 - 1);
    assert_eq!(
        named_count(&st, me, BAT),
        1,
        "crest is gained first, so the Fanfare's own damage already summons a Bat"
    );
    assert_eq!(
        st.player(me)
            .field
            .iter()
            .flatten()
            .find(|c| c.card.as_str() == BAT)
            .unwrap()
            .traits
            .rush,
        Some(true),
        "give it Rush"
    );

    // Damage to the enemy leader does not summon a second Bat.
    assert_eq!(
        named_count(&st, me, BAT),
        1,
        "negative: one Bat per own-leader damage event, not per both-leaders"
    );

    // Evolve: one more both-leaders hit → one more Bat (2). Super-Evolve: twice instead (3 total
    // from play+SE, not 4).
    let mut st = started(&db, 11_154_111);
    play_pp(&db, &mut st, VANIA, 5);
    let slot = field_slot(&st, me, VANIA);
    evolve_now(&db, &mut st, slot, false);
    assert_eq!(
        named_count(&st, me, BAT),
        2,
        "Evolve: Do this 1 time → one more Bat"
    );

    let mut st = started(&db, 11_154_112);
    play_pp(&db, &mut st, VANIA, 5);
    let slot = field_slot(&st, me, VANIA);
    evolve_now(&db, &mut st, slot, true);
    assert_eq!(
        named_count(&st, me, BAT),
        3,
        "Super-Evolve: twice instead (Fanfare 1 + SE 2, not three extra)"
    );
}

#[test]
fn cerberus_self_damage_adds_coco_then_mimi_and_can_kill() {
    let db = load_db();
    let me = PlayerId::A;
    let mut st = started(&db, 11_154_120);
    let mine0 = leader_def(&st, me);
    play_pp(&db, &mut st, CERBERUS, 2);
    assert_eq!(
        leader_def(&st, me),
        mine0 - 1,
        "Fanfare: Deal 1 damage to your leader"
    );
    assert!(
        hand_has(&st, me, COCO),
        "Add a Coco, Left Paw Hellhound to your hand"
    );
    assert!(
        !hand_has(&st, me, MIMI),
        "negative: Fanfare does not add Mimi"
    );
    let slot = field_slot(&st, me, CERBERUS);
    evolve_now(&db, &mut st, slot, false);
    assert_eq!(leader_def(&st, me), mine0 - 2);
    assert!(
        hand_has(&st, me, MIMI),
        "Evolve: Add a Mimi, Right Paw Hellhound to your hand"
    );

    // Real damage can kill you.
    let mut st = started(&db, 11_154_121);
    st.player_mut(me).leader_defense = 1;
    play_pp(&db, &mut st, CERBERUS, 2);
    assert_eq!(st.winner, Some(PlayerId::B), "self-damage can kill you");
}

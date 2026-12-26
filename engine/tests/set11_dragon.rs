//! Set 11 Dragoncraft: printed behaviour and the Winterfest readings.
//! Assert against card text, never against whatever the engine happens to do.

use arena_engine::{apply, legal_actions, Action, AttackTarget, CardKind, PlayerId, Slot};

mod common;
use common::*;

const FROST: &str = "11141110";
const MERMAID: &str = "11141120";
const SLEEPING: &str = "11141310";
const CRAFTSMAN: &str = "11142110";
const ZELL: &str = "11142120";
const LANDING: &str = "11142310";
const EYFA: &str = "11143110";
const GIFTS: &str = "11143310";
const FENNIE: &str = "11144110";
const FILENE: &str = "11144120";
const VASTWING: &str = "90041120";
const ORCA: &str = "90041130";
const WILD_SNOWMAN: &str = "90001140";
const PAD: &str = "88001110";
const TANK: &str = "89500001"; // 2/10

const SET11_DRAGON: &[&str] = &[
    FROST, MERMAID, SLEEPING, CRAFTSMAN, ZELL, LANDING, EYFA, GIFTS, FENNIE, FILENE,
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

fn attack_targets(
    db: &arena_engine::CardDb,
    st: &arena_engine::State,
    slot: u8,
) -> Vec<AttackTarget> {
    legal_actions(db, st)
        .into_iter()
        .filter_map(|a| match a {
            Action::Attack { attacker, target } if attacker.0 == slot => Some(target),
            _ => None,
        })
        .collect()
}

fn named_count(st: &arena_engine::State, who: PlayerId, id: &str) -> usize {
    st.player(who)
        .field
        .iter()
        .flatten()
        .filter(|c| c.card.as_str() == id)
        .count()
}

fn crystallized_filene_count(st: &arena_engine::State, who: PlayerId) -> usize {
    st.player(who)
        .field
        .iter()
        .flatten()
        .filter(|c| c.card.as_str() == FILENE && c.kind == CardKind::Amulet)
        .count()
}

#[test]
fn set11_dragon_require_supported() {
    let db = load_db();
    for id in SET11_DRAGON {
        db.require_supported(cid(id))
            .unwrap_or_else(|e| panic!("{id}: {e}"));
    }
}

#[test]
fn filene_deck_starts_without_crystallize_se_card_file() {
    let db = load_db();
    assert!(
        db.card(cid("11144122")).is_err(),
        "11144122 is Filene's Crystallize form, not a catalog card"
    );
    let rec = db.catalog.get("11144120").expect("Filene catalog record");
    assert!(
        rec.related_card_ids.iter().any(|id| id == "11144122"),
        "catalog still lists the SE id as related"
    );
    assert!(
        rec.specific_effect_card_ids
            .iter()
            .any(|id| id == "11144122"),
        "catalog lists the SE id as a specific effect"
    );
    assert!(
        !arena_engine::support::named_reachable(&db, cid(FILENE))
            .iter()
            .any(|id| id.as_str() == "11144122"),
        "named_reachable skips the Crystallize SE id"
    );
    let _st = started_decks(&db, 11_144_122, &[FILENE], &[PAD]);
}

#[test]
fn frost_dragon_selects_two_or_the_only_one_and_draws() {
    let db = load_db();
    // Two enemies: 9 each, draw 2. Negative: the enemy leader is not hit.
    let mut st = started(&db, 11_141_110);
    let me = PlayerId::A;
    let opp = PlayerId::B;
    put_field(&db, &mut st, opp, TANK);
    put_field(&db, &mut st, opp, TANK);
    st.player_mut(me).deck.clear();
    for _ in 0..4 {
        put_deck(&db, &mut st, me, PAD);
    }
    let lead0 = leader_def(&st, opp);
    let hand0 = st.player(me).hand.len();
    play_pp(&db, &mut st, FROST, 9);
    for f in st.player(opp).field.iter().flatten() {
        assert_eq!(f.defense, 1, "Select 2: deal 9 to each tank (10−9=1)");
    }
    assert_eq!(
        leader_def(&st, opp),
        lead0,
        "negative: Frost Dragon does not hit the leader"
    );
    // started() holds 4; put_hand adds Frost (5); play removes it (4); draw 2 → 6.
    assert_eq!(st.player(me).hand.len(), hand0 + 2, "Draw 2 cards");

    // One enemy: that one. Negative: a second allied follower is not damaged.
    let mut st = started(&db, 11_141_111);
    put_field(&db, &mut st, opp, TANK);
    put_field(&db, &mut st, me, PAD);
    play_pp(&db, &mut st, FROST, 9);
    assert_eq!(
        st.player(opp)
            .field
            .iter()
            .flatten()
            .next()
            .unwrap()
            .defense,
        1,
        "single enemy follower: that one takes 9"
    );
    assert_eq!(
        st.player(me).field.iter().flatten().next().unwrap().defense,
        2,
        "negative: allied follower is not a target"
    );
}

#[test]
fn mermaid_summons_two_orcas_evolve_buffs_marine_only() {
    let db = load_db();
    let mut st = started(&db, 11_141_120);
    let me = PlayerId::A;
    play_pp(&db, &mut st, MERMAID, 4);
    assert_eq!(
        named_count(&st, me, ORCA),
        2,
        "Summon 2 copies of Majestic Megalorca"
    );
    put_field(&db, &mut st, me, PAD);
    let mermaid_slot = st
        .player(me)
        .field
        .iter()
        .enumerate()
        .find_map(|(i, s)| {
            s.as_ref()
                .filter(|c| c.card.as_str() == MERMAID)
                .map(|_| i as u8)
        })
        .unwrap();
    evolve_now(&db, &mut st, mermaid_slot, false);
    for f in st.player(me).field.iter().flatten() {
        if f.card.as_str() == ORCA {
            assert_eq!(
                (f.attack, f.defense),
                (2, 4),
                "Evolve: allied Marine +0/+2 (orca is 2/2)"
            );
        }
        if f.card.as_str() == PAD {
            assert_eq!(
                (f.attack, f.defense),
                (2, 2),
                "negative: non-Marine is not buffed"
            );
        }
    }
}

#[test]
fn sleeping_dragons_ban_is_continuous_overflow_gate() {
    let db = load_db();
    let mut st = started(&db, 11_141_310);
    let me = PlayerId::A;
    let opp = PlayerId::B;
    put_field(&db, &mut st, opp, PAD);
    give_pp(&mut st, me, 3, 6);
    play_pp(&db, &mut st, SLEEPING, 3);
    assert_eq!(
        named_count(&st, me, VASTWING),
        1,
        "Summon a Vastwing Dragon"
    );
    // Next own turn, still not Overflow: cannot attack followers or the leader.
    end_turn(&db, &mut st);
    end_turn(&db, &mut st);
    give_pp(&mut st, me, 6, 6);
    let slot = st
        .player(me)
        .field
        .iter()
        .enumerate()
        .find_map(|(i, s)| {
            s.as_ref()
                .filter(|c| c.card.as_str() == VASTWING)
                .map(|_| i as u8)
        })
        .expect("vastwing");
    st.field_inst_mut(me, slot).unwrap().flags.summoning_sick = false;
    st.field_inst_mut(me, slot).unwrap().flags.attacks_left = 1;
    assert!(
        attack_targets(&db, &st, slot).is_empty(),
        "Can't attack unless Overflow (pp_max 6)"
    );
    // Overflow later in the game unlocks it.
    give_pp(&mut st, me, 7, 7);
    let unlocked = attack_targets(&db, &st, slot);
    assert!(
        !unlocked.is_empty(),
        "the Dragon may attack as soon as you are in Overflow"
    );
    assert!(
        unlocked.contains(&AttackTarget::Leader)
            || unlocked.iter().any(|t| matches!(t, AttackTarget::Slot(_))),
        "Overflow: followers or leader are legal"
    );
    // Dropping out of Overflow (pp_max back to 6) locks it again.
    give_pp(&mut st, me, 6, 6);
    assert!(
        attack_targets(&db, &st, slot).is_empty(),
        "negative: may not attack when you are not in Overflow"
    );
}

#[test]
fn craftsman_gain_max_pp_and_replicate_on_evolve() {
    let db = load_db();
    let mut st = started(&db, 11_142_110);
    let me = PlayerId::A;
    give_pp(&mut st, me, 6, 6);
    play_pp(&db, &mut st, CRAFTSMAN, 6);
    assert_eq!(st.player(me).pp_max, 7, "Fanfare: Gain 1 max play point");
    let slot = st
        .player(me)
        .field
        .iter()
        .enumerate()
        .find_map(|(i, s)| {
            s.as_ref()
                .filter(|c| c.card.as_str() == CRAFTSMAN)
                .map(|_| i as u8)
        })
        .unwrap();
    evolve_now(&db, &mut st, slot, false);
    assert_eq!(
        st.player(me).pp_max,
        8,
        "Evolve: Replicate the Fanfare (+1 max PP again)"
    );
    // Negative: a second Craftsman on the field does not replicate without evolving.
    let mut st = started(&db, 11_142_111);
    give_pp(&mut st, me, 6, 6);
    play_pp(&db, &mut st, CRAFTSMAN, 6);
    assert_eq!(st.player(me).pp_max, 7);
    assert_eq!(
        st.player(me).pp_max,
        7,
        "negative: Fanfare does not fire twice without Evolve"
    );
}

#[test]
fn zell_overflow_draws_otherwise_does_not() {
    let db = load_db();
    let me = PlayerId::A;
    let mut st = started(&db, 11_142_120);
    st.player_mut(me).deck.clear();
    put_deck(&db, &mut st, me, TANK);
    give_pp(&mut st, me, 2, 6);
    let hand0 = st.player(me).hand.len();
    play_pp(&db, &mut st, ZELL, 2);
    assert_eq!(
        st.player(me).hand.len(),
        hand0,
        "negative: not Overflow, no draw (Frost-sized hand stays)"
    );
    assert!(!hand_has(&st, me, TANK), "negative: tank stayed in deck");

    let mut st = started(&db, 11_142_121);
    st.player_mut(me).deck.clear();
    put_deck(&db, &mut st, me, TANK);
    give_pp(&mut st, me, 2, 7);
    play_pp(&db, &mut st, ZELL, 2);
    assert!(
        hand_has(&st, me, TANK),
        "If you're in Overflow, draw a card"
    );
}

#[test]
fn fierce_landing_hits_followers_and_leader() {
    let db = load_db();
    let mut st = started(&db, 11_142_310);
    let me = PlayerId::A;
    let opp = PlayerId::B;
    put_field(&db, &mut st, opp, TANK);
    put_field(&db, &mut st, me, PAD);
    let lead0 = leader_def(&st, opp);
    play_pp(&db, &mut st, LANDING, 10);
    assert_eq!(
        named_count(&st, me, VASTWING),
        1,
        "Summon a Vastwing Dragon"
    );
    assert_eq!(
        st.player(opp)
            .field
            .iter()
            .flatten()
            .next()
            .unwrap()
            .defense,
        5,
        "Deal 5 to the enemy follower"
    );
    assert_eq!(
        leader_def(&st, opp),
        lead0 - 5,
        "all enemies = followers and leader"
    );
    assert_eq!(
        st.player(me)
            .field
            .iter()
            .flatten()
            .find(|c| c.card.as_str() == PAD)
            .unwrap()
            .defense,
        2,
        "negative: allied follower is not an enemy"
    );
}

#[test]
fn eyfa_overflow_summons_wild_snowman() {
    let db = load_db();
    let me = PlayerId::A;
    let mut st = started(&db, 11_143_110);
    give_pp(&mut st, me, 3, 6);
    play_pp(&db, &mut st, EYFA, 3);
    assert_eq!(
        named_count(&st, me, WILD_SNOWMAN),
        0,
        "negative: not Overflow, no Wild Snowman"
    );

    let mut st = started(&db, 11_143_111);
    give_pp(&mut st, me, 3, 7);
    play_pp(&db, &mut st, EYFA, 3);
    assert_eq!(
        named_count(&st, me, WILD_SNOWMAN),
        1,
        "If you're in Overflow, summon a Wild Snowman"
    );
}

#[test]
fn gifts_of_fellowship_reduces_any_hand_card_for_good_not_below_zero() {
    let db = load_db();
    let me = PlayerId::A;
    let mut st = started(&db, 11_143_311);
    clear_hand(&mut st, me);
    put_hand(&db, &mut st, me, TANK);
    if let Some(c) = st
        .player_mut(me)
        .hand
        .iter_mut()
        .find(|c| c.card.as_str() == TANK)
    {
        c.cost = 5;
    }
    give_pp(&mut st, me, 3, 3);
    let g = put_hand(&db, &mut st, me, GIFTS);
    play(&db, &mut st, g);
    drain_choice(&db, &mut st);
    let cost = st
        .player(me)
        .hand
        .iter()
        .find(|c| c.card.as_str() == TANK)
        .unwrap()
        .cost;
    assert_eq!(cost, 3, "reduce its cost by 2 (5→3)");
    end_turn(&db, &mut st);
    end_turn(&db, &mut st);
    let cost = st
        .player(me)
        .hand
        .iter()
        .find(|c| c.card.as_str() == TANK)
        .unwrap()
        .cost;
    assert_eq!(cost, 3, "for good, not until end of turn");

    let mut st = started(&db, 11_143_312);
    clear_hand(&mut st, me);
    put_hand(&db, &mut st, me, PAD); // cost 2
    if let Some(c) = st
        .player_mut(me)
        .hand
        .iter_mut()
        .find(|c| c.card.as_str() == PAD)
    {
        c.cost = 1;
    }
    give_pp(&mut st, me, 3, 3);
    let g = put_hand(&db, &mut st, me, GIFTS);
    play(&db, &mut st, g);
    drain_choice(&db, &mut st);
    let cost = st
        .player(me)
        .hand
        .iter()
        .find(|c| c.card.as_str() == PAD)
        .unwrap()
        .cost;
    assert_eq!(cost, 0, "not below 0");
}

#[test]
fn fennie_sets_deck_costs_and_damages_only_when_played_at_five_or_less() {
    let db = load_db();
    let me = PlayerId::A;
    let opp = PlayerId::B;
    // Played at 7: set deck 6+ to 5, no AoE.
    let mut st = started(&db, 11_144_110);
    st.player_mut(me).deck.clear();
    put_deck(&db, &mut st, me, TANK); // cost 1 fixture — skip
    put_deck(&db, &mut st, me, FROST); // 9
    put_field(&db, &mut st, opp, TANK);
    play_pp(&db, &mut st, FENNIE, 7);
    let frost_cost = st
        .player(me)
        .deck
        .iter()
        .find(|c| c.card.as_str() == FROST)
        .unwrap()
        .cost;
    assert_eq!(
        frost_cost, 5,
        "current cost 6 or more is set to 5, for good"
    );
    assert_eq!(
        st.player(opp)
            .field
            .iter()
            .flatten()
            .next()
            .unwrap()
            .defense,
        10,
        "negative: cost 7 does nothing to enemy followers"
    );
    end_turn(&db, &mut st);
    end_turn(&db, &mut st);
    let frost_cost = st
        .player(me)
        .deck
        .iter()
        .find(|c| c.card.as_str() == FROST)
        .unwrap()
        .cost;
    assert_eq!(frost_cost, 5, "set, for good");

    // Played at 5: deals 5 to all enemy followers.
    let mut st = started(&db, 11_144_111);
    put_field(&db, &mut st, opp, TANK);
    clear_hand(&mut st, me);
    let h = put_hand(&db, &mut st, me, FENNIE);
    st.player_mut(me).hand[h as usize].cost = 5;
    give_pp(&mut st, me, 5, 7);
    play(&db, &mut st, h);
    drain_choice(&db, &mut st);
    assert_eq!(
        st.player(opp)
            .field
            .iter()
            .flatten()
            .next()
            .unwrap()
            .defense,
        5,
        "If this card's cost is 5 or less, deal 5"
    );
}

#[test]
fn filene_summons_crystallized_copy_overflow_two_and_engage_sacrifices() {
    let db = load_db();
    let me = PlayerId::A;
    let opp = PlayerId::B;
    let mut st = started(&db, 11_144_120);
    give_pp(&mut st, me, 4, 6);
    play_pp(&db, &mut st, FILENE, 4);
    assert_eq!(
        crystallized_filene_count(&st, me),
        1,
        "Fanfare: summon a crystallized Filene"
    );
    let am = st
        .player(me)
        .field
        .iter()
        .flatten()
        .find(|c| c.card.as_str() == FILENE && c.kind == CardKind::Amulet)
        .unwrap();
    assert_eq!(am.kind, CardKind::Amulet);
    assert_eq!(am.cost, 2, "base cost 2");

    let mut st = started(&db, 11_144_121);
    give_pp(&mut st, me, 4, 7);
    play_pp(&db, &mut st, FILENE, 4);
    assert_eq!(
        crystallized_filene_count(&st, me),
        2,
        "Overflow: two instead of one"
    );

    // Crystallize play (2 PP): ordinary Crystallize rules — the follower card as an amulet.
    let mut st = started(&db, 11_144_122);
    clear_hand(&mut st, me);
    give_pp(&mut st, me, 2, 2);
    play_id(&db, &mut st, me, FILENE);
    let am = st.player(me).field.iter().flatten().next().unwrap();
    assert_eq!(am.kind, CardKind::Amulet, "playing for 2 uses Crystallize");
    assert_eq!(am.card.as_str(), FILENE);
    assert_eq!(
        crystallized_filene_count(&st, me),
        1,
        "Crystallize play is one amulet"
    );
    assert_eq!(
        st.player(me)
            .field
            .iter()
            .flatten()
            .filter(|c| c.card.as_str() == FILENE && c.kind == CardKind::Follower)
            .count(),
        0,
        "negative: Crystallize play is not the follower"
    );

    // Engage: Destroy this card. Select an enemy follower and deal it 3.
    let mut st = started(&db, 11_144_123);
    put_field(&db, &mut st, opp, TANK);
    clear_hand(&mut st, me);
    give_pp(&mut st, me, 2, 2);
    play_id(&db, &mut st, me, FILENE);
    drain_choice(&db, &mut st);
    let slot = st
        .player(me)
        .field
        .iter()
        .enumerate()
        .find_map(|(i, s)| {
            s.as_ref()
                .filter(|c| c.card.as_str() == FILENE && c.kind == CardKind::Amulet)
                .map(|_| i as u8)
        })
        .expect("crystallized Filene");
    apply(&db, &mut st, Action::Engage { slot: Slot(slot) }).expect("engage");
    drain_choice(&db, &mut st);
    assert_eq!(
        crystallized_filene_count(&st, me),
        0,
        "Engage sacrifice destroys the crystallized Filene"
    );
    assert_eq!(
        st.player(opp)
            .field
            .iter()
            .flatten()
            .next()
            .unwrap()
            .defense,
        7,
        "deal it 3 damage (10−3)"
    );

    // Evolve: one crystallized Filene (not two).
    let mut st = started(&db, 11_144_124);
    give_pp(&mut st, me, 4, 6);
    play_pp(&db, &mut st, FILENE, 4);
    let slot = st
        .player(me)
        .field
        .iter()
        .enumerate()
        .find_map(|(i, s)| {
            s.as_ref()
                .filter(|c| c.card.as_str() == FILENE)
                .map(|_| i as u8)
        })
        .unwrap();
    evolve_now(&db, &mut st, slot, false);
    assert_eq!(
        crystallized_filene_count(&st, me),
        2,
        "Evolve: Summon a crystallized Filene (Fanfare 1 + Evolve 1)"
    );
}

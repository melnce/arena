//! Pin `Debug` of in-flight effects against `main` (`fd772f90`).
//! `search_key` hashes some Aftermath / play-pick steps via `Debug`; the
//! identity golden does not cover those strings.

use arena_engine::card::{Effect, Mode};

mod common;
use common::*;

fn first_debug(db: &arena_engine::CardDb, id: &str, want: impl Fn(&Effect) -> bool) -> String {
    let card = db.card(cid(id)).unwrap_or_else(|e| panic!("{id}: {e}"));
    for ab in card.abilities() {
        for e in ab.effects() {
            if want(e) {
                return format!("{e:?}");
            }
        }
    }
    for m in card.modes() {
        let effects = match m {
            Mode::Enhance { effects, .. } | Mode::Accelerate { effects, .. } => effects.as_slice(),
            Mode::Crystallize { .. } => continue,
        };
        for e in effects {
            if want(e) {
                return format!("{e:?}");
            }
        }
    }
    panic!("{id}: no matching effect");
}

#[test]
fn old_card_effect_debug_matches_main() {
    let db = load_db();
    assert_eq!(
        first_debug(&db, "10461120", |e| matches!(e, Effect::GrantTraits { .. })),
        r#"GrantTraits { printed: Some("Give this follower \"Can't attack followers or leaders\" until the end of the turn."), as_bind: None, when: None, select: Ref(RefSelector { pick: Self_ }), traits: Traits { ward: None, bane: None, rush: None, storm: None, ambush: None, aura: None, intimidate: None, drain: None, barrier: None, ignores_ward: None, cant_attack_followers: Some(true), cant_attack_leader: Some(true), cant_be_destroyed_by_abilities: None, cant_be_played: None, attacks_per_turn: None, damage_cap: None }, until: Some(EndOfTurn) }"#
    );
    assert_eq!(
        first_debug(&db, "10471130", |e| matches!(e, Effect::AddToHand { .. })),
        r#"AddToHand { printed: Some("Add a Striker Artifact to your hand."), as_bind: None, when: None, card: Named { named: CardId(90072110) }, count: Int(1) }"#
    );
    assert_eq!(
        first_debug(&db, "10561310", |e| matches!(e, Effect::Draw { .. })),
        r#"Draw { printed: Some("Draw 3 cards."), as_bind: None, when: None, count: Int(3), filter: None, distinct_names: None, player: None }"#
    );
    assert_eq!(
        first_debug(&db, "10412110", |e| matches!(e, Effect::Summon { .. })),
        r#"Summon { printed: Some("Select a follower in your hand and summon it."), as_bind: None, when: None, card: From { from: Pool(PoolSelector { pick: Choose, side: Ally, zone: Hand, kind: Follower, filter: Some(Filter { all: None, any: None, not: None, tribe: None, card: None, cards: None, not_card: None, kind: Some(Follower), class: None, cost_eq: None, cost_lte: None, cost_gte: None, cost_in: None, base_cost_eq: None, base_cost_lte: None, base_cost_gte: None, base_cost_in: None, attack_lte: None, attack_gte: None, defense_lte: None, defense_gte: None, evolved: None, unevolved: None, damaged: None, has_trait: None, enhanced: None, same_cost_group: None, has_last_words: None, has_spellboost: None, destroyed_this_match: None, did_not_attack_this_turn: None, super_evolved: None, not_bound: None }), count: None, other: None, include_leader: None, order_by: None }) }, count: Int(1), controller: None }"#
    );
    assert_eq!(
        first_debug(&db, "10703210", |e| matches!(e, Effect::Sequence { .. })),
        r#"Sequence { printed: Some("activate an ability in sequence from the following.\n1. Deal 2 damage to a random enemy follower.\n2. Restore 2 defense to your leader.\n3. Deal 2 damage to the enemy leader. Destroy this card."), as_bind: None, when: None, steps: [SequenceStep { printed: "1. Deal 2 damage to a random enemy follower.", effects: [Damage { printed: None, as_bind: None, when: None, select: Pool(PoolSelector { pick: Random, side: Enemy, zone: Field, kind: Follower, filter: None, count: None, other: None, include_leader: None, order_by: None }), amount: Int(2), split: None }] }, SequenceStep { printed: "2. Restore 2 defense to your leader.", effects: [Restore { printed: None, as_bind: None, when: None, select: Pool(PoolSelector { pick: All, side: Ally, zone: Leader, kind: Leader, filter: None, count: None, other: None, include_leader: None, order_by: None }), amount: Int(2) }] }, SequenceStep { printed: "3. Deal 2 damage to the enemy leader. Destroy this card.", effects: [Damage { printed: None, as_bind: None, when: None, select: Pool(PoolSelector { pick: All, side: Enemy, zone: Leader, kind: Leader, filter: None, count: None, other: None, include_leader: None, order_by: None }), amount: Int(2), split: None }, Destroy { printed: None, as_bind: None, when: None, select: Ref(RefSelector { pick: Self_ }) }] }] }"#
    );

    // Depths of the Eld Axe: `addToHand` nested in `seq`. `player` at None must
    // not appear (same as a top-level AddToHand); that is what search_key hashes
    // when the nested choose is a PlayPickStep.
    let nested = first_debug(&db, "90074320", |e| matches!(e, Effect::Seq { .. }));
    assert!(
        nested.contains("AddToHand {"),
        "expected nested AddToHand: {nested}"
    );
    assert!(
        !nested.contains("player:"),
        "nested AddToHand must omit player at None: {nested}"
    );
}

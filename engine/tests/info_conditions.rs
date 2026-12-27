//! A hand card turns yellow when its printed condition is met (`engine::info`): every condition
//! read as the card is played gives a gate, and a yellow card does what it is yellow for.

use std::collections::BTreeSet;

use arena_engine::card::{Ability, Condition, Effect, Mode, Selector};
use arena_engine::{
    apply, hand_info, Action, AttackTarget, CardDb, GateInfo, PlayerId, Slot, State,
};

mod common;
use common::*;

const ME: PlayerId = PlayerId::A;
const OPP: PlayerId = PlayerId::B;

const SNOW_DAY: &str = "11153310";
const ALMINA: &str = "11152120";
const FENNIE: &str = "11144110";
const MELODY: &str = "11032310";
const FORENSICS: &str = "11022310";
const CROSS_EXAMINATION: &str = "11023310";

const NIGHT_FIEND: &str = "10051120"; // Fanfare: Deal 1 damage to your leader.
const WILD_SNOWMAN: &str = "90001140";
const NEWSIE: &str = "11021110";
const DIVINE_EVIDENCE: &str = "90001210"; // Clue, Engage (1)
const WITCHS_NEW_BREW: &str = "10031210"; // no Clue, Engage (1)
const PAD: &str = "88001110"; // 2/2
const TANK: &str = "89500001"; // 2/10

fn gates(db: &CardDb, st: &State, id: &str) -> Vec<GateInfo> {
    let card = hand_info(db, st, ME).into_iter().find(|c| c.id == id);
    let card = card.unwrap_or_else(|| panic!("{id} is not in the hand"));
    assert!(card.playable, "{id}: {:?}", card.blocked_reason);
    card.gates
}

/// As the client decides it: one met gate that may glow is enough.
fn yellow(db: &CardDb, st: &State, id: &str) -> bool {
    gates(db, st, id).iter().any(|g| g.met && g.glow)
}

/// Whether the card, played now (on a copy of the match), does what its condition adds.
fn does_more(db: &CardDb, before: &State, id: &str) -> bool {
    let mut st = before.clone();
    let hand = &st.player(ME).hand;
    let pos = hand.iter().position(|c| c.card == cid(id)).unwrap() as u8;
    play(db, &mut st, pos);
    drain_choice(db, &mut st);
    let tank = field_def(&st, OPP, TANK).unwrap_or(0);
    match id {
        SNOW_DAY => field_has(&st, ME, WILD_SNOWMAN),
        ALMINA => st.player(ME).hand.len() == before.player(ME).hand.len() + 1, // one played, two drawn
        MELODY => tank == 10 - 3,
        CROSS_EXAMINATION => field_has(&st, ME, NEWSIE),
        FORENSICS => tank == 0,
        FENNIE => tank == 10 - 5,
        _ => unreachable!("{id}"),
    }
}

fn check(db: &CardDb, st: &State, id: &str, want: bool, when: &str) {
    assert_eq!(does_more(db, st, id), want, "{id} {when}: effect");
    assert_eq!(yellow(db, st, id), want, "{id} {when}: yellow");
}

/// My turn with 10 play points, only this card in the hand and a 2/10 follower against me. The
/// card is in the starting deck too: the engine keeps track of leader damage and Engage only for
/// a deck that reads them.
fn holding(db: &CardDb, id: &str) -> State {
    let mut st = started_decks(db, 1, &[id], &[PAD]);
    give_pp(&mut st, ME, 10, 10);
    clear_hand(&mut st, ME);
    put_hand(db, &mut st, ME, id);
    put_field(db, &mut st, OPP, TANK);
    st
}

fn hit_leader(db: &CardDb, st: &mut State) {
    let attacker = Slot(put_field(db, st, st.active, PAD));
    let target = AttackTarget::Leader;
    apply(db, st, Action::Attack { attacker, target }).expect("attack the leader");
}

fn my_next_turn(db: &CardDb, st: &mut State) {
    end_turn(db, st);
    end_turn(db, st);
    give_pp(st, ME, 10, 10);
}

#[test]
fn yellow_after_damage_to_my_leader_in_this_turn_only() {
    let db = load_db();
    for id in [SNOW_DAY, ALMINA] {
        let mut st = holding(&db, id);
        check(&db, &st, id, false, "at first");
        hit_leader(&db, &mut st);
        check(&db, &st, id, false, "after damage to the enemy leader");
        play_id(&db, &mut st, ME, NIGHT_FIEND);
        check(&db, &st, id, true, "after damage to my leader");
        my_next_turn(&db, &mut st);
        check(&db, &st, id, false, "in my next turn");
    }
}

#[test]
fn damage_in_the_enemy_turn_is_over_by_mine() {
    let db = load_db();
    for id in [SNOW_DAY, ALMINA] {
        let mut st = holding(&db, id);
        end_turn(&db, &mut st);
        let defense = leader_def(&st, ME);
        hit_leader(&db, &mut st);
        assert_eq!(leader_def(&st, ME), defense - 2);
        end_turn(&db, &mut st);
        give_pp(&mut st, ME, 10, 10);
        check(&db, &st, id, false, "after damage in the enemy turn");
    }
}

#[test]
fn yellow_after_an_engage_in_this_turn_only() {
    let db = load_db();
    for (id, needs_clue) in [
        (MELODY, false),
        (CROSS_EXAMINATION, true),
        (FORENSICS, true),
    ] {
        for (amulet, clue) in [(WITCHS_NEW_BREW, false), (DIVINE_EVIDENCE, true)] {
            let mut st = holding(&db, id);
            let slot = Slot(put_field(&db, &mut st, ME, amulet));
            check(&db, &st, id, false, "before the Engage");
            apply(&db, &mut st, Action::Engage { slot }).expect("engage");
            check(&db, &st, id, clue || !needs_clue, amulet);
            my_next_turn(&db, &mut st);
            check(&db, &st, id, false, "in my next turn");
        }
    }
}

#[test]
fn fennie_is_yellow_once_she_costs_five_or_less() {
    let db = load_db();
    for cost in [7, 6, 5, 4] {
        let mut st = holding(&db, FENNIE);
        st.player_mut(ME).hand[0].cost = cost;
        check(&db, &st, FENNIE, cost <= 5, &format!("for {cost}"));
    }
}

/// The client writes `have/need` for a count and a tick or a cross where both are 0.
#[test]
fn a_yes_or_no_condition_has_no_count() {
    let db = load_db();
    for (id, label) in [
        (SNOW_DAY, "your leader has taken damage this turn"),
        (ALMINA, "your leader has taken damage this turn"),
        (MELODY, "engaged an amulet this turn"),
        (CROSS_EXAMINATION, "engaged a Clue amulet this turn"),
        (FORENSICS, "engaged a Clue amulet this turn"),
        (FENNIE, "this card costs 5 or less"),
    ] {
        let gates = gates(&db, &holding(&db, id), id);
        assert_eq!(gates.len(), 1, "{id}: {gates:?}");
        assert_eq!(
            (gates[0].label.as_str(), gates[0].need, gates[0].have),
            (label, 0, 0),
            "{id}"
        );
    }
}

fn conditions_of<'a>(effects: &'a [Effect], out: &mut Vec<&'a Condition>) {
    for e in effects {
        out.extend(e.when_cond());
        match e {
            Effect::If {
                cond,
                then,
                else_effects,
                ..
            } => {
                out.push(cond);
                conditions_of(then, out);
                conditions_of(else_effects.as_deref().unwrap_or(&[]), out);
            }
            Effect::Pay { effects, .. }
            | Effect::Seq { effects, .. }
            | Effect::Repeat { effects, .. } => conditions_of(effects, out),
            Effect::Choose {
                options: Some(options),
                ..
            } => {
                options.iter().for_each(|o| conditions_of(&o.effects, out));
            }
            Effect::Sequence { steps, .. } => {
                steps.iter().for_each(|s| conditions_of(&s.effects, out));
            }
            _ => {}
        }
    }
}

/// Everything a card asks for while it is being played, taken apart to single conditions.
fn conditions_on_play(card: &arena_engine::Card) -> Vec<&Condition> {
    let mut found = Vec::new();
    let mut abilities: Vec<&Ability> = card.abilities().iter().collect();
    for mode in card.modes() {
        match mode {
            Mode::Enhance { effects, .. } | Mode::Accelerate { effects, .. } => {
                conditions_of(effects, &mut found);
            }
            Mode::Crystallize { abilities: a, .. } => abilities.extend(a.iter().flatten()),
        }
    }
    for a in abilities {
        if matches!(a, Ability::Fanfare { .. }) {
            found.extend(a.when_cond());
            conditions_of(a.effects(), &mut found);
        }
    }
    let mut single = Vec::new();
    while let Some(c) = found.pop() {
        match c {
            Condition::All { all: cs } | Condition::Any { any: cs } => found.extend(cs),
            c => single.push(c),
        }
    }
    single
}

/// A card set brings new conditions. One without a gate leaves its card green for good, which
/// nobody notices before they hold the card: Hellhound's Snow Day, 2026-12-27.
#[test]
fn every_condition_read_on_play_gives_a_gate() {
    let db = load_db();
    let mut seen = BTreeSet::new();
    let mut without = BTreeSet::new();
    for (card_id, card) in &db.cards {
        let id = card_id.as_str();
        // Test cards.
        if id.starts_with("88") || id.starts_with("89") {
            continue;
        }
        let mut st = started(&db, 1);
        clear_hand(&mut st, ME);
        put_hand(&db, &mut st, ME, &id);
        let gates = hand_info(&db, &st, ME).remove(0).gates;
        for c in conditions_on_play(card) {
            let ok_without = match c {
                // Known only while the card resolves.
                Condition::Did { .. } | Condition::BoundHas { .. } => true,
                Condition::CountAtLeast { count_at_least } => {
                    matches!(count_at_least.select, Selector::Ref(_) | Selector::Bound(_))
                }
                // "Otherwise": the condition itself has the gate.
                Condition::Not { .. } => true,
                // Severed Ties "If this card's cost is 3": met from the moment it is drawn.
                Condition::CostEq { .. } => true,
                _ => false,
            };
            let json = serde_json::to_value(c).unwrap();
            let key = json.as_object().unwrap().keys().next().unwrap().clone();
            // Artifact counts have a kind of their own.
            let gate = gates
                .iter()
                .find(|g| g.kind == key || (key == "amountAtLeast" && g.kind == "artifacts"));
            if gate.is_none_or(|g| g.met && !g.glow) && !ok_without {
                without.insert(format!("{id} {}: {key}", card.name()));
            }
            seen.insert(format!("{id} {key}"));
        }
    }
    assert!(
        without.is_empty(),
        "these can't turn yellow; add their condition to `push_evaluated` in info.rs: {without:#?}"
    );
    // The walk above does see them, in every place where a condition can stand.
    for known in [
        "11153310 leaderTakenDamageThisTurn", // if
        "11144110 costLte",                   // when, on an effect
        "11023310 engagedClueAmuletThisTurn", // if, after another effect
    ] {
        assert!(seen.contains(known), "{known} not found");
    }
}

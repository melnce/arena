//! `Event::Combat`: the numbers two followers fight with, right before the damage. The client shows them, because a
//! follower that dies in the fight is never seen with what the attack gave it.

use arena_engine::event::{Event, EventTarget, Fighter};
use arena_engine::{
    apply, legal_actions, new_game, policy_rng, Action, AttackTarget, CardDb, First, GameConfig,
    PlayerId, Slot, State,
};

mod common;
use common::*;

const A: PlayerId = PlayerId::A;
const B: PlayerId = PlayerId::B;

const BERGENT: &str = "11134110"; // 5/5, three Onion Patches; evolved: Crest, Snowmen get +1/+0 when they attack
const ONION: &str = "90032110"; // 1/1
const MONK: &str = "11061120"; // 4/4, Strike: +2/+2 and Barrier
const ARMES: &str = "10654110"; // 10/10, Clash: destroy the opposing follower
const EUSTACE: &str = "10472110"; // 5/4, Clash: 3 damage to the opposing follower
const VANILLA: &str = "88001110"; // 2/2
const TANK: &str = "89500001"; // 2/10

fn attack(db: &CardDb, st: &mut State, attacker: u8, target: AttackTarget) -> Vec<Event> {
    let attacker = Slot(attacker);
    apply(db, st, Action::Attack { attacker, target }).expect("attack")
}

fn at(slot: u8) -> AttackTarget {
    AttackTarget::Slot(Slot(slot))
}

fn fighter(player: PlayerId, slot: u8, attack: i32, defense: i32) -> Fighter {
    Fighter {
        player,
        slot: Slot(slot),
        attack,
        defense,
    }
}

/// The two who fight, and the damage that follows at once.
fn blow(events: &[Event]) -> Option<(Fighter, Option<Fighter>, EventTarget, i32)> {
    let i = events
        .iter()
        .position(|e| matches!(e, Event::Combat { .. }))?;
    match events[i..] {
        [Event::Combat { attacker, defender }, Event::Damage { target, amount, .. }, ..] => {
            Some((attacker, defender, target, amount))
        }
        _ => panic!("{:?}", &events[i..]),
    }
}

#[test]
fn a_snowman_fights_with_what_the_crest_gives_it() {
    let db = load_db();
    let mut st = started(&db, 1);
    give_pp(&mut st, A, 6, 10);
    play_id(&db, &mut st, A, BERGENT);
    set_round(&mut st, A, 5);
    st.player_mut(A).ep = 1;
    let (slot, super_evolve) = (Slot(0), false);
    apply(&db, &mut st, Action::Evolve { slot, super_evolve }).expect("evolve");
    put_field(&db, &mut st, B, TANK);

    let events = attack(&db, &mut st, 1, at(0));
    assert_eq!(
        blow(&events),
        Some((
            fighter(A, 1, 2, 1),
            Some(fighter(B, 0, 2, 10)),
            EventTarget::Slot(B, Slot(0)),
            2
        ))
    );
    let patches = st.player(A).field.iter().flatten();
    assert_eq!(patches.filter(|c| c.card == cid(ONION)).count(), 2);
}

#[test]
fn a_strike_counts_too_and_a_leader_brings_no_numbers() {
    let db = load_db();
    let mut st = started(&db, 1);
    put_field(&db, &mut st, A, MONK);
    let events = attack(&db, &mut st, 0, AttackTarget::Leader);
    assert_eq!(
        blow(&events),
        Some((fighter(A, 0, 6, 6), None, EventTarget::Leader(B), 6))
    );
}

#[test]
fn an_attack_that_a_clash_has_ended_has_no_blow() {
    // Under the old rules whoever has 0 defense by then is still on the field.
    for db in [load_db(), with_rules_before_2026_12_24(load_db())] {
        for clash in [ARMES, EUSTACE] {
            for (mine, theirs) in [(clash, VANILLA), (VANILLA, clash)] {
                let mut st = started(&db, 1);
                put_field(&db, &mut st, A, mine);
                put_field(&db, &mut st, B, theirs);
                let events = attack(&db, &mut st, 0, at(0));
                assert_eq!(blow(&events), None, "{mine} attacks {theirs}");
                assert_eq!(field_count(&st, A) + field_count(&st, B), 1);
            }
        }
    }
}

/// In random games every attack has one blow at most, on the target it was declared on, and nothing else has any.
#[test]
fn one_blow_for_each_attack() {
    let db = load_db();
    let decks = ["rune-spell", "dragon-aggro", "abyss-midrange"]
        .map(|id| load_deck_file(format!("oracle/decks/s11-{id}.json")));
    let mut blows = 0;
    for seed in 0..90 {
        let cfg = GameConfig {
            seed,
            deck_a: decks[seed as usize % 3].clone(),
            deck_b: decks[seed as usize / 3 % 3].clone(),
            first: First::A,
            opening_hands: None,
        };
        let mut st = new_game(&db, cfg).unwrap();
        let mut policy = policy_rng(seed);
        loop {
            let legal = legal_actions(&db, &st);
            if legal.is_empty() {
                break;
            }
            let action = legal[policy.gen_range(legal.len() as u32) as usize].clone();
            let me = st.active;
            let events = apply(&db, &mut st, action.clone()).unwrap();
            let Some((attacker, defender, target, _)) = blow(&events) else {
                continue;
            };
            let Action::Attack { target: wanted, .. } = action else {
                panic!("seed {seed}: a blow after {action:?}");
            };
            assert_eq!(attacker.player, me, "seed {seed}");
            match (wanted, defender) {
                (AttackTarget::Leader, None) => {
                    assert_eq!(target, EventTarget::Leader(me.opponent()))
                }
                (AttackTarget::Slot(_), Some(d)) => {
                    assert_eq!(target, EventTarget::Slot(me.opponent(), d.slot))
                }
                other => panic!("seed {seed}: {other:?}"),
            }
            let all = events.iter().filter(|e| matches!(e, Event::Combat { .. }));
            assert_eq!(all.count(), 1, "seed {seed}");
            blows += 1;
        }
    }
    assert!(blows > 500, "{blows}");
}

//! `Event::Burn`: a card that finds the hand full. The client shows its owner which card it was; the position does
//! not tell, because everything else that is gone lies in the same cemetery.

use std::collections::HashSet;

use arena_engine::event::Event;
use arena_engine::{
    apply, legal_actions, new_game, policy_rng, Action, CardDb, CardId, First, GameConfig,
    PlayerId, Slot, State,
};

mod common;
use common::*;

const A: PlayerId = PlayerId::A;
const B: PlayerId = PlayerId::B;

const VANILLA: &str = "88001110"; // 2/2
const TANK: &str = "89500001"; // 2/10
const STORM: &str = "88001120";
const SAMMY: &str = "10832110"; // draw 2, the opponent draws 1
const THIEF: &str = "11121110"; // a Gold to the opponent's hand
const GOLD: &str = "90021350";
const SELWYN: &str = "10012120"; // Super-Evolve: return an enemy follower to hand

/// The draws (`+`) and the burns (`-`) in their order.
fn cards(events: &[Event]) -> Vec<(PlayerId, char, CardId)> {
    let card = |e: &Event| match *e {
        Event::Draw { player, card } => Some((player, '+', card)),
        Event::Burn { player, card } => Some((player, '-', card)),
        _ => None,
    };
    events.iter().filter_map(card).collect()
}

fn hand_of(db: &CardDb, st: &mut State, who: PlayerId, n: usize) {
    clear_hand(st, who);
    for _ in 0..n {
        put_hand(db, st, who, VANILLA);
    }
}

fn deck_of(db: &CardDb, st: &mut State, who: PlayerId, id: &str) {
    st.player_mut(who).deck.clear();
    for _ in 0..5 {
        put_deck(db, st, who, id);
    }
}

fn play_last(db: &CardDb, st: &mut State, who: PlayerId, id: &str) -> Vec<Event> {
    give_pp(st, who, 10, 10);
    let hand = put_hand(db, st, who, id);
    apply(db, st, Action::Play { hand }).unwrap()
}

#[test]
fn the_draw_of_a_turn_burns_when_the_hand_is_full() {
    let db = load_db();
    for (n, burns) in [(8, false), (9, true)] {
        let mut st = started(&db, 1);
        hand_of(&db, &mut st, B, n);
        deck_of(&db, &mut st, B, TANK);
        let events = apply(&db, &mut st, Action::EndTurn).unwrap();
        let mut want = vec![(B, '+', cid(TANK))];
        if burns {
            want.push((B, '-', cid(TANK)));
        }
        assert_eq!(cards(&events), want, "{n} cards in hand");
        assert_eq!(st.player(B).hand.len(), 9);
    }
}

#[test]
fn of_two_cards_only_the_one_that_finds_no_room_burns() {
    let db = load_db();
    let mut st = started(&db, 1);
    hand_of(&db, &mut st, A, 8);
    hand_of(&db, &mut st, B, 9);
    deck_of(&db, &mut st, A, TANK);
    deck_of(&db, &mut st, B, STORM);
    let events = play_last(&db, &mut st, A, SAMMY);
    assert_eq!(
        cards(&events),
        [
            (A, '+', cid(TANK)),
            (A, '+', cid(TANK)),
            (A, '-', cid(TANK)),
            (B, '+', cid(STORM)),
            (B, '-', cid(STORM)),
        ]
    );
}

#[test]
fn an_added_card_burns_without_a_draw() {
    let db = load_db();
    for (n, burns) in [(8, false), (9, true)] {
        let mut st = started(&db, 1);
        hand_of(&db, &mut st, B, n);
        let events = play_last(&db, &mut st, A, THIEF);
        let want: &[_] = if burns { &[(B, '-', cid(GOLD))] } else { &[] };
        assert_eq!(cards(&events), want, "{n} cards in hand");
    }
}

#[test]
fn a_returned_follower_burns_too() {
    let db = load_db();
    for (n, burns) in [(8, false), (9, true)] {
        let mut st = started(&db, 1);
        hand_of(&db, &mut st, B, n);
        put_field(&db, &mut st, B, TANK);
        let slot = Slot(put_field(&db, &mut st, A, SELWYN));
        set_round(&mut st, A, 7);
        st.player_mut(A).sep = 1;
        let super_evolve = true;
        let mut events = apply(&db, &mut st, Action::Evolve { slot, super_evolve }).unwrap();
        events.extend(apply(&db, &mut st, Action::Choose(0)).unwrap());
        let want: &[_] = if burns { &[(B, '-', cid(TANK))] } else { &[] };
        assert_eq!(cards(&events), want, "{n} cards in hand");
        assert_eq!(field_count(&st, B), 0);
    }
}

/// In random games the burned draws are the cards that went from the deck straight to the hidden removals.
#[test]
fn every_burned_draw_is_told_and_no_other() {
    let db = load_db();
    let decks = ["rune-spell", "dragon-aggro", "abyss-midrange"]
        .map(|id| load_deck_file(format!("oracle/decks/s11-{id}.json")));
    let mut burns = 0;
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
            let before = [A, B].map(|who| {
                let p = st.player(who);
                let deck: HashSet<u32> = p.deck.iter().map(|c| c.id).collect();
                (deck, p.hidden_removals.len())
            });
            let events = apply(&db, &mut st, action.clone()).unwrap();
            let told = cards(&events);
            for (who, (deck, n)) in [A, B].into_iter().zip(before) {
                let drawn = told.windows(2).filter(|w| w[1].1 == '-' && w[0].1 == '+');
                let mut got: Vec<CardId> = drawn
                    .filter(|w| w[1].0 == who && w[0].0 == who && w[0].2 == w[1].2)
                    .map(|w| w[1].2)
                    .collect();
                let p = st.player(who);
                let gone = p.hidden_removals[n..].iter().filter(|id| deck.contains(id));
                let mut want: Vec<CardId> = gone
                    .map(|id| p.cemetery.iter().find(|c| c.id == *id).unwrap().card)
                    .collect();
                got.sort();
                want.sort();
                assert_eq!(got, want, "seed {seed}: {action:?}");
                burns += got.len();
            }
        }
    }
    assert!(burns > 100, "{burns}");
}

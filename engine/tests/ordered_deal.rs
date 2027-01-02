//! A seed that keeps the order of the decks: the same cards come in the same order, whatever is played (`GameRng::Ordered`).

use arena_engine::{
    apply, determinize, is_ordered_seed, legal_actions, new_game, policy_rng, Action, CardDb,
    CardId, First, GameConfig, GameRng, Phase, PlayerId, State, ORDERED_SEED,
};
use std::collections::{BTreeMap, HashSet};

mod common;
use common::*;

/// They search their deck, put cards back or into it, and draw more than one a turn.
const DECKS: [&str; 4] = [
    "oracle/decks/s11-rune-spell.json",
    "oracle/decks/elf-neanisu2.json",
    "oracle/decks/s11-forest-combo.json",
    "oracle/decks/s11-abyss-midrange.json",
];

fn ordered(n: u64) -> u64 {
    n << 24 | ORDERED_SEED
}

fn game(db: &CardDb, deck: &[CardId], seed: u64) -> State {
    let cfg = GameConfig {
        seed,
        deck_a: deck.to_vec(),
        deck_b: deck.to_vec(),
        first: First::A,
        opening_hands: None,
    };
    new_game(db, cfg).unwrap()
}

fn swap(db: &CardDb, state: &mut State, swap: [bool; 4]) {
    apply(db, state, Action::MulliganConfirm { swap }).unwrap();
}

fn order(state: &State, who: PlayerId) -> Vec<u32> {
    state.player(who).deck.iter().map(|c| c.id).collect()
}

/// Both players keep their hands, then everything is played at random. Calls `look` before each action.
fn play(db: &CardDb, mut state: State, luck: u64, mut look: impl FnMut(&State, &Action, &State)) {
    let mut policy = policy_rng(luck);
    for _ in 0..2 {
        swap(db, &mut state, [false; 4]);
    }
    while !matches!(state.phase, Phase::Terminal) {
        let legal = legal_actions(db, &state);
        let action = legal[policy.gen_range(legal.len() as u32) as usize].clone();
        let before = state.clone();
        apply(db, &mut state, action.clone()).unwrap();
        look(&before, &action, &state);
    }
}

/// So many cards have gone into the deck of this player.
fn placed(state: &State, who: PlayerId) -> u32 {
    let GameRng::Ordered { placed, .. } = &state.rng else {
        panic!("another kind of luck");
    };
    placed[usize::from(who == PlayerId::B)]
}

/// The longest part of `cards` that has the order of `dealt`.
fn in_order(cards: &[u32], dealt: &[u32]) -> Vec<u32> {
    let place = |id: &u32| dealt.iter().position(|d| d == id);
    let mut best: Vec<Vec<u32>> = Vec::new();
    for (i, id) in cards.iter().enumerate() {
        let before = (0..i).filter(|&j| place(&cards[j]) < place(id));
        let mut line = before
            .max_by_key(|&j| best[j].len())
            .map_or(Vec::new(), |j| best[j].clone());
        line.push(*id);
        best.push(line);
    }
    best.into_iter().max_by_key(Vec::len).unwrap_or_default()
}

#[test]
fn the_same_cards_come_in_the_same_order_whatever_is_played() {
    let db = load_db();
    let (mut drawn, mut put_in) = (0, 0);
    for path in DECKS {
        let deck = load_deck_file(path);
        for n in 0..25 {
            let start = game(&db, &deck, ordered(n));
            let dealt = PlayerId::ALL.map(|who| order(&start, who));
            for luck in 0..4 {
                // They have been out of the deck and may have come back at another place.
                let mut moved: HashSet<u32> = HashSet::new();
                play(
                    &db,
                    start.clone(),
                    1000 * n + luck,
                    |before, action, after| {
                        for (who, dealt) in PlayerId::ALL.into_iter().zip(&dealt) {
                            let (was, is) = (order(before, who), order(after, who));
                            let into_it = placed(after, who) - placed(before, who);
                            moved.extend(was.iter().filter(|id| !is.contains(id)));
                            let still = |deck: &[u32]| -> Vec<u32> {
                                let kept = |id: &&u32| dealt.contains(id) && !moved.contains(id);
                                deck.iter().filter(kept).copied().collect()
                            };
                            // Nothing else changes its place, not even when cards go in.
                            let (now, same) = (still(&is), in_order(&still(&is), dealt));
                            assert!(
                                now.len() - same.len() <= into_it as usize,
                                "{path} {n} {luck}"
                            );
                            moved.extend(now.iter().filter(|id| !same.contains(id)));
                            put_in += into_it;
                            // The draw of a turn is the card on top.
                            let turn_begins =
                                matches!(action, Action::EndTurn) && after.active == who;
                            if turn_begins && into_it == 0 && was.len() == is.len() + 1 {
                                assert_eq!(was[1..], is[..], "{path} {n} {luck}");
                                drawn += 1;
                            }
                        }
                    },
                );
            }
        }
    }
    assert!(drawn > 2000, "{drawn}");
    assert!(put_in > 100, "{put_in}");
}

#[test]
fn another_opening_swap_leaves_the_other_deck_as_it_was_and_the_rest_of_your_own() {
    let db = load_db();
    let deck = load_deck_file(DECKS[3]);
    for n in 0..200 {
        let start = game(&db, &deck, ordered(n));
        let [yours, theirs] = PlayerId::ALL.map(|who| order(&start, who));
        let mut seen = HashSet::new();
        for mask in 0..16u32 {
            let yes = |card: u32| mask >> card & 1 == 1;
            let mut state = start.clone();
            swap(&db, &mut state, [yes(0), yes(1), yes(2), yes(3)]);
            let sent = mask.count_ones() as usize;
            let now: Vec<u32> = order(&state, PlayerId::A)
                .into_iter()
                .filter(|id| yours.contains(id))
                .collect();
            assert_eq!(
                now,
                yours[sent..],
                "the cards on top have come for those sent back"
            );
            swap(&db, &mut state, [true, false, true, false]);
            // Before the first turn of A nobody draws from the deck of B.
            let now = order(&state, PlayerId::B);
            let old: Vec<u32> = now
                .iter()
                .copied()
                .filter(|id| theirs.contains(id))
                .collect();
            assert_eq!(old, theirs[2..]);
            seen.insert(now);
        }
        assert_eq!(seen.len(), 1, "what A sends back is no matter of B");
    }
}

/// A deck in a fixed order is a shuffled deck: each card is as likely at each place, also one that has been put back.
#[test]
fn every_place_is_as_likely() {
    const GAMES: u32 = 12_000;
    let db = load_db();
    let deck = load_deck_file(DECKS[0]);
    let mut copies: BTreeMap<CardId, u32> = BTreeMap::new();
    for card in &deck {
        *copies.entry(*card).or_default() += 1;
    }
    let none = || {
        copies
            .keys()
            .map(|card| (*card, 0))
            .collect::<BTreeMap<_, _>>()
    };
    let (mut first, mut last, mut back) = (none(), none(), [0u32; 36]);
    for n in 0..GAMES {
        let seed = u64::from(n).wrapping_mul(0x9E37_79B9_7F4A_7C15);
        let mut state = game(&db, &deck, ordered(seed));
        let cards = &state.player(PlayerId::A).deck;
        *first.get_mut(&cards[0].card).unwrap() += 1;
        *last.get_mut(&cards[35].card).unwrap() += 1;
        let hand = state.player(PlayerId::A).hand[0].id;
        swap(&db, &mut state, [true, false, false, false]);
        let place = order(&state, PlayerId::A).iter().position(|&id| id == hand);
        back[place.expect("sent back")] += 1;
    }
    let chi2 = |counts: Vec<(u32, f64)>| -> f64 {
        let off = |(n, expected): (u32, f64)| (f64::from(n) - expected).powi(2) / expected;
        counts.into_iter().map(off).sum()
    };
    let games = f64::from(GAMES);
    let by_card = |counts: &BTreeMap<CardId, u32>| {
        let expected = |card| games * f64::from(copies[card]) / 40.0;
        chi2(
            counts
                .iter()
                .map(|(card, n)| (*n, expected(card)))
                .collect(),
        )
    };
    // One in 10,000 is above 45 with 16 kinds of cards, and above 75 with 36 places.
    assert!(copies.len() <= 17);
    assert!(by_card(&first) < 45.0, "{}: {first:?}", by_card(&first));
    assert!(by_card(&last) < 45.0, "{}: {last:?}", by_card(&last));
    let places = chi2(back.iter().map(|n| (*n, games / 36.0)).collect());
    assert!(places < 75.0, "{places}: {back:?}");
}

#[test]
fn any_other_seed_rolls_every_draw_and_the_bots_never_see_the_order() {
    let db = load_db();
    let deck = load_deck_file(DECKS[0]);
    let live = |state: &State| matches!(state.rng, GameRng::Live(_));
    for seed in (0..100_000).chain([u64::MAX, ORDERED_SEED + 1, ORDERED_SEED << 8]) {
        assert!(!is_ordered_seed(seed), "{seed}");
    }
    assert!(live(&game(&db, &deck, 7)));
    let state = game(&db, &deck, ordered(7));
    assert!(matches!(state.rng, GameRng::Ordered { .. }));
    // A bot thinks in a copy with luck of its own.
    for who in PlayerId::ALL {
        assert!(live(&determinize(&state, who, 1)));
    }
}

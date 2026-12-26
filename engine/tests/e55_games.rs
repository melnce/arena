//! E55 in whole random games: only copies that differ change a game, and a replay draws the same copies.

use arena_engine::trace::Pick;
use arena_engine::{
    apply, from_neutral, hash, legal_actions, new_game, policy_rng, snapshot_json, to_neutral,
    Action, CardDb, CardId, First, GameConfig, GameRng, OpeningHands, Phase, PlayerId, State,
};

mod common;
use common::*;

const A: PlayerId = PlayerId::A;
const B: PlayerId = PlayerId::B;

/// Decks that put cards back, change cards in the deck, or copy them from there.
const DECKS: [&str; 5] = [
    "engine/tests/fixtures/decks/set11-rune.json",
    "oracle/decks/s11-rune-spell.json",
    "oracle/decks/elf-neanisu2.json",
    "oracle/decks/s11-forest-combo.json",
    "oracle/decks/wgp-forest-tempo.json",
];

/// Nothing in these decks changes a card before it is drawn. Only the mulligan puts cards back.
const PLAIN_DECKS: [&str; 2] = [
    "oracle/decks/s11-abyss-midrange.json",
    "oracle/decks/wgp-dragon-ramp.json",
];

/// The rule before E55: the oldest copy.
fn as_recorded() -> CardDb {
    let mut db = load_db();
    db.as_recorded.oldest_copy_drawn = true;
    db
}

fn game(db: &CardDb, deck: &[CardId], seed: u64, opening_hands: Option<OpeningHands>) -> State {
    let cfg = GameConfig {
        seed,
        deck_a: deck.to_vec(),
        deck_b: deck.to_vec(),
        first: First::A,
        opening_hands,
    };
    new_game(db, cfg).unwrap()
}

fn names_a_copy(picks: &[Pick]) -> bool {
    picks.iter().any(|p| p.copy.unwrap_or(0) > 0)
}

fn random_action(
    db: &CardDb,
    st: &State,
    policy: &mut arena_engine::Xoshiro256ss,
) -> Option<Action> {
    let legal = legal_actions(db, st);
    let i = policy.gen_range(legal.len().max(1) as u32) as usize;
    legal.get(i).cloned()
}

/// As long as no copy differs from the oldest of its card, a game is the same as before the fix, card for card. With
/// plain decks that is the whole game.
#[test]
fn only_copies_that_differ_change_a_game() {
    let (db, old) = (load_db(), as_recorded());
    let mut parted = 0;
    for path in DECKS.into_iter().chain(PLAIN_DECKS) {
        let deck = load_deck_file(path);
        for seed in 0..60 {
            let (mut now, mut then) = (game(&db, &deck, seed, None), game(&old, &deck, seed, None));
            let mut policy = policy_rng(seed);
            while let Some(action) = random_action(&db, &now, &mut policy) {
                apply(&db, &mut now, action.clone()).unwrap();
                apply(&old, &mut then, action).unwrap();
                if names_a_copy(&now.picks) {
                    assert!(!PLAIN_DECKS.contains(&path), "{path} seed {seed}");
                    parted += 1;
                    break;
                }
                assert_eq!(now.picks, then.picks, "{path} seed {seed}");
                assert_eq!(hash(&now), hash(&then), "{path} seed {seed}");
            }
        }
    }
    assert!(parted > 20, "{parted}");
}

/// Whole random games through the JSON of a trace.
#[test]
fn a_replay_draws_the_same_copies() {
    let db = load_db();
    let mut named = 0;
    for path in DECKS {
        let deck = load_deck_file(path);
        for seed in 0..60 {
            let mut live = game(&db, &deck, seed, None);
            let hand = |p| live.player(p).hand.iter().map(|c| c.card).collect();
            let opening = OpeningHands {
                a: hand(A),
                b: hand(B),
            };
            let mut replay = game(&db, &deck, seed, Some(opening));
            let mut policy = policy_rng(seed);
            while let Some(action) = random_action(&db, &live, &mut policy) {
                let log = serde_json::to_string(&to_neutral(&live, &action)).unwrap();
                apply(&db, &mut live, action).unwrap();
                named += usize::from(names_a_copy(&live.picks));
                let rng = serde_json::to_string(&live.picks).unwrap();
                replay.rng = GameRng::scripted(serde_json::from_str(&rng).unwrap(), seed);
                let action = from_neutral(&replay, &serde_json::from_str(&log).unwrap()).unwrap();
                apply(&db, &mut replay, action).unwrap_or_else(|e| panic!("{path} {seed}: {e}"));
                let (got, want) = (snapshot_json(&replay), snapshot_json(&live));
                assert_eq!(
                    arena_engine::replay_state_diff(&got, &want),
                    None,
                    "{path} {seed} {rng}"
                );
                if matches!(live.phase, Phase::Terminal) {
                    break;
                }
            }
        }
    }
    assert!(named > 100, "{named}");
}

/// `search_key` seeds the bot's re-rolls and hashes the recorded picks: a pick without a copy has to look as before.
#[test]
fn a_pick_without_a_copy_hashes_as_before() {
    let pick: Pick = serde_json::from_str(r#"{"what":"draw","chose":"10131320"}"#).unwrap();
    assert_eq!(
        format!("{pick:?}"),
        r#"Pick { what: Draw, among: None, chose: Id("10131320") }"#
    );
    assert_eq!(
        serde_json::to_string(&pick).unwrap(),
        r#"{"what":"draw","chose":"10131320"}"#
    );
}

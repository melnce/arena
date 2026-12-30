//! E56 — evolving is "given + attack or defense", and a played spell does not count itself for its
//! own Necromancy. Both were seen in ranked games of 26 December 2026.

use arena_engine::{
    apply, hash, legal_actions, new_game, policy_rng, Action, CardDb, CardId, First, GameConfig,
    Phase, PlayerId, Slot, State,
};

mod common;
use common::*;

const A: PlayerId = PlayerId::A;
const B: PlayerId = PlayerId::B;

const RUFLET: &str = "10812110";
const TIA: &str = "10814120";
const FAIRY: &str = "90011110";
const EVE: &str = "90014110";
const SNOWMAN: &str = "90001120";
const EUDIE: &str = "10874120";
const HARK: &str = "10753310";
const ELD_SIGHT: &str = "10651310";
const GREMORY: &str = "11054120";
const VANILLA: &str = "88001110";
/// "Destroy a random follower with the highest attack."
const PUNISHMENT: &str = "11162310";

/// The rules of a match recorded before E56.
fn as_recorded() -> CardDb {
    let mut db = load_db();
    db.as_recorded.rules_before_2026_12_27 = true;
    db
}

fn evolve(db: &CardDb, st: &mut State, slot: u8, super_evolve: bool) {
    let me = st.active;
    if st.player(me).turns_taken < 7 {
        set_round(st, me, 7);
    }
    st.player_mut(me).evolved_this_turn = false;
    let action = Action::Evolve {
        slot: Slot(slot),
        super_evolve,
    };
    apply(db, st, action).expect("evolve");
}

fn board(st: &State, who: PlayerId) -> Vec<(String, i32, i32)> {
    let f = st.player(who).field.iter().flatten();
    f.map(|c| (c.card.as_str().to_string(), c.attack, c.defense))
        .collect()
}

fn count(st: &State, who: PlayerId, id: &str) -> usize {
    board(st, who).iter().filter(|c| c.0 == id).count()
}

/// The board of the ranked game, before Ruflet evolves: she stands beside a Frosty Snowman.
fn ruflet_and_snowman(db: &CardDb) -> State {
    let mut st = started(db, 56);
    put_field(db, &mut st, A, RUFLET);
    put_field(db, &mut st, A, SNOWMAN);
    st
}

#[test]
fn ruflet_summons_her_fairy_when_she_evolves() {
    let db = load_db();
    for (super_evolve, n) in [(false, 4), (true, 5)] {
        let mut st = ruflet_and_snowman(&db);
        evolve(&db, &mut st, 0, super_evolve);
        let want = [(RUFLET, n, n), (SNOWMAN, 1, 1), (FAIRY, 1, 1)];
        assert_eq!(
            board(&st, A),
            want.map(|(c, a, d)| (c.to_string(), a, d)),
            "super {super_evolve}"
        );
    }
    let old = as_recorded();
    let mut st = ruflet_and_snowman(&old);
    evolve(&old, &mut st, 0, false);
    assert_eq!(count(&st, A, FAIRY), 0, "recorded before E56");
}

/// "Once on each of your turns": the evolution and Tia's enhance give one Fairy together, in either order.
#[test]
fn evolving_and_a_buff_are_once_a_turn_together() {
    let db = load_db();
    for evolve_first in [true, false] {
        let mut st = ruflet_and_snowman(&db);
        clear_hand(&mut st, A);
        if evolve_first {
            evolve(&db, &mut st, 0, false);
        }
        give_pp(&mut st, A, 4, 7);
        play_id(&db, &mut st, A, TIA);
        if !evolve_first {
            evolve(&db, &mut st, 0, false);
        }
        assert_eq!(count(&st, A, FAIRY), 1, "evolve first {evolve_first}");
        assert_eq!(field_atk(&st, A, RUFLET), Some(5));
    }
}

#[test]
fn tia_adds_eve_when_she_evolves() {
    let db = load_db();
    let mut st = started(&db, 57);
    clear_hand(&mut st, A);
    put_field(&db, &mut st, A, TIA);
    evolve(&db, &mut st, 0, false);
    assert!(hand_has(&st, A, EVE));
}

/// An evolution by an ability gives the same +2/+2.
#[test]
fn evolved_by_an_ability_counts_too() {
    let db = load_db();
    let mut st = started(&db, 58);
    put_field(&db, &mut st, A, RUFLET);
    let eudie = put_field(&db, &mut st, A, EUDIE);
    evolve(&db, &mut st, eudie, false);
    drain_choice(&db, &mut st);
    assert_eq!(field_atk(&st, A, RUFLET), Some(4), "evolved by Eudie");
    assert_eq!(count(&st, A, FAIRY), 1);
}

#[test]
fn a_full_field_has_no_room_for_the_fairy() {
    let db = load_db();
    let mut st = started(&db, 59);
    put_field(&db, &mut st, A, RUFLET);
    for _ in 0..4 {
        put_field(&db, &mut st, A, VANILLA);
    }
    evolve(&db, &mut st, 0, false);
    assert_eq!(count(&st, A, FAIRY), 0);
    assert_eq!(field_count(&st, A), 5);
}

/// Plays a spell with so many shadows; returns (shadows, own leader, enemy leader) afterwards.
fn spell_with(db: &CardDb, spell: &str, shadows: i32) -> (i32, i32, i32) {
    let mut st = started(db, 60);
    clear_hand(&mut st, A);
    for _ in 0..3 {
        put_field(db, &mut st, B, VANILLA);
    }
    st.player_mut(A).leader_defense = 10;
    st.player_mut(B).leader_defense = 16;
    st.player_mut(A).shadows = shadows;
    give_pp(&mut st, A, 3, 4);
    play_id(db, &mut st, A, spell);
    drain_choice(db, &mut st);
    (st.player(A).shadows, leader_def(&st, A), leader_def(&st, B))
}

/// Ranked game: five shadows, Hark to the Night Song, Necromancy (6). The counter goes to six and stays there,
/// the leader stays at 16.
#[test]
fn a_spell_does_not_count_itself_for_its_necromancy() {
    let db = load_db();
    assert_eq!(spell_with(&db, HARK, 5), (6, 10, 16));
    assert_eq!(spell_with(&db, HARK, 6), (1, 10, 14));
    assert_eq!(
        spell_with(&db, HARK, 20),
        (15, 10, 14),
        "seen in a ranked game"
    );
    assert_eq!(spell_with(&db, ELD_SIGHT, 3), (4, 10, 16));
    assert_eq!(spell_with(&db, ELD_SIGHT, 4), (1, 12, 16));
    let old = as_recorded();
    assert_eq!(
        spell_with(&old, HARK, 5),
        (0, 10, 14),
        "recorded before E56"
    );
    assert_eq!(spell_with(&old, ELD_SIGHT, 3), (0, 12, 16));
}

/// Official Q&A `11054120` and FAQ: Last Words count the follower that died and the spell that killed it.
#[test]
fn last_words_still_count_the_dead_and_the_spell() {
    let db = load_db();
    let mut st = started(&db, 61);
    clear_hand(&mut st, A);
    put_field(&db, &mut st, A, GREMORY);
    st.player_mut(A).shadows = 0;
    give_pp(&mut st, A, 2, 4);
    play_id(&db, &mut st, A, PUNISHMENT);
    assert!(!field_has(&st, A, GREMORY));
    assert_eq!(
        st.player(A).shadows,
        0,
        "one for the spell, one for Gremory, two paid"
    );
    assert_eq!(st.player(A).hand.len(), 1, "Necromancy (2) - Draw a card");
}

/// Tia, Hark to the Night Song, and two decks with neither.
const DECKS: [&str; 5] = [
    "oracle/decks/s11-forest-tempo.json",
    "oracle/decks/wgp-forest-tempo.json",
    "oracle/decks/s11-abyss-midrange.json",
    "oracle/decks/s11-dragon-fennie.json",
    "oracle/decks/s11-rune-spell.json",
];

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

/// 0 = evolves Ruflet or Tia, 1 = plays a spell that lacks one shadow for its Necromancy.
fn changed_by_e56(st: &State, action: &Action) -> Option<usize> {
    let me = st.player(st.active);
    match action {
        Action::Evolve { slot, .. } => {
            let id = st.field_inst(st.active, slot.0)?.card;
            [RUFLET, TIA].contains(&id.as_str().as_ref()).then_some(0)
        }
        Action::Play { hand, .. } => {
            let price = match me.hand[*hand as usize].card.as_str().as_ref() {
                HARK => 6,
                ELD_SIGHT => 4,
                _ => return None,
            };
            (me.shadows + 1 == price).then_some(1)
        }
        _ => None,
    }
}

/// Random games under both rules at once: where they part, it is always one of the two.
#[test]
fn nothing_else_changes_a_game() {
    let (db, old) = (load_db(), as_recorded());
    let mut parted = [0, 0];
    for path in DECKS {
        let deck = load_deck_file(path);
        for seed in 0..60 {
            let (mut now, mut then) = (game(&db, &deck, seed), game(&old, &deck, seed));
            let mut policy = policy_rng(seed);
            while !matches!(now.phase, Phase::Terminal) {
                let legal = legal_actions(&db, &now);
                let action = legal[policy.gen_range(legal.len() as u32) as usize].clone();
                let cause = changed_by_e56(&now, &action);
                apply(&db, &mut now, action.clone()).unwrap();
                apply(&old, &mut then, action).unwrap();
                if hash(&now) != hash(&then) {
                    parted[cause.unwrap_or_else(|| panic!("{path} seed {seed}"))] += 1;
                    break;
                }
            }
        }
    }
    assert!(parted.iter().all(|n| *n > 5), "{parted:?}");
}

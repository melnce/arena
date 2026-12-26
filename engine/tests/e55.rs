//! E55 — every copy in the deck is as likely as any other.
//!
//! A draw (and the other deck rolls of an id) takes the rolled copy. Copies that
//! are equal in everything that matters for a card in the deck collapse to the
//! first one, so a match whose copies do not differ stays bit for bit what it
//! was. `AsRecorded.oldest_copy_drawn` restores the pre-E55 "oldest copy" rule.

use arena_engine::card::VarKey;
use arena_engine::{
    apply, hash, Action, CardDb, CardInstance, GameRng, Illegal, Pick, PickChose, PickWhat,
    PlayerId, State,
};

mod common;
use common::*;

const HART: &str = "10714120";
const MOELLE: &str = "10811130";
const TETRA: &str = "10834110";
const DARIA: &str = "11134120";
const SEARCH: &str = "88001610";
const RANDOM_FROM: &str = "89201120";
const VANILLA: &str = "88001110";

fn buffed_hart(db: &CardDb, st: &mut State) -> CardInstance {
    let card = db.card(cid(HART)).expect("hart");
    let mut inst = CardInstance::from_card(card, st.alloc_id());
    inst.attack += 1;
    inst.defense += 1;
    inst.max_defense += 1;
    inst
}

/// Deck: one Thestae-buffed Hart, then Moelle returns a printed copy and draws.
fn moelle_ready(db: &CardDb, seed: u64) -> State {
    let mut st = started(db, seed);
    let me = PlayerId::A;
    let buffed = buffed_hart(db, &mut st);
    st.player_mut(me).deck.clear();
    st.player_mut(me).deck.push(buffed);
    st.player_mut(me).hand.clear();
    put_hand(db, &mut st, me, HART);
    give_pp(&mut st, me, 1, 1);
    st
}

fn play_moelle(db: &CardDb, st: &mut State) {
    play_id(db, st, PlayerId::A, MOELLE);
    drain_choice(db, st);
}

fn hart_in_hand_attack(st: &State) -> Option<i32> {
    st.player(PlayerId::A)
        .hand
        .iter()
        .find(|c| c.card.as_str() == HART)
        .map(|c| c.attack)
}

fn contents_eq(a: &CardInstance, b: &CardInstance) -> bool {
    a.card == b.card
        && a.cost == b.cost
        && a.base_cost == b.base_cost
        && a.attack == b.attack
        && a.defense == b.defense
        && a.max_defense == b.max_defense
        && a.vars == b.vars
        && a.spellboost_count == b.spellboost_count
        && a.skybound == b.skybound
        && a.countdown == b.countdown
        && a.evolved == b.evolved
}

fn zone_contents_eq(a: &[CardInstance], b: &[CardInstance]) -> bool {
    a.len() == b.len() && a.iter().zip(b).all(|(x, y)| contents_eq(x, y))
}

/// Test 1: two copies that differ; each is drawn in 45–55% of 4,000 seeds.
/// With `oldest_copy_drawn` the oldest (buffed) copy is always taken.
#[test]
fn return_to_deck_then_draw_any_copy() {
    let db = load_db();
    let template = moelle_ready(&db, 104);
    let mut oldest = 0u32;
    let mut returned = 0u32;
    for seed in 0u64..4_000 {
        let mut st = template.clone();
        st.rng = GameRng::live(seed);
        play_moelle(&db, &mut st);
        match hart_in_hand_attack(&st) {
            Some(6) => oldest += 1,
            Some(5) => returned += 1,
            other => panic!("unexpected drawn Hart attack {other:?} seed={seed}"),
        }
    }
    let n = (oldest + returned) as f64;
    let p_old = oldest as f64 / n * 100.0;
    let p_new = returned as f64 / n * 100.0;
    eprintln!("e55 draw copies: oldest={p_old:.2}% returned={p_new:.2}% ({oldest}/{returned})");
    assert!(
        (45.0..=55.0).contains(&p_old) && (45.0..=55.0).contains(&p_new),
        "each copy 45–55% over 4000 seeds; oldest={p_old:.2}% returned={p_new:.2}% ({oldest}/{returned})"
    );

    let mut rec = load_db();
    rec.as_recorded.oldest_copy_drawn = true;
    let template = moelle_ready(&rec, 104);
    for seed in 0u64..4_000 {
        let mut st = template.clone();
        st.rng = GameRng::live(seed);
        play_moelle(&rec, &mut st);
        assert_eq!(
            hart_in_hand_attack(&st),
            Some(6),
            "oldest_copy_drawn always takes the oldest (buffed) copy, seed={seed}"
        );
        let left = st
            .player(PlayerId::A)
            .deck
            .iter()
            .find(|c| c.card.as_str() == HART)
            .map(|c| c.attack);
        assert_eq!(left, Some(5), "printed copy stays in the deck, seed={seed}");
    }
}

fn daria_ready(db: &CardDb) -> State {
    let mut st = started(db, 11_400);
    let me = PlayerId::A;
    st.player_mut(me).hand.clear();
    st.player_mut(me).deck.clear();
    for _ in 0..2 {
        put_deck(db, &mut st, me, TETRA);
    }
    for _ in 0..27 {
        put_deck(db, &mut st, me, VANILLA);
    }
    let pos = put_hand(db, &mut st, me, TETRA);
    let h = &mut st.player_mut(me).hand[pos as usize];
    h.spellboost_count = 12;
    h.vars.insert(VarKey::X, 12);
    st
}

fn play_daria(db: &CardDb, st: &mut State) {
    give_pp(st, PlayerId::A, 12, 12);
    let h = put_hand(db, st, PlayerId::A, DARIA);
    play(db, st, h);
    drain_choice(db, st);
}

/// Test 2: after Daria, the 12-boost Tetra is among the six drawn about as
/// often as each of the two new copies, and then has 18 boosts.
#[test]
fn daria_boosted_tetra_as_likely_as_new_copies() {
    let db = load_db();
    let template = daria_ready(&db);
    let mut boosted = 0u32;
    let mut new_copies = 0u32;
    const N: u32 = 20_000;
    for seed in 0u64..N as u64 {
        let mut st = template.clone();
        st.rng = GameRng::live(seed.wrapping_add(1));
        play_daria(&db, &mut st);
        let tetras: Vec<&CardInstance> = st
            .player(PlayerId::A)
            .hand
            .iter()
            .filter(|c| c.card.as_str() == TETRA)
            .collect();
        for t in &tetras {
            let x = t.vars.get(&VarKey::X).copied().unwrap_or(0);
            if t.spellboost_count == 18 || x == 18 {
                boosted += 1;
                assert_eq!(
                    t.spellboost_count, 18,
                    "boosted Tetra then has 18 Spellboosts"
                );
            } else if t.spellboost_count == 6 || x == 6 {
                new_copies += 1;
            }
        }
    }
    let p_boost = boosted as f64 / N as f64 * 100.0;
    let p_each_new = (new_copies as f64 / 2.0) / N as f64 * 100.0;
    eprintln!("e55 daria: boosted {p_boost:.2}% each-new {p_each_new:.2}% (boosted={boosted} new={new_copies})");
    assert!(
        (p_boost - p_each_new).abs() <= 1.5
            && (p_boost - 20.0).abs() <= 1.5
            && (p_each_new - 20.0).abs() <= 1.5,
        "boosted {p_boost:.2}% each-new {p_each_new:.2}% (want ~20 ± 1.5); boosted={boosted} new={new_copies}"
    );
}

/// Test 3: live draw of differing copies, replay of the recorded picks, same
/// hand and deck. At least 50 of the picks carry `copy`.
#[test]
fn live_draw_replay_names_the_copy() {
    let db = load_db();
    let mut with_copy = 0u32;
    for seed in 0u64..300 {
        let mut live = moelle_ready(&db, seed.wrapping_add(1));
        let before = live.clone();
        play_moelle(&db, &mut live);
        let picks = live.picks.clone();
        with_copy += picks.iter().filter(|p| p.copy.unwrap_or(0) > 0).count() as u32;
        let mut replay = before.clone();
        replay.rng = GameRng::scripted(picks, seed);
        play_moelle(&db, &mut replay);
        assert_eq!(hash(&live), hash(&replay), "seed={seed}");
        assert!(
            zone_contents_eq(
                &live.player(PlayerId::A).hand,
                &replay.player(PlayerId::A).hand
            ),
            "hand seed={seed}"
        );
        assert!(
            zone_contents_eq(
                &live.player(PlayerId::A).deck,
                &replay.player(PlayerId::A).deck
            ),
            "deck seed={seed}"
        );
    }
    assert!(
        with_copy >= 50,
        "at least 50 recorded draws should name copy; got {with_copy}"
    );
}

fn hart_draw_pick(copy: Option<u8>) -> Pick {
    Pick {
        what: PickWhat::Draw,
        among: None,
        chose: PickChose::Id(HART.into()),
        copy,
    }
}

/// Test 4: a log without `copy` takes the first copy; `copy: 7` is refused.
#[test]
fn scripted_copy_zero_is_first_copy_seven_is_illegal() {
    let db = load_db();
    let mut st = moelle_ready(&db, 7);
    st.rng = GameRng::scripted(vec![hart_draw_pick(None)], 7);
    play_moelle(&db, &mut st);
    assert_eq!(
        hart_in_hand_attack(&st),
        Some(6),
        "a pick without copy takes the first (oldest) copy"
    );

    let mut st = moelle_ready(&db, 7);
    st.rng = GameRng::scripted(vec![hart_draw_pick(Some(7))], 7);
    play_id(&db, &mut st, PlayerId::A, MOELLE);
    let err = apply(&db, &mut st, Action::Choose(0)).unwrap_err();
    match err {
        Illegal::OraclePickNotLegal(o) => {
            assert_eq!(o.what, PickWhat::Draw);
        }
        other => panic!("expected OraclePickNotLegal, got {other}"),
    }
}

fn two_differing_harts_deck(db: &CardDb, st: &mut State) {
    let me = PlayerId::A;
    let buffed = buffed_hart(db, st);
    st.player_mut(me).deck.clear();
    st.player_mut(me).deck.push(buffed);
    put_deck(db, st, me, HART);
}

/// Test 5a: summon from the deck (`randomFrom`) with differing copies.
#[test]
fn random_from_live_replay_differing_copies() {
    let db = load_db();
    db.require_supported(cid(RANDOM_FROM))
        .unwrap_or_else(|e| panic!("{RANDOM_FROM}: {e}"));
    let mut with_copy = 0u32;
    let mut oldest = 0u32;
    let mut printed = 0u32;
    for seed in 0u64..300 {
        let mut live = started(&db, seed.wrapping_add(9));
        two_differing_harts_deck(&db, &mut live);
        live.player_mut(PlayerId::A).hand.clear();
        give_pp(&mut live, PlayerId::A, 1, 1);
        let before = live.clone();
        play_id(&db, &mut live, PlayerId::A, RANDOM_FROM);
        let picks = live.picks.clone();
        with_copy += picks.iter().filter(|p| p.copy.unwrap_or(0) > 0).count() as u32;
        match live
            .player(PlayerId::A)
            .field
            .iter()
            .flatten()
            .find(|c| c.card.as_str() == HART)
            .map(|c| c.attack)
        {
            Some(6) => oldest += 1,
            Some(5) => printed += 1,
            other => panic!("summoned Hart attack {other:?} seed={seed}"),
        }
        let mut replay = before;
        replay.rng = GameRng::scripted(picks, seed);
        play_id(&db, &mut replay, PlayerId::A, RANDOM_FROM);
        assert_eq!(hash(&live), hash(&replay), "randomFrom seed={seed}");
        assert!(zone_contents_eq(
            live.player(PlayerId::A)
                .field
                .iter()
                .flatten()
                .cloned()
                .collect::<Vec<_>>()
                .as_slice(),
            replay
                .player(PlayerId::A)
                .field
                .iter()
                .flatten()
                .cloned()
                .collect::<Vec<_>>()
                .as_slice()
        ));
    }
    assert!(
        oldest > 50 && printed > 50,
        "both copies summoned; oldest={oldest} printed={printed}"
    );
    assert!(
        with_copy >= 50,
        "at least 50 randomFrom picks name copy; got {with_copy}"
    );
}

/// Test 5b: a deck search with differing copies.
#[test]
fn deck_search_live_replay_differing_copies() {
    let db = load_db();
    db.require_supported(cid(SEARCH))
        .unwrap_or_else(|e| panic!("{SEARCH}: {e}"));
    let mut with_copy = 0u32;
    let mut oldest = 0u32;
    let mut printed = 0u32;
    for seed in 0u64..300 {
        let mut live = started(&db, seed.wrapping_add(11));
        two_differing_harts_deck(&db, &mut live);
        live.player_mut(PlayerId::A).hand.clear();
        give_pp(&mut live, PlayerId::A, 1, 1);
        let before = live.clone();
        play_id(&db, &mut live, PlayerId::A, SEARCH);
        let picks = live.picks.clone();
        with_copy += picks.iter().filter(|p| p.copy.unwrap_or(0) > 0).count() as u32;
        match hart_in_hand_attack(&live) {
            Some(6) => oldest += 1,
            Some(5) => printed += 1,
            other => panic!("searched Hart attack {other:?} seed={seed}"),
        }
        let mut replay = before;
        replay.rng = GameRng::scripted(picks, seed);
        play_id(&db, &mut replay, PlayerId::A, SEARCH);
        assert_eq!(hash(&live), hash(&replay), "search seed={seed}");
        assert!(
            zone_contents_eq(
                &live.player(PlayerId::A).hand,
                &replay.player(PlayerId::A).hand
            ),
            "search hand seed={seed}"
        );
        assert!(
            zone_contents_eq(
                &live.player(PlayerId::A).deck,
                &replay.player(PlayerId::A).deck
            ),
            "search deck seed={seed}"
        );
    }
    assert!(
        oldest > 50 && printed > 50,
        "both copies searched; oldest={oldest} printed={printed}"
    );
    assert!(
        with_copy >= 50,
        "at least 50 search picks name copy; got {with_copy}"
    );
}

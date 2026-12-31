//! Set-10 identity golden: bit-identical state hashes, legal lists, v3 encodings,
//! and snapshot JSON on every ply of a fixed schedule of seeded random-legal games.
//!
//! Generated once on unmodified `main` (`ARENA_SET10_IDENTITY_WRITE=1`). The golden
//! freezes every enumerated input (deck stems, deck card lists + file hashes, seeds
//! and seat pairing). Verification reads **only** `golden.json` — never `POOLS.json`
//! or live deck files — so later PRs that add pools/decks cannot touch this gate.
//!
//! Release runtime target: < 60 s.
//!
//! Walk/digest helpers live in [`common::identity`] (shared with `set11_identity`).

use arena_engine::event::Event;
use arena_engine::{
    apply, legal_actions, new_game, policy_rng, Action, First, GameConfig, Phase, MAX_ACTIONS,
};

mod common;
use common::identity::*;
use common::*;

const GOLDEN_REL: &str = "engine/tests/fixtures/set10_identity/golden.json";
/// Games per (deck, seat): ≥ 8 as required; 32 decks × 2 seats × 8 = 512 ≥ 300.
const GAMES_PER_DECK_SEAT: u32 = 8;
const BASE_SEED: u64 = 10_010_000;

/// The cards the golden was recorded with (before the patch of 2026-11-26).
fn load_golden_db() -> arena_engine::CardDb {
    let mut db = load_db();
    overlay_recorded_after_20260929(&mut db);
    db
}

fn golden_path() -> std::path::PathBuf {
    repo_root().join(GOLDEN_REL)
}

fn all_stems_from_pools() -> Vec<String> {
    pool_stems("all")
}

fn write_set10_golden(db: &arena_engine::CardDb) -> GoldenFile {
    let stems = all_stems_from_pools();
    let sources: Vec<DeckSource> = stems.iter().map(|s| oracle_deck_source(s)).collect();
    write_golden(
        db,
        &sources,
        GAMES_PER_DECK_SEAT,
        BASE_SEED,
        format!(
            "ARENA_SET10_IDENTITY_WRITE=1 cargo test --release --test set10_identity -- --nocapture \
             on unmodified main (reads POOLS.json pool \"all\" once; freezes decks+seeds into {GOLDEN_REL})"
        ),
        "ARENA_SET10_IDENTITY_SHA",
    )
}

#[test]
fn set10_identity_golden() {
    // Part 1: recording switches on → byte-identical to the committed golden
    // (crest Countdown before SoT, and turn-boundary deaths after the turn
    // passes — matching the tree that wrote the golden). Overlay 2026-11-26
    // recording-time cards (Wolfraud in forest-pool, …) without the 2026-09-29
    // overlay — this golden was recorded after 09-29, before the 11-26 patch.
    let db = with_boundary_deaths_as_recorded(with_crest_turn_start_as_recorded(load_golden_db()));
    let path = golden_path();
    let write = std::env::var("ARENA_SET10_IDENTITY_WRITE")
        .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
        .unwrap_or(false);

    let start = std::time::Instant::now();
    if write {
        // Writes must use the same recording-order switches the golden was
        // built under; do not regenerate under the new defaults.
        let golden = write_set10_golden(&db);
        save_golden(&path, &golden);
        eprintln!(
            "set10_identity WRITE ok: {} decks, {} games, schedule={}, elapsed={:.2}s → {}",
            golden.decks.len(),
            golden.games.len(),
            golden.schedule_digest,
            start.elapsed().as_secs_f64(),
            path.display()
        );
        return;
    }

    let golden = load_golden(&path);
    verify_golden(&db, &golden, GAMES_PER_DECK_SEAT, BASE_SEED);
    let elapsed = start.elapsed().as_secs_f64();
    eprintln!(
        "set10_identity VERIFY ok (crest switch on): {} decks, {} games (main_sha={}), elapsed={:.2}s",
        golden.decks.len(),
        golden.games.len(),
        golden.main_sha,
        elapsed
    );
    // Debug `cargo test` also runs this binary; the 60s gate is the release
    // step in ci.yml. Three tests in this file share the runner, so debug
    // wall time can cross 60s with the identity hashes still matching.
    #[cfg(not(debug_assertions))]
    assert!(
        elapsed < 60.0,
        "set10_identity exceeded 60s release budget: {elapsed:.2}s"
    );
}

/// Part 2: under the new crest turn-start default, digests match the golden
/// except games where a crest with a start-of-turn ability was lost to its
/// Countdown at a turn start (`CrestTurnStartCountdownLost`). That set must be
/// non-empty; every differing game must show the event.
#[test]
fn set10_identity_crest_turn_start_diffs() {
    // Live crest order, recording-time boundary deaths — only this rule differs
    // from the golden (which freezes both switches). Cards as recorded.
    let db_new = with_boundary_deaths_as_recorded(load_golden_db());
    let path = golden_path();
    let golden = load_golden(&path);

    let parsed: Vec<Vec<arena_engine::CardId>> = golden
        .decks
        .iter()
        .map(|d| parse_deck_cards(&d.cards))
        .collect();

    let mut differing: Vec<(usize, u64, CrestCountdownLostHit)> = Vec::new();
    let start = std::time::Instant::now();
    for (i, g) in golden.games.iter().enumerate() {
        let (digest, final_hash, hit) =
            play_digest_tracking(&db_new, g.seed, &parsed[g.deck_a], &parsed[g.deck_b], true);
        let digest_ok = hex_u64(digest) == g.digest;
        let hash_ok = hex_u64(final_hash) == g.final_hash;
        if digest_ok && hash_ok {
            assert!(
                hit.is_none(),
                "game {i} seed={}: identical digest but saw CrestTurnStartCountdownLost at {:?}",
                g.seed,
                hit
            );
            continue;
        }
        let hit = hit.unwrap_or_else(|| {
            panic!(
                "game {i} seed={}: digest differs without CrestTurnStartCountdownLost",
                g.seed
            )
        });
        differing.push((i, g.seed, hit));
    }
    assert!(
        !differing.is_empty(),
        "expected at least one golden game to differ under crest turn-start default"
    );
    eprintln!(
        "set10_identity crest-turn-start diffs: {} games (elapsed={:.2}s)",
        differing.len(),
        start.elapsed().as_secs_f64()
    );
    for (i, seed, hit) in &differing {
        eprintln!(
            "  game_id={i} seed={seed} event_ply={} crest={}",
            hit.ply, hit.crest_id
        );
    }
}

fn destroy_relative_to_turn_pass(events: &[Event]) -> Vec<&'static str> {
    events
        .iter()
        .filter_map(|e| match e {
            Event::Destroy { .. } => Some("Destroy"),
            Event::TurnStart { .. } => Some("TurnStart"),
            Event::Draw { .. } => Some("Draw"),
            _ => None,
        })
        .collect()
}

/// Part 3: with only the turn-boundary death rule different from the golden
/// (crest Countdown-before-SoT and the rules from before the review of
/// 2026-12-24 still on), the differing games are non-empty,
/// and in every one the first different action is an `end_turn` whose two
/// event lists disagree on where a `Destroy` stands relative to `TurnStart`
/// or the turn's `Draw`.
#[test]
fn set10_identity_boundary_death_diffs() {
    let db_golden =
        with_boundary_deaths_as_recorded(with_crest_turn_start_as_recorded(load_golden_db()));
    let db_live = with_crest_turn_start_as_recorded(with_rules_before_2026_12_24(load_golden_db()));
    let path = golden_path();
    let golden = load_golden(&path);
    let parsed: Vec<Vec<arena_engine::CardId>> = golden
        .decks
        .iter()
        .map(|d| parse_deck_cards(&d.cards))
        .collect();

    let mut differing = 0usize;
    let start = std::time::Instant::now();
    for (i, g) in golden.games.iter().enumerate() {
        let (digest, final_hash) =
            play_digest(&db_live, g.seed, &parsed[g.deck_a], &parsed[g.deck_b]);
        if hex_u64(digest) == g.digest && hex_u64(final_hash) == g.final_hash {
            continue;
        }
        differing += 1;
        let (ply, rec_ev, live_ev) = first_action_event_diff(
            &db_golden,
            &db_live,
            g.seed,
            &parsed[g.deck_a],
            &parsed[g.deck_b],
        )
        .unwrap_or_else(|| {
            panic!(
                "game {i} seed={}: digest differs with identical event lists",
                g.seed
            )
        });
        let rec_rel = destroy_relative_to_turn_pass(&rec_ev);
        let live_rel = destroy_relative_to_turn_pass(&live_ev);
        assert_ne!(
            rec_rel, live_rel,
            "game {i} seed={}: ply {ply} events differ but Destroy vs TurnStart/Draw is the same\n  rec={rec_rel:?}\n  live={live_rel:?}",
            g.seed
        );
    }
    assert!(
        differing > 0,
        "expected at least one golden game to differ under boundary-death default"
    );
    eprintln!(
        "set10_identity boundary-death diffs: {differing} games (elapsed={:.2}s)",
        start.elapsed().as_secs_f64()
    );
}

fn first_action_event_diff(
    db_rec: &arena_engine::CardDb,
    db_live: &arena_engine::CardDb,
    seed: u64,
    deck_a: &[arena_engine::CardId],
    deck_b: &[arena_engine::CardId],
) -> Option<(u32, Vec<Event>, Vec<Event>)> {
    let mut rec = new_game(
        db_rec,
        GameConfig {
            seed,
            deck_a: deck_a.to_vec(),
            deck_b: deck_b.to_vec(),
            first: First::A,
            opening_hands: None,
        },
    )
    .expect("new_game rec");
    let mut live = new_game(
        db_live,
        GameConfig {
            seed,
            deck_a: deck_a.to_vec(),
            deck_b: deck_b.to_vec(),
            first: First::A,
            opening_hands: None,
        },
    )
    .expect("new_game live");
    let mut policy = policy_rng(seed);
    let mut ply = 0u32;
    while rec.winner.is_none()
        && live.winner.is_none()
        && !matches!(rec.phase, Phase::Terminal)
        && !matches!(live.phase, Phase::Terminal)
    {
        assert!(ply < MAX_ACTIONS, "seed={seed}: did not terminate");
        let legal = legal_actions(db_rec, &rec);
        assert_eq!(
            legal,
            legal_actions(db_live, &live),
            "seed={seed}: legal lists diverged before an event diff at ply {ply}"
        );
        assert!(!legal.is_empty(), "seed={seed}: empty legal at ply {ply}");
        let idx = policy.gen_range(legal.len() as u32) as usize;
        let action = legal[idx].clone();
        let rec_ev = apply(db_rec, &mut rec, action.clone()).expect("apply rec");
        let live_ev = apply(db_live, &mut live, action.clone()).expect("apply live");
        if format!("{rec_ev:?}") != format!("{live_ev:?}") {
            assert!(
                matches!(action, Action::EndTurn),
                "seed={seed}: first event-diff at ply {ply} is {action:?}, not EndTurn"
            );
            return Some((ply, rec_ev, live_ev));
        }
        ply += 1;
    }
    None
}

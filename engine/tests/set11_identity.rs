//! Set-11 identity golden: bit-identical state hashes, legal lists, v3 encodings,
//! and snapshot JSON on every ply of a frozen schedule of seeded random-legal games.
//!
//! Generated once on unmodified `main` (`ARENA_SET11_IDENTITY_WRITE=1`) under
//! **today's rules** — no recording-time switches, no `oracle/cards-as-recorded`
//! overlay. The 14 decks of pool `wgp` plus the 8 `engine/tests/fixtures/decks/set10-*.json`
//! decks, both seats. Verification reads **only** `golden.json`.
//!
//! Rewritten with E56 (27 December 2026). 5 of the 352 games changed: 93 (Hark to the Night Song
//! with five shadows) and 128, 132, 136, 157 (Tia evolves). Under `rules_before_2026_12_27` all
//! 352 are what they were.
//!
//! Walk/digest helpers are [`common::identity`] (same method as `set10_identity`).
//! Release runtime target: < 60 s.

mod common;
use common::identity::*;
use common::*;

const GOLDEN_REL: &str = "engine/tests/fixtures/set11_identity/golden.json";
/// 22 decks × 2 seats × 8 = 352 ≥ 300.
const GAMES_PER_DECK_SEAT: u32 = 8;
const BASE_SEED: u64 = 11_011_000;

/// Frozen at write time: POOLS.json `wgp` order, then the eight set-10 class
/// fixture stems in filename order. Verification does not re-read these.
const WGP_STEMS: &[&str] = &[
    "wgp-forest-combo",
    "wgp-rune-test-subject",
    "wgp-haven-bunny",
    "wgp-dragon-ramp",
    "wgp-portal-fusion",
    "wgp-rune-dawnblossom",
    "wgp-abyss-midrange",
    "wgp-sword-pirate",
    "wgp-rune-earth",
    "wgp-forest-tempo",
    "wgp-portal-artifact",
    "wgp-rune-chimera",
    "wgp-portal-highlander",
    "wgp-rune-spell",
];

const SET10_FIXTURE_STEMS: &[&str] = &[
    "set10-abyss",
    "set10-dragon",
    "set10-forest",
    "set10-haven",
    "set10-neutral",
    "set10-portal",
    "set10-rune",
    "set10-sword",
];

fn golden_path() -> std::path::PathBuf {
    repo_root().join(GOLDEN_REL)
}

fn set11_sources() -> Vec<DeckSource> {
    let mut sources = Vec::with_capacity(WGP_STEMS.len() + SET10_FIXTURE_STEMS.len());
    for stem in WGP_STEMS {
        sources.push(oracle_deck_source(stem));
    }
    for stem in SET10_FIXTURE_STEMS {
        sources.push(DeckSource {
            stem: (*stem).to_string(),
            path: repo_root().join(format!("engine/tests/fixtures/decks/{stem}.json")),
        });
    }
    sources
}

fn write_set11_golden(db: &arena_engine::CardDb) -> GoldenFile {
    // Write-time check that the frozen lists still match live POOLS.json / fixtures.
    let live_wgp = pool_stems("wgp");
    assert_eq!(
        live_wgp,
        WGP_STEMS
            .iter()
            .map(|s| (*s).to_string())
            .collect::<Vec<_>>(),
        "WGP_STEMS drifted from POOLS.json pool \"wgp\""
    );
    write_golden(
        db,
        &set11_sources(),
        GAMES_PER_DECK_SEAT,
        BASE_SEED,
        format!(
            "ARENA_SET11_IDENTITY_WRITE=1 cargo test --release --test set11_identity -- --nocapture \
             on unmodified main (today's rules, no overlay; pool \"wgp\" + set10-*.json fixtures; \
             freezes decks+seeds into {GOLDEN_REL})"
        ),
        "ARENA_SET11_IDENTITY_SHA",
    )
}

#[test]
fn set11_identity_golden() {
    // Today's rules: `load_db()` only — no recorded switches, no overlay.
    let db = load_db();
    let path = golden_path();
    let write = std::env::var("ARENA_SET11_IDENTITY_WRITE")
        .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
        .unwrap_or(false);

    let start = std::time::Instant::now();
    if write {
        let golden = write_set11_golden(&db);
        save_golden(&path, &golden);
        eprintln!(
            "set11_identity WRITE ok: {} decks, {} games, schedule={}, elapsed={:.2}s → {}",
            golden.decks.len(),
            golden.games.len(),
            golden.schedule_digest,
            start.elapsed().as_secs_f64(),
            path.display()
        );
        return;
    }

    let golden = load_golden(&path);
    assert_eq!(
        golden.decks.len(),
        WGP_STEMS.len() + SET10_FIXTURE_STEMS.len(),
        "frozen deck count"
    );
    for (i, stem) in WGP_STEMS.iter().enumerate() {
        assert_eq!(golden.decks[i].stem, *stem, "frozen wgp stem {i}");
    }
    for (i, stem) in SET10_FIXTURE_STEMS.iter().enumerate() {
        assert_eq!(
            golden.decks[WGP_STEMS.len() + i].stem,
            *stem,
            "frozen set10 fixture stem {i}"
        );
    }
    verify_golden(&db, &golden, GAMES_PER_DECK_SEAT, BASE_SEED);
    let elapsed = start.elapsed().as_secs_f64();
    eprintln!(
        "set11_identity VERIFY ok (today's rules): {} decks, {} games (main_sha={}), elapsed={:.2}s",
        golden.decks.len(),
        golden.games.len(),
        golden.main_sha,
        elapsed
    );
    #[cfg(not(debug_assertions))]
    assert!(
        elapsed < 60.0,
        "set11_identity exceeded 60s release budget: {elapsed:.2}s"
    );
}

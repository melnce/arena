//! Set-11 soak: ≥200 seeded games per synthetic Neutral / Forest / Sword /
//! Rune / Dragon / Abyss / Haven / Portal deck vs two meta decks, plus 20
//! games per published `s11` and `s11bot` list against its neighbour in the pool.

use arena_engine::{
    apply, hash, legal_actions, new_game, policy_rng, zone_count, First, GameConfig, Phase,
    PlayerId, MAX_ACTIONS,
};

mod common;
use common::*;

fn play_pair(
    db: &arena_engine::CardDb,
    seed: u64,
    deck_a: &[arena_engine::CardId],
    deck_b: &[arena_engine::CardId],
) -> u32 {
    let mut state = new_game(
        db,
        GameConfig {
            seed,
            deck_a: deck_a.to_vec(),
            deck_b: deck_b.to_vec(),
            first: First::A,
            opening_hands: None,
        },
    )
    .expect("new_game");
    let mut policy = policy_rng(seed);
    let start_account = zone_count(state.player(PlayerId::A));
    let mut actions = 0u32;
    while state.winner.is_none() && !matches!(state.phase, Phase::Terminal) {
        assert!(actions < MAX_ACTIONS, "seed={seed}: did not terminate");
        let h = hash(&state);
        let legal = legal_actions(db, &state);
        assert_eq!(hash(&state), h, "legal_actions mutated");
        assert!(!legal.is_empty(), "seed={seed}: empty legal");
        let idx = policy.gen_range(legal.len() as u32) as usize;
        apply(db, &mut state, legal[idx].clone()).unwrap_or_else(|e| {
            panic!("seed={seed}: {e:?}");
        });
        actions += 1;
        for p in PlayerId::ALL {
            let pl = state.player(p);
            assert!(pl.hand.len() <= 9);
            assert!(pl.field_count() <= 5);
            let z = zone_count(pl);
            assert!(z + 64 >= start_account);
        }
    }
    actions
}

fn set11_vs_meta_soak(label: &str, deck_path: &str, seed_base: u64) {
    let n: u32 = std::env::var("ARENA_SET11_SOAK_GAMES")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(200);
    let db = load_db();
    let deck = load_deck_file(deck_path);
    assert!(deck_ready(&db, &deck), "{label} deck not ready");
    assert_eq!(deck.len(), 40, "{label} must be 40 cards");
    let meta_a = load_deck_file("oracle/decks/meta-sword-rally.json");
    let meta_b = load_deck_file("oracle/decks/meta-haven-kukishiro.json");
    assert!(deck_ready(&db, &meta_a) && deck_ready(&db, &meta_b));

    let start = std::time::Instant::now();
    let mut games = 0u32;
    let mut actions = 0u64;
    let per = (n / 4).max(1);
    for (i, meta) in [meta_a.as_slice(), meta_b.as_slice()]
        .into_iter()
        .enumerate()
    {
        for g in 0..per {
            let seed = seed_base + (i as u64) * 1_000 + u64::from(g);
            actions += u64::from(play_pair(&db, seed, &deck, meta));
            games += 1;
            actions += u64::from(play_pair(&db, seed + 500, meta, &deck));
            games += 1;
        }
    }
    eprintln!(
        "set11_soak {label} {games} games: mean_actions={} elapsed={:.2}s",
        actions / u64::from(games.max(1)),
        start.elapsed().as_secs_f64()
    );
    assert!(
        games >= n,
        "{label}: need ≥ {n} games (ARENA_SET11_SOAK_GAMES / default 200), got {games}"
    );
}

#[test]
fn set11_forest_vs_meta_soak() {
    set11_vs_meta_soak(
        "forest",
        "engine/tests/fixtures/decks/set11-forest.json",
        71_000,
    );
}

#[test]
fn set11_sword_vs_meta_soak() {
    set11_vs_meta_soak(
        "sword",
        "engine/tests/fixtures/decks/set11-sword.json",
        72_000,
    );
}

#[test]
fn set11_rune_vs_meta_soak() {
    set11_vs_meta_soak(
        "rune",
        "engine/tests/fixtures/decks/set11-rune.json",
        73_000,
    );
}

#[test]
fn set11_neutral_vs_meta_soak() {
    set11_vs_meta_soak(
        "neutral",
        "engine/tests/fixtures/decks/set11-neutral.json",
        80_000,
    );
}

#[test]
fn set11_haven_vs_meta_soak() {
    set11_vs_meta_soak(
        "haven",
        "engine/tests/fixtures/decks/set11-haven.json",
        81_000,
    );
}

#[test]
fn set11_dragon_vs_meta_soak() {
    set11_vs_meta_soak(
        "dragon",
        "engine/tests/fixtures/decks/set11-dragon.json",
        84_000,
    );
}

#[test]
fn set11_abyss_vs_meta_soak() {
    set11_vs_meta_soak(
        "abyss",
        "engine/tests/fixtures/decks/set11-abyss.json",
        85_000,
    );
}

#[test]
fn set11_portal_vs_meta_soak() {
    set11_vs_meta_soak(
        "portal",
        "engine/tests/fixtures/decks/set11-portal.json",
        86_000,
    );
}

fn pool_stems(key: &str) -> Vec<String> {
    let text =
        std::fs::read_to_string(repo_root().join("oracle/decks/POOLS.json")).expect("POOLS.json");
    let pools: serde_json::Value = serde_json::from_str(&text).expect("pools json");
    pools[key]
        .as_array()
        .unwrap_or_else(|| panic!("{key} pool"))
        .iter()
        .map(|v| v.as_str().expect("deck stem").to_string())
        .collect()
}

fn neighbour_soak(pool: &str, expected: usize, seed_base: u64) {
    let n: u32 = std::env::var("ARENA_S11_NEIGHBOUR_SOAK_GAMES")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(20);
    let db = load_db();
    let stems = pool_stems(pool);
    assert_eq!(stems.len(), expected, "{pool} pool size");
    let decks: Vec<Vec<arena_engine::CardId>> = stems
        .iter()
        .map(|s| load_deck_file(format!("oracle/decks/{s}.json")))
        .collect();
    for (i, d) in decks.iter().enumerate() {
        assert!(deck_ready(&db, d), "{} deck not ready", stems[i]);
        assert_eq!(d.len(), 40, "{} must be 40 cards", stems[i]);
    }

    let start = std::time::Instant::now();
    let mut games = 0u32;
    let mut actions = 0u64;
    for (i, da) in decks.iter().enumerate() {
        let neighbour = &decks[(i + 1) % decks.len()];
        for g in 0..n {
            let seed = seed_base + (i as u64) * 100 + u64::from(g);
            actions += u64::from(play_pair(&db, seed, da, neighbour));
            games += 1;
        }
    }
    eprintln!(
        "{pool}_neighbour_soak {games} games ({} decks × {n}): mean_actions={} elapsed={:.2}s",
        stems.len(),
        actions / u64::from(games.max(1)),
        start.elapsed().as_secs_f64()
    );
    assert_eq!(games, n * stems.len() as u32);
}

#[test]
fn s11_pool_neighbour_soak() {
    neighbour_soak("s11", 24, 90_000);
}

#[test]
fn s11bot_pool_neighbour_soak() {
    neighbour_soak("s11bot", 14, 91_000);
}

#[test]
fn s11new_pool_neighbour_soak() {
    let n: u32 = std::env::var("ARENA_S11_NEIGHBOUR_SOAK_GAMES")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(20);
    let db = load_db();
    let stems = pool_stems("s11new");
    assert_eq!(stems.len(), 3, "s11new pool size");
    let neighbour = load_deck_file(repo_root().join("oracle/decks/s11-sword-enhance.json"));
    assert!(
        deck_ready(&db, &neighbour),
        "s11-sword-enhance deck not ready"
    );
    assert_eq!(neighbour.len(), 40, "s11-sword-enhance must be 40 cards");

    let start = std::time::Instant::now();
    let mut actions = 0u64;
    let mut games = 0u64;
    for (li, stem) in stems.iter().enumerate() {
        let da = load_deck_file(format!("oracle/decks/{}.json", stem));
        assert!(deck_ready(&db, &da), "{stem} deck not ready");
        assert_eq!(da.len(), 40, "{stem} must be 40 cards");
        for g in 0..n {
            let seed = 92_000 + (u64::from(li as u32) * u64::from(n) + u64::from(g)) * 100;
            actions += u64::from(play_pair(&db, seed, &da, &neighbour));
            games += 1;
        }
    }
    let deck_count = stems.len();
    eprintln!(
        "s11new_neighbour_soak {games} games ({deck_count} decks × {n} vs s11-sword-enhance): mean_actions={} elapsed={:.2}s",
        actions / games.max(1),
        start.elapsed().as_secs_f64()
    );
}

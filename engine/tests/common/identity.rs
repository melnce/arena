//! Shared identity-golden walk: bit-identical state hashes, legal lists, v3
//! encodings, and snapshot JSON on every ply of a frozen schedule of seeded
//! random-legal games.
//!
//! `set10_identity` and `set11_identity` both use this. Each golden freezes its
//! own decks, seeds, and digests; verification reads **only** that golden —
//! never `POOLS.json` or live deck files.

use std::path::{Path, PathBuf};

use arena_engine::event::Event;
use arena_engine::{
    apply, encode_version, hash, legal_actions, new_game, policy_rng, snapshot_json, to_neutral,
    trace::fnv1a64, CardDb, CardId, EncodingVersion, First, GameConfig, Phase, PlayerId,
    MAX_ACTIONS,
};

use super::*;

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct GoldenDeck {
    pub stem: String,
    /// FNV-1a 64 of the raw deck-file bytes at generation time.
    pub file_fnv: String,
    /// Expanded 40-card list (card id strings), frozen — the only deck source at verify.
    pub cards: Vec<String>,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct GoldenGame {
    pub seed: u64,
    /// Index into `GoldenFile.decks`.
    pub deck_a: usize,
    pub deck_b: usize,
    /// Folded per-ply digest (state hash, legal-list hash, both-seat v3, snapshot JSON).
    pub digest: String,
    /// `hash(&state)` after the game ends (or hits the action cap).
    pub final_hash: String,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct GoldenFile {
    /// `git rev-parse HEAD` of the tree that generated this golden.
    pub main_sha: String,
    /// How the golden was produced (command + note).
    pub generated_by: String,
    pub games_per_deck_seat: u32,
    pub base_seed: u64,
    pub decks: Vec<GoldenDeck>,
    pub games: Vec<GoldenGame>,
    /// FNV-1a over every game's digest bytes (ordered).
    pub schedule_digest: String,
}

#[derive(Debug, Clone)]
pub struct DeckSource {
    pub stem: String,
    pub path: PathBuf,
}

#[derive(Debug, Clone)]
pub struct CrestCountdownLostHit {
    pub ply: u32,
    pub crest_id: String,
}

pub fn hex_u64(h: u64) -> String {
    format!("0x{h:016x}")
}

pub fn fnv_update(h: u64, bytes: &[u8]) -> u64 {
    let mut h = h;
    for &b in bytes {
        h ^= b as u64;
        h = h.wrapping_mul(0x0100_0000_01b3);
    }
    h
}

pub fn fnv_u64(h: u64, v: u64) -> u64 {
    fnv_update(h, &v.to_le_bytes())
}

pub fn legal_list_hash(db: &CardDb, state: &arena_engine::State) -> u64 {
    let legal = legal_actions(db, state);
    let mut h = 0xcbf2_9ce4_8422_2325u64;
    h = fnv_u64(h, legal.len() as u64);
    for a in &legal {
        let neut = to_neutral(state, a);
        let s = serde_json::to_string(&neut).expect("neutral action json");
        h = fnv_update(h, s.as_bytes());
    }
    h
}

fn encoding3_remapped_slot(i: usize) -> bool {
    if (144..153).contains(&i) {
        return true;
    }
    for base in [153usize, 253] {
        if i >= base && i < base + 100 && (i - base) % 20 == 18 {
            return true;
        }
    }
    false
}

pub fn encoding_v3_hash(db: &CardDb, state: &arena_engine::State) -> u64 {
    let mut h = 0xcbf2_9ce4_8422_2325u64;
    for me in [PlayerId::A, PlayerId::B] {
        let obs = encode_version(state, me, EncodingVersion::V3, Some(db));
        // Goldens recorded encoding 3 when 144..152 were `own_hand_once_used`
        // and board place 18 was `bound` (encoding 2's values). Keep hashing
        // those so the golden files stay put; `hidden_inputs` covers the live
        // numbers.
        let v2 = encode_version(state, me, EncodingVersion::V2, Some(db));
        h = fnv_u64(h, obs.features.len() as u64);
        for (i, f) in obs.features.iter().enumerate() {
            let bits = if encoding3_remapped_slot(i) {
                v2.features.get(i).copied().unwrap_or(0.0).to_bits()
            } else {
                f.to_bits()
            };
            h = fnv_u64(h, u64::from(bits));
        }
        h = fnv_u64(h, obs.ids.len() as u64);
        for id in &obs.ids {
            h = fnv_u64(h, u64::from(*id));
        }
    }
    h
}

pub fn snapshot_json_hash(state: &arena_engine::State) -> u64 {
    let json = snapshot_json(state);
    let bytes = serde_json::to_vec(&json).expect("snapshot json bytes");
    fnv1a64(&bytes)
}

pub fn fold_ply(acc: u64, db: &CardDb, state: &arena_engine::State) -> u64 {
    let mut h = acc;
    h = fnv_u64(h, hash(state));
    h = fnv_u64(h, legal_list_hash(db, state));
    h = fnv_u64(h, encoding_v3_hash(db, state));
    h = fnv_u64(h, snapshot_json_hash(state));
    h
}

pub fn parse_deck_cards(cards: &[String]) -> Vec<CardId> {
    cards
        .iter()
        .map(|s| CardId::parse(s).unwrap_or_else(|| panic!("bad card id in golden: {s}")))
        .collect()
}

pub fn play_digest(db: &CardDb, seed: u64, deck_a: &[CardId], deck_b: &[CardId]) -> (u64, u64) {
    let (digest, final_hash, _) = play_digest_tracking(db, seed, deck_a, deck_b, false);
    (digest, final_hash)
}

/// Same schedule walk as [`play_digest`], optionally recording the first ply at
/// which a crest with a start-of-turn ability was lost to Countdown in step 2.
pub fn play_digest_tracking(
    db: &CardDb,
    seed: u64,
    deck_a: &[CardId],
    deck_b: &[CardId],
    track_crest_event: bool,
) -> (u64, u64, Option<CrestCountdownLostHit>) {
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
    let mut digest = 0xcbf2_9ce4_8422_2325u64;
    let mut actions = 0u32;
    let mut first_crest_event = None;
    while state.winner.is_none() && !matches!(state.phase, Phase::Terminal) {
        assert!(actions < MAX_ACTIONS, "seed={seed}: game did not terminate");
        digest = fold_ply(digest, db, &state);
        let legal = legal_actions(db, &state);
        assert!(
            !legal.is_empty(),
            "seed={seed}: empty legal before terminal"
        );
        let idx = policy.gen_range(legal.len() as u32) as usize;
        let events = apply(db, &mut state, legal[idx].clone()).unwrap_or_else(|e| {
            panic!("seed={seed}: legal action failed: {e:?}");
        });
        if track_crest_event && first_crest_event.is_none() {
            if let Some(Event::CrestTurnStartCountdownLost { id, .. }) = events
                .iter()
                .find(|e| matches!(e, Event::CrestTurnStartCountdownLost { .. }))
            {
                first_crest_event = Some(CrestCountdownLostHit {
                    ply: actions,
                    crest_id: id.clone(),
                });
            }
        }
        actions += 1;
    }
    // Terminal / post-game ply: include final public state once more.
    digest = fold_ply(digest, db, &state);
    (digest, hash(&state), first_crest_event)
}

pub fn build_schedule(
    n_decks: usize,
    games_per_deck_seat: u32,
    base_seed: u64,
) -> Vec<(u64, usize, usize)> {
    // Each deck appears ≥ games_per_deck_seat times in seat A and seat B.
    // Opponent is the next stem (wrapping). Seeds are fully determined by indices.
    let mut out = Vec::with_capacity(n_decks * 2 * games_per_deck_seat as usize);
    for i in 0..n_decks {
        let opp = (i + 1) % n_decks;
        for g in 0..games_per_deck_seat {
            let seed_a = base_seed + (i as u64) * 1_000 + u64::from(g) * 2;
            out.push((seed_a, i, opp)); // deck i as A
            let seed_b = base_seed + (i as u64) * 1_000 + u64::from(g) * 2 + 1;
            out.push((seed_b, opp, i)); // deck i as B
        }
    }
    out
}

pub fn write_golden(
    db: &CardDb,
    sources: &[DeckSource],
    games_per_deck_seat: u32,
    base_seed: u64,
    generated_by: String,
    sha_env: &str,
) -> GoldenFile {
    assert!(
        sources.len() >= 2,
        "identity golden needs ≥ 2 decks, got {}",
        sources.len()
    );

    let mut decks = Vec::with_capacity(sources.len());
    for src in sources {
        let raw = std::fs::read(&src.path).unwrap_or_else(|e| panic!("read {}: {e}", src.stem));
        let file_fnv = hex_u64(fnv1a64(&raw));
        let ids = load_deck_file(&src.path);
        assert_eq!(ids.len(), 40, "deck {} must be 40 cards", src.stem);
        assert!(deck_ready(db, &ids), "deck {} must load", src.stem);
        decks.push(GoldenDeck {
            stem: src.stem.clone(),
            file_fnv,
            cards: ids.iter().map(|id| id.as_str().to_string()).collect(),
        });
    }

    let schedule = build_schedule(decks.len(), games_per_deck_seat, base_seed);
    assert!(
        schedule.len() >= 300,
        "need ≥ 300 games, got {}",
        schedule.len()
    );

    let mut as_a = vec![0u32; decks.len()];
    let mut as_b = vec![0u32; decks.len()];
    for &(_, da, db_idx) in &schedule {
        as_a[da] += 1;
        as_b[db_idx] += 1;
    }
    for i in 0..decks.len() {
        assert!(
            as_a[i] >= games_per_deck_seat && as_b[i] >= games_per_deck_seat,
            "deck {} coverage A={} B={}",
            decks[i].stem,
            as_a[i],
            as_b[i]
        );
    }

    let parsed: Vec<Vec<CardId>> = decks.iter().map(|d| parse_deck_cards(&d.cards)).collect();
    let mut games = Vec::with_capacity(schedule.len());
    let mut schedule_h = 0xcbf2_9ce4_8422_2325u64;
    for (seed, da, db_idx) in schedule {
        let (digest, final_hash) = play_digest(db, seed, &parsed[da], &parsed[db_idx]);
        schedule_h = fnv_u64(schedule_h, digest);
        schedule_h = fnv_u64(schedule_h, final_hash);
        games.push(GoldenGame {
            seed,
            deck_a: da,
            deck_b: db_idx,
            digest: hex_u64(digest),
            final_hash: hex_u64(final_hash),
        });
    }

    let main_sha = std::env::var(sha_env).unwrap_or_else(|_| {
        String::from_utf8(
            std::process::Command::new("git")
                .args(["rev-parse", "HEAD"])
                .current_dir(repo_root())
                .output()
                .expect("git rev-parse")
                .stdout,
        )
        .expect("utf8")
        .trim()
        .to_string()
    });

    GoldenFile {
        main_sha,
        generated_by,
        games_per_deck_seat,
        base_seed,
        decks,
        games,
        schedule_digest: hex_u64(schedule_h),
    }
}

pub fn verify_golden(db: &CardDb, golden: &GoldenFile, games_per_deck_seat: u32, base_seed: u64) {
    assert_eq!(golden.games_per_deck_seat, games_per_deck_seat);
    assert_eq!(golden.base_seed, base_seed);
    assert!(
        golden.games.len() >= 300,
        "golden has {} games, need ≥ 300",
        golden.games.len()
    );
    assert!(golden.decks.len() >= 2, "golden must freeze ≥ 2 decks");

    let parsed: Vec<Vec<CardId>> = golden
        .decks
        .iter()
        .map(|d| {
            assert_eq!(d.cards.len(), 40, "frozen deck {} must be 40 cards", d.stem);
            let ids = parse_deck_cards(&d.cards);
            assert!(
                deck_ready(db, &ids),
                "frozen deck {} missing cards in CardDb",
                d.stem
            );
            ids
        })
        .collect();

    let expect = build_schedule(golden.decks.len(), games_per_deck_seat, base_seed);
    assert_eq!(
        expect.len(),
        golden.games.len(),
        "golden game count drifted from frozen schedule"
    );
    for (i, &(seed, da, db_idx)) in expect.iter().enumerate() {
        let g = &golden.games[i];
        assert_eq!(g.seed, seed, "game {i} seed");
        assert_eq!(g.deck_a, da, "game {i} deck_a");
        assert_eq!(g.deck_b, db_idx, "game {i} deck_b");
    }

    let mut schedule_h = 0xcbf2_9ce4_8422_2325u64;
    for (i, g) in golden.games.iter().enumerate() {
        let (digest, final_hash) = play_digest(db, g.seed, &parsed[g.deck_a], &parsed[g.deck_b]);
        assert_eq!(
            hex_u64(digest),
            g.digest,
            "game {i} seed={} digest mismatch (identity broken)",
            g.seed
        );
        assert_eq!(
            hex_u64(final_hash),
            g.final_hash,
            "game {i} seed={} final_hash mismatch (identity broken)",
            g.seed
        );
        schedule_h = fnv_u64(schedule_h, digest);
        schedule_h = fnv_u64(schedule_h, final_hash);
    }
    assert_eq!(
        hex_u64(schedule_h),
        golden.schedule_digest,
        "schedule_digest mismatch"
    );
}

pub fn save_golden(path: &Path, golden: &GoldenFile) {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).expect("mkdir golden dir");
    }
    let text = serde_json::to_string_pretty(golden).expect("serialize golden");
    std::fs::write(path, text.as_bytes()).expect("write golden");
}

pub fn load_golden(path: &Path) -> GoldenFile {
    let text = std::fs::read_to_string(path).unwrap_or_else(|e| {
        panic!("missing {}: {e}", path.display());
    });
    serde_json::from_str(&text).expect("parse golden")
}

pub fn pool_stems(pool: &str) -> Vec<String> {
    let text =
        std::fs::read_to_string(repo_root().join("oracle/decks/POOLS.json")).expect("POOLS.json");
    let pools: serde_json::Value = serde_json::from_str(&text).expect("pools json");
    pools[pool]
        .as_array()
        .unwrap_or_else(|| panic!("pool {pool}"))
        .iter()
        .map(|v| v.as_str().expect("deck stem").to_string())
        .collect()
}

pub fn oracle_deck_source(stem: &str) -> DeckSource {
    DeckSource {
        stem: stem.to_string(),
        path: repo_root().join(format!("oracle/decks/{stem}.json")),
    }
}

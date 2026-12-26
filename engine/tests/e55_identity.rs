//! Test 6 of E55: 60 random-legal matches on s11 lists that never put a card
//! back or change a card in the deck. Comparable to a build of the base commit
//! (seed + final_hash + chosen only). Not a pinned fixture.

use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;

use arena_engine::{
    new_game, play_game_record, policy_rng, CardDb, CardId, First, GameConfig, Random,
};

mod common;
use common::*;

fn json_mutates_deck(text: &str) -> bool {
    if text.contains("returnToDeck") || text.contains("addToDeck") {
        return true;
    }
    if text.contains("\"zone\": \"deck\"")
        && (text.contains("\"op\": \"cost\"")
            || text.contains("\"op\": \"buff\"")
            || text.contains("\"op\": \"transform\"")
            || text.contains("\"op\": \"modifyStats\"")
            || text.contains("\"op\": \"give\"")
            || text.contains("\"op\": \"grantTraits\""))
    {
        return true;
    }
    false
}

fn index_card_json(root: &std::path::Path) -> BTreeMap<String, PathBuf> {
    let mut out = BTreeMap::new();
    let mut stack = vec![root.to_path_buf()];
    while let Some(cur) = stack.pop() {
        let Ok(rd) = fs::read_dir(&cur) else {
            continue;
        };
        for ent in rd.flatten() {
            let p = ent.path();
            if p.is_dir() {
                stack.push(p);
            } else if p.extension().and_then(|s| s.to_str()) == Some("json") {
                if let Some(stem) = p.file_stem().and_then(|s| s.to_str()) {
                    out.insert(stem.to_string(), p);
                }
            }
        }
    }
    out
}

fn s11_decks_without_deck_mutation() -> Vec<(String, Vec<CardId>)> {
    let root = repo_root();
    let cards = index_card_json(&root.join("cards"));
    let mut crests = index_card_json(&root.join("cards/crests"));
    crests.extend(index_card_json(&root.join("cards")));
    let dir = root.join("oracle/decks");
    let mut decks = Vec::new();
    let rd = fs::read_dir(&dir).expect("oracle/decks");
    for ent in rd.flatten() {
        let p = ent.path();
        let name = p.file_name().and_then(|s| s.to_str()).unwrap_or("");
        if !name.starts_with("s11-") || !name.ends_with(".json") {
            continue;
        }
        let ids = load_deck_file(&p);
        let mut skip = false;
        let mut seen = std::collections::BTreeSet::new();
        for id in &ids {
            let key = id.as_str();
            if !seen.insert(key.clone()) {
                continue;
            }
            let Some(path) = cards.get(&key) else {
                continue;
            };
            let text = fs::read_to_string(path).unwrap_or_default();
            if json_mutates_deck(&text) {
                skip = true;
                break;
            }
            for cap in text.split("crest:") {
                if cap == text {
                    continue;
                }
                let crest_id: String = cap
                    .chars()
                    .take_while(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_')
                    .collect();
                if crest_id.is_empty() {
                    continue;
                }
                let crest_key = format!("crest:{crest_id}");
                if let Some(cp) = crests.get(&crest_key).or_else(|| crests.get(&crest_id)) {
                    let ct = fs::read_to_string(cp).unwrap_or_default();
                    if json_mutates_deck(&ct) {
                        skip = true;
                        break;
                    }
                }
            }
            if skip {
                break;
            }
        }
        if !skip && ids.len() == 40 {
            decks.push((name.to_string(), ids));
        }
    }
    decks.sort_by(|a, b| a.0.cmp(&b.0));
    decks
}

fn random_match_digest(db: &CardDb, decks: &[(String, Vec<CardId>)], n: u32) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    let mix = |h: &mut u64, x: u64| {
        *h ^= x;
        *h = h.wrapping_mul(0x0100_0000_01b3);
    };
    for i in 0..n {
        let (na, da) = &decks[i as usize % decks.len()];
        let (nb, dbk) = &decks[(i as usize / decks.len() + 1) % decks.len()];
        let seed = 20_261_226u64.wrapping_add(i as u64);
        let mut st = new_game(
            db,
            GameConfig {
                seed,
                deck_a: da.clone(),
                deck_b: dbk.clone(),
                first: First::A,
                opening_hands: None,
            },
        )
        .unwrap_or_else(|e| panic!("new_game {na} vs {nb}: {e}"));
        let mut pol_a = Random;
        let mut pol_b = Random;
        let mut rng = policy_rng(seed);
        let out = play_game_record(db, &mut st, &mut pol_a, &mut pol_b, &mut rng, true);
        mix(&mut h, seed);
        mix(&mut h, out.final_hash);
        mix(&mut h, out.actions as u64);
        mix(&mut h, out.chosen.len() as u64);
        for c in &out.chosen {
            mix(&mut h, *c as u64);
        }
        let _ = (na, nb, st);
    }
    h
}

/// 60 random-legal matches on s11 lists that never put a card back or
/// change a card in the deck. Run against a build of the base commit and
/// compare the printed digest; not a pinned fixture.
#[test]
fn s11_random_matches_without_deck_mutation() {
    let db = load_db();
    let decks = s11_decks_without_deck_mutation();
    assert!(
        !decks.is_empty(),
        "expected s11 lists with no returnToDeck / deck mutate"
    );
    const N: u32 = 60;
    let digest = random_match_digest(&db, &decks, N);
    let names: Vec<&str> = decks.iter().map(|(n, _)| n.as_str()).collect();
    println!(
        "e55 identity: {} s11 lists {:?}, {N} matches, digest={digest:016x}",
        decks.len(),
        names
    );
}

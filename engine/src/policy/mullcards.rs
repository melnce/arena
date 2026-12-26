//! Card-level opening-mulligan weights (`mullcards=`). Default off.
//!
//! The built-in model is `include_str!`-embedded and parsed once through
//! [`OnceLock`]. [`MullCardsTable::load`] uses `std::fs::read_to_string`, which
//! compiles for `wasm32-unknown-unknown` and is never called from the WASM
//! client.

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::{Arc, OnceLock};

use crate::card::CardId;

const BUILTIN_JSON: &str = include_str!("../../models/h0-mullcards-v1.json");
/// Committed name of the built-in mullcards table (`engine/models/h0-mullcards-v1.json`).
pub const BUILTIN_MULLCARDS_NAME: &str = "h0-mullcards-v1";
static BUILTIN: OnceLock<Arc<MullCardsTable>> = OnceLock::new();

#[cfg(not(target_arch = "wasm32"))]
const BUILTIN_V2_JSON: &str = include_str!("../../models/h0-mullcards-v2.json");
/// Committed name of the v2 mullcards table (`engine/models/h0-mullcards-v2.json`).
#[cfg(not(target_arch = "wasm32"))]
pub const BUILTIN_MULLCARDS_V2_NAME: &str = "h0-mullcards-v2";
#[cfg(not(target_arch = "wasm32"))]
static BUILTIN_V2: OnceLock<Arc<MullCardsTable>> = OnceLock::new();

#[cfg(not(target_arch = "wasm32"))]
const BUILTIN_V3_JSON: &str = include_str!("../../models/h0-mullcards-v3.json");
/// Committed name of the v3 mullcards table (`engine/models/h0-mullcards-v3.json`).
#[cfg(not(target_arch = "wasm32"))]
pub const BUILTIN_MULLCARDS_V3_NAME: &str = "h0-mullcards-v3";
#[cfg(not(target_arch = "wasm32"))]
static BUILTIN_V3: OnceLock<Arc<MullCardsTable>> = OnceLock::new();

const BUILTIN_V4_JSON: &str = include_str!("../../models/h0-mullcards-v4.json");
/// Committed name of the v4 mullcards table (`engine/models/h0-mullcards-v4.json`).
pub const BUILTIN_MULLCARDS_V4_NAME: &str = "h0-mullcards-v4";
static BUILTIN_V4: OnceLock<Arc<MullCardsTable>> = OnceLock::new();

/// Which additive terms to include. Production uses [`MullCardsTerms::ALL`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MullCardsTerms {
    pub second_copy: bool,
    pub opponent: bool,
    pub first: bool,
    pub pairs: bool,
}

impl MullCardsTerms {
    pub const ALL: Self = Self {
        second_copy: true,
        opponent: true,
        first: true,
        pairs: true,
    };
}

/// Per-list weights. Vectors index [`MullCardsDeck::cards`].
#[derive(Debug, Clone)]
pub struct MullCardsDeck {
    pub name: String,
    pub cards: Vec<CardId>,
    /// Copies of each card in the 40 (`L`), taken from the fingerprint key.
    pub copies: Vec<u32>,
    pub count: Vec<f64>,
    pub second_copy: Vec<f64>,
    pub first: Vec<f64>,
    pub opponent: BTreeMap<String, Vec<f64>>,
    pub pairs: Vec<(usize, usize, f64)>,
    card_index: BTreeMap<CardId, usize>,
}

/// Version-1 mullcards table (JSON). `version` must be 1 and `kind` `"mullcards"`.
#[derive(Debug, Clone)]
pub struct MullCardsTable {
    pub path: String,
    pub decks: BTreeMap<String, MullCardsDeck>,
}

impl MullCardsTable {
    /// Load a table from disk. Errors name `path` and the field, like [`super::mulligan::MulliganTable::load`].
    pub fn load(path: impl AsRef<Path>) -> Result<Arc<MullCardsTable>, String> {
        let path = path.as_ref();
        let name = path.display().to_string();
        let text = std::fs::read_to_string(path).map_err(|e| format!("{name}: {e}"))?;
        Self::from_json_named(&name, &text).map(Arc::new)
    }

    pub fn from_json_named(name: &str, text: &str) -> Result<MullCardsTable, String> {
        let root: serde_json::Value =
            serde_json::from_str(text).map_err(|e| format!("{name}: {e}"))?;
        let version = root
            .get("version")
            .and_then(|v| v.as_u64())
            .ok_or_else(|| format!("{name}: missing version"))?;
        if version != 1 {
            return Err(format!("{name}: unsupported version {version}"));
        }
        let kind = root
            .get("kind")
            .and_then(|v| v.as_str())
            .ok_or_else(|| format!("{name}: missing kind"))?;
        if kind != "mullcards" {
            return Err(format!("{name}: unsupported kind {kind}"));
        }
        let decks_obj = root
            .get("decks")
            .and_then(|v| v.as_object())
            .ok_or_else(|| format!("{name}: missing decks"))?;
        let mut decks = BTreeMap::new();
        for (fp, entry) in decks_obj {
            decks.insert(fp.clone(), parse_deck(name, fp, entry)?);
        }
        Ok(MullCardsTable {
            path: name.to_string(),
            decks,
        })
    }

    pub fn lookup(&self, fingerprint: &str) -> Option<&MullCardsDeck> {
        self.decks.get(fingerprint)
    }

    /// Scores each mask in leaf points. `None` when the player's own list is
    /// not in the table. An opposing fingerprint that is missing uses
    /// `opponent["other"]`.
    pub fn score_masks(
        &self,
        own_fp: &str,
        opp_fp: Option<&str>,
        going_first: bool,
        dealt: &[CardId],
        masks: &[[bool; 4]],
        terms: MullCardsTerms,
    ) -> Option<Vec<f64>> {
        let deck = self.lookup(own_fp)?;
        let opp_name = opp_fp
            .and_then(|fp| self.lookup(fp))
            .map(|d| d.name.as_str());
        Some(score_deck(deck, opp_name, going_first, dealt, masks, terms))
    }
}

/// The built-in `h0-mullcards-v1` table, parsed once. A parse failure is a
/// build defect.
pub fn builtin_mullcards() -> Arc<MullCardsTable> {
    BUILTIN
        .get_or_init(|| {
            Arc::new(
                MullCardsTable::from_json_named(BUILTIN_MULLCARDS_NAME, BUILTIN_JSON)
                    .expect("built-in mullcards table parses"),
            )
        })
        .clone()
}

/// The built-in `h0-mullcards-v2` table, parsed once. A parse failure is a
/// build defect.
#[cfg(not(target_arch = "wasm32"))]
pub fn builtin_mullcards_v2() -> Arc<MullCardsTable> {
    BUILTIN_V2
        .get_or_init(|| {
            Arc::new(
                MullCardsTable::from_json_named(BUILTIN_MULLCARDS_V2_NAME, BUILTIN_V2_JSON)
                    .expect("built-in mullcards v2 table parses"),
            )
        })
        .clone()
}

/// The built-in `h0-mullcards-v3` table, parsed once. A parse failure is a
/// build defect.
#[cfg(not(target_arch = "wasm32"))]
pub fn builtin_mullcards_v3() -> Arc<MullCardsTable> {
    BUILTIN_V3
        .get_or_init(|| {
            Arc::new(
                MullCardsTable::from_json_named(BUILTIN_MULLCARDS_V3_NAME, BUILTIN_V3_JSON)
                    .expect("built-in mullcards v3 table parses"),
            )
        })
        .clone()
}

/// The built-in `h0-mullcards-v4` table, parsed once. A parse failure is a
/// build defect.
pub fn builtin_mullcards_v4() -> Arc<MullCardsTable> {
    BUILTIN_V4
        .get_or_init(|| {
            Arc::new(
                MullCardsTable::from_json_named(BUILTIN_MULLCARDS_V4_NAME, BUILTIN_V4_JSON)
                    .expect("built-in mullcards v4 table parses"),
            )
        })
        .clone()
}

/// Resolve `mullcards=` : a built-in name is matched before a path.
pub fn load_mullcards(name_or_path: &str) -> Result<Arc<MullCardsTable>, String> {
    match name_or_path {
        BUILTIN_MULLCARDS_NAME => Ok(builtin_mullcards()),
        #[cfg(not(target_arch = "wasm32"))]
        BUILTIN_MULLCARDS_V2_NAME => Ok(builtin_mullcards_v2()),
        #[cfg(not(target_arch = "wasm32"))]
        BUILTIN_MULLCARDS_V3_NAME => Ok(builtin_mullcards_v3()),
        BUILTIN_MULLCARDS_V4_NAME => Ok(builtin_mullcards_v4()),
        _ => MullCardsTable::load(name_or_path),
    }
}

fn parse_deck(path: &str, fp: &str, entry: &serde_json::Value) -> Result<MullCardsDeck, String> {
    let name = entry
        .get("name")
        .and_then(|v| v.as_str())
        .ok_or_else(|| format!("{path}: decks.{fp}.name missing"))?
        .to_string();
    let cards_v = entry
        .get("cards")
        .and_then(|v| v.as_array())
        .ok_or_else(|| format!("{path}: decks.{fp}.cards missing"))?;
    let mut cards = Vec::with_capacity(cards_v.len());
    let mut card_index = BTreeMap::new();
    for (i, v) in cards_v.iter().enumerate() {
        let s = v
            .as_str()
            .ok_or_else(|| format!("{path}: decks.{fp}.cards.{i} must be string"))?;
        let id = CardId::parse(s).ok_or_else(|| format!("{path}: decks.{fp}.cards.{i} invalid"))?;
        card_index.insert(id, i);
        cards.push(id);
    }
    let k = cards.len();
    let fp_counts = parse_fingerprint_counts(path, fp)?;
    let copies: Vec<u32> = cards
        .iter()
        .map(|c| fp_counts.get(c).copied().unwrap_or(0))
        .collect();
    let count = parse_f64_vec(entry.get("count"), path, fp, "count", k)?;
    let second_copy = parse_f64_vec(entry.get("second_copy"), path, fp, "second_copy", k)?;
    let first = parse_f64_vec(entry.get("first"), path, fp, "first", k)?;
    let opp_obj = entry
        .get("opponent")
        .and_then(|v| v.as_object())
        .ok_or_else(|| format!("{path}: decks.{fp}.opponent missing"))?;
    let mut opponent = BTreeMap::new();
    for (opp_name, vec) in opp_obj {
        opponent.insert(
            opp_name.clone(),
            parse_f64_array(vec, path, fp, &format!("opponent.{opp_name}"), k)?,
        );
    }
    if !opponent.contains_key("other") {
        return Err(format!("{path}: decks.{fp}.opponent.other missing"));
    }
    let pairs_v = entry
        .get("pairs")
        .and_then(|v| v.as_array())
        .ok_or_else(|| format!("{path}: decks.{fp}.pairs missing"))?;
    let mut pairs = Vec::with_capacity(pairs_v.len());
    for (pi, item) in pairs_v.iter().enumerate() {
        let arr = item
            .as_array()
            .ok_or_else(|| format!("{path}: decks.{fp}.pairs.{pi} missing"))?;
        if arr.len() != 3 {
            return Err(format!("{path}: decks.{fp}.pairs.{pi} length"));
        }
        let i = as_index(&arr[0])
            .ok_or_else(|| format!("{path}: decks.{fp}.pairs.{pi}.i must be index"))?;
        let j = as_index(&arr[1])
            .ok_or_else(|| format!("{path}: decks.{fp}.pairs.{pi}.j must be index"))?;
        let w = arr[2]
            .as_f64()
            .ok_or_else(|| format!("{path}: decks.{fp}.pairs.{pi}.w must be number"))?;
        if i >= k || j >= k {
            return Err(format!("{path}: decks.{fp}.pairs.{pi} index"));
        }
        pairs.push((i, j, w));
    }
    Ok(MullCardsDeck {
        name,
        cards,
        copies,
        count,
        second_copy,
        first,
        opponent,
        pairs,
        card_index,
    })
}

fn parse_fingerprint_counts(path: &str, fp: &str) -> Result<BTreeMap<CardId, u32>, String> {
    let mut counts = BTreeMap::new();
    if fp.is_empty() {
        return Ok(counts);
    }
    for part in fp.split(',') {
        let Some((id, n)) = part.split_once('x') else {
            return Err(format!("{path}: decks.{fp} fingerprint"));
        };
        let card = CardId::parse(id).ok_or_else(|| format!("{path}: decks.{fp} fingerprint"))?;
        let n: u32 = n
            .parse()
            .map_err(|_| format!("{path}: decks.{fp} fingerprint"))?;
        counts.insert(card, n);
    }
    Ok(counts)
}

fn parse_f64_vec(
    v: Option<&serde_json::Value>,
    path: &str,
    fp: &str,
    field: &str,
    k: usize,
) -> Result<Vec<f64>, String> {
    let arr = v.ok_or_else(|| format!("{path}: decks.{fp}.{field} missing"))?;
    parse_f64_array(arr, path, fp, field, k)
}

fn parse_f64_array(
    v: &serde_json::Value,
    path: &str,
    fp: &str,
    field: &str,
    k: usize,
) -> Result<Vec<f64>, String> {
    let arr = v
        .as_array()
        .ok_or_else(|| format!("{path}: decks.{fp}.{field} missing"))?;
    if arr.len() != k {
        return Err(format!("{path}: decks.{fp}.{field} length"));
    }
    let mut out = Vec::with_capacity(k);
    for (i, x) in arr.iter().enumerate() {
        let n = x
            .as_f64()
            .ok_or_else(|| format!("{path}: decks.{fp}.{field}.{i} must be number"))?;
        out.push(n);
    }
    Ok(out)
}

fn as_index(v: &serde_json::Value) -> Option<usize> {
    if let Some(u) = v.as_u64() {
        return Some(u as usize);
    }
    let f = v.as_f64()?;
    if f.is_finite() && f >= 0.0 && f.fract() == 0.0 {
        Some(f as usize)
    } else {
        None
    }
}

/// Binomial coefficient `C(a, b)` as f64; 0 outside `0 <= b <= a`.
pub fn binom(a: i64, b: i64) -> f64 {
    if b < 0 || a < 0 || b > a {
        return 0.0;
    }
    let k = b.min(a - b);
    let mut acc = 1.0;
    for i in 0..k {
        acc *= (a - i) as f64;
        acc /= (i + 1) as f64;
    }
    acc
}

fn score_deck(
    deck: &MullCardsDeck,
    opp_name: Option<&str>,
    going_first: bool,
    dealt: &[CardId],
    masks: &[[bool; 4]],
    terms: MullCardsTerms,
) -> Vec<f64> {
    let k = deck.cards.len();
    let n_dealt = dealt.len().min(4);
    let mut pos: Vec<Vec<usize>> = vec![Vec::new(); k];
    for (i, id) in dealt.iter().take(n_dealt).enumerate() {
        if let Some(&ci) = deck.card_index.get(id) {
            pos[ci].push(i);
        }
    }
    let zeros = vec![0.0; k];
    let opp = if terms.opponent {
        opp_name
            .and_then(|n| deck.opponent.get(n))
            .or_else(|| deck.opponent.get("other"))
            .map(|v| v.as_slice())
            .unwrap_or(&zeros)
    } else {
        &zeros
    };
    let add_first = terms.first && going_first;
    masks
        .iter()
        .map(|mask| score_one(deck, &pos, n_dealt, mask, opp, add_first, terms))
        .collect()
}

fn score_one(
    deck: &MullCardsDeck,
    pos: &[Vec<usize>],
    n_dealt: usize,
    mask: &[bool; 4],
    opp: &[f64],
    add_first: bool,
    terms: MullCardsTerms,
) -> f64 {
    let k = deck.cards.len();
    let n = (0..n_dealt).filter(|&i| mask[i]).count() as i64;
    let c36n = binom(36, n);
    let mut p0 = vec![0.0; k];
    let mut p1 = vec![0.0; k];
    let mut e = vec![0.0; k];
    let mut two = vec![0.0; k];
    let mut has = vec![0.0; k];
    let mut r = vec![0i64; k];
    for c in 0..k {
        let d = pos[c].len() as i64;
        let kept = pos[c].iter().filter(|&&i| !mask[i]).count() as i64;
        let remaining = deck.copies[c] as i64 - d;
        r[c] = remaining;
        p0[c] = binom(36 - remaining, n) / c36n;
        p1[c] = if n == 0 {
            0.0
        } else {
            remaining as f64 * binom(36 - remaining, n - 1) / c36n
        };
        e[c] = kept as f64 + (n as f64) * remaining as f64 / 36.0;
        two[c] = if kept >= 2 {
            1.0
        } else if kept == 1 {
            1.0 - p0[c]
        } else {
            1.0 - p0[c] - p1[c]
        };
        has[c] = if kept >= 1 { 1.0 } else { 1.0 - p0[c] };
    }
    let mut score = 0.0;
    for c in 0..k {
        let mut w = deck.count[c] + opp[c];
        if add_first {
            w += deck.first[c];
        }
        score += w * e[c];
        if terms.second_copy {
            score += deck.second_copy[c] * two[c];
        }
    }
    if terms.pairs {
        for &(i, j, w) in &deck.pairs {
            let kept_i = pos[i].iter().any(|&s| !mask[s]);
            let kept_j = pos[j].iter().any(|&s| !mask[s]);
            let both = if kept_i && kept_j {
                1.0
            } else if kept_i {
                has[j]
            } else if kept_j {
                has[i]
            } else {
                1.0 - p0[i] - p0[j] + binom(36 - r[i] - r[j], n) / c36n
            };
            score += w * both;
        }
    }
    score
}

/// Direct (not expected) score of a realized 4-card hand: copies, second
/// copies, pairs. Used by the brute-force test.
pub fn score_hand(
    deck: &MullCardsDeck,
    opp_name: Option<&str>,
    going_first: bool,
    hand: &[CardId],
    terms: MullCardsTerms,
) -> f64 {
    let k = deck.cards.len();
    let zeros = vec![0.0; k];
    let opp = if terms.opponent {
        opp_name
            .and_then(|n| deck.opponent.get(n))
            .or_else(|| deck.opponent.get("other"))
            .map(|v| v.as_slice())
            .unwrap_or(&zeros)
    } else {
        &zeros
    };
    let add_first = terms.first && going_first;
    let mut copies = vec![0i64; k];
    for id in hand {
        if let Some(&ci) = deck.card_index.get(id) {
            copies[ci] += 1;
        }
    }
    let mut score = 0.0;
    for c in 0..k {
        let mut w = deck.count[c] + opp[c];
        if add_first {
            w += deck.first[c];
        }
        score += w * copies[c] as f64;
        if terms.second_copy {
            let two = if copies[c] >= 2 { 1.0 } else { 0.0 };
            score += deck.second_copy[c] * two;
        }
    }
    if terms.pairs {
        for &(i, j, w) in &deck.pairs {
            let both = if copies[i] >= 1 && copies[j] >= 1 {
                1.0
            } else {
                0.0
            };
            score += w * both;
        }
    }
    score
}

//! Opponent-hand deal weights (`hand=`). Default off.
//!
//! The built-in model is `include_str!`-embedded and parsed once through
//! [`OnceLock`]. [`HandTable::load`] uses `std::fs::read_to_string`, which
//! compiles for `wasm32-unknown-unknown` and is never called from the WASM
//! client.

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::{Arc, OnceLock};

use crate::card::CardId;

const BUILTIN_JSON: &str = include_str!("../models/h0-hand-v1.json");
/// Committed name of the built-in hand table (`engine/models/h0-hand-v1.json`).
pub const BUILTIN_HAND_NAME: &str = "h0-hand-v1";
static BUILTIN: OnceLock<Arc<HandTable>> = OnceLock::new();

const BUILTIN_V2_JSON: &str = include_str!("../models/h0-hand-v2.json");
/// Committed name of the v2 hand table (`engine/models/h0-hand-v2.json`).
pub const BUILTIN_HAND_V2_NAME: &str = "h0-hand-v2";
static BUILTIN_V2: OnceLock<Arc<HandTable>> = OnceLock::new();

/// Test-only knobs that make a correct table fail the statistical gates.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct HandOpts {
    /// Use the bot's `pp_max` instead of the opponent's.
    pub use_own_pp: bool,
    /// Negate every log weight.
    pub invert: bool,
    /// Draw the block `perm` per world instead of per block of 8.
    pub perm_per_world: bool,
}

/// Log-weight table for sampling an unknown opponent hand.
#[derive(Debug, Clone)]
pub struct HandTable {
    pub path: String,
    cards: BTreeMap<CardId, [f64; 10]>,
    cost: [[f64; 10]; 11],
}

/// Per-deal view of the table plus sabotage knobs.
#[derive(Clone, Copy)]
pub struct HandDeal<'a> {
    pub table: &'a HandTable,
    pub opts: HandOpts,
}

impl HandTable {
    /// Load a table from disk. Errors name `path` and the field.
    pub fn load(path: impl AsRef<Path>) -> Result<Arc<HandTable>, String> {
        let path = path.as_ref();
        let name = path.display().to_string();
        let text = std::fs::read_to_string(path).map_err(|e| format!("{name}: {e}"))?;
        Self::from_json_named(&name, &text).map(Arc::new)
    }

    pub fn from_json_named(name: &str, text: &str) -> Result<HandTable, String> {
        let root: serde_json::Value =
            serde_json::from_str(text).map_err(|e| format!("{name}: {e}"))?;
        let kind = root
            .get("kind")
            .and_then(|v| v.as_str())
            .ok_or_else(|| format!("{name}: missing kind"))?;
        if kind != "hand" {
            return Err(format!("{name}: unsupported kind {kind}"));
        }
        let cards_obj = root
            .get("cards")
            .and_then(|v| v.as_object())
            .ok_or_else(|| format!("{name}: missing cards"))?;
        let mut cards = BTreeMap::new();
        for (key, val) in cards_obj {
            let id =
                CardId::parse(key).ok_or_else(|| format!("{name}: cards.{key} invalid card id"))?;
            cards.insert(id, parse_row10(name, &format!("cards.{key}"), val)?);
        }
        let cost_v = root
            .get("cost")
            .and_then(|v| v.as_array())
            .ok_or_else(|| format!("{name}: missing cost"))?;
        if cost_v.len() != 11 {
            return Err(format!(
                "{name}: cost must have 11 rows, got {}",
                cost_v.len()
            ));
        }
        let mut cost = [[0.0f64; 10]; 11];
        for (i, row) in cost_v.iter().enumerate() {
            cost[i] = parse_row10(name, &format!("cost.{i}"), row)?;
        }
        Ok(HandTable {
            path: name.to_string(),
            cards,
            cost,
        })
    }

    pub fn card_count(&self) -> usize {
        self.cards.len()
    }

    /// True when `card` has its own log-weight row (not the cost fallback).
    pub fn has_card(&self, card: CardId) -> bool {
        self.cards.contains_key(&card)
    }

    /// Log weight of `card` at play-point column `col` (0..9).
    pub fn log_weight(&self, card: CardId, base_cost: i32, col: usize) -> f64 {
        let col = col.min(9);
        if let Some(row) = self.cards.get(&card) {
            row[col]
        } else {
            let c = base_cost.clamp(0, 10) as usize;
            self.cost[c][col]
        }
    }
}

/// Column = `min(10, pp_max + 1) - 1` (opponent's play points next turn).
pub fn pp_column(pp_max: i32) -> usize {
    (pp_max.saturating_add(1).clamp(1, 10) - 1) as usize
}

/// The built-in `h0-hand-v1` table, parsed once. A parse failure is a
/// build defect.
pub fn builtin_hand() -> Arc<HandTable> {
    BUILTIN
        .get_or_init(|| {
            Arc::new(
                HandTable::from_json_named(BUILTIN_HAND_NAME, BUILTIN_JSON)
                    .expect("built-in hand table parses"),
            )
        })
        .clone()
}

/// The built-in `h0-hand-v2` table, parsed once. A parse failure is a
/// build defect.
pub fn builtin_hand_v2() -> Arc<HandTable> {
    BUILTIN_V2
        .get_or_init(|| {
            Arc::new(
                HandTable::from_json_named(BUILTIN_HAND_V2_NAME, BUILTIN_V2_JSON)
                    .expect("built-in h0-hand-v2 parses"),
            )
        })
        .clone()
}

/// Resolve `hand=` : a built-in name is matched before a path.
pub fn load_hand(name_or_path: &str) -> Result<Arc<HandTable>, String> {
    match name_or_path {
        BUILTIN_HAND_NAME => Ok(builtin_hand()),
        BUILTIN_HAND_V2_NAME => Ok(builtin_hand_v2()),
        _ => HandTable::load(name_or_path),
    }
}

fn parse_row10(path: &str, field: &str, v: &serde_json::Value) -> Result<[f64; 10], String> {
    let arr = v
        .as_array()
        .ok_or_else(|| format!("{path}: {field} must be an array of 10 numbers"))?;
    if arr.len() != 10 {
        return Err(format!(
            "{path}: {field} must have 10 numbers, got {}",
            arr.len()
        ));
    }
    let mut out = [0.0f64; 10];
    for (i, x) in arr.iter().enumerate() {
        out[i] = x
            .as_f64()
            .ok_or_else(|| format!("{path}: {field}.{i} must be a number"))?;
        if !out[i].is_finite() {
            return Err(format!("{path}: {field}.{i} must be finite"));
        }
    }
    Ok(out)
}

//! `CardDb` and `Game` pyclasses.

use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::{Arc, OnceLock};

use arena_engine::trace::NeutralAction;
use arena_engine::trace::Pick;
use arena_engine::{
    acting_player, apply_neutral, determinize_block_hand, encode_version, encode_with_vocab,
    endpts_report, legal_actions, legal_actions_neutral, mark_cand_xrules, names, new_game,
    policy_rng, snapshot_json, to_neutral, vocab, AnyPolicy, CardDb, CardId, EncodingVersion,
    GameConfig, GameRng, Phase, PlayerId, Policy, PolicyNet, XRules,
};
use pyo3::prelude::*;
use pyo3::types::PyAny;

use crate::convert::{
    deck_from_value, event_to_value, full_state_json, opening_hands_from_value, parse_first,
    phase_str, player_str, py_err_illegal, py_err_load, py_err_msg, py_to_value,
    resolve_cards_root, value_to_py,
};
use crate::play::play_one;
use crate::policy_cache::parse_game_policy;

/// Crest turn-start Countdown vs SoT order for a `Game`.
/// `"rulebook"` (default) queues crest start-of-turn before Countdown;
/// `"as_recorded"` restores the pre-fix order used by older bots recordings.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum CrestOrder {
    Rulebook,
    AsRecorded,
}

impl CrestOrder {
    fn parse(s: &str) -> PyResult<Self> {
        match s {
            "rulebook" => Ok(Self::Rulebook),
            "as_recorded" => Ok(Self::AsRecorded),
            other => Err(py_err_msg(format!(
                "crest_order must be \"rulebook\" or \"as_recorded\" (got {other:?})"
            ))),
        }
    }

    fn as_str(self) -> &'static str {
        match self {
            Self::Rulebook => "rulebook",
            Self::AsRecorded => "as_recorded",
        }
    }
}

/// Turn-boundary death order for a `Game`.
/// `"rulebook"` (default) settles 0-defense followers before the turn passes;
/// `"as_recorded"` restores the pre-fix order (turn passes, then deaths) and
/// every other rule from before the review of 2026-12-24 (E48 to E54).
/// `crest_order="as_recorded"` implies this too.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum BoundaryDeaths {
    Rulebook,
    AsRecorded,
}

impl BoundaryDeaths {
    fn parse(s: &str) -> PyResult<Self> {
        match s {
            "rulebook" => Ok(Self::Rulebook),
            "as_recorded" => Ok(Self::AsRecorded),
            other => Err(py_err_msg(format!(
                "boundary_deaths must be \"rulebook\" or \"as_recorded\" (got {other:?})"
            ))),
        }
    }

    fn as_str(self) -> &'static str {
        match self {
            Self::Rulebook => "rulebook",
            Self::AsRecorded => "as_recorded",
        }
    }
}

#[pyclass(module = "arena", name = "CardDb")]
#[derive(Clone)]
pub struct PyCardDb {
    pub inner: Arc<CardDb>,
    /// Lazily built `CardDb` with crest Countdown-before-SoT **and** the
    /// pre-fix turn-boundary death order. `crest_order="as_recorded"` implies
    /// both (every recording older than the crest fix is older than E47).
    as_recorded_crest: Arc<OnceLock<Arc<CardDb>>>,
    /// Lazily built `CardDb` with only `turn_passes_before_boundary_deaths`.
    as_recorded_boundary: Arc<OnceLock<Arc<CardDb>>>,
}

impl PyCardDb {
    fn db_for_switches(&self, crest: CrestOrder, boundary: BoundaryDeaths) -> Arc<CardDb> {
        let boundary = if crest == CrestOrder::AsRecorded {
            BoundaryDeaths::AsRecorded
        } else {
            boundary
        };
        match (crest, boundary) {
            (CrestOrder::Rulebook, BoundaryDeaths::Rulebook) => self.inner.clone(),
            (CrestOrder::AsRecorded, _) => self
                .as_recorded_crest
                .get_or_init(|| {
                    let mut db = (*self.inner).clone();
                    db.as_recorded.crest_countdown_before_start_triggers = true;
                    db.as_recorded.turn_passes_before_boundary_deaths = true;
                    db.as_recorded.rules_before_2026_12_24 = true;
                    db.as_recorded.oldest_copy_drawn = true;
                    Arc::new(db)
                })
                .clone(),
            (CrestOrder::Rulebook, BoundaryDeaths::AsRecorded) => self
                .as_recorded_boundary
                .get_or_init(|| {
                    let mut db = (*self.inner).clone();
                    db.as_recorded.turn_passes_before_boundary_deaths = true;
                    db.as_recorded.rules_before_2026_12_24 = true;
                    db.as_recorded.oldest_copy_drawn = true;
                    Arc::new(db)
                })
                .clone(),
        }
    }
}

/// Live game. Policy strings on `bot_action`, `bot_action_value`,
/// `bot_action_explain`, `evaluate`, `endpts`, `opponent_value`,
/// `determinize`, and `sample_opponent_hands` are parsed into a thread-local
/// map (key = the exact string, at most 16; the entry used longest ago is
/// dropped). Each call clones the stored parse, so stats, bases, and per-turn
/// caches do not carry over. A network or table file that changes on disk
/// after the first parse is not noticed. Set `ARENA_POLICY_CACHE=0` (read
/// once, at first use) to parse on every call.
#[pyclass(module = "arena", name = "Game")]
#[derive(Clone)]
pub struct PyGame {
    db: Arc<CardDb>,
    state: arena_engine::State,
    seed: u64,
    crest_order: CrestOrder,
    boundary_deaths: BoundaryDeaths,
}

#[pyfunction]
#[pyo3(signature = (root = "cards"))]
pub fn load_cards(root: &str) -> PyResult<PyCardDb> {
    crate::convert::assert_send_sync();
    let resolved = resolve_cards_root(root);
    let db = CardDb::load(&resolved).map_err(py_err_load)?;
    // `new_game` calls `require_supported` on every deck id. Walking here
    // surfaces load-time unsupported constructs without failing the whole
    // pool (M2/M3 files may still stub constructs).
    for id in db.cards.keys().copied() {
        let _ = db.require_supported(id);
    }
    Ok(PyCardDb {
        inner: Arc::new(db),
        as_recorded_crest: Arc::new(OnceLock::new()),
        as_recorded_boundary: Arc::new(OnceLock::new()),
    })
}

#[pymethods]
impl PyGame {
    #[new]
    #[pyo3(signature = (
        db,
        seed,
        deck_a,
        deck_b,
        first = "coin",
        opening_hands = None,
        crest_order = "rulebook",
        boundary_deaths = "rulebook",
    ))]
    #[allow(clippy::too_many_arguments)]
    fn new(
        db: &PyCardDb,
        seed: u64,
        deck_a: Bound<'_, PyAny>,
        deck_b: Bound<'_, PyAny>,
        first: &str,
        opening_hands: Option<Bound<'_, PyAny>>,
        crest_order: &str,
        boundary_deaths: &str,
    ) -> PyResult<Self> {
        let order = CrestOrder::parse(crest_order)?;
        let mut boundary = BoundaryDeaths::parse(boundary_deaths)?;
        if order == CrestOrder::AsRecorded {
            boundary = BoundaryDeaths::AsRecorded;
        }
        let engine_db = db.db_for_switches(order, boundary);
        let da = deck_from_value(&py_to_value(&deck_a)?)?;
        let dbk = deck_from_value(&py_to_value(&deck_b)?)?;
        let opening = match opening_hands {
            Some(h) if !h.is_none() => Some(opening_hands_from_value(&py_to_value(&h)?)?),
            _ => None,
        };
        let state = new_game(
            &engine_db,
            GameConfig {
                seed,
                deck_a: da,
                deck_b: dbk,
                first: parse_first(first)?,
                opening_hands: opening,
            },
        )
        .map_err(py_err_load)?;
        Ok(Self {
            db: engine_db,
            state,
            seed,
            crest_order: order,
            boundary_deaths: boundary,
        })
    }

    /// `"rulebook"` (default) or `"as_recorded"` — crest turn-start Countdown order.
    #[getter]
    fn crest_order(&self) -> &'static str {
        self.crest_order.as_str()
    }

    /// `"rulebook"` (default) or `"as_recorded"` — turn-boundary death order.
    #[getter]
    fn boundary_deaths(&self) -> &'static str {
        self.boundary_deaths.as_str()
    }

    /// NeutralAction dicts, engine order (`legal_actions_neutral`).
    fn legal<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        let acts = legal_actions_neutral(&self.db, &self.state);
        let vals: Vec<serde_json::Value> = acts
            .iter()
            .map(|a| serde_json::to_value(a).unwrap_or(serde_json::Value::Null))
            .collect();
        value_to_py(py, &serde_json::Value::Array(vals))
    }

    /// NeutralAction dicts in [`legal_actions`] order (indices match recorded
    /// `chosen`; duplicates are kept unlike [`Self::legal`]).
    fn legal_engine<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        let legal = legal_actions(&self.db, &self.state);
        let vals: Vec<serde_json::Value> = legal
            .iter()
            .map(|a| {
                serde_json::to_value(to_neutral(&self.state, a)).unwrap_or(serde_json::Value::Null)
            })
            .collect();
        value_to_py(py, &serde_json::Value::Array(vals))
    }

    /// Per-legal-action xrules marks for the side to act (`legal_engine` order).
    /// `xrules` is the spec-key value (e.g. `"thestae1+pp4+keep1+combo3"`).
    /// Unmarked actions are `[]`. Does not change the state or its rng.
    fn xrules_marks(&self, xrules: &str) -> PyResult<Vec<Vec<String>>> {
        let parsed = XRules::parse(xrules).map_err(py_err_msg)?;
        let legal = legal_actions(&self.db, &self.state);
        let me = acting_player(&self.state);
        let cand: Vec<usize> = (0..legal.len()).collect();
        let marks = mark_cand_xrules(&self.state, me, parsed, &legal, &cand);
        Ok(marks
            .into_iter()
            .map(|m| m.names().into_iter().map(str::to_string).collect())
            .collect())
    }

    /// Policy-network logits for the acting player, one per `legal_engine()` entry.
    #[pyo3(signature = (path, last = 0))]
    fn policy_logits(&self, path: &str, last: u32) -> PyResult<Vec<f32>> {
        let net = load_policy_net(path).map_err(py_err_msg)?;
        let who = acting_player(&self.state);
        let legal = legal_actions(&self.db, &self.state);
        let mut out = Vec::new();
        net.logits(&self.db, &self.state, who, last, &legal, &mut out);
        Ok(out)
    }

    /// Apply a NeutralAction dict. Optional `rng` is that action line's pick
    /// array (`docs/trace-format.md`) — used to replay committed traces.
    #[pyo3(signature = (action, rng = None))]
    fn apply<'py>(
        &mut self,
        py: Python<'py>,
        action: Bound<'_, PyAny>,
        rng: Option<Bound<'_, PyAny>>,
    ) -> PyResult<Bound<'py, PyAny>> {
        let v = py_to_value(&action)?;
        let act: NeutralAction =
            serde_json::from_value(v).map_err(|e| py_err_msg(format!("invalid action: {e}")))?;
        if let Some(r) = rng {
            if !r.is_none() {
                let picks = picks_from_py(&r)?;
                self.state.rng = GameRng::scripted(picks, self.seed);
            }
        }
        let events = apply_neutral(&self.db, &mut self.state, &act).map_err(py_err_illegal)?;
        let vals: Vec<serde_json::Value> = events.iter().map(event_to_value).collect();
        value_to_py(py, &serde_json::Value::Array(vals))
    }

    fn snapshot<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        value_to_py(py, &snapshot_json(&self.state))
    }

    fn full<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        value_to_py(py, &full_state_json(&self.state))
    }

    fn hash(&self) -> u64 {
        arena_engine::hash(&self.state)
    }

    /// Replace the live RNG. Canonical `hash` is unchanged (same as wasm `reseed`).
    fn reseed(&mut self, seed: u64) {
        self.state.reseed(seed);
    }

    /// One NeutralAction dict for the acting player via a cached
    /// `AnyPolicy::parse_spec` clone (see the `Game` class docstring).
    fn bot_action<'py>(
        &self,
        py: Python<'py>,
        policy: &str,
        seed: u64,
    ) -> PyResult<Bound<'py, PyAny>> {
        let legal = legal_actions(&self.db, &self.state);
        if legal.is_empty() {
            return Err(py_err_msg("no legal actions"));
        }
        let available = serde_json::to_string(names()).unwrap_or_else(|_| "[]".into());
        let parsed = parse_game_policy(policy)
            .map_err(|_| py_err_msg(format!("unknown policy {policy}; available {available}")))?;
        let mut boxed: Box<dyn Policy> = Box::new(parsed);
        let mut rng = policy_rng(seed);
        let idx = boxed.choose(&self.db, &self.state, &legal, &mut rng);
        if idx >= legal.len() {
            return Err(py_err_msg(format!(
                "policy {policy} chose {idx} past legal_len={}",
                legal.len()
            )));
        }
        let chosen = to_neutral(&self.state, &legal[idx]);
        let val = serde_json::to_value(&chosen).unwrap_or(serde_json::Value::Null);
        value_to_py(py, &val)
    }

    /// Same decision as [`Self::bot_action`], plus the policy's `last_value`
    /// after `choose` (`None` when the policy did not search).
    fn bot_action_value<'py>(
        &self,
        py: Python<'py>,
        policy: &str,
        seed: u64,
    ) -> PyResult<Bound<'py, PyAny>> {
        let legal = legal_actions(&self.db, &self.state);
        if legal.is_empty() {
            return Err(py_err_msg("no legal actions"));
        }
        let available = serde_json::to_string(names()).unwrap_or_else(|_| "[]".into());
        let parsed = parse_game_policy(policy)
            .map_err(|_| py_err_msg(format!("unknown policy {policy}; available {available}")))?;
        let mut boxed: Box<dyn Policy> = Box::new(parsed);
        let mut rng = policy_rng(seed);
        let idx = boxed.choose(&self.db, &self.state, &legal, &mut rng);
        if idx >= legal.len() {
            return Err(py_err_msg(format!(
                "policy {policy} chose {idx} past legal_len={}",
                legal.len()
            )));
        }
        let chosen = to_neutral(&self.state, &legal[idx]);
        let val = serde_json::to_value(&chosen).unwrap_or(serde_json::Value::Null);
        let value = boxed
            .last_value()
            .map(serde_json::Value::from)
            .unwrap_or(serde_json::Value::Null);
        value_to_py(py, &serde_json::json!({"action": val, "value": value}))
    }

    /// Same decision as [`Self::bot_action_value`], plus an H0 explain
    /// record when `policy` parses to `h0`. Non-H0 policies return
    /// `{"chosen": …, "path": "opaque"}`.
    fn bot_action_explain<'py>(
        &self,
        py: Python<'py>,
        policy: &str,
        seed: u64,
    ) -> PyResult<Bound<'py, PyAny>> {
        let legal = legal_actions(&self.db, &self.state);
        if legal.is_empty() {
            return Err(py_err_msg("no legal actions"));
        }
        let available = serde_json::to_string(names()).unwrap_or_else(|_| "[]".into());
        let parsed = parse_game_policy(policy).map_err(|e| {
            py_err_msg(format!(
                "unknown policy {policy}; available {available}: {e}"
            ))
        })?;
        let mut rng = policy_rng(seed);
        match parsed {
            AnyPolicy::H0(mut h0) => {
                h0.arm_explain();
                let idx = h0.choose(&self.db, &self.state, &legal, &mut rng);
                if idx >= legal.len() {
                    return Err(py_err_msg(format!(
                        "policy {policy} chose {idx} past legal_len={}",
                        legal.len()
                    )));
                }
                let chosen = to_neutral(&self.state, &legal[idx]);
                let value = h0
                    .last_value()
                    .map(serde_json::Value::from)
                    .unwrap_or(serde_json::Value::Null);
                let explain = h0
                    .take_explain()
                    .ok_or_else(|| py_err_msg("h0 explain record missing"))?;
                let explain_json =
                    serde_json::to_value(&explain).unwrap_or(serde_json::Value::Null);
                let chosen_json = serde_json::to_value(&chosen).unwrap_or(serde_json::Value::Null);
                let mut payload = serde_json::json!({
                    "chosen": chosen_json,
                    "value": value,
                    "path": explain_json.get("path").cloned().unwrap_or(serde_json::Value::Null),
                    "k": explain_json.get("k"),
                    "node_cap": explain_json.get("node_cap"),
                    "alloc": explain_json.get("alloc"),
                    "nodes": explain_json.get("nodes"),
                    "nodes_lethal": explain_json.get("nodes_lethal"),
                    "horizon_nodes": explain_json.get("horizon_nodes"),
                    "candidates": explain_json.get("candidates"),
                    "chosen_index": explain_json.get("chosen_index"),
                    "tie_set": explain_json.get("tie_set"),
                    "holdback": explain_json.get("holdback"),
                    "holdback_resample": explain_json.get("holdback_resample"),
                    "wbase": explain_json.get("wbase"),
                    "wbase_reused": explain_json.get("wbase_reused"),
                    "lost_rerank": explain_json.get("lost_rerank"),
                    "fuse_dropped": explain_json.get("fuse_dropped"),
                    "deal": explain_json.get("deal"),
                    "deal_seed": explain_json.get("deal_seed"),
                    "hread": explain_json.get("hread"),
                    "mull": explain_json.get("mull"),
                });
                if let Some(v) = explain_json.get("hand") {
                    payload["hand"] = v.clone();
                }
                if let Some(v) = explain_json.get("endpts") {
                    payload["endpts"] = v.clone();
                }
                if let Some(v) = explain_json.get("plans") {
                    payload["plans"] = v.clone();
                }
                if let Some(v) = explain_json.get("drawn") {
                    payload["drawn"] = v.clone();
                }
                value_to_py(py, &payload)
            }
            other => {
                let mut boxed: Box<dyn Policy> = Box::new(other);
                let idx = boxed.choose(&self.db, &self.state, &legal, &mut rng);
                if idx >= legal.len() {
                    return Err(py_err_msg(format!(
                        "policy {policy} chose {idx} past legal_len={}",
                        legal.len()
                    )));
                }
                let chosen = to_neutral(&self.state, &legal[idx]);
                let chosen_json = serde_json::to_value(&chosen).unwrap_or(serde_json::Value::Null);
                value_to_py(
                    py,
                    &serde_json::json!({"chosen": chosen_json, "path": "opaque"}),
                )
            }
        }
    }

    #[getter]
    fn phase(&self) -> &'static str {
        phase_str(&self.state.phase)
    }

    #[getter]
    fn active(&self) -> &'static str {
        player_str(self.state.active)
    }

    #[getter]
    fn turn(&self) -> u32 {
        self.state.turn
    }

    #[getter]
    fn winner(&self) -> Option<&'static str> {
        self.state.winner.map(player_str)
    }

    #[getter]
    fn terminal(&self) -> bool {
        self.state.winner.is_some() || matches!(self.state.phase, Phase::Terminal)
    }

    /// Sorted card-id vocabulary for histogram encoding at this state (H0 `root_vocab`).
    fn vocab(&self) -> Vec<u32> {
        vocab(&self.state).into_iter().map(|c| c.0).collect()
    }

    /// Perspective-masked observation (`features`, `ids`) for training / leaf eval.
    #[pyo3(signature = (player, version=3, vocab=None))]
    fn encode<'py>(
        &self,
        py: Python<'py>,
        player: &str,
        version: u8,
        vocab: Option<Bound<'_, PyAny>>,
    ) -> PyResult<Bound<'py, PyAny>> {
        let me = parse_player(player)?;
        let enc = EncodingVersion::parse(version)
            .ok_or_else(|| py_err_msg(format!("version must be 1, 2 or 3 (got {version})")))?;
        let db = &self.db;
        let obs = match vocab {
            None => encode_version(&self.state, me, enc, Some(db)),
            Some(v) if v.is_none() => encode_version(&self.state, me, enc, Some(db)),
            Some(v) => {
                let vocab_ids = card_ids_from_list(&v)?;
                encode_with_vocab(&self.state, me, &vocab_ids, enc, Some(db))
            }
        };
        value_to_py(
            py,
            &serde_json::json!({
                "features": obs.features,
                "ids": obs.ids,
            }),
        )
    }

    /// H0 leaf value for `player` under `policy` (`h0` specs only).
    fn evaluate(&self, policy: &str, player: &str) -> PyResult<f32> {
        let me = parse_player(player)?;
        let parsed = parse_game_policy(policy).map_err(py_err_msg)?;
        match parsed {
            AnyPolicy::H0(h0) => Ok(h0.evaluate(&self.db, &self.state, me)),
            _ => Err(py_err_msg(format!(
                "evaluate requires an h0 policy, got {policy}"
            ))),
        }
    }

    /// Measured end-of-turn numbers and points for `player` under `policy`.
    fn endpts<'py>(
        &self,
        py: Python<'py>,
        policy: &str,
        player: &str,
    ) -> PyResult<Bound<'py, PyAny>> {
        let me = parse_player(player)?;
        let parsed = parse_game_policy(policy).map_err(py_err_msg)?;
        match parsed {
            AnyPolicy::H0(h0) => {
                let rep = endpts_report(h0.endpts.as_deref(), &self.db, &self.state, me);
                let mut numbers = serde_json::Map::new();
                for (k, v) in &rep.numbers {
                    numbers.insert(k.clone(), serde_json::json!(v));
                }
                let mut payload = serde_json::json!({
                    "phase": rep.phase,
                    "list": rep.list,
                    "numbers": numbers,
                    "points": rep.points,
                });
                if let Some(s) = h0.endpts_static(&self.db, &self.state, me) {
                    payload["static"] = serde_json::json!(s);
                }
                if let Some(u) = h0.endpts_own(&self.db, &self.state, me) {
                    payload["own"] = serde_json::json!(u);
                }
                value_to_py(py, &payload)
            }
            _ => Err(py_err_msg(format!(
                "endpts requires an h0 policy, got {policy}"
            ))),
        }
    }

    /// The opponent model's value from `player`'s side at a state where the other player is to act — the
    /// engine's own `H0::opponent_value` on the true state.
    fn opponent_value(&self, policy: &str, player: &str) -> PyResult<f32> {
        let me = parse_player(player)?;
        let parsed = parse_game_policy(policy).map_err(py_err_msg)?;
        match parsed {
            AnyPolicy::H0(mut h0) => Ok(h0.opponent_value(&self.db, &self.state, me)),
            _ => Err(py_err_msg(format!(
                "opponent_value requires an h0 policy, got {policy}"
            ))),
        }
    }

    /// Sample `n` opponent hands for the side to move's opponent under the
    /// policy's `info`, `deal`, and `hread` settings.
    #[pyo3(signature = (policy, seed, n))]
    fn sample_opponent_hands(&self, policy: &str, seed: u64, n: u32) -> PyResult<Vec<Vec<String>>> {
        let parsed = parse_game_policy(policy)
            .map_err(|e| py_err_msg(format!("unknown policy {policy}: {e}")))?;
        match parsed {
            AnyPolicy::H0(mut h0) => {
                let hands = h0.sample_opponent_hands(&self.state, seed, n);
                Ok(hands
                    .into_iter()
                    .map(|hand| hand.iter().map(|c| c.0.to_string()).collect())
                    .collect())
            }
            _ => Err(py_err_msg(format!(
                "sample_opponent_hands requires an h0 policy, got {policy}"
            ))),
        }
    }

    /// Hidden cards resampled from the side to move's perspective under the
    /// policy's `info` regime (single-world `determinize_block`; `h0` only).
    fn determinize(&self, policy: &str, seed: u64) -> PyResult<Self> {
        let parsed = parse_game_policy(policy).map_err(py_err_msg)?;
        match parsed {
            AnyPolicy::H0(h0) => {
                if h0.hread.is_some() {
                    return Err(py_err_msg(
                        "determinize does not support policies with hread enabled",
                    ));
                }
                let me = self.state.active;
                let state = determinize_block_hand(
                    &self.state,
                    me,
                    seed,
                    0,
                    0,
                    h0.info,
                    None,
                    false,
                    None,
                    h0.hand_deal(),
                );
                Ok(Self {
                    db: self.db.clone(),
                    state,
                    seed: self.seed,
                    crest_order: self.crest_order,
                    boundary_deaths: self.boundary_deaths,
                })
            }
            _ => Err(py_err_msg(format!(
                "determinize requires an h0 policy, got {policy}"
            ))),
        }
    }

    fn clone(&self) -> Self {
        Clone::clone(self)
    }

    fn __repr__(&self) -> String {
        format!(
            "Game(seed={}, turn={}, phase={}, active={}, winner={:?}, terminal={})",
            self.seed,
            self.state.turn,
            phase_str(&self.state.phase),
            player_str(self.state.active),
            self.state.winner.map(player_str),
            self.terminal()
        )
    }
}

impl PyGame {
    pub(crate) fn engine_db(&self) -> &arena_engine::CardDb {
        &self.db
    }

    pub(crate) fn engine_state(&self) -> &arena_engine::State {
        &self.state
    }
}

/// Persistent policy: `bestof` / `plans` turn state lives across `act` / `explain`.
#[pyclass(module = "arena", name = "Bot")]
pub struct PyBot {
    policy: AnyPolicy,
}

#[pymethods]
impl PyBot {
    #[new]
    fn new(spec: &str) -> PyResult<Self> {
        let policy = AnyPolicy::parse_spec(spec).map_err(py_err_msg)?;
        Ok(Self { policy })
    }

    /// One NeutralAction dict. Turn state (`bestof`, `plans`) is kept.
    fn act<'py>(
        &mut self,
        py: Python<'py>,
        game: PyRef<'_, PyGame>,
        seed: u64,
    ) -> PyResult<Bound<'py, PyAny>> {
        let legal = legal_actions(&game.db, &game.state);
        if legal.is_empty() {
            return Err(py_err_msg("no legal actions"));
        }
        let mut rng = policy_rng(seed);
        let idx = self.policy.choose(&game.db, &game.state, &legal, &mut rng);
        if idx >= legal.len() {
            return Err(py_err_msg(format!(
                "policy chose {idx} past legal_len={}",
                legal.len()
            )));
        }
        let chosen = to_neutral(&game.state, &legal[idx]);
        let val = serde_json::to_value(&chosen).unwrap_or(serde_json::Value::Null);
        value_to_py(py, &val)
    }

    /// Same decision as [`Self::act`], plus value and H0 explain when applicable.
    fn explain<'py>(
        &mut self,
        py: Python<'py>,
        game: PyRef<'_, PyGame>,
        seed: u64,
    ) -> PyResult<Bound<'py, PyAny>> {
        let legal = legal_actions(&game.db, &game.state);
        if legal.is_empty() {
            return Err(py_err_msg("no legal actions"));
        }
        let mut rng = policy_rng(seed);
        match &mut self.policy {
            AnyPolicy::H0(h0) => {
                h0.arm_explain();
                let idx = h0.choose(&game.db, &game.state, &legal, &mut rng);
                if idx >= legal.len() {
                    return Err(py_err_msg(format!(
                        "policy chose {idx} past legal_len={}",
                        legal.len()
                    )));
                }
                let chosen = to_neutral(&game.state, &legal[idx]);
                let value = h0
                    .last_value()
                    .map(serde_json::Value::from)
                    .unwrap_or(serde_json::Value::Null);
                let explain = h0
                    .take_explain()
                    .ok_or_else(|| py_err_msg("h0 explain record missing"))?;
                let explain_json =
                    serde_json::to_value(&explain).unwrap_or(serde_json::Value::Null);
                let chosen_json = serde_json::to_value(&chosen).unwrap_or(serde_json::Value::Null);
                let mut payload = serde_json::json!({
                    "chosen": chosen_json,
                    "value": value,
                    "path": explain_json.get("path").cloned().unwrap_or(serde_json::Value::Null),
                    "k": explain_json.get("k"),
                    "node_cap": explain_json.get("node_cap"),
                    "alloc": explain_json.get("alloc"),
                    "nodes": explain_json.get("nodes"),
                    "nodes_lethal": explain_json.get("nodes_lethal"),
                    "horizon_nodes": explain_json.get("horizon_nodes"),
                    "candidates": explain_json.get("candidates"),
                    "chosen_index": explain_json.get("chosen_index"),
                    "tie_set": explain_json.get("tie_set"),
                    "holdback": explain_json.get("holdback"),
                    "holdback_resample": explain_json.get("holdback_resample"),
                    "wbase": explain_json.get("wbase"),
                    "wbase_reused": explain_json.get("wbase_reused"),
                    "lost_rerank": explain_json.get("lost_rerank"),
                    "fuse_dropped": explain_json.get("fuse_dropped"),
                    "deal": explain_json.get("deal"),
                    "deal_seed": explain_json.get("deal_seed"),
                    "hread": explain_json.get("hread"),
                    "mull": explain_json.get("mull"),
                });
                if let Some(v) = explain_json.get("hand") {
                    payload["hand"] = v.clone();
                }
                if let Some(v) = explain_json.get("endpts") {
                    payload["endpts"] = v.clone();
                }
                if let Some(v) = explain_json.get("plans") {
                    payload["plans"] = v.clone();
                }
                if let Some(v) = explain_json.get("drawn") {
                    payload["drawn"] = v.clone();
                }
                value_to_py(py, &payload)
            }
            other => {
                let idx = other.choose(&game.db, &game.state, &legal, &mut rng);
                if idx >= legal.len() {
                    return Err(py_err_msg(format!(
                        "policy chose {idx} past legal_len={}",
                        legal.len()
                    )));
                }
                let chosen = to_neutral(&game.state, &legal[idx]);
                let chosen_json = serde_json::to_value(&chosen).unwrap_or(serde_json::Value::Null);
                value_to_py(
                    py,
                    &serde_json::json!({"chosen": chosen_json, "path": "opaque"}),
                )
            }
        }
    }

    /// Canonical `h0:` string of this bot (`AnyPolicy::spec`).
    fn spec(&self) -> String {
        self.policy.spec()
    }
}

fn parse_player(s: &str) -> PyResult<PlayerId> {
    match s {
        "a" => Ok(PlayerId::A),
        "b" => Ok(PlayerId::B),
        _ => Err(py_err_msg(format!(
            "player must be \"a\" or \"b\" (got {s})"
        ))),
    }
}

fn card_ids_from_list(obj: &Bound<'_, PyAny>) -> PyResult<Vec<CardId>> {
    let v = py_to_value(obj)?;
    let arr = v
        .as_array()
        .ok_or_else(|| py_err_msg("vocab must be a list of card ids"))?;
    let mut out = Vec::with_capacity(arr.len());
    let mut prev: Option<u32> = None;
    for item in arr {
        let n = item
            .as_u64()
            .ok_or_else(|| py_err_msg("vocab entries must be integers"))?;
        let id = u32::try_from(n).map_err(|_| py_err_msg("vocab card id out of range"))?;
        if let Some(p) = prev {
            if id <= p {
                return Err(py_err_msg("vocab must be strictly ascending"));
            }
        }
        prev = Some(id);
        out.push(CardId(id));
    }
    Ok(out)
}

fn picks_from_py(obj: &Bound<'_, PyAny>) -> PyResult<Vec<Pick>> {
    let v = py_to_value(obj)?;
    Ok(arena_engine::picks_from_trace_rng(&v))
}

#[pyfunction]
#[pyo3(signature = (db, seed, deck_a, deck_b, first = "coin"))]
pub fn play_random<'py>(
    py: Python<'py>,
    db: &PyCardDb,
    seed: u64,
    deck_a: Bound<'_, PyAny>,
    deck_b: Bound<'_, PyAny>,
    first: &str,
) -> PyResult<Bound<'py, PyAny>> {
    let da = deck_from_value(&py_to_value(&deck_a)?)?;
    let dbk = deck_from_value(&py_to_value(&deck_b)?)?;
    let result = play_one(
        &db.inner,
        seed,
        &da,
        &dbk,
        parse_first(first)?,
        "random",
        "random",
    )
    .map_err(py_err_msg)?;
    let winner = result
        .winner
        .map(|w| serde_json::Value::String(w.as_str().into()))
        .unwrap_or(serde_json::Value::Null);
    value_to_py(
        py,
        &serde_json::json!({
            "winner": winner,
            "turns": result.turns,
            "actions": result.actions,
            "first": result.first.as_str(),
        }),
    )
}

thread_local! {
    static PNET_CACHE: RefCell<HashMap<String, Arc<PolicyNet>>> = RefCell::new(HashMap::new());
}

fn load_policy_net(path: &str) -> Result<Arc<PolicyNet>, String> {
    PNET_CACHE.with(|c| {
        let mut m = c.borrow_mut();
        if let Some(n) = m.get(path) {
            return Ok(n.clone());
        }
        let n = PolicyNet::load(path)?;
        m.insert(path.to_string(), n.clone());
        Ok(n)
    })
}

//! Wasm surface for whole-turn `plans` (one search, look in fresh worlds).

use std::cell::RefCell;

use arena_engine::{
    decode_engine_action, encode_engine_action, legal_actions, parse_h0_policy, to_neutral,
    AnyPolicy, PlansHost, PlansHostOutcome,
};
use serde::Serialize;
use wasm_bindgen::prelude::*;

use crate::Game;

#[derive(Serialize)]
struct OutcomeJson {
    kind: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    index: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    action: Option<serde_json::Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    engine_action: Option<serde_json::Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    carried: Option<Vec<serde_json::Value>>,
}

fn outcome_json(
    state: &arena_engine::State,
    legal: &[arena_engine::Action],
    out: PlansHostOutcome,
) -> Result<String, String> {
    let j = match out {
        PlansHostOutcome::Off => OutcomeJson {
            kind: "off",
            index: None,
            action: None,
            engine_action: None,
            carried: None,
        },
        PlansHostOutcome::Follow { index } => {
            if index >= legal.len() {
                return Err(format!(
                    "follow index {index} past legal_len={}",
                    legal.len()
                ));
            }
            OutcomeJson {
                kind: "follow",
                index: Some(index),
                action: Some(
                    serde_json::to_value(to_neutral(state, &legal[index]))
                        .map_err(|e| e.to_string())?,
                ),
                engine_action: Some(
                    serde_json::from_str(&encode_engine_action(&legal[index])?)
                        .map_err(|e: serde_json::Error| e.to_string())?,
                ),
                carried: None,
            }
        }
        PlansHostOutcome::Search { carried } => {
            let carried = match carried {
                Some(p) => Some(
                    p.iter()
                        .map(|a| {
                            serde_json::from_str(&encode_engine_action(a)?)
                                .map_err(|e: serde_json::Error| e.to_string())
                        })
                        .collect::<Result<Vec<_>, _>>()?,
                ),
                None => None,
            };
            OutcomeJson {
                kind: "search",
                index: None,
                action: None,
                engine_action: None,
                carried,
            }
        }
    };
    serde_json::to_string(&j).map_err(|e| e.to_string())
}

#[wasm_bindgen(js_name = PlansHost)]
pub struct PlansHostJs {
    inner: RefCell<PlansHost>,
    spec: String,
}

#[wasm_bindgen(js_class = PlansHost)]
impl PlansHostJs {
    #[wasm_bindgen(js_name = fromSpec)]
    pub fn from_spec(spec: String) -> Result<PlansHostJs, JsValue> {
        let inner = PlansHost::from_spec(&spec).map_err(JsValue::from)?;
        Ok(Self {
            inner: RefCell::new(inner),
            spec,
        })
    }

    pub fn reset(&self) {
        self.inner.borrow_mut().reset();
    }

    pub fn plans(&self) -> u32 {
        self.inner.borrow().plans()
    }

    #[wasm_bindgen(js_name = beginDecision)]
    pub fn begin_decision(&self, game: &Game) -> Result<String, JsValue> {
        let db = game.inner.db();
        let state = game.inner.state();
        let legal = legal_actions(db, state);
        let mut h = parse_h0_policy(&self.spec).map_err(JsValue::from)?;
        let out = self
            .inner
            .borrow_mut()
            .begin_decision(&mut h, db, state, &legal, false);
        outcome_json(state, &legal, out).map_err(JsValue::from)
    }

    #[wasm_bindgen(js_name = hasPlan)]
    pub fn has_plan(&self) -> bool {
        self.inner.borrow().has_plan()
    }

    /// Remaining plan steps from a finished job (`[{view_key, action}, ...]`).
    pub fn install(&self, rest_json: String, judged: Option<f32>) -> Result<(), JsValue> {
        let raw: Vec<serde_json::Value> = if rest_json.trim().is_empty() {
            Vec::new()
        } else {
            serde_json::from_str(&rest_json).map_err(|e| JsValue::from_str(&e.to_string()))?
        };
        let mut steps = Vec::with_capacity(raw.len());
        for v in raw {
            let view_key = v
                .get("view_key")
                .and_then(|k| {
                    k.as_str()
                        .and_then(|s| s.parse::<u64>().ok())
                        .or_else(|| k.as_u64())
                })
                .ok_or_else(|| JsValue::from_str("rest step missing view_key"))?;
            let action_v = v
                .get("action")
                .ok_or_else(|| JsValue::from_str("rest step missing action"))?;
            let action_s =
                serde_json::to_string(action_v).map_err(|e| JsValue::from_str(&e.to_string()))?;
            let action = decode_engine_action(&action_s).map_err(JsValue::from)?;
            steps.push((view_key, action));
        }
        self.inner
            .borrow_mut()
            .install_remaining(steps, judged.unwrap_or(0.0));
        Ok(())
    }
}

#[wasm_bindgen(js_name = specPlans)]
pub fn js_spec_plans(spec: String) -> u32 {
    parse_h0_policy(&spec).map(|h| h.plans).unwrap_or(0)
}

/// `parse(spec).spec()` — canonical printed form of a parsed h0 bot.
#[wasm_bindgen(js_name = h0PrintedSpec)]
pub fn js_h0_printed_spec(spec: String) -> Result<String, JsValue> {
    AnyPolicy::parse_spec(&spec)
        .map(|p| p.spec())
        .map_err(JsValue::from)
}

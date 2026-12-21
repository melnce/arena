//! Wasm surface for whole-turn `bestof` planning (helpers + persistent host).

use std::cell::RefCell;

use arena_engine::{
    decode_engine_action, encode_engine_action, judge_plan_reduce, legal_actions, mix_seed,
    parse_h0_policy, plan_seed_from_decision_seed, policy_rng, rollout_decision_seed, rollout_spec,
    strip_bestof_keys, to_neutral, BestofHost, BestofOutcome, Xoshiro256ss,
};
use serde::{Deserialize, Serialize};
use wasm_bindgen::prelude::*;

use crate::bundle::card_db;
use crate::Game;

fn u64_dec(v: u64) -> String {
    v.to_string()
}

fn parse_u64_dec(s: &str) -> Result<u64, String> {
    s.parse::<u64>().map_err(|e| format!("u64 decimal: {e}"))
}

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
    plan_seed: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    rng_skips: Option<u32>,
}

fn outcome_json(
    state: &arena_engine::State,
    legal: &[arena_engine::Action],
    out: BestofOutcome,
) -> Result<String, String> {
    let json = match out {
        BestofOutcome::Follow { index } => {
            if index >= legal.len() {
                return Err(format!(
                    "follow index {index} past legal_len={}",
                    legal.len()
                ));
            }
            let action = serde_json::to_value(to_neutral(state, &legal[index]))
                .map_err(|e| e.to_string())?;
            let engine_action = serde_json::from_str(&encode_engine_action(&legal[index])?)
                .map_err(|e: serde_json::Error| e.to_string())?;
            OutcomeJson {
                kind: "follow",
                index: Some(index),
                action: Some(action),
                engine_action: Some(engine_action),
                plan_seed: None,
                rng_skips: None,
            }
        }
        BestofOutcome::NeedPlan { plan_seed } => OutcomeJson {
            kind: "need_plan",
            index: None,
            action: None,
            engine_action: None,
            plan_seed: Some(u64_dec(plan_seed)),
            rng_skips: None,
        },
        BestofOutcome::Search { rng_skips } => OutcomeJson {
            kind: "search",
            index: None,
            action: None,
            engine_action: None,
            plan_seed: None,
            rng_skips: Some(rng_skips),
        },
    };
    serde_json::to_string(&json).map_err(|e| e.to_string())
}

#[derive(Deserialize)]
struct CandJson {
    steps: Vec<StepJson>,
    value: f32,
}

#[derive(Deserialize)]
struct StepJson {
    view_key: String,
    action: serde_json::Value,
}

/// Persistent `BestofHost` for the browser driver. Holds the decision rng
/// across `beginDecision` → `NeedPlan` → `install` → `resume`.
#[wasm_bindgen(js_name = BestofHost)]
pub struct BestofHostJs {
    inner: RefCell<BestofHost>,
    rng: RefCell<Option<Xoshiro256ss>>,
}

#[wasm_bindgen(js_class = BestofHost)]
impl BestofHostJs {
    #[wasm_bindgen(js_name = fromSpec)]
    pub fn from_spec(spec: String) -> Result<BestofHostJs, JsValue> {
        let inner = BestofHost::from_spec(&spec).map_err(JsValue::from)?;
        Ok(Self {
            inner: RefCell::new(inner),
            rng: RefCell::new(None),
        })
    }

    pub fn reset(&self) {
        self.inner.borrow_mut().reset();
        *self.rng.borrow_mut() = None;
    }

    pub fn bestof(&self) -> u32 {
        self.inner.borrow().bestof()
    }

    pub fn bestofre(&self) -> u32 {
        self.inner.borrow().bestofre()
    }

    #[wasm_bindgen(js_name = hasPlan)]
    pub fn has_plan(&self) -> bool {
        self.inner.borrow().has_plan()
    }

    pub fn counters(&self) -> String {
        let c = self.inner.borrow().counters().clone();
        serde_json::json!({
            "plans": c.plans,
            "steps_followed": c.steps_followed,
            "divergences": c.divergences,
            "replans": c.replans,
            "planning_closed": c.planning_closed,
        })
        .to_string()
    }

    #[wasm_bindgen(js_name = beginDecision)]
    pub fn begin_decision(&self, game: &Game, seed: JsValue) -> Result<String, JsValue> {
        let seed = crate::seed_from_js(&seed)?;
        let db = card_db();
        let state = game.inner.state();
        let legal = legal_actions(db, state);
        let mut rng = policy_rng(seed);
        let out = self
            .inner
            .borrow_mut()
            .begin_decision(state, &legal, &mut rng);
        *self.rng.borrow_mut() = Some(rng);
        outcome_json(state, &legal, out).map_err(JsValue::from)
    }

    pub fn resume(&self, game: &Game) -> Result<String, JsValue> {
        let db = card_db();
        let state = game.inner.state();
        let legal = legal_actions(db, state);
        let mut slot = self.rng.borrow_mut();
        let rng = slot
            .as_mut()
            .ok_or_else(|| JsValue::from_str("resume without beginDecision"))?;
        let out = self.inner.borrow_mut().resume(state, &legal, rng);
        outcome_json(state, &legal, out).map_err(JsValue::from)
    }

    pub fn install(&self, cands_json: String) -> Result<(), JsValue> {
        let raw: Vec<CandJson> =
            serde_json::from_str(&cands_json).map_err(|e| JsValue::from_str(&e.to_string()))?;
        let mut cands = Vec::with_capacity(raw.len());
        for c in raw {
            let mut steps = Vec::with_capacity(c.steps.len());
            for s in c.steps {
                let view_key = parse_u64_dec(&s.view_key).map_err(JsValue::from)?;
                let action_s = serde_json::to_string(&s.action)
                    .map_err(|e| JsValue::from_str(&e.to_string()))?;
                let action = decode_engine_action(&action_s).map_err(JsValue::from)?;
                steps.push((view_key, action));
            }
            cands.push((steps, c.value));
        }
        self.inner.borrow_mut().install_candidates(&cands);
        Ok(())
    }

    #[wasm_bindgen(js_name = closePlanning)]
    pub fn close_planning(&self) {
        self.inner.borrow_mut().close_planning();
    }
}

#[wasm_bindgen]
impl Game {
    #[wasm_bindgen(js_name = enterPlan)]
    pub fn enter_plan(
        &self,
        spec: String,
        plan_seed: JsValue,
        plan_slot: Option<u32>,
    ) -> Result<(), JsValue> {
        let seed = crate::seed_from_js(&plan_seed)?;
        self.inner
            .enter_plan(&spec, seed, plan_slot)
            .map_err(JsValue::from)
    }

    #[wasm_bindgen(js_name = clearPlan)]
    pub fn clear_plan(&self, plan_slot: Option<u32>) -> Result<(), JsValue> {
        self.inner.clear_plan(plan_slot).map_err(JsValue::from)
    }

    #[wasm_bindgen(js_name = applyPlanEngineAction)]
    pub fn apply_plan_engine_action(
        &self,
        action: String,
        plan_slot: Option<u32>,
    ) -> Result<(), JsValue> {
        self.inner
            .apply_plan_engine_action(&action, plan_slot)
            .map_err(JsValue::from)
    }

    #[wasm_bindgen(js_name = viewKey)]
    pub fn view_key(&self, which: Option<String>) -> Result<String, JsValue> {
        let plan = matches!(which.as_deref(), Some(s) if s == "plan" || s.starts_with("plan:"));
        let slot = match which.as_deref() {
            Some(s) if s.starts_with("plan:") => s[5..].parse::<u32>().ok(),
            _ => None,
        };
        self.inner
            .view_key(plan, slot)
            .map(u64_dec)
            .map_err(JsValue::from)
    }

    #[wasm_bindgen(js_name = ownTurnBotDecision)]
    pub fn own_turn_bot_decision(&self) -> bool {
        self.inner.own_turn()
    }

    #[wasm_bindgen(js_name = botTurnStillActive)]
    pub fn bot_turn_still_active(&self, player: String) -> Result<bool, JsValue> {
        self.inner
            .bot_turn_still_active_for(&player)
            .map_err(JsValue::from)
    }

    #[wasm_bindgen(js_name = followIndex)]
    pub fn follow_index(&self, view_key: JsValue, action: String) -> Result<JsValue, JsValue> {
        let key = crate::seed_from_js(&view_key)?;
        match self
            .inner
            .follow_index(key, &action)
            .map_err(JsValue::from)?
        {
            Some(i) => Ok(JsValue::from_f64(i as f64)),
            None => Ok(JsValue::NULL),
        }
    }

    #[wasm_bindgen(js_name = engineActionAt)]
    pub fn engine_action_at(&self, which: Option<String>, index: u32) -> Result<String, JsValue> {
        let plan = matches!(which.as_deref(), Some(s) if s == "plan" || s.starts_with("plan:"));
        let slot = match which.as_deref() {
            Some(s) if s.starts_with("plan:") => s[5..].parse::<u32>().ok(),
            _ => None,
        };
        self.inner
            .engine_action_at(plan, index as usize, slot)
            .map_err(JsValue::from)
    }

    #[wasm_bindgen(js_name = planRolloutContinues)]
    pub fn plan_rollout_continues(
        &self,
        actions: u32,
        plan_slot: Option<u32>,
    ) -> Result<bool, JsValue> {
        self.inner
            .plan_rollout_continues(actions, plan_slot)
            .map_err(JsValue::from)
    }

    #[wasm_bindgen(js_name = planJudge)]
    pub fn plan_judge(
        &self,
        spec: String,
        plan_seed: JsValue,
        plan_slot: Option<u32>,
    ) -> Result<f32, JsValue> {
        let seed = crate::seed_from_js(&plan_seed)?;
        self.inner
            .plan_judge(&spec, seed, plan_slot)
            .map_err(JsValue::from)
    }

    #[wasm_bindgen(js_name = planJudgeTerminal)]
    pub fn plan_judge_terminal(
        &self,
        spec: String,
        plan_slot: Option<u32>,
    ) -> Result<JsValue, JsValue> {
        match self
            .inner
            .plan_judge_terminal(&spec, plan_slot)
            .map_err(JsValue::from)?
        {
            Some(v) => Ok(JsValue::from_f64(f64::from(v))),
            None => Ok(JsValue::NULL),
        }
    }

    #[wasm_bindgen(js_name = planJudgeWorld)]
    pub fn plan_judge_world(
        &self,
        spec: String,
        plan_seed: JsValue,
        world: u32,
        plan_slot: Option<u32>,
    ) -> Result<f32, JsValue> {
        let seed = crate::seed_from_js(&plan_seed)?;
        self.inner
            .plan_judge_world(&spec, seed, world, plan_slot)
            .map_err(JsValue::from)
    }

    #[wasm_bindgen(js_name = copyPlanFromLive)]
    pub fn copy_plan_from_live(&self, plan_slot: Option<u32>) -> Result<(), JsValue> {
        self.inner
            .copy_plan_from_live(plan_slot)
            .map_err(JsValue::from)
    }

    #[wasm_bindgen(js_name = planHash)]
    pub fn plan_hash(&self, plan_slot: Option<u32>) -> Result<String, JsValue> {
        self.inner.plan_hash(plan_slot).map_err(JsValue::from)
    }

    #[wasm_bindgen(js_name = planBotTurnStillActive)]
    pub fn plan_bot_turn_still_active(
        &self,
        player: String,
        plan_slot: Option<u32>,
    ) -> Result<bool, JsValue> {
        self.inner
            .plan_bot_turn_still_active(&player, plan_slot)
            .map_err(JsValue::from)
    }

    /// Native `H0::choose` plan values for the live position (fidelity checks).
    #[wasm_bindgen(js_name = nativeBestofPlanValues)]
    pub fn native_bestof_plan_values(
        &self,
        spec: String,
        seed: JsValue,
    ) -> Result<Vec<f32>, JsValue> {
        let seed = crate::seed_from_js(&seed)?;
        self.inner
            .native_bestof_plan_values(&spec, seed)
            .map_err(JsValue::from)
    }
}

#[wasm_bindgen(js_name = planJudgeReduce)]
pub fn js_plan_judge_reduce(values: Vec<f32>) -> f32 {
    judge_plan_reduce(&values)
}

#[wasm_bindgen(js_name = planSeedFromDecisionSeed)]
pub fn js_plan_seed_from_decision_seed(seed: JsValue) -> Result<String, JsValue> {
    let seed = crate::seed_from_js(&seed)?;
    Ok(u64_dec(plan_seed_from_decision_seed(seed)))
}

#[wasm_bindgen(js_name = mixSeed)]
pub fn js_mix_seed(a: JsValue, b: JsValue) -> Result<String, JsValue> {
    let a = crate::seed_from_js(&a)?;
    let b = crate::seed_from_js(&b)?;
    Ok(u64_dec(mix_seed(a, b)))
}

#[wasm_bindgen(js_name = rolloutDecisionSeed)]
pub fn js_rollout_decision_seed(
    plan_seed: JsValue,
    plan_index: u32,
    action_index: u32,
) -> Result<String, JsValue> {
    let plan_seed = crate::seed_from_js(&plan_seed)?;
    Ok(u64_dec(rollout_decision_seed(
        plan_seed,
        plan_index,
        action_index,
    )))
}

#[wasm_bindgen(js_name = rolloutSpec)]
pub fn js_rollout_spec(spec: String) -> Result<String, JsValue> {
    rollout_spec(&spec).map_err(JsValue::from)
}

#[wasm_bindgen(js_name = stripBestofKeys)]
pub fn js_strip_bestof_keys(spec: String) -> String {
    strip_bestof_keys(&spec)
}

#[wasm_bindgen(js_name = specBestof)]
pub fn js_spec_bestof(spec: String) -> u32 {
    parse_h0_policy(&spec).map(|h| h.bestof).unwrap_or(1)
}

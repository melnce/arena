//! Stepped H0 bot decisions for multi-worker wasm clients.

use arena_engine::{
    by_name, encode_engine_action, kill_det_skip, kill_roll_skip, legal_actions, parse_h0_policy,
    policy_rng, refuse_bestof, to_neutral, world_skip, H0Job, JobStep, KillDetOutcome,
    KillRollOutcome, Policy, State, WorldOutcome,
};
use serde::Serialize;
use wasm_bindgen::prelude::*;

use crate::inner::{GameInner, PLAN_SLOT_COUNT};
use crate::Game;

#[derive(Serialize)]
struct StepJson {
    step: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    roll: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    budgets: Option<Vec<u32>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    action: Option<serde_json::Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    engine_action: Option<serde_json::Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    value: Option<serde_json::Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    stage: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    plan_seed: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    plans: Option<Vec<Vec<serde_json::Value>>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    tasks: Option<Vec<serde_json::Value>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    rest: Option<Vec<serde_json::Value>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    candidates: Option<serde_json::Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    kills: Option<(u32, u32, u32, u32)>,
}

fn which_plan(which: &Option<String>) -> bool {
    matches!(which.as_deref(), Some(s) if s == "plan" || s.starts_with("plan:"))
}

/// `"plan"` / `"plan:0"` → slot 0; `"plan:N"` → slot N; anything else → live.
fn which_slot(which: &Option<String>) -> usize {
    match which.as_deref() {
        Some("plan") => 0,
        Some(s) if s.starts_with("plan:") => s[5..]
            .parse::<usize>()
            .ok()
            .filter(|&i| i < PLAN_SLOT_COUNT)
            .unwrap_or(0),
        _ => 0,
    }
}

fn skip_u32(skip: Option<u32>) -> u32 {
    skip.unwrap_or(0)
}

fn step_to_json(db: &arena_engine::CardDb, state: &State, step: JobStep) -> Result<String, String> {
    step_to_json_rest(db, state, step, &[])
}

type CandsKills = (Option<serde_json::Value>, Option<(u32, u32, u32, u32)>);

fn explain_cands_kills(rec: Option<&arena_engine::ExplainRecord>) -> CandsKills {
    let Some(pe) = rec.and_then(|r| r.plans.as_ref()) else {
        return (None, None);
    };
    let cands = serde_json::to_value(&pe.candidates).ok();
    let kills = pe.rounds.as_ref().and_then(|r| r.kills);
    (cands, kills)
}

fn step_to_json_rest(
    db: &arena_engine::CardDb,
    state: &State,
    step: JobStep,
    rest: &[(u64, arena_engine::Action)],
) -> Result<String, String> {
    step_to_json_rest_explain(db, state, step, rest, None)
}

fn step_to_json_rest_explain(
    db: &arena_engine::CardDb,
    state: &State,
    step: JobStep,
    rest: &[(u64, arena_engine::Action)],
    rec: Option<&arena_engine::ExplainRecord>,
) -> Result<String, String> {
    let legal = legal_actions(db, state);
    match step {
        JobStep::Done { index, value } => {
            let idx = index as usize;
            if idx >= legal.len() {
                return Err(format!("job chose {idx} past legal_len={}", legal.len()));
            }
            let action =
                serde_json::to_value(to_neutral(state, &legal[idx])).map_err(|e| e.to_string())?;
            let engine_action = serde_json::from_str(&encode_engine_action(&legal[idx])?)
                .map_err(|e: serde_json::Error| e.to_string())?;
            let value = value.map(serde_json::Value::from);
            let (candidates, kills) = explain_cands_kills(rec);
            serde_json::to_string(&StepJson {
                step: "done",
                roll: None,
                budgets: None,
                action: Some(action),
                engine_action: Some(engine_action),
                value,
                stage: None,
                plan_seed: None,
                plans: None,
                tasks: None,
                rest: if rest.is_empty() {
                    None
                } else {
                    Some(
                        rest.iter()
                            .filter_map(|(k, a)| {
                                let s = encode_engine_action(a).ok()?;
                                let action: serde_json::Value = serde_json::from_str(&s).ok()?;
                                Some(serde_json::json!({
                                    "view_key": k.to_string(),
                                    "action": action
                                }))
                            })
                            .collect(),
                    )
                },
                candidates,
                kills,
            })
            .map_err(|e| e.to_string())
        }
        JobStep::Kill { roll } => serde_json::to_string(&StepJson {
            step: "kill",
            roll: Some(roll),
            budgets: None,
            action: None,
            engine_action: None,
            value: None,
            stage: None,
            plan_seed: None,
            plans: None,
            tasks: None,
            rest: None,
            candidates: None,
            kills: None,
        })
        .map_err(|e| e.to_string()),
        JobStep::AwaitRoll => serde_json::to_string(&StepJson {
            step: "await_roll",
            roll: None,
            budgets: None,
            action: None,
            engine_action: None,
            value: None,
            stage: None,
            plan_seed: None,
            plans: None,
            tasks: None,
            rest: None,
            candidates: None,
            kills: None,
        })
        .map_err(|e| e.to_string()),
        JobStep::Worlds { budgets } => serde_json::to_string(&StepJson {
            step: "worlds",
            roll: None,
            budgets: Some(budgets),
            action: None,
            engine_action: None,
            value: None,
            stage: None,
            plan_seed: None,
            plans: None,
            tasks: None,
            rest: None,
            candidates: None,
            kills: None,
        })
        .map_err(|e| e.to_string()),
        JobStep::Tasks {
            stage,
            plan_seed,
            plans,
            tasks,
        } => {
            let plans_json: Vec<Vec<serde_json::Value>> = plans
                .iter()
                .map(|p| {
                    p.iter()
                        .map(|s| serde_json::from_str(s).unwrap_or(serde_json::Value::Null))
                        .collect()
                })
                .collect();
            let tasks_json: Vec<serde_json::Value> = tasks
                .iter()
                .map(|t| serde_json::json!({"stage": t.stage, "plan": t.plan, "world": t.world}))
                .collect();
            serde_json::to_string(&StepJson {
                step: "tasks",
                roll: None,
                budgets: None,
                action: None,
                engine_action: None,
                value: None,
                stage: Some(stage),
                plan_seed: Some(plan_seed.to_string()),
                plans: Some(plans_json),
                tasks: Some(tasks_json),
                rest: None,
                candidates: None,
                kills: None,
            })
            .map_err(|e| e.to_string())
        }
    }
}

fn with_target_state<R>(
    inner: &GameInner,
    plan: bool,
    slot: usize,
    f: impl FnOnce(&State) -> Result<R, String>,
) -> Result<R, String> {
    if plan {
        let g = inner.plan_borrow(slot)?;
        f(&g)
    } else {
        f(inner.state())
    }
}

#[wasm_bindgen]
impl Game {
    #[wasm_bindgen(js_name = h0JobStart)]
    pub fn h0_job_start(
        &self,
        policy: String,
        seed: JsValue,
        which: Option<String>,
        skip: Option<u32>,
        carried_plan: Option<String>,
    ) -> Result<String, JsValue> {
        let seed = crate::seed_from_js(&seed)?;
        let plan = which_plan(&which);
        let slot = which_slot(&which);
        let skip = skip_u32(skip);
        let db = self.inner.db();
        *self.inner.job_slot(plan, slot) = None;
        let carried = match carried_plan.as_deref() {
            None | Some("") => None,
            Some(raw) => {
                let vals: Vec<serde_json::Value> =
                    serde_json::from_str(raw).map_err(|e| JsValue::from_str(&e.to_string()))?;
                let acts: Result<Vec<_>, _> = vals
                    .iter()
                    .map(|v| arena_engine::decode_engine_action(&v.to_string()))
                    .collect();
                Some(acts.map_err(JsValue::from)?)
            }
        };
        let (mut job, step) = with_target_state(&self.inner, plan, slot, |st| {
            H0Job::start_skip_carried(db, st, &policy, seed, skip, carried.clone())
        })
        .map_err(JsValue::from)?;
        job.arm_explain();
        *self.inner.job_slot(plan, slot) = Some(job);
        with_target_state(&self.inner, plan, slot, |st| {
            step_to_json(self.inner.db(), st, step)
        })
        .map_err(JsValue::from)
    }

    #[wasm_bindgen(js_name = h0KillDet)]
    pub fn h0_kill_det(
        &self,
        policy: String,
        seed: JsValue,
        which: Option<String>,
        skip: Option<u32>,
    ) -> Result<String, JsValue> {
        let seed = crate::seed_from_js(&seed)?;
        let plan = which_plan(&which);
        let slot = which_slot(&which);
        let skip = skip_u32(skip);
        let out = with_target_state(&self.inner, plan, slot, |st| {
            kill_det_skip(self.inner.db(), st, &policy, seed, skip)
        })
        .map_err(JsValue::from)?;
        serde_json::to_string(&out).map_err(|e| JsValue::from_str(&e.to_string()))
    }

    #[wasm_bindgen(js_name = h0KillRoll)]
    pub fn h0_kill_roll(
        &self,
        policy: String,
        seed: JsValue,
        which: Option<String>,
        skip: Option<u32>,
    ) -> Result<String, JsValue> {
        let seed = crate::seed_from_js(&seed)?;
        let plan = which_plan(&which);
        let slot = which_slot(&which);
        let skip = skip_u32(skip);
        let out = with_target_state(&self.inner, plan, slot, |st| {
            kill_roll_skip(self.inner.db(), st, &policy, seed, skip)
        })
        .map_err(JsValue::from)?;
        serde_json::to_string(&out).map_err(|e| JsValue::from_str(&e.to_string()))
    }

    #[wasm_bindgen(js_name = h0JobKillDet)]
    pub fn h0_job_kill_det(
        &self,
        outcome_json: String,
        which: Option<String>,
    ) -> Result<String, JsValue> {
        let plan = which_plan(&which);
        let slot = which_slot(&which);
        let outcome: KillDetOutcome =
            serde_json::from_str(&outcome_json).map_err(|e| JsValue::from_str(&e.to_string()))?;
        let db = self.inner.db();
        let step = {
            let mut guard = self.inner.job_slot(plan, slot);
            let job = guard
                .as_mut()
                .ok_or_else(|| JsValue::from_str("no h0 job in progress; call h0JobStart first"))?;
            job.provide_kill_det(db, outcome).map_err(JsValue::from)?
        };
        with_target_state(&self.inner, plan, slot, |st| {
            step_to_json(self.inner.db(), st, step)
        })
        .map_err(JsValue::from)
    }

    #[wasm_bindgen(js_name = h0JobKillRoll)]
    pub fn h0_job_kill_roll(
        &self,
        outcome_json: String,
        which: Option<String>,
    ) -> Result<String, JsValue> {
        let plan = which_plan(&which);
        let slot = which_slot(&which);
        let outcome: KillRollOutcome =
            serde_json::from_str(&outcome_json).map_err(|e| JsValue::from_str(&e.to_string()))?;
        let db = self.inner.db();
        let step = {
            let mut guard = self.inner.job_slot(plan, slot);
            let job = guard
                .as_mut()
                .ok_or_else(|| JsValue::from_str("no h0 job in progress; call h0JobStart first"))?;
            job.provide_kill_roll(db, outcome).map_err(JsValue::from)?
        };
        with_target_state(&self.inner, plan, slot, |st| {
            step_to_json(self.inner.db(), st, step)
        })
        .map_err(JsValue::from)
    }

    #[wasm_bindgen(js_name = h0JobWorld)]
    pub fn h0_job_world(
        &self,
        policy: String,
        seed: JsValue,
        r: u32,
        budget: u32,
        which: Option<String>,
        skip: Option<u32>,
    ) -> Result<String, JsValue> {
        let seed = crate::seed_from_js(&seed)?;
        let plan = which_plan(&which);
        let slot = which_slot(&which);
        let skip = skip_u32(skip);
        let out = with_target_state(&self.inner, plan, slot, |st| {
            world_skip(self.inner.db(), st, &policy, seed, r as usize, budget, skip)
        })
        .map_err(JsValue::from)?;
        serde_json::to_string(&out).map_err(|e| JsValue::from_str(&e.to_string()))
    }

    #[wasm_bindgen(js_name = h0JobFinish)]
    pub fn h0_job_finish(
        &self,
        outcomes_json: String,
        which: Option<String>,
    ) -> Result<String, JsValue> {
        let plan = which_plan(&which);
        let slot = which_slot(&which);
        let worlds: Vec<WorldOutcome> =
            serde_json::from_str(&outcomes_json).map_err(|e| JsValue::from_str(&e.to_string()))?;
        let db = self.inner.db();
        let (step, rest, rec) = {
            let mut guard = self.inner.job_slot(plan, slot);
            let job = guard
                .as_mut()
                .ok_or_else(|| JsValue::from_str("no h0 job in progress; call h0JobStart first"))?;
            let step = job.finish(db, &worlds).map_err(JsValue::from)?;
            let rest = if matches!(step, JobStep::Done { .. }) {
                job.remaining_plan_steps()
            } else {
                Vec::new()
            };
            let rec = matches!(step, JobStep::Done { .. })
                .then(|| job.take_explain())
                .flatten();
            (step, rest, rec)
        };
        let keep = matches!(step, JobStep::Tasks { .. });
        if !keep {
            *self.inner.job_slot(plan, slot) = None;
        }
        with_target_state(&self.inner, plan, slot, |st| {
            step_to_json_rest_explain(self.inner.db(), st, step, &rest, rec.as_ref())
        })
        .map_err(JsValue::from)
    }

    #[wasm_bindgen(js_name = h0JobProvideTasks)]
    pub fn h0_job_provide_tasks(
        &self,
        values_json: String,
        abort: Option<bool>,
        which: Option<String>,
    ) -> Result<String, JsValue> {
        let plan = which_plan(&which);
        let slot = which_slot(&which);
        let values: Vec<f32> =
            serde_json::from_str(&values_json).map_err(|e| JsValue::from_str(&e.to_string()))?;
        let db = self.inner.db();
        let (step, rest, rec) = {
            let mut guard = self.inner.job_slot(plan, slot);
            let job = guard
                .as_mut()
                .ok_or_else(|| JsValue::from_str("no h0 job in progress; call h0JobStart first"))?;
            let step = job
                .provide_tasks(db, &values, abort.unwrap_or(false))
                .map_err(JsValue::from)?;
            let rest = if matches!(step, JobStep::Done { .. }) {
                job.remaining_plan_steps()
            } else {
                Vec::new()
            };
            let rec = matches!(step, JobStep::Done { .. })
                .then(|| job.take_explain())
                .flatten();
            (step, rest, rec)
        };
        let keep = matches!(step, JobStep::Tasks { .. });
        if !keep {
            *self.inner.job_slot(plan, slot) = None;
        }
        with_target_state(&self.inner, plan, slot, |st| {
            step_to_json_rest_explain(self.inner.db(), st, step, &rest, rec.as_ref())
        })
        .map_err(JsValue::from)
    }

    #[wasm_bindgen(js_name = plansLookWorld)]
    pub fn plans_look_world(
        &self,
        policy: String,
        plan_json: String,
        plan_seed: JsValue,
        world: u32,
        which: Option<String>,
    ) -> Result<f32, JsValue> {
        use arena_engine::{decode_engine_action, plans_look_world};
        let seed = crate::seed_from_js(&plan_seed)?;
        let plan = which_plan(&which);
        let slot = which_slot(&which);
        let raw: Vec<serde_json::Value> =
            serde_json::from_str(&plan_json).map_err(|e| JsValue::from_str(&e.to_string()))?;
        let actions: Result<Vec<_>, _> = raw
            .iter()
            .map(|v| decode_engine_action(&v.to_string()))
            .collect();
        let actions = actions.map_err(JsValue::from)?;
        with_target_state(&self.inner, plan, slot, |st| {
            plans_look_world(&policy, self.inner.db(), st, &actions, seed, world)
        })
        .map_err(JsValue::from)
    }

    #[wasm_bindgen(js_name = roundsLookWorld)]
    pub fn rounds_look_world(
        &self,
        policy: String,
        plan_json: String,
        plan_seed: JsValue,
        world: u32,
        which: Option<String>,
    ) -> Result<f32, JsValue> {
        use arena_engine::{decode_engine_action, rounds_look_world};
        let seed = crate::seed_from_js(&plan_seed)?;
        let plan = which_plan(&which);
        let slot = which_slot(&which);
        let raw: Vec<serde_json::Value> =
            serde_json::from_str(&plan_json).map_err(|e| JsValue::from_str(&e.to_string()))?;
        let actions: Result<Vec<_>, _> = raw
            .iter()
            .map(|v| decode_engine_action(&v.to_string()))
            .collect();
        let actions = actions.map_err(JsValue::from)?;
        with_target_state(&self.inner, plan, slot, |st| {
            rounds_look_world(&policy, self.inner.db(), st, &actions, seed, world)
        })
        .map_err(JsValue::from)
    }

    #[wasm_bindgen(js_name = botActionValue)]
    pub fn bot_action_value(&self, policy: String, seed: JsValue) -> Result<String, JsValue> {
        refuse_bestof(&policy, "botActionValue").map_err(JsValue::from)?;
        let seed = crate::seed_from_js(&seed)?;
        let db = self.inner.db();
        let legal = legal_actions(db, self.inner.state());
        if legal.is_empty() {
            return Err(JsValue::from_str("no legal actions"));
        }
        let mut rng = policy_rng(seed);
        let (idx, value, rec) = if let Ok(mut h) = parse_h0_policy(&policy) {
            h.arm_explain();
            let idx = Policy::choose(&mut h, db, self.inner.state(), &legal, &mut rng);
            let value = h.last_value();
            let rec = h.take_explain();
            (idx, value, rec)
        } else {
            let mut boxed = by_name(&policy, seed)
                .ok_or_else(|| JsValue::from_str(&format!("unknown policy {policy}")))?;
            let idx = boxed.choose(db, self.inner.state(), &legal, &mut rng);
            (idx, boxed.last_value(), None)
        };
        if idx >= legal.len() {
            return Err(JsValue::from_str(&format!(
                "policy {policy} chose {idx} past legal_len={}",
                legal.len()
            )));
        }
        let action = serde_json::to_value(to_neutral(self.inner.state(), &legal[idx]))
            .map_err(|e| JsValue::from_str(&e.to_string()))?;
        let value = value
            .map(serde_json::Value::from)
            .unwrap_or(serde_json::Value::Null);
        let (candidates, kills) = explain_cands_kills(rec.as_ref());
        serde_json::to_string(&serde_json::json!({
            "action": action,
            "value": value,
            "candidates": candidates,
            "kills": kills,
        }))
        .map_err(|e| JsValue::from_str(&e.to_string()))
    }
}

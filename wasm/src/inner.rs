//! JSON-neutral game driver. Shared by the wasm-bindgen wrapper and native tests.

use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap};

use arena_engine::{
    acting_player, apply, apply_neutral, board_info, bot_plan_view_key, bot_turn_still_active,
    by_name, decode_engine_action, encode_engine_action, follow_index, hand_info, hash,
    judge_plan_end, legal_actions, legal_actions_neutral, mode_choice_info, names, new_game,
    own_turn_bot_decision, plan_base_from_spec, player_info, policy_rng, refuse_bestof,
    rollout_continues, snapshot_json, to_neutral, CardDb, CardId, First, GameConfig, H0Job,
    NeutralAction, PlayerId, Policy, State,
};

use crate::bundle::card_db;
use crate::ser::{events_json, full_json, phase_str};

pub struct GameInner {
    state: State,
    /// Determinized whole-turn plan copy (browser bestof driver).
    plan: RefCell<Option<State>>,
    /// Bot side that opened the plan (`enter_plan`); not `acting_player` of the copy.
    plan_me: RefCell<Option<PlayerId>>,
    /// Cached by policy name. Recreated empty on `clone` (H0 is stateless today).
    policies: RefCell<HashMap<String, Box<dyn Policy>>>,
    /// In-flight [`H0Job`] for stepped bot decisions on this position.
    h0_job: RefCell<Option<H0Job>>,
    plan_job: RefCell<Option<H0Job>>,
}

impl Clone for GameInner {
    fn clone(&self) -> Self {
        Self {
            state: self.state.clone(),
            plan: RefCell::new(None),
            plan_me: RefCell::new(None),
            policies: RefCell::new(HashMap::new()),
            h0_job: RefCell::new(None),
            plan_job: RefCell::new(None),
        }
    }
}

impl GameInner {
    pub fn new(seed: u64, deck_a: &str, deck_b: &str, first: &str) -> Result<Self, String> {
        let first = parse_first(first)?;
        let deck_a = parse_deck(deck_a)?;
        let deck_b = parse_deck(deck_b)?;
        let state = new_game(
            db(),
            GameConfig {
                seed,
                deck_a,
                deck_b,
                first,
                opening_hands: None,
            },
        )
        .map_err(|e| e.to_string())?;
        Ok(Self {
            state,
            plan: RefCell::new(None),
            plan_me: RefCell::new(None),
            policies: RefCell::new(HashMap::new()),
            h0_job: RefCell::new(None),
            plan_job: RefCell::new(None),
        })
    }

    pub fn legal(&self) -> Result<String, String> {
        let acts = legal_actions_neutral(db(), &self.state);
        serde_json::to_string(&acts).map_err(|e| e.to_string())
    }

    pub fn apply(&mut self, action: &str) -> Result<String, String> {
        let parsed: NeutralAction = serde_json::from_str(action)
            .map_err(|e| format!("parse NeutralAction: {e}; legal_len={}", self.legal_len()))?;
        match apply_neutral(db(), &mut self.state, &parsed) {
            Ok(events) => events_json(&events),
            Err(err) => Err(format!(
                "illegal: {}; action={}; legal_len={}",
                err,
                action.trim(),
                self.legal_len()
            )),
        }
    }

    pub fn snapshot(&self) -> Result<String, String> {
        serde_json::to_string(&snapshot_json(&self.state)).map_err(|e| e.to_string())
    }

    pub fn full(&self) -> Result<String, String> {
        full_json(&self.state)
    }

    pub fn hash(&self) -> String {
        hash(&self.state).to_string()
    }

    pub fn phase(&self) -> String {
        phase_str(&self.state.phase).to_string()
    }

    pub fn acting(&self) -> String {
        acting_player(&self.state).as_str().to_string()
    }

    pub fn active(&self) -> String {
        self.state.active.as_str().to_string()
    }

    pub fn turn(&self) -> u32 {
        self.state.turn
    }

    pub fn winner(&self) -> Option<String> {
        self.state.winner.map(|p| p.as_str().to_string())
    }

    pub(crate) fn state(&self) -> &State {
        &self.state
    }

    pub(crate) fn plan_borrow(&self) -> Result<std::cell::Ref<'_, State>, String> {
        let g = self.plan.borrow();
        if g.is_none() {
            return Err("no plan game; call enterPlan first".into());
        }
        Ok(std::cell::Ref::map(g, |p| p.as_ref().unwrap()))
    }

    pub(crate) fn job_slot(&self, plan: bool) -> std::cell::RefMut<'_, Option<H0Job>> {
        if plan {
            self.plan_job.borrow_mut()
        } else {
            self.h0_job.borrow_mut()
        }
    }

    pub fn enter_plan(&self, spec: &str, plan_seed: u64) -> Result<(), String> {
        let me = acting_player(&self.state);
        let base = plan_base_from_spec(spec, &self.state, me, plan_seed)?;
        *self.plan.borrow_mut() = Some(base);
        *self.plan_me.borrow_mut() = Some(me);
        *self.plan_job.borrow_mut() = None;
        Ok(())
    }

    pub fn clear_plan(&self) {
        *self.plan.borrow_mut() = None;
        *self.plan_me.borrow_mut() = None;
        *self.plan_job.borrow_mut() = None;
    }

    fn plan_side(&self) -> Result<PlayerId, String> {
        self.plan_me
            .borrow()
            .ok_or_else(|| "no plan game; call enterPlan first".to_string())
    }

    pub fn apply_plan_engine_action(&self, json: &str) -> Result<(), String> {
        let action = decode_engine_action(json)?;
        let mut guard = self.plan.borrow_mut();
        let st = guard
            .as_mut()
            .ok_or_else(|| "no plan game; call enterPlan first".to_string())?;
        apply(db(), st, action).map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn view_key(&self, plan: bool) -> Result<u64, String> {
        if plan {
            let g = self.plan.borrow();
            let st = g
                .as_ref()
                .ok_or_else(|| "no plan game; call enterPlan first".to_string())?;
            let me = self.plan_side()?;
            Ok(bot_plan_view_key(st, me))
        } else {
            let me = acting_player(&self.state);
            Ok(bot_plan_view_key(&self.state, me))
        }
    }

    pub fn own_turn(&self) -> bool {
        let me = acting_player(&self.state);
        own_turn_bot_decision(&self.state, me)
    }

    pub fn bot_turn_still_active_for(&self, player: &str) -> Result<bool, String> {
        let me = parse_player(player)?;
        Ok(bot_turn_still_active(&self.state, me))
    }

    pub fn follow_index(&self, view_key: u64, action_json: &str) -> Result<Option<usize>, String> {
        let action = decode_engine_action(action_json)?;
        let me = acting_player(&self.state);
        let legal = legal_actions(db(), &self.state);
        Ok(follow_index(&self.state, me, &legal, view_key, &action))
    }

    pub fn engine_action_at(&self, plan: bool, index: usize) -> Result<String, String> {
        if plan {
            let g = self.plan.borrow();
            let st = g
                .as_ref()
                .ok_or_else(|| "no plan game; call enterPlan first".to_string())?;
            let legal = legal_actions(db(), st);
            if index >= legal.len() {
                return Err(format!("index {index} past legal_len={}", legal.len()));
            }
            encode_engine_action(&legal[index])
        } else {
            let legal = legal_actions(db(), &self.state);
            if index >= legal.len() {
                return Err(format!("index {index} past legal_len={}", legal.len()));
            }
            encode_engine_action(&legal[index])
        }
    }

    pub fn plan_rollout_continues(&self, actions: u32) -> Result<bool, String> {
        let g = self.plan.borrow();
        let st = g
            .as_ref()
            .ok_or_else(|| "no plan game; call enterPlan first".to_string())?;
        let me = self.plan_side()?;
        Ok(rollout_continues(db(), st, me, actions))
    }

    pub fn plan_judge(&self, spec: &str, plan_seed: u64) -> Result<f32, String> {
        let g = self.plan.borrow();
        let st = g
            .as_ref()
            .ok_or_else(|| "no plan game; call enterPlan first".to_string())?;
        let me = self.plan_side()?;
        judge_plan_end(spec, db(), st, me, plan_seed)
    }

    pub fn copy_plan_from_live(&self) -> Result<(), String> {
        *self.plan.borrow_mut() = Some(self.state.clone());
        *self.plan_me.borrow_mut() = Some(acting_player(&self.state));
        *self.plan_job.borrow_mut() = None;
        Ok(())
    }

    pub fn apply_engine_action(&mut self, json: &str) -> Result<String, String> {
        let action = decode_engine_action(json)?;
        match apply(db(), &mut self.state, action) {
            Ok(events) => events_json(&events),
            Err(err) => Err(format!(
                "illegal engine action: {}; action={}; legal_len={}",
                err,
                json.trim(),
                self.legal_len()
            )),
        }
    }

    pub fn engine_action_to_neutral(&self, json: &str) -> Result<String, String> {
        let action = decode_engine_action(json)?;
        serde_json::to_string(&to_neutral(&self.state, &action)).map_err(|e| e.to_string())
    }

    /// One NeutralAction for the acting player via `engine::policy::by_name`.
    pub fn bot_action(&self, policy: &str, seed: u64) -> Result<String, String> {
        let chosen = pick_bot_action(self, policy, seed)?;
        serde_json::to_string(&chosen).map_err(|e| e.to_string())
    }

    pub fn hand_info(&self, player: &str) -> Result<String, String> {
        let who = parse_player(player)?;
        serde_json::to_string(&hand_info(db(), &self.state, who)).map_err(|e| e.to_string())
    }

    pub fn board_info(&self, player: &str) -> Result<String, String> {
        let who = parse_player(player)?;
        serde_json::to_string(&board_info(db(), &self.state, who)).map_err(|e| e.to_string())
    }

    pub fn player_info(&self, player: &str) -> Result<String, String> {
        let who = parse_player(player)?;
        serde_json::to_string(&player_info(db(), &self.state, who)).map_err(|e| e.to_string())
    }

    pub fn mode_choice_info(&self) -> Result<String, String> {
        match mode_choice_info(db(), &self.state) {
            Some(info) => serde_json::to_string(&info).map_err(|e| e.to_string()),
            None => Ok("null".into()),
        }
    }

    pub fn reseed(&mut self, seed: u64) {
        self.state.reseed(seed);
    }

    /// Test helper: grant a printed `cant_attack_leader` lock on a field follower.
    /// No catalog card has that trait without also locking followers.
    pub fn debug_grant_cant_attack_leader(&mut self, player: &str, slot: u8) -> Result<(), String> {
        let who = parse_player(player)?;
        let inst = self
            .state
            .player_mut(who)
            .field
            .get_mut(slot as usize)
            .and_then(|s| s.as_mut())
            .ok_or_else(|| format!("no follower at {player} slot {slot}"))?;
        inst.traits.cant_attack_leader = Some(true);
        Ok(())
    }

    fn legal_len(&self) -> usize {
        legal_actions_neutral(db(), &self.state).len()
    }
}

fn parse_player(s: &str) -> Result<PlayerId, String> {
    match s {
        "a" => Ok(PlayerId::A),
        "b" => Ok(PlayerId::B),
        other => Err(format!("player must be a|b, got {other}")),
    }
}

pub fn bot_policy_names() -> &'static [&'static str] {
    names()
}

pub fn bot_policies_json() -> String {
    serde_json::to_string(bot_policy_names()).expect("botPolicies")
}

fn pick_bot_action(game: &GameInner, policy: &str, seed: u64) -> Result<NeutralAction, String> {
    refuse_bestof(policy, "botAction")?;
    let legal = legal_actions(db(), &game.state);
    if legal.is_empty() {
        return Err("no legal actions".into());
    }
    let mut policies = game.policies.borrow_mut();
    if !policies.contains_key(policy) {
        let boxed = by_name(policy, seed)
            .ok_or_else(|| format!("unknown policy {policy}; available {}", bot_policies_json()))?;
        policies.insert(policy.to_string(), boxed);
    }
    let p = policies.get_mut(policy).expect("policy inserted");
    let mut rng = policy_rng(seed);
    let idx = p.choose(db(), &game.state, &legal, &mut rng);
    if idx >= legal.len() {
        return Err(format!(
            "policy {policy} chose {idx} past legal_len={}",
            legal.len()
        ));
    }
    Ok(to_neutral(&game.state, &legal[idx]))
}

fn db() -> &'static CardDb {
    card_db()
}

fn parse_first(s: &str) -> Result<First, String> {
    match s {
        "coin" => Ok(First::Coin),
        "a" => Ok(First::A),
        "b" => Ok(First::B),
        other => Err(format!("first must be coin|a|b, got {other}")),
    }
}

fn parse_deck(text: &str) -> Result<Vec<CardId>, String> {
    let map: BTreeMap<String, u32> =
        serde_json::from_str(text).map_err(|e| format!("deck JSON: {e}"))?;
    let mut ids = Vec::new();
    for (k, n) in map {
        let id = CardId::parse(&k).ok_or_else(|| format!("invalid card id {k}"))?;
        for _ in 0..n {
            ids.push(id);
        }
    }
    Ok(ids)
}

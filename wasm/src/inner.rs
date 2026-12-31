//! JSON-neutral game driver. Shared by the wasm-bindgen wrapper and native tests.

use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap};
use std::sync::OnceLock;

use arena_engine::{
    acting_player, apply, apply_neutral, board_info, bot_plan_view_key, bot_turn_still_active,
    by_name, decode_engine_action, encode_engine_action, encode_with_vocab, endpts_phase,
    follow_index, hand_info, hash, judge_plan_end, judge_plan_terminal, judge_plan_world,
    legal_actions, legal_actions_neutral, mode_choice_info, names, new_game, own_turn_bot_decision,
    parse_h0_policy, plan_base_from_spec, player_info, policy_rng, refuse_bestof,
    rollout_continues, snapshot_json, to_neutral, vocab, CardDb, CardId, First, GameConfig, H0Job,
    NeutralAction, PlayerId, Policy, PolicyNet, State, ValueNet,
};

use crate::bundle::card_db;
use crate::ser::{events_json, full_json, phase_str};

/// Concurrent `bestof` plans (browser driver). Slot 0 is today's single plan.
pub const PLAN_SLOT_COUNT: usize = 4;

/// One plan copy. `origin` is the live position at `enterPlan` /
/// `copyPlanFromLive` (seen by `me`); it stays fixed while plan actions
/// apply. Every worker receives those broadcasts, so a slot a worker did
/// not enter itself does not arise and the TypeScript messages need not
/// carry the origin.
#[derive(Default)]
struct PlanSlot {
    state: Option<State>,
    origin: Option<State>,
    me: Option<PlayerId>,
    job: Option<H0Job>,
}

pub struct GameInner {
    db: &'static CardDb,
    state: State,
    /// Determinized whole-turn plan copies, keyed by plan index.
    plans: RefCell<[PlanSlot; PLAN_SLOT_COUNT]>,
    /// Cached by policy name. Recreated empty on `clone` (H0 is stateless today).
    policies: RefCell<HashMap<String, Box<dyn Policy>>>,
    /// In-flight [`H0Job`] for stepped live-position bot decisions.
    h0_job: RefCell<Option<H0Job>>,
}

impl Clone for GameInner {
    fn clone(&self) -> Self {
        Self {
            db: self.db,
            state: self.state.clone(),
            plans: RefCell::new(std::array::from_fn(|_| PlanSlot::default())),
            policies: RefCell::new(HashMap::new()),
            h0_job: RefCell::new(None),
        }
    }
}

impl GameInner {
    pub fn new(seed: u64, deck_a: &str, deck_b: &str, first: &str) -> Result<Self, String> {
        Self::with_opts(seed, deck_a, deck_b, first, None)
    }

    pub fn with_opts(
        seed: u64,
        deck_a: &str,
        deck_b: &str,
        first: &str,
        boundary_deaths: Option<&str>,
    ) -> Result<Self, String> {
        let first = parse_first(first)?;
        let deck_a = parse_deck(deck_a)?;
        let deck_b = parse_deck(deck_b)?;
        let db = db_for_boundary_deaths(parse_boundary_deaths(boundary_deaths)?);
        let state = new_game(
            db,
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
            db,
            state,
            plans: RefCell::new(std::array::from_fn(|_| PlanSlot::default())),
            policies: RefCell::new(HashMap::new()),
            h0_job: RefCell::new(None),
        })
    }

    pub fn boundary_deaths(&self) -> &'static str {
        if self.db.as_recorded.turn_passes_before_boundary_deaths {
            "as_recorded"
        } else {
            "rulebook"
        }
    }

    pub(crate) fn db(&self) -> &'static CardDb {
        self.db
    }

    pub fn legal(&self) -> Result<String, String> {
        let acts = legal_actions_neutral(self.db, &self.state);
        serde_json::to_string(&acts).map_err(|e| e.to_string())
    }

    pub fn apply(&mut self, action: &str) -> Result<String, String> {
        let parsed: NeutralAction = serde_json::from_str(action)
            .map_err(|e| format!("parse NeutralAction: {e}; legal_len={}", self.legal_len()))?;
        match apply_neutral(self.db, &mut self.state, &parsed) {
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

    pub fn resolve_plan_slot(slot: Option<u32>) -> Result<usize, String> {
        let i = slot.unwrap_or(0) as usize;
        if i >= PLAN_SLOT_COUNT {
            return Err(format!("plan slot {i} out of range (0..{PLAN_SLOT_COUNT})"));
        }
        Ok(i)
    }

    pub(crate) fn plan_borrow(&self, slot: usize) -> Result<std::cell::Ref<'_, State>, String> {
        let g = self.plans.borrow();
        if g.get(slot).and_then(|p| p.state.as_ref()).is_none() {
            return Err("no plan game; call enterPlan first".into());
        }
        Ok(std::cell::Ref::map(g, move |p| {
            p[slot].state.as_ref().unwrap()
        }))
    }

    pub(crate) fn job_slot(&self, plan: bool, slot: usize) -> std::cell::RefMut<'_, Option<H0Job>> {
        if plan {
            std::cell::RefMut::map(self.plans.borrow_mut(), move |p| &mut p[slot].job)
        } else {
            self.h0_job.borrow_mut()
        }
    }

    pub fn enter_plan(&self, spec: &str, plan_seed: u64, slot: Option<u32>) -> Result<(), String> {
        let slot = Self::resolve_plan_slot(slot)?;
        let me = acting_player(&self.state);
        let base = plan_base_from_spec(spec, &self.state, me, plan_seed)?;
        let mut plans = self.plans.borrow_mut();
        plans[slot] = PlanSlot {
            state: Some(base),
            origin: Some(self.state.clone()),
            me: Some(me),
            job: None,
        };
        Ok(())
    }

    pub fn clear_plan(&self, slot: Option<u32>) -> Result<(), String> {
        let slot = Self::resolve_plan_slot(slot)?;
        self.plans.borrow_mut()[slot] = PlanSlot::default();
        Ok(())
    }

    pub fn apply_plan_engine_action(&self, json: &str, slot: Option<u32>) -> Result<(), String> {
        let slot = Self::resolve_plan_slot(slot)?;
        let action = decode_engine_action(json)?;
        let mut guard = self.plans.borrow_mut();
        let st = guard[slot]
            .state
            .as_mut()
            .ok_or_else(|| "no plan game; call enterPlan first".to_string())?;
        apply(self.db, st, action).map_err(|e| e.to_string())?;
        Ok(())
    }

    fn with_plan<R>(
        &self,
        slot: usize,
        f: impl FnOnce(&State, PlayerId, &State) -> R,
    ) -> Result<R, String> {
        let g = self.plans.borrow();
        let p = g
            .get(slot)
            .ok_or_else(|| format!("plan slot {slot} out of range"))?;
        let st = p
            .state
            .as_ref()
            .ok_or_else(|| "no plan game; call enterPlan first".to_string())?;
        let origin = p
            .origin
            .as_ref()
            .ok_or_else(|| "no plan origin; call enterPlan first".to_string())?;
        let me =
            p.me.ok_or_else(|| "no plan game; call enterPlan first".to_string())?;
        Ok(f(st, me, origin))
    }

    pub fn view_key(&self, plan: bool, slot: Option<u32>) -> Result<u64, String> {
        if plan {
            let slot = Self::resolve_plan_slot(slot)?;
            self.with_plan(slot, |st, me, _origin| bot_plan_view_key(st, me))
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
        let legal = legal_actions(self.db, &self.state);
        Ok(follow_index(&self.state, me, &legal, view_key, &action))
    }

    pub fn engine_action_at(
        &self,
        plan: bool,
        index: usize,
        slot: Option<u32>,
    ) -> Result<String, String> {
        if plan {
            let slot = Self::resolve_plan_slot(slot)?;
            let g = self.plans.borrow();
            let st = g[slot]
                .state
                .as_ref()
                .ok_or_else(|| "no plan game; call enterPlan first".to_string())?;
            let legal = legal_actions(self.db, st);
            if index >= legal.len() {
                return Err(format!("index {index} past legal_len={}", legal.len()));
            }
            encode_engine_action(&legal[index])
        } else {
            let legal = legal_actions(self.db, &self.state);
            if index >= legal.len() {
                return Err(format!("index {index} past legal_len={}", legal.len()));
            }
            encode_engine_action(&legal[index])
        }
    }

    pub fn plan_rollout_continues(&self, actions: u32, slot: Option<u32>) -> Result<bool, String> {
        let slot = Self::resolve_plan_slot(slot)?;
        self.with_plan(slot, |st, me, _origin| {
            rollout_continues(self.db, st, me, actions)
        })
    }

    pub fn plan_judge(&self, spec: &str, plan_seed: u64, slot: Option<u32>) -> Result<f32, String> {
        let slot = Self::resolve_plan_slot(slot)?;
        self.with_plan(slot, |st, me, origin| {
            judge_plan_end(spec, self.db, st, me, plan_seed, origin)
        })?
    }

    pub fn plan_judge_terminal(
        &self,
        spec: &str,
        slot: Option<u32>,
    ) -> Result<Option<f32>, String> {
        let slot = Self::resolve_plan_slot(slot)?;
        self.with_plan(slot, |st, me, _origin| judge_plan_terminal(spec, st, me))?
    }

    pub fn plan_judge_world(
        &self,
        spec: &str,
        plan_seed: u64,
        world: u32,
        slot: Option<u32>,
    ) -> Result<f32, String> {
        let slot = Self::resolve_plan_slot(slot)?;
        self.with_plan(slot, |st, me, origin| {
            judge_plan_world(spec, self.db, st, me, plan_seed, world, origin)
        })?
    }

    pub fn copy_plan_from_live(&self, slot: Option<u32>) -> Result<(), String> {
        let slot = Self::resolve_plan_slot(slot)?;
        self.plans.borrow_mut()[slot] = PlanSlot {
            state: Some(self.state.clone()),
            origin: Some(self.state.clone()),
            me: Some(acting_player(&self.state)),
            job: None,
        };
        Ok(())
    }

    pub fn plan_hash(&self, slot: Option<u32>) -> Result<String, String> {
        let slot = Self::resolve_plan_slot(slot)?;
        self.with_plan(slot, |st, _me, _origin| hash(st).to_string())
    }

    pub fn plan_bot_turn_still_active(
        &self,
        player: &str,
        slot: Option<u32>,
    ) -> Result<bool, String> {
        let me = parse_player(player)?;
        let slot = Self::resolve_plan_slot(slot)?;
        self.with_plan(slot, |st, _me, _origin| bot_turn_still_active(st, me))
    }

    pub fn endpts_phase_for(&self, player: Option<&str>) -> Result<u8, String> {
        let me = match player {
            Some(p) => parse_player(p)?,
            None => acting_player(&self.state),
        };
        Ok(endpts_phase(&self.state, me))
    }

    pub fn apply_engine_action(&mut self, json: &str) -> Result<String, String> {
        let action = decode_engine_action(json)?;
        match apply(self.db, &mut self.state, action) {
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

    /// Residual / linear value of the current position from a JSON model.
    pub fn value_from_json(&self, model_json: &str) -> Result<f32, String> {
        let net = ValueNet::from_json(model_json)?;
        let who = acting_player(&self.state);
        let v = vocab(&self.state);
        let obs = encode_with_vocab(&self.state, who, &v, net.encoding, Some(self.db));
        Ok(net.value(&obs))
    }

    /// Policy-network logits for the acting player (one per engine legal action).
    pub fn policy_logits(&self, model_json: &str, last: u32) -> Result<Vec<f32>, String> {
        let net = PolicyNet::from_json(model_json)?;
        let who = acting_player(&self.state);
        let legal = legal_actions(self.db, &self.state);
        let mut out = Vec::new();
        net.logits(self.db, &self.state, who, last, &legal, &mut out);
        Ok(out)
    }

    /// `pnet=` choose with a JSON model (no filesystem). Same RNG as native `choose`.
    pub fn pnet_choose(&self, model_json: &str, pk: u32, seed: u64) -> Result<String, String> {
        let net = PolicyNet::from_json(model_json)?;
        let mut h = parse_h0_policy("h0:k=1,endpts=h0-endpts-quick-v6,tkill=0")?;
        h.inject_pnet(net, false);
        h.pk = pk.clamp(1, 256);
        let legal = legal_actions(self.db, &self.state);
        if legal.is_empty() {
            return Err("no legal actions".into());
        }
        let mut rng = policy_rng(seed);
        let idx = Policy::choose(&mut h, self.db, &self.state, &legal, &mut rng);
        if idx >= legal.len() {
            return Err(format!("pnet chose {idx} past legal_len={}", legal.len()));
        }
        serde_json::to_string(&to_neutral(&self.state, &legal[idx])).map_err(|e| e.to_string())
    }

    /// Inject a JSON policy model into an h0 spec (no filesystem). Used for
    /// `planpol` / `pnet`+`plans` wasm identity; the job protocol cannot carry a file.
    #[allow(clippy::too_many_arguments)]
    pub fn pnet_inject_choose(
        &self,
        model_json: &str,
        spec: &str,
        seed: u64,
        pk: u32,
        planpol: u32,
        planpoln: u32,
        planpolk: u32,
    ) -> Result<String, String> {
        let net = PolicyNet::from_json(model_json)?;
        let mut h = parse_h0_policy(spec)?;
        if pk > 0 {
            h.pk = pk;
        }
        if planpol > 0 {
            h.planpol = planpol;
            if planpoln > 0 {
                h.planpoln = planpoln;
            }
            if planpolk > 0 {
                h.planpolk = planpolk;
            }
        }
        h.inject_pnet(net, planpol > 0);
        let legal = legal_actions(self.db, &self.state);
        if legal.is_empty() {
            return Err("no legal actions".into());
        }
        let mut rng = policy_rng(seed);
        let idx = Policy::choose(&mut h, self.db, &self.state, &legal, &mut rng);
        if idx >= legal.len() {
            return Err(format!("pnet chose {idx} past legal_len={}", legal.len()));
        }
        let action = serde_json::to_value(to_neutral(&self.state, &legal[idx]))
            .map_err(|e| e.to_string())?;
        let value = h
            .last_value
            .filter(|v| v.is_finite())
            .map(serde_json::Value::from)
            .unwrap_or(serde_json::Value::Null);
        serde_json::to_string(&serde_json::json!({ "action": action, "value": value }))
            .map_err(|e| e.to_string())
    }

    pub fn hand_info(&self, player: &str) -> Result<String, String> {
        let who = parse_player(player)?;
        serde_json::to_string(&hand_info(self.db, &self.state, who)).map_err(|e| e.to_string())
    }

    pub fn board_info(&self, player: &str) -> Result<String, String> {
        let who = parse_player(player)?;
        serde_json::to_string(&board_info(self.db, &self.state, who)).map_err(|e| e.to_string())
    }

    pub fn player_info(&self, player: &str) -> Result<String, String> {
        let who = parse_player(player)?;
        serde_json::to_string(&player_info(self.db, &self.state, who)).map_err(|e| e.to_string())
    }

    pub fn mode_choice_info(&self) -> Result<String, String> {
        match mode_choice_info(self.db, &self.state) {
            Some(info) => serde_json::to_string(&info).map_err(|e| e.to_string()),
            None => Ok("null".into()),
        }
    }

    pub fn reseed(&mut self, seed: u64) {
        self.state.reseed(seed);
    }

    /// Native `H0::choose` plan values (`make_plan` judge with this live origin).
    pub fn native_bestof_plan_values(&self, spec: &str, seed: u64) -> Result<Vec<f32>, String> {
        let mut h = parse_h0_policy(spec)?;
        let legal = legal_actions(self.db, &self.state);
        if legal.is_empty() {
            return Err("no legal actions".into());
        }
        let mut rng = policy_rng(seed);
        let _ = Policy::choose(&mut h, self.db, &self.state, &legal, &mut rng);
        Ok(h.bestof_plan_values().to_vec())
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
        legal_actions_neutral(self.db, &self.state).len()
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
    let legal = legal_actions(game.db, &game.state);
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
    let idx = p.choose(game.db, &game.state, &legal, &mut rng);
    if idx >= legal.len() {
        return Err(format!(
            "policy {policy} chose {idx} past legal_len={}",
            legal.len()
        ));
    }
    Ok(to_neutral(&game.state, &legal[idx]))
}

fn parse_boundary_deaths(s: Option<&str>) -> Result<bool, String> {
    match s {
        None | Some("") | Some("rulebook") => Ok(false),
        Some("as_recorded") => Ok(true),
        Some(other) => Err(format!(
            "boundary_deaths must be \"rulebook\" or \"as_recorded\" (got {other:?})"
        )),
    }
}

fn db_for_boundary_deaths(as_recorded: bool) -> &'static CardDb {
    if !as_recorded {
        return card_db();
    }
    static REC: OnceLock<CardDb> = OnceLock::new();
    REC.get_or_init(|| {
        let mut db = card_db().clone();
        db.as_recorded.turn_passes_before_boundary_deaths = true;
        db.as_recorded.rules_before_2026_12_24 = true;
        db.as_recorded.oldest_copy_drawn = true;
        db
    })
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

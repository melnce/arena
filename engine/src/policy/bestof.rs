//! Whole-turn planning (`bestof>1`): simulate several bot turns on one
//! determinized copy, judge end states, follow the best plan during the live turn.

use std::collections::BTreeSet;

use super::super::{bot_turn_still_active, Deal, SearchStats, H0};
use super::{run_h0_decision_mode, JobExecMode};
use serde::{Deserialize, Serialize};

use crate::action::{acting_player, Action};
use crate::apply::{apply, legal_actions};
use crate::card::CardId;
use crate::db::CardDb;
use crate::determinize::determinize_block_hand;
use crate::ids::{AttackTarget, PlayerId};
use crate::limits::MAX_ACTIONS;
use crate::policy::explain::ChoosePath;
use crate::policy::AnyPolicy;
use crate::rng::{policy_rng, Xoshiro256ss};
use crate::search_key::search_key;
use crate::state::{CardInstance, Phase, State};

/// Mix two seeds for derived RNG streams (plan / world indices).
pub fn mix_seed(a: u64, b: u64) -> u64 {
    policy_rng(a.wrapping_mul(0x9E37_79B9_7F4A_7C15).wrapping_add(b)).next_u64()
}

/// Test-only offset on protocol rollout seeds. Must stay `0` in production.
/// Gate 3 sets this to `1`, confirms the fidelity test fails, then restores it.
pub const ROLLOUT_SEED_BUMP: u64 = 0;

/// Salt for the per-turn judge deal seed (`mix_seed(plan_seed, this)`).
/// Distinct from the rollout search salt `0x1000`.
pub const JUDGE_DEAL_SEED_SALT: u64 = 0x2000;

/// First draw from `policy_rng(decision_seed)`, matching `make_plan`.
pub fn plan_seed_from_decision_seed(decision_seed: u64) -> u64 {
    policy_rng(decision_seed).next_u64()
}

/// `search_base` for candidate `plan_index` (native: `mix_seed(plan_seed, i + 0x1000)`).
pub fn rollout_search_base(plan_seed: u64, plan_index: u32) -> u64 {
    mix_seed(plan_seed, u64::from(plan_index).wrapping_add(0x1000))
}

/// Seed for rollout step `action_index` of candidate `plan_index`.
pub fn rollout_decision_seed(plan_seed: u64, plan_index: u32, action_index: u32) -> u64 {
    mix_seed(
        rollout_search_base(plan_seed, plan_index),
        action_index as u64,
    )
    .wrapping_add(ROLLOUT_SEED_BUMP)
}

/// Judge world seed (native: `mix_seed(plan_seed, w + 1)`).
pub fn judge_world_seed(plan_seed: u64, world: u32) -> u64 {
    mix_seed(plan_seed, u64::from(world).wrapping_add(1))
}

/// One deal seed per planned turn, shared by every plan and every judge world.
pub fn judge_deal_seed(plan_seed: u64) -> u64 {
    mix_seed(plan_seed, JUDGE_DEAL_SEED_SALT)
}

fn judge_deal_and_world(h: &H0, plan_seed: u64, world: u32) -> (u64, u32) {
    if h.bestof_one_hand {
        (0, 0)
    } else {
        (judge_deal_seed(plan_seed), world)
    }
}

/// Determinized copy of `end` for judge world `world` (`deal=block` uses
/// [`judge_deal_seed`] and the world's own index so the 16 worlds hold
/// distinct opponent hands).
fn judge_world_root(h: &H0, end: &State, me: PlayerId, plan_seed: u64, world: u32) -> State {
    let block = h.deal == Deal::Block && h.hread.is_none();
    let wseed = judge_world_seed(plan_seed, world);
    let (deal_seed, world) = judge_deal_and_world(h, plan_seed, world);
    determinize_block_hand(
        end,
        me,
        wseed,
        deal_seed,
        world,
        h.info,
        None,
        block,
        h.hread_deal(),
        h.hand_deal(),
    )
}

/// Drop `bestof` / `bestofk` / `bestofre` from an h0 spec string.
pub fn strip_bestof_keys(spec: &str) -> String {
    let spec = spec.trim();
    if spec == "h0" || !spec.starts_with("h0:") {
        return spec.to_string();
    }
    let rest = &spec[3..];
    let kept: Vec<&str> = rest
        .split(',')
        .map(str::trim)
        .filter(|p| !p.is_empty())
        .filter(|p| {
            let key = p.split('=').next().unwrap_or("");
            key != "bestof" && key != "bestofk" && key != "bestofre"
        })
        .collect();
    if kept.is_empty() {
        "h0".to_string()
    } else {
        format!("h0:{}", kept.join(","))
    }
}

/// Spec used for each in-plan h0 job (`bestof=1`).
pub fn rollout_spec(spec: &str) -> Result<String, String> {
    let mut h = parse_h0_policy(spec)?;
    h.bestof = 1;
    Ok(AnyPolicy::H0(h).spec())
}

pub fn parse_h0_policy(spec: &str) -> Result<H0, String> {
    match AnyPolicy::parse_spec(spec.trim())? {
        AnyPolicy::H0(h) => Ok(h),
        other => Err(format!("expected h0 spec, got {other:?}")),
    }
}

pub fn refuse_bestof(spec: &str, where_: &str) -> Result<(), String> {
    if let Ok(h) = parse_h0_policy(spec) {
        if h.bestof > 1 {
            return Err(format!(
                "{where_} does not support bestof>1 (got bestof={})",
                h.bestof
            ));
        }
    }
    Ok(())
}

/// Native follow test: view key plus engine `Action ==` in the live legal list.
pub fn follow_index(
    state: &State,
    me: PlayerId,
    legal: &[Action],
    view_key: u64,
    action: &Action,
) -> Option<usize> {
    if bot_plan_view_key(state, me) != view_key {
        return None;
    }
    legal.iter().position(|a| a == action)
}

/// Same loop exits as `rollout_bot_turn`.
pub fn rollout_continues(db: &CardDb, pos: &State, me: PlayerId, actions: u32) -> bool {
    bot_turn_still_active(pos, me)
        && pos.winner.is_none()
        && actions < MAX_ACTIONS
        && acting_player(pos) == me
        && !legal_actions(db, pos).is_empty()
}

pub fn judge_plan_end(
    spec: &str,
    db: &CardDb,
    end: &State,
    me: PlayerId,
    plan_seed: u64,
    origin: &State,
) -> Result<f32, String> {
    let mut h = parse_h0_policy(spec)?;
    h.bestof = 1;
    h.reset_turn_world_cache();
    h.stats = SearchStats::default();
    Ok(judge_end_value_at(&mut h, db, end, me, plan_seed, origin))
}

/// Terminal plan-end value (`Some`) or `None` if the judge must run `bestofk` worlds.
pub fn judge_plan_terminal(spec: &str, end: &State, me: PlayerId) -> Result<Option<f32>, String> {
    let h = parse_h0_policy(spec)?;
    if let Some(w) = end.winner {
        return Ok(Some(if w == me { h.wv } else { -h.wv }));
    }
    if matches!(end.phase, Phase::Terminal) {
        return Ok(Some(0.0));
    }
    Ok(None)
}

/// One `bestofk` judge world; same arithmetic as one iteration of [`judge_end_value_at`].
pub fn judge_plan_world(
    spec: &str,
    db: &CardDb,
    end: &State,
    me: PlayerId,
    plan_seed: u64,
    world: u32,
    origin: &State,
) -> Result<f32, String> {
    let mut h = parse_h0_policy(spec)?;
    h.bestof = 1;
    h.reset_turn_world_cache();
    h.stats = SearchStats::default();
    if let Some(v) = judge_plan_terminal(spec, end, me)? {
        return Ok(v);
    }
    let base = judge_origin_base(&h, db, origin, me);
    let root = judge_world_root(&h, end, me, plan_seed, world);
    Ok(h.opponent_value_with_base(db, &root, me, base))
}

/// Sequential f32 mean, matching [`judge_end_value_at`]: `sum += v` then `/ k`.
pub fn judge_plan_reduce(values: &[f32]) -> f32 {
    if values.is_empty() {
        return 0.0;
    }
    let mut sum = 0.0f32;
    for &v in values {
        sum += v;
    }
    sum / values.len() as f32
}

fn parse_h0_policy_for_deal(spec: &str) -> Result<H0, String> {
    parse_h0_policy(spec)
}

pub fn plan_base_from_spec(
    spec: &str,
    state: &State,
    me: PlayerId,
    plan_seed: u64,
) -> Result<State, String> {
    let h = parse_h0_policy_for_deal(spec)?;
    Ok(plan_deal_base(&h, state, me, plan_seed))
}

#[derive(Clone, Debug)]
struct PlanStep {
    view_key: u64,
    action: Action,
}

#[derive(Clone, Debug)]
struct ActivePlan {
    judged_value: f32,
    steps: Vec<PlanStep>,
    step_ix: usize,
}

#[derive(Clone, Debug)]
pub struct BestofRuntime {
    turn: u32,
    active: crate::ids::PlayerId,
    me: crate::ids::PlayerId,
    plan: Option<ActivePlan>,
    replans: u32,
    /// Once the re-plan budget is spent (or the first plan diverged with
    /// `bestofre=0`), later decisions this turn must not plan again.
    planning_closed: bool,
    last_values: Vec<f32>,
    last_kept: u32,
}

impl Default for BestofRuntime {
    fn default() -> Self {
        Self {
            turn: 0,
            active: crate::ids::PlayerId::A,
            me: crate::ids::PlayerId::A,
            plan: None,
            replans: 0,
            planning_closed: false,
            last_values: Vec::new(),
            last_kept: 0,
        }
    }
}

impl BestofRuntime {
    fn sync_turn(&mut self, state: &State, me: crate::ids::PlayerId) {
        if self.turn != state.turn
            || self.active != state.active
            || self.me != me
            || state.winner.is_some()
            || matches!(state.phase, Phase::Terminal)
        {
            self.plan = None;
            self.replans = 0;
            self.planning_closed = false;
            self.last_values.clear();
            self.last_kept = 0;
            self.turn = state.turn;
            self.active = state.active;
            self.me = me;
        }
    }

    fn drop_plan(&mut self, stats: &mut SearchStats) {
        if self.plan.is_some() {
            stats.bestof_divergences += 1;
        }
        self.plan = None;
    }

    pub fn last_values(&self) -> &[f32] {
        &self.last_values
    }

    pub fn last_kept(&self) -> u32 {
        self.last_kept
    }

    pub fn planning_closed(&self) -> bool {
        self.planning_closed
    }
}

fn plan_enabled(h: &H0) -> bool {
    h.bestof > 1
}

fn h0_for_plan_rollout(h: &H0) -> H0 {
    let mut c = h.clone();
    c.bestof = 1;
    c.bestof_runtime = BestofRuntime::default();
    c.reset_turn_world_cache();
    c.last_value = None;
    c.last_path = None;
    c.stats = SearchStats::default();
    c
}

pub fn plan_deal_base(h: &H0, state: &State, me: crate::ids::PlayerId, plan_seed: u64) -> State {
    let block = h.deal == Deal::Block && h.hread.is_none();
    let (deal_seed, world) = judge_deal_and_world(h, plan_seed, 0);
    determinize_block_hand(
        state,
        me,
        plan_seed,
        deal_seed,
        world,
        h.info,
        None,
        block,
        h.hread_deal(),
        h.hand_deal(),
    )
}

/// Points of `origin` (the live position where the plan was made, seen by
/// `me`) subtracted by the judge so a plan's value stays on the won/lost
/// scale (`±wv`). Terminal worlds skip this.
fn judge_origin_base(h: &H0, db: &CardDb, origin: &State, me: PlayerId) -> f64 {
    if !h.endpts_judge {
        return 0.0;
    }
    match h.endpts.as_ref() {
        Some(t) => t.points_opts(db, origin, me, h.endpts_opts),
        None => 0.0,
    }
}

/// Judge a plan end. `origin` is the position where the plan was made, seen
/// by `me`; its points are subtracted so the judged value stays on the
/// won/lost scale (`±wv`). Terminal worlds pass through unchanged. The WASM
/// plan slot keeps `origin` from `enterPlan` / `copyPlanFromLive`.
pub fn judge_end_value_at(
    h: &mut H0,
    db: &CardDb,
    end: &State,
    me: crate::ids::PlayerId,
    plan_seed: u64,
    origin: &State,
) -> f32 {
    if let Some(w) = end.winner {
        return if w == me { h.wv } else { -h.wv };
    }
    if matches!(end.phase, Phase::Terminal) {
        return 0.0;
    }
    let base = judge_origin_base(h, db, origin, me);
    let endpts_saved = if h.endpts_judge {
        None
    } else {
        h.endpts.take()
    };
    let mut sum = 0.0f32;
    let k = h.bestofk;
    for w in 0..k {
        h.stats.bestof_judge_calls += 1;
        let root = judge_world_root(h, end, me, plan_seed, w);
        sum += h.opponent_value_with_base(db, &root, me, base);
    }
    if let Some(t) = endpts_saved {
        h.endpts = Some(t);
    }
    sum / k as f32
}

fn accum_xsoft_stats(dst: &mut SearchStats, src: &SearchStats) {
    dst.xsoft_marked_best_thestae1 += src.xsoft_marked_best_thestae1;
    dst.xsoft_marked_best_pp4 += src.xsoft_marked_best_pp4;
    dst.xsoft_marked_best_keep1 += src.xsoft_marked_best_keep1;
    dst.xsoft_marked_best_combo3 += src.xsoft_marked_best_combo3;
    dst.xsoft_override_thestae1 += src.xsoft_override_thestae1;
    dst.xsoft_override_pp4 += src.xsoft_override_pp4;
    dst.xsoft_override_keep1 += src.xsoft_override_keep1;
    dst.xsoft_override_combo3 += src.xsoft_override_combo3;
    dst.xsoft_gap_n += src.xsoft_gap_n;
    dst.xsoft_gap_sum += src.xsoft_gap_sum;
    dst.xsoft_gaps.extend_from_slice(&src.xsoft_gaps);
    dst.xsoft_post_blocked += src.xsoft_post_blocked;
}

fn rollout_bot_turn(
    h_spec: &H0,
    db: &CardDb,
    mut pos: State,
    me: crate::ids::PlayerId,
    plan_seed: u64,
    plan_index: u32,
) -> (Vec<PlanStep>, State, SearchStats) {
    let mut steps = Vec::new();
    let mut xsoft_stats = SearchStats::default();
    let search_base = mix_seed(plan_seed, u64::from(plan_index).wrapping_add(0x1000));
    let mut actions = 0u32;
    while bot_turn_still_active(&pos, me) {
        if pos.winner.is_some() || actions >= MAX_ACTIONS {
            break;
        }
        let legal = legal_actions(db, &pos);
        if legal.is_empty() {
            break;
        }
        if acting_player(&pos) != me {
            break;
        }
        let view_key = bot_plan_view_key(&pos, me);
        let mut pol = h0_for_plan_rollout(h_spec);
        let mut rng = policy_rng(mix_seed(search_base, actions as u64));
        let idx = run_h0_decision_mode(
            &mut pol,
            db,
            &pos,
            &legal,
            &mut rng,
            JobExecMode::Direct,
            None,
        );
        // Plan rollouts clone H0 with empty stats; fold xsoft counters back so
        // Max `bestof` planning is visible on the live policy.
        accum_xsoft_stats(&mut xsoft_stats, &pol.stats);
        let idx = idx.min(legal.len().saturating_sub(1));
        let action = legal[idx].clone();
        steps.push(PlanStep {
            view_key,
            action: action.clone(),
        });
        if apply(db, &mut pos, action).is_err() {
            break;
        }
        actions += 1;
    }
    (steps, pos, xsoft_stats)
}

fn make_plan(
    h: &mut H0,
    db: &CardDb,
    state: &State,
    me: crate::ids::PlayerId,
    rng: &mut Xoshiro256ss,
) -> ActivePlan {
    let plan_seed = rng.next_u64();
    let base = plan_deal_base(h, state, me, plan_seed);
    let n = h.bestof;
    let mut best_i = 0u32;
    let mut best_v = f32::NEG_INFINITY;
    let mut best_steps = Vec::new();
    let mut end_state = base.clone();
    let mut first_actions_differ = false;
    let mut first_action: Option<Action> = None;
    let mut values = Vec::with_capacity(n as usize);
    h.stats.bestof_plans += 1;
    for i in 0..n {
        let (steps, end, xsoft_stats) = rollout_bot_turn(h, db, base.clone(), me, plan_seed, i);
        accum_xsoft_stats(&mut h.stats, &xsoft_stats);
        let mut judge_h = h.clone();
        judge_h.bestof = 1;
        judge_h.reset_turn_world_cache();
        judge_h.stats = SearchStats::default();
        let v = judge_end_value_at(&mut judge_h, db, &end, me, plan_seed, state);
        values.push(v);
        h.stats.accum(&judge_h.stats);
        if let Some(a0) = steps.first() {
            match &first_action {
                None => first_action = Some(a0.action.clone()),
                Some(fa) if fa != &a0.action => first_actions_differ = true,
                _ => {}
            }
        }
        if v > best_v || (v == best_v && i < best_i) {
            best_v = v;
            best_i = i;
            best_steps = steps;
            end_state = end;
        }
    }
    if best_i != 0 {
        h.stats.bestof_kept_not_zero += 1;
    }
    if first_actions_differ {
        h.stats.bestof_first_actions_differ += 1;
    }
    h.bestof_runtime.last_values = values;
    h.bestof_runtime.last_kept = best_i;
    let _ = end_state;
    ActivePlan {
        judged_value: best_v,
        steps: best_steps,
        step_ix: 0,
    }
}

/// Canonical view key: equal when hidden opponent cards / own deck order / rng
/// may differ but everything [`determinize_block`] holds fixed matches.
pub fn bot_plan_view_key(state: &State, me: crate::ids::PlayerId) -> u64 {
    search_key(&normalize_plan_view(state, me))
}

pub fn bot_plan_view_eq(a: &State, b: &State, me: crate::ids::PlayerId) -> bool {
    bot_plan_view_key(a, me) == bot_plan_view_key(b, me)
}

fn normalize_plan_view(state: &State, me: crate::ids::PlayerId) -> State {
    let mut s = state.clone();
    let opp = me.opponent();
    // Own deck order is resampled; sort while instance ids still distinguish copies.
    {
        let mut deck: Vec<CardInstance> = s.player(me).deck.iter().cloned().collect();
        deck.sort_by_key(|c| (c.card.0, c.id));
        s.player_mut(me).deck = deck.into();
    }
    {
        // Unknown opponent hand is resampled. Leftover `public_hand_additions`
        // (tokens in the hidden pool, not the live hand) can match a dealt
        // deck card and surface as a "known" hand card on the copy only.
        // Fused hosts can similarly arrive from hidden cemetery. Length is
        // deal-invariant; identities in those slots are not.
        let n = s.player(opp).hand.len();
        s.player_mut(opp).hand.clear();
        for _ in 0..n {
            s.player_mut(opp).hand.push(anonymous_hidden(0));
        }
        let deck_len = s.player(opp).deck.len();
        s.player_mut(opp).deck.clear();
        for _ in 0..deck_len {
            s.player_mut(opp).deck.push(anonymous_hidden(0));
        }
    }
    {
        let mut hidden: BTreeSet<u32> = BTreeSet::new();
        for &id in s.player(opp).hidden_removals.iter() {
            hidden.insert(id);
        }
        for &id in s.player(opp).hidden_cemetery_restores.iter() {
            hidden.insert(id);
        }
        if !hidden.is_empty() {
            let mut cemetery: Vec<CardInstance> = s.player(opp).cemetery.iter().cloned().collect();
            for c in &mut cemetery {
                if hidden.contains(&c.id) {
                    *c = anonymous_hidden(0);
                }
            }
            s.player_mut(opp).cemetery = cemetery.into();
        }
        // Hidden banished slots are refilled from the pool; restore ids are
        // not recorded (unlike cemetery). Live anonymizes by hidden_removals
        // id, the copy keeps the replacement's public identity. Length is
        // deal-invariant.
        let n = s.player(opp).banished.len();
        s.player_mut(opp).banished.clear();
        for _ in 0..n {
            s.player_mut(opp).banished.push(anonymous_hidden(0));
        }
    }
    wipe_instance_ids(&mut s);
    s
}

fn wipe_instance_ids(s: &mut State) {
    for p in &mut s.players {
        for c in p.hand.iter_mut() {
            c.id = 0;
        }
        for c in p.field.iter_mut().flatten() {
            c.id = 0;
        }
        for c in p.deck.iter_mut() {
            c.id = 0;
        }
        for c in p.cemetery.iter_mut() {
            c.id = 0;
        }
        for c in p.banished.iter_mut() {
            c.id = 0;
        }
    }
}

fn anonymous_hidden(id: u32) -> CardInstance {
    let mut c = CardInstance {
        id,
        card: CardId(0),
        cost: 0,
        base_cost: 0,
        attack: 0,
        defense: 0,
        max_defense: 0,
        evolved: false,
        super_evolved: false,
        traits: Default::default(),
        granted: Vec::new(),
        granted_whens: 0,
        statics: crate::state::InstStatic {
            name: String::new(),
            printed_tags: Default::default(),
            tribes: Vec::new(),
            has_fuse: false,
            printed_cost: 0,
            printed_attack: 0,
            printed_defense: 0,
        }
        .into(),
        flags: Default::default(),
        vars: Default::default(),
        skybound: 0,
        countdown: None,
        spellboost_count: 0,
        kind: crate::card::CardKind::Follower,
        class: crate::card::Class::Neutral,
        once_used: Vec::new(),
        sequence_index: 0,
        temp_traits: Vec::new(),
        choose_used: Default::default(),
        hand_since: 0,
        clue_count: 0,
    };
    c.id = id;
    c
}

pub fn own_turn_bot_decision(state: &State, me: crate::ids::PlayerId) -> bool {
    if matches!(state.phase, Phase::Mulligan { .. }) {
        return false;
    }
    acting_player(state) == me
        && matches!(
            state.phase,
            Phase::Main | Phase::Combat | Phase::Choice { .. }
        )
}

/// If this returns `Some(ix)`, the decision is satisfied without running search.
pub(super) fn try_bestof_choose(
    h: &mut H0,
    db: &CardDb,
    state: &State,
    legal: &[Action],
    rng: &mut Xoshiro256ss,
) -> Option<usize> {
    if !plan_enabled(h) {
        return None;
    }
    let me = acting_player(state);
    if !own_turn_bot_decision(state, me) {
        return None;
    }
    h.bestof_runtime.sync_turn(state, me);
    if h.bestof_runtime.planning_closed {
        return None;
    }

    if let Some(plan) = h.bestof_runtime.plan.as_mut() {
        if plan.step_ix < plan.steps.len() {
            let step = &plan.steps[plan.step_ix];
            if bot_plan_view_key(state, me) == step.view_key {
                if let Some(ix) = legal.iter().position(|a| a == &step.action) {
                    h.stats.bestof_steps_followed += 1;
                    h.last_value = Some(plan.judged_value);
                    h.last_path = Some(ChoosePath::Search);
                    plan.step_ix += 1;
                    return Some(ix);
                }
            }
        }
        h.bestof_runtime.drop_plan(&mut h.stats);
        if h.bestof_runtime.replans < h.bestofre {
            h.bestof_runtime.replans += 1;
            h.stats.bestof_replans += 1;
            let new_plan = make_plan(h, db, state, me, rng);
            h.bestof_runtime.plan = Some(new_plan);
            return try_bestof_choose(h, db, state, legal, rng);
        }
        h.bestof_runtime.planning_closed = true;
        h.bestof_runtime.plan = None;
        return None;
    }

    let plan = make_plan(h, db, state, me, rng);
    h.bestof_runtime.plan = Some(plan);
    try_bestof_choose(h, db, state, legal, rng)
}

/// Engine `Action` as JSON for the wasm / TypeScript driver (not NeutralAction).
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "t")]
pub enum EngineActionSer {
    Mulligan {
        swap: [bool; 4],
    },
    Play {
        hand: u8,
    },
    Attack {
        attacker: u8,
        target: EngineTargetSer,
    },
    Evolve {
        slot: u8,
        super_evolve: bool,
    },
    Engage {
        slot: u8,
    },
    Fuse {
        host: u8,
    },
    BonusPp,
    Choose {
        i: u8,
    },
    Confirm,
    EndTurn,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "t")]
pub enum EngineTargetSer {
    Slot { slot: u8 },
    Leader,
}

pub fn encode_engine_action(action: &Action) -> Result<String, String> {
    serde_json::to_string(&engine_action_ser(action)).map_err(|e| e.to_string())
}

pub fn decode_engine_action(json: &str) -> Result<Action, String> {
    let ser: EngineActionSer = serde_json::from_str(json).map_err(|e| e.to_string())?;
    Ok(engine_action_de(ser))
}

fn engine_action_ser(action: &Action) -> EngineActionSer {
    match action {
        Action::MulliganConfirm { swap } => EngineActionSer::Mulligan { swap: *swap },
        Action::Play { hand } => EngineActionSer::Play { hand: *hand },
        Action::Attack { attacker, target } => EngineActionSer::Attack {
            attacker: attacker.0,
            target: match target {
                AttackTarget::Slot(s) => EngineTargetSer::Slot { slot: s.0 },
                AttackTarget::Leader => EngineTargetSer::Leader,
            },
        },
        Action::Evolve { slot, super_evolve } => EngineActionSer::Evolve {
            slot: slot.0,
            super_evolve: *super_evolve,
        },
        Action::Engage { slot } => EngineActionSer::Engage { slot: slot.0 },
        Action::Fuse { host } => EngineActionSer::Fuse { host: *host },
        Action::BonusPp => EngineActionSer::BonusPp,
        Action::Choose(i) => EngineActionSer::Choose { i: *i },
        Action::Confirm => EngineActionSer::Confirm,
        Action::EndTurn => EngineActionSer::EndTurn,
    }
}

fn engine_action_de(ser: EngineActionSer) -> Action {
    match ser {
        EngineActionSer::Mulligan { swap } => Action::MulliganConfirm { swap },
        EngineActionSer::Play { hand } => Action::Play { hand },
        EngineActionSer::Attack { attacker, target } => Action::Attack {
            attacker: crate::ids::Slot(attacker),
            target: match target {
                EngineTargetSer::Slot { slot } => AttackTarget::Slot(crate::ids::Slot(slot)),
                EngineTargetSer::Leader => AttackTarget::Leader,
            },
        },
        EngineActionSer::Evolve { slot, super_evolve } => Action::Evolve {
            slot: crate::ids::Slot(slot),
            super_evolve,
        },
        EngineActionSer::Engage { slot } => Action::Engage {
            slot: crate::ids::Slot(slot),
        },
        EngineActionSer::Fuse { host } => Action::Fuse { host },
        EngineActionSer::BonusPp => Action::BonusPp,
        EngineActionSer::Choose { i } => Action::Choose(i),
        EngineActionSer::Confirm => Action::Confirm,
        EngineActionSer::EndTurn => Action::EndTurn,
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct BestofCounters {
    pub plans: u64,
    pub steps_followed: u64,
    pub divergences: u64,
    pub replans: u64,
    pub planning_closed: bool,
}

#[derive(Debug, Clone)]
pub enum BestofOutcome {
    Follow { index: usize },
    NeedPlan { plan_seed: u64 },
    Search { rng_skips: u32 },
}

/// Persistent whole-turn planner for the browser protocol and native fidelity.
/// Same follow / replan / close rules as [`try_bestof_choose`], without running search.
#[derive(Clone, Debug)]
pub struct BestofHost {
    runtime: BestofRuntime,
    bestof: u32,
    bestofre: u32,
    counters: BestofCounters,
    plan_draws: u32,
}

impl BestofHost {
    pub fn new(bestof: u32, bestofre: u32) -> Self {
        Self {
            runtime: BestofRuntime::default(),
            bestof,
            bestofre,
            counters: BestofCounters::default(),
            plan_draws: 0,
        }
    }

    pub fn from_spec(spec: &str) -> Result<Self, String> {
        let h = parse_h0_policy(spec)?;
        Ok(Self::new(h.bestof, h.bestofre))
    }

    pub fn reset(&mut self) {
        self.runtime = BestofRuntime::default();
        self.counters = BestofCounters::default();
        self.plan_draws = 0;
    }

    pub fn counters(&self) -> &BestofCounters {
        &self.counters
    }

    pub fn plan_draws(&self) -> u32 {
        self.plan_draws
    }

    pub fn bestof(&self) -> u32 {
        self.bestof
    }

    pub fn bestofre(&self) -> u32 {
        self.bestofre
    }

    /// Start of a decision (`policy_rng(seed_i)`). Resets this-decision draw count.
    pub fn begin_decision(
        &mut self,
        state: &State,
        legal: &[Action],
        rng: &mut Xoshiro256ss,
    ) -> BestofOutcome {
        self.plan_draws = 0;
        self.dispatch(state, legal, rng)
    }

    /// After [`Self::install_candidates`]; keeps `plan_draws` for the rng edge case.
    pub fn resume(
        &mut self,
        state: &State,
        legal: &[Action],
        rng: &mut Xoshiro256ss,
    ) -> BestofOutcome {
        self.dispatch(state, legal, rng)
    }

    fn dispatch(
        &mut self,
        state: &State,
        legal: &[Action],
        rng: &mut Xoshiro256ss,
    ) -> BestofOutcome {
        if self.bestof <= 1 {
            return BestofOutcome::Search {
                rng_skips: self.plan_draws,
            };
        }
        let me = acting_player(state);
        if !own_turn_bot_decision(state, me) {
            return BestofOutcome::Search {
                rng_skips: self.plan_draws,
            };
        }
        self.runtime.sync_turn(state, me);
        self.counters.planning_closed = self.runtime.planning_closed;
        if self.runtime.planning_closed {
            return BestofOutcome::Search {
                rng_skips: self.plan_draws,
            };
        }

        if self.runtime.plan.is_some() {
            let followed = self.runtime.plan.as_ref().and_then(|plan| {
                plan.steps
                    .get(plan.step_ix)
                    .and_then(|step| follow_index(state, me, legal, step.view_key, &step.action))
            });
            if let Some(ix) = followed {
                if let Some(plan) = self.runtime.plan.as_mut() {
                    plan.step_ix += 1;
                }
                self.counters.steps_followed += 1;
                return BestofOutcome::Follow { index: ix };
            }
            self.counters.divergences += 1;
            self.runtime.plan = None;
            if self.runtime.replans < self.bestofre {
                self.runtime.replans += 1;
                self.counters.replans += 1;
                let plan_seed = rng.next_u64();
                self.plan_draws += 1;
                return BestofOutcome::NeedPlan { plan_seed };
            }
            self.runtime.planning_closed = true;
            self.counters.planning_closed = true;
            self.runtime.plan = None;
            return BestofOutcome::Search {
                rng_skips: self.plan_draws,
            };
        }

        let plan_seed = rng.next_u64();
        self.plan_draws += 1;
        BestofOutcome::NeedPlan { plan_seed }
    }

    /// Keep the argmax-lowest-index candidate (same as `make_plan`).
    pub fn install_candidates(&mut self, cands: &[(Vec<(u64, Action)>, f32)]) {
        if cands.is_empty() {
            return;
        }
        self.counters.plans += 1;
        let mut best_i = 0u32;
        let mut best_v = f32::NEG_INFINITY;
        let mut first_action: Option<Action> = None;
        let mut first_actions_differ = false;
        let mut values = Vec::with_capacity(cands.len());
        for (i, (steps, v)) in cands.iter().enumerate() {
            values.push(*v);
            if let Some((_, a0)) = steps.first() {
                match &first_action {
                    None => first_action = Some(a0.clone()),
                    Some(fa) if fa != a0 => first_actions_differ = true,
                    _ => {}
                }
            }
            if *v > best_v || (*v == best_v && (i as u32) < best_i) {
                best_v = *v;
                best_i = i as u32;
            }
        }
        let _ = first_actions_differ;
        let (steps, judged) = &cands[best_i as usize];
        self.runtime.last_values = values;
        self.runtime.last_kept = best_i;
        self.runtime.plan = Some(ActivePlan {
            judged_value: *judged,
            steps: steps
                .iter()
                .map(|(view_key, action)| PlanStep {
                    view_key: *view_key,
                    action: action.clone(),
                })
                .collect(),
            step_ix: 0,
        });
    }

    pub fn close_planning(&mut self) {
        self.runtime.planning_closed = true;
        self.runtime.plan = None;
        self.counters.planning_closed = true;
    }

    pub fn has_plan(&self) -> bool {
        self.runtime.plan.is_some()
    }

    pub fn step_ix(&self) -> usize {
        self.runtime.plan.as_ref().map(|p| p.step_ix).unwrap_or(0)
    }
}

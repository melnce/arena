//! Whole-turn planning (`bestof>1`): simulate several bot turns on one
//! determinized copy, judge end states, follow the best plan during the live turn.

use std::collections::BTreeSet;

use super::super::{bot_turn_still_active, Deal, SearchStats, H0};
use super::{run_h0_decision_mode, JobExecMode};
use crate::action::{acting_player, Action};
use crate::apply::{apply, legal_actions};
use crate::card::CardId;
use crate::db::CardDb;
use crate::determinize::determinize_block_hand;
use crate::limits::MAX_ACTIONS;
use crate::policy::explain::ChoosePath;
use crate::rng::{policy_rng, Xoshiro256ss};
use crate::search_key::search_key;
use crate::state::{CardInstance, Phase, State};

/// Mix two seeds for derived RNG streams (plan / world indices).
pub fn mix_seed(a: u64, b: u64) -> u64 {
    policy_rng(a.wrapping_mul(0x9E37_79B9_7F4A_7C15).wrapping_add(b)).next_u64()
}

/// Salt for the per-turn judge deal seed (`mix_seed(plan_seed, this)`).
/// Distinct from the rollout search salt `0x1000`.
pub const JUDGE_DEAL_SEED_SALT: u64 = 0x2000;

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

fn judge_world_root(
    h: &H0,
    end: &State,
    me: crate::ids::PlayerId,
    plan_seed: u64,
    world: u32,
) -> State {
    let block = h.deal == Deal::Block && h.hread.is_none();
    let wseed = mix_seed(plan_seed, u64::from(world).wrapping_add(1));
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

fn plan_deal_base(h: &H0, state: &State, me: crate::ids::PlayerId, plan_seed: u64) -> State {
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

#[allow(dead_code)]
pub fn judge_end_value(
    h: &mut H0,
    db: &CardDb,
    end: &State,
    me: crate::ids::PlayerId,
    plan_seed: u64,
) -> f32 {
    judge_end_value_at(h, db, end, me, plan_seed, None)
}

/// Judge a plan end. `origin` is the position where the plan was made; its
/// points are subtracted so the judged value stays a win chance. Direct /
/// WASM calls pass `None` (`base = 0`).
pub fn judge_end_value_at(
    h: &mut H0,
    db: &CardDb,
    end: &State,
    me: crate::ids::PlayerId,
    plan_seed: u64,
    origin: Option<&State>,
) -> f32 {
    if let Some(w) = end.winner {
        return if w == me { h.wv } else { -h.wv };
    }
    if matches!(end.phase, Phase::Terminal) {
        return 0.0;
    }
    let base = if h.endpts_judge {
        match (h.endpts.as_ref(), origin) {
            (Some(t), Some(o)) => t.points_opts(db, o, me, h.endpts_opts),
            _ => 0.0,
        }
    } else {
        0.0
    };
    let endpts_saved = if h.endpts_judge {
        None
    } else {
        h.endpts.take()
    };
    let rp_saved_base = h.replypts_base;
    let rp_saved_lists = h.replypts_lists.clone();
    match (h.replypts.as_ref(), origin) {
        (Some(t), Some(o)) => {
            let opp = me.opponent();
            let lists = t.bind_lists(o, opp, h.endpts_opts);
            h.replypts_base = t.points_with_lists(db, o, opp, h.endpts_opts, &lists);
            h.replypts_lists = Some(lists);
        }
        _ => {
            h.replypts_base = 0.0;
            h.replypts_lists = None;
        }
    }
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
    h.replypts_base = rp_saved_base;
    h.replypts_lists = rp_saved_lists;
    sum / k as f32
}

fn rollout_bot_turn(
    h_spec: &H0,
    db: &CardDb,
    mut pos: State,
    me: crate::ids::PlayerId,
    plan_seed: u64,
    plan_index: u32,
) -> (Vec<PlanStep>, State) {
    let mut steps = Vec::new();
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
    (steps, pos)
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
        let (steps, end) = rollout_bot_turn(h, db, base.clone(), me, plan_seed, i);
        let mut judge_h = h.clone();
        judge_h.bestof = 1;
        judge_h.reset_turn_world_cache();
        judge_h.stats = SearchStats::default();
        let v = judge_end_value_at(&mut judge_h, db, &end, me, plan_seed, Some(state));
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
    };
    c.id = id;
    c
}

pub(super) fn own_turn_bot_decision(state: &State, me: crate::ids::PlayerId) -> bool {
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

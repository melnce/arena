//! Two-turn planning (`plan2>0`): choose this turn by what it leads to on
//! the bot's next turn.
//!
//! Today's h0 own-turn search scores a line after the opponent reply
//! ([`H0::opponent_value`] / `opponent_reply`): greedy `odepth=0` plus
//! optional `oopen` openings, then the leaf. `horizon>=3` finishes the
//! *current* turn greedily and runs that same reply; it does not search
//! the bot's next turn.
//!
//! `bestof` builds `bestof` whole-turn plans on one [`determinize_block`]
//! copy, judges each end with `bestofk` `opponent_value` worlds, and
//! follows the winner (`try_bestof_choose`). Candidates rarely differ in
//! the strategic choice (both play Thestae now) because they are the same
//! search with different seeds.
//!
//! **D2 (this module):** one plain plan at full nodes, plus generic
//! hold-back variants derived from what that plan *plays* (unique cards,
//! last 1-cost, Bonus PP — no card ids). Each candidate is judged after
//! the opponent's greedy reply, a cheap rollout of the bot's next turn,
//! and [`H0::opponent_value`] at that T1 end (same scoring point as
//! bestof). Worlds are paired: the same `plan2k` deal seeds (via
//! [`super::bestof::judge_world_seed`]) run for the base plan and every
//! variant. A variant is kept only if its paired mean difference to the
//! base exceeds `plan2se` standard errors of that mean (default 1).
//!
//! Cost, search calls per live turn (no replan), `N = node_cap`,
//! `n = plan2n or N/8`, `V ≤ plan2v`, `K = plan2k`, `A0`/`A1` actions:
//!
//! ```text
//! C_plain = A0 * Search(N)
//! C_var   = V * A0 * Search(n)
//! C_t1    = (1+V) * K * A1 * Search(n)
//! C_opp   = (1+V) * K * OppValue      // T1-end, same as bestof's judge
//!
//! bestof=2 today: 2 * A0 * Search(N) + 2 * bestofk * OppValue
//!
//! With N=32000, n=4000, V=2, K=8, A0≈A1:
//!   D2 search ≈ 1 + 2/8 + 24/8 = 4.25  vs bestof2 search 2
//! Lookahead/variant H0 also drops tkill/hbcheck/oopen (outside node_cap).
//! ```
//!
//! Replaces `bestof` when `plan2>0` (same follow / replan runtime).

use super::super::{bot_turn_still_active, Deal, H0};
use super::bestof::{
    bot_plan_view_key, h0_for_plan_rollout, judge_world_seed, mix_seed, plan_deal_base, ActivePlan,
    PlanStep,
};
use super::{run_h0_decision_mode, JobExecMode};

use crate::action::{acting_player, Action};
use crate::apply::{apply, legal_actions};
use crate::card::CardId;
use crate::db::CardDb;
use crate::determinize::determinize_block;
use crate::ids::PlayerId;
use crate::limits::MAX_ACTIONS;
use crate::rng::Xoshiro256ss;
use crate::state::{Phase, State};

/// Hold back one investment the plain plan spent this turn.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Hold {
    /// Do not play this card id (any copy) this turn.
    Card(CardId),
    /// Do not spend Bonus PP this turn.
    BonusPp,
}

pub(crate) fn lookahead_node_cap(h: &H0) -> u32 {
    if h.plan2n > 0 {
        h.plan2n.clamp(1, h.node_cap.max(1))
    } else {
        let cap = h.node_cap.max(1);
        (h.node_cap / 8).clamp(250.min(cap), cap)
    }
}

fn h0_for_lookahead(h: &H0) -> H0 {
    let mut c = h0_for_plan_rollout(h);
    c.node_cap = lookahead_node_cap(h);
    // Lethal / holdback checks sit outside `node_cap` and dominate cheap
    // rollouts if left on. The live plain T0 keeps the caller's knobs.
    c.tkill = 0;
    c.tkroll = 0;
    c.hbcheck = 0;
    c.hbk = 0;
    c.oopen = 0;
    c.determinizations = c.determinizations.clamp(1, 4);
    c
}

fn action_is_held(state: &State, me: PlayerId, action: &Action, hold: Hold) -> bool {
    match hold {
        Hold::BonusPp => matches!(action, Action::BonusPp),
        Hold::Card(id) => match action {
            Action::Play { hand } => state
                .player(me)
                .hand
                .get(*hand as usize)
                .is_some_and(|c| c.card == id),
            _ => false,
        },
    }
}

fn filter_hold(state: &State, me: PlayerId, legal: &[Action], hold: Option<Hold>) -> Vec<Action> {
    let Some(hold) = hold else {
        return legal.to_vec();
    };
    let kept: Vec<Action> = legal
        .iter()
        .filter(|a| !action_is_held(state, me, a, hold))
        .cloned()
        .collect();
    if kept.is_empty() {
        legal.to_vec()
    } else {
        kept
    }
}

/// Roll out one bot turn. Each action goes through
/// [`run_h0_decision_mode`] → `prepare_roots` → [`filter_cand_xrules`]
/// on the bot's own root candidates — the same function `bestof` uses.
/// [`h0_for_plan_rollout`] keeps `xrules` (it only zeros `plan2` / `bestof`).
fn rollout_bot_turn(
    template: &H0,
    db: &CardDb,
    mut pos: State,
    me: PlayerId,
    plan_seed: u64,
    plan_index: u32,
    hold: Option<Hold>,
) -> (Vec<PlanStep>, State, H0) {
    let mut steps = Vec::new();
    let search_base = mix_seed(plan_seed, u64::from(plan_index).wrapping_add(0x1000));
    let mut actions = 0u32;
    let mut stats_h = h0_for_plan_rollout(template);
    stats_h.node_cap = template.node_cap;
    while bot_turn_still_active(&pos, me) {
        if pos.winner.is_some() || actions >= MAX_ACTIONS {
            break;
        }
        let raw = legal_actions(db, &pos);
        if raw.is_empty() {
            break;
        }
        if acting_player(&pos) != me {
            break;
        }
        let legal = filter_hold(&pos, me, &raw, hold);
        let view_key = bot_plan_view_key(&pos, me);
        let mut pol = stats_h.clone();
        pol.stats = Default::default();
        let mut rng = crate::rng::policy_rng(mix_seed(search_base, actions as u64));
        let idx = run_h0_decision_mode(
            &mut pol,
            db,
            &pos,
            &legal,
            &mut rng,
            JobExecMode::Direct,
            None,
        );
        stats_h.stats.accum(&pol.stats);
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
    (steps, pos, stats_h)
}

fn collect_holds(
    db: &CardDb,
    start: &State,
    me: PlayerId,
    steps: &[PlanStep],
    max_v: u32,
) -> Vec<Hold> {
    if max_v == 0 {
        return Vec::new();
    }
    let mut pos = start.clone();
    let mut best_cost: std::collections::BTreeMap<CardId, i32> = std::collections::BTreeMap::new();
    let mut order: Vec<CardId> = Vec::new();
    let mut bonus = false;
    let mut last_one: Option<CardId> = None;
    for step in steps {
        match &step.action {
            Action::Play { hand } => {
                if let Some(c) = pos.player(me).hand.get(*hand as usize) {
                    let id = c.card;
                    let cost = c.cost;
                    if !best_cost.contains_key(&id) {
                        order.push(id);
                    }
                    let e = best_cost.entry(id).or_insert(0);
                    *e = (*e).max(cost);
                    if cost == 1 {
                        last_one = Some(id);
                    }
                }
            }
            Action::BonusPp => bonus = true,
            _ => {}
        }
        let _ = apply(db, &mut pos, step.action.clone());
    }
    let mut cards = order;
    cards.sort_by_key(|id| {
        let cost = best_cost.get(id).copied().unwrap_or(0);
        (std::cmp::Reverse(cost), id.0)
    });
    if let Some(one) = last_one {
        if let Some(i) = cards.iter().position(|c| *c == one) {
            if i + 1 > max_v as usize && max_v > 0 {
                // Keep the last 1-cost inside the cap by swapping with the tail.
                let last = (max_v as usize).saturating_sub(1);
                if last < cards.len() {
                    cards.swap(i, last);
                }
            }
        }
    }
    let mut holds = Vec::new();
    if bonus {
        holds.push(Hold::BonusPp);
    }
    for id in cards {
        if holds.len() >= max_v as usize {
            break;
        }
        holds.push(Hold::Card(id));
    }
    holds.truncate(max_v as usize);
    holds
}

fn force_end_if_still_opponent(db: &CardDb, state: &mut State, me: PlayerId) {
    if state.winner.is_some() || matches!(state.phase, Phase::Terminal) {
        return;
    }
    if acting_player(state) != me.opponent() {
        return;
    }
    let legal = legal_actions(db, state);
    if let Some(end) = legal.into_iter().find(|a| matches!(a, Action::EndTurn)) {
        let _ = apply(db, state, end);
    }
}

/// Paired mean difference `var - base` and the standard error of that mean.
/// `K < 2` returns `se = +∞` so a single noisy deal cannot beat the base.
pub(crate) fn paired_mean_se(base: &[f32], var: &[f32]) -> (f32, f32) {
    let k = base.len().min(var.len());
    if k == 0 {
        return (0.0, f32::INFINITY);
    }
    let mut diffs = Vec::with_capacity(k);
    let mut sum = 0.0f32;
    for i in 0..k {
        let d = var[i] - base[i];
        diffs.push(d);
        sum += d;
    }
    let mean = sum / k as f32;
    if k < 2 {
        return (mean, f32::INFINITY);
    }
    let mut ss = 0.0f32;
    for d in &diffs {
        let x = *d - mean;
        ss += x * x;
    }
    let sample_var = ss / (k as f32 - 1.0);
    let se = sample_var.max(0.0).sqrt() / (k as f32).sqrt();
    (mean, se)
}

pub(crate) fn variant_beats_base(base: &[f32], var: &[f32], se_mult: f32) -> bool {
    let (mean, se) = paired_mean_se(base, var);
    mean.is_finite() && mean > se.max(0.0) * se_mult.max(0.0)
}

fn mean_f32(xs: &[f32]) -> f32 {
    if xs.is_empty() {
        0.0
    } else {
        xs.iter().copied().sum::<f32>() / xs.len() as f32
    }
}

/// Continue a T0 end through greedy opponent reply + T1 rollout, then score
/// with [`H0::opponent_value`] (opponent's next reply, then the leaf) — the
/// same point and scale as [`super::bestof::judge_end_value`].
///
/// World `w` uses [`judge_world_seed`]`(plan_seed, w)` for every candidate,
/// so the K deals are paired.
fn judge_worlds(h: &mut H0, db: &CardDb, end: &State, me: PlayerId, plan_seed: u64) -> Vec<f32> {
    let k = h.plan2k.max(1);
    let block = h.deal == Deal::Block && h.hread.is_none();
    let mut out = Vec::with_capacity(k as usize);
    for w in 0..k {
        h.stats.bestof_judge_calls += 1;
        h.stats.plan2_judge_calls += 1;
        let wseed = judge_world_seed(plan_seed, w);
        let mut pos = determinize_block(end, me, wseed, 0, 0, h.info, None, block, h.hread_deal());
        let mut reply_h = h0_for_lookahead(h);
        reply_h.apply_opponent_reply(db, &mut pos, me);
        force_end_if_still_opponent(db, &mut pos, me);
        h.stats.accum(&reply_h.stats);
        if acting_player(&pos) == me && bot_turn_still_active(&pos, me) {
            let look = h0_for_lookahead(h);
            let (_, t1_end, t1_h) =
                rollout_bot_turn(&look, db, pos, me, plan_seed, 0x100 + w, None);
            h.stats.accum(&t1_h.stats);
            pos = t1_end;
        }
        let mut val_h = h0_for_plan_rollout(h);
        let v = val_h.opponent_value(db, &pos, me);
        h.stats.accum(&val_h.stats);
        out.push(v);
    }
    out
}

/// Build the D2 plan and return it for [`super::bestof::try_bestof_choose`].
pub(crate) fn make_plan2(
    h: &mut H0,
    db: &CardDb,
    state: &State,
    me: PlayerId,
    rng: &mut Xoshiro256ss,
) -> ActivePlan {
    let plan_seed = rng.next_u64();
    let base = plan_deal_base(h, state, me, plan_seed);
    h.stats.bestof_plans += 1;

    let full = h0_for_plan_rollout(h);
    let (plain_steps, plain_end, plain_h) =
        rollout_bot_turn(&full, db, base.clone(), me, plan_seed, 0, None);
    h.stats.accum(&plain_h.stats);

    let holds = collect_holds(db, &base, me, &plain_steps, h.plan2v);
    h.stats.plan2_holds += holds.len() as u64;

    let mut values = Vec::new();
    let mut best_i = 0u32;
    let mut best_steps;
    let mut first_action: Option<Action> = None;
    let mut first_actions_differ = false;

    let note_first =
        |steps: &[PlanStep], first_action: &mut Option<Action>, first_actions_differ: &mut bool| {
            if let Some(a0) = steps.first() {
                match first_action {
                    None => *first_action = Some(a0.action.clone()),
                    Some(fa) if fa != &a0.action => *first_actions_differ = true,
                    _ => {}
                }
            }
        };

    let worlds0 = judge_worlds(h, db, &plain_end, me, plan_seed);
    let v0 = mean_f32(&worlds0);
    values.push(v0);
    note_first(&plain_steps, &mut first_action, &mut first_actions_differ);
    let mut best_v = v0;
    best_steps = plain_steps;

    let cheap = h0_for_lookahead(h);
    let se_mult = h.plan2se;
    for (i, hold) in holds.iter().copied().enumerate() {
        let plan_index = (i as u32).saturating_add(1);
        let (steps, end, var_h) = rollout_bot_turn(
            &cheap,
            db,
            base.clone(),
            me,
            plan_seed,
            plan_index,
            Some(hold),
        );
        h.stats.accum(&var_h.stats);
        let worlds = judge_worlds(h, db, &end, me, plan_seed);
        let v = mean_f32(&worlds);
        values.push(v);
        note_first(&steps, &mut first_action, &mut first_actions_differ);
        if variant_beats_base(&worlds0, &worlds, se_mult) {
            if v > best_v || (v == best_v && plan_index < best_i) {
                best_v = v;
                best_i = plan_index;
                best_steps = steps;
            }
        } else {
            h.stats.plan2_se_rejects += 1;
        }
    }

    h.stats.plan2_candidates += values.len() as u64;
    if best_i != 0 {
        h.stats.bestof_kept_not_zero += 1;
    }
    if first_actions_differ {
        h.stats.bestof_first_actions_differ += 1;
    }
    h.bestof_runtime.last_values = values;
    h.bestof_runtime.last_kept = best_i;
    ActivePlan {
        judged_value: best_v,
        steps: best_steps,
        step_ix: 0,
    }
}

#[cfg(test)]
mod tests {
    use super::{paired_mean_se, variant_beats_base};

    #[test]
    fn paired_se_gate() {
        let base = [0.0f32; 8];
        let lift = [1.0f32; 8];
        assert!(variant_beats_base(&base, &lift, 1.0));
        let (mean, se) = paired_mean_se(&base, &lift);
        assert!((mean - 1.0).abs() < 1e-6);
        assert!(se.abs() < 1e-6);

        let k1_base = [0.0f32];
        let k1_var = [10.0f32];
        assert!(!variant_beats_base(&k1_base, &k1_var, 1.0));
        let (_, se1) = paired_mean_se(&k1_base, &k1_var);
        assert!(se1.is_infinite());

        // One lucky world: mean equals SE, so the 1-SE gate rejects.
        let spike = [10.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0];
        assert!(!variant_beats_base(&base, &spike, 1.0));
    }
}

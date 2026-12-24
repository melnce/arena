//! Play the look's surviving plans on for `rounds` quick-bot turns (`rounds>`0).
#![allow(clippy::too_many_arguments)]

use super::super::{Deal, SearchStats, H0};
use super::bestof::mix_seed;
use super::plans::{
    apply_plan, apply_plan_adapt, cached_h0, deal_plan_world, own_part, planadapt_seed_of, Cand,
    LookAdvance, LookResult, PlansRuntime, PLANADAPT_ROUND_SALT,
};
use crate::action::{acting_player, Action};
use crate::apply::{apply_known_legal, legal_actions};
use crate::db::CardDb;
use crate::determinize::determinize_block_hand;
use crate::ids::PlayerId;
use crate::policy::endpts::endpts_phase;
use crate::policy::explain::RoundsExplain;
use crate::policy::Policy;
use crate::rng::policy_rng;
use crate::state::{Phase, State};
use std::cell::RefCell;

pub const DEFAULT_ROUNDW: u32 = 64;
pub const DEFAULT_ROUNDP: u32 = 8;
pub const DEFAULT_ROUNDIN: f32 = 12.0;
pub const DEFAULT_ROUNDSHARE: [f32; 5] = [0.65, 0.85, 0.45, 0.75, 0.7];
pub const DEFAULT_ROUNDN0: f32 = 8.0;
pub const DEFAULT_ROUNDK: f32 = 1.6;
const FIRST_BATCH: u32 = 8;
const NEXT_BATCH: u32 = 4;
const EXTREME: f32 = 70.0;
const CARRIED_SLACK: f32 = 2.0;
pub const ROUND_CLIP: f32 = 80.0;
const QUICK_ACTION_CAP: u32 = 100;

fn mean_f32(xs: &[f32]) -> f32 {
    if xs.is_empty() {
        return 0.0;
    }
    let mut s = 0.0f32;
    for &x in xs {
        s += x;
    }
    s / xs.len() as f32
}

fn sample_sd(xs: &[f32]) -> f32 {
    let n = xs.len();
    if n < 2 {
        return 0.0;
    }
    let m = mean_f32(xs);
    let mut v = 0.0f32;
    for &x in xs {
        let d = x - m;
        v += d * d;
    }
    (v / (n as f32 - 1.0)).sqrt()
}

fn is_terminal(pos: &State) -> bool {
    pos.winner.is_some() || matches!(pos.phase, Phase::Terminal)
}

fn end_value(h: &H0, pos: &State, me: PlayerId) -> Option<f32> {
    if let Some(w) = pos.winner {
        return Some(if w == me { h.wv } else { -h.wv });
    }
    if matches!(pos.phase, Phase::Terminal) {
        return Some(0.0);
    }
    None
}

pub(crate) fn clip_net(h: &H0, db: &CardDb, pos: &State, me: PlayerId) -> f32 {
    h.evaluate(db, pos, me).clamp(-ROUND_CLIP, ROUND_CLIP)
}

fn hand_ids(pos: &State, who: PlayerId) -> Vec<u32> {
    pos.player(who).hand.iter().map(|c| c.id).collect()
}

fn gained_a_card(old: &[u32], pos: &State, who: PlayerId) -> bool {
    pos.player(who).hand.iter().any(|c| !old.contains(&c.id))
}

pub(crate) fn reset_quick(bot: &mut H0) {
    bot.last_value = None;
    bot.last_path = None;
    bot.last_line = None;
    bot.explain = None;
    bot.explain_armed = false;
    bot.turn_world_cache = None;
    bot.bestof_runtime = Default::default();
    bot.plans_runtime = PlansRuntime::default();
    bot.endpts_base = 0.0;
    bot.endpts_lists = None;
    bot.plans_block_look = false;
    bot.stats = SearchStats::default();
}

/// Deal one rounds world. Seeds do not contain the plan index.
pub fn deal_round_world(
    h: &H0,
    state: &State,
    me: PlayerId,
    plan_seed: u64,
    world: u32,
    mix_plan: Option<u32>,
) -> State {
    if h.rounds_sabotage_look_worlds {
        return deal_plan_world(h, state, me, plan_seed, world, mix_plan, false, None, None);
    }
    let mut root = mix_seed(plan_seed, 0x3000u64.wrapping_add(u64::from(world)));
    if let Some(p) = mix_plan {
        root = mix_seed(root, u64::from(p));
    }
    let deal = mix_seed(plan_seed, 0x3fff);
    let block = h.deal == Deal::Block && h.hread.is_none();
    determinize_block_hand(
        state,
        me,
        root,
        deal,
        world,
        h.info,
        None,
        block,
        h.hread_deal(),
        h.hand_deal(),
    )
}

/// One quick-bot turn from `pos`. `seed` is mixed with the action index.
/// Returns `(searches, actions played)`.
pub fn play_quick_turn(
    db: &CardDb,
    pos: &mut State,
    bot: &mut H0,
    seed: u64,
) -> (u32, Vec<Action>) {
    if is_terminal(pos) {
        return (0, Vec::new());
    }
    let who = acting_player(pos);
    let turn = pos.turn;
    let mut n = 0u32;
    let mut searches = 0u32;
    let mut plan: Vec<Action> = Vec::new();
    let mut played = Vec::new();
    while !is_terminal(pos) && acting_player(pos) == who && pos.turn == turn && n < QUICK_ACTION_CAP
    {
        let legal = legal_actions(db, pos);
        if legal.is_empty() {
            break;
        }
        let a = if legal.len() == 1 {
            let a = legal[0].clone();
            if plan.first() == Some(&a) {
                plan.remove(0);
            }
            a
        } else if let Some(ix) = plan.first().and_then(|p| legal.iter().position(|x| x == p)) {
            plan.remove(0);
            legal[ix].clone()
        } else {
            reset_quick(bot);
            bot.capture_line = true;
            let mut rng = policy_rng(mix_seed(seed, u64::from(n)));
            searches += 1;
            let idx = bot.choose(db, pos, &legal, &mut rng);
            let a = legal.get(idx).cloned().unwrap_or_else(|| legal[0].clone());
            plan.clear();
            if let Some(line) = bot.last_line.as_ref().and_then(|pv| own_part(pv)) {
                if line.first() == Some(&a) && line.len() > 1 {
                    plan = line[1..].to_vec();
                }
            }
            a
        };
        let old = if plan.is_empty() {
            None
        } else {
            Some(hand_ids(pos, who))
        };
        if apply_known_legal(db, pos, a.clone()).is_err() {
            break;
        }
        played.push(a);
        n += 1;
        if let Some(old) = old {
            if !is_terminal(pos)
                && acting_player(pos) == who
                && gained_a_card(&old, pos, who)
                && !bot.roundline_sabotage_keep_after_draw
            {
                plan.clear();
            }
        }
    }
    (searches, played)
}

fn continuation_seed(plan_seed: u64, world: u32, mix_plan: Option<u32>) -> u64 {
    let mut s = mix_seed(plan_seed, 0x4000u64.wrapping_add(u64::from(world)));
    if let Some(p) = mix_plan {
        s = mix_seed(s, u64::from(p));
    }
    s
}

fn maybe_end_value(judge: &H0, pos: &State, me: PlayerId) -> Option<f32> {
    if judge.rounds_sabotage_mix_won {
        return None;
    }
    end_value(judge, pos, me)
}

fn score_continuation(judge: &H0, quick: &H0, db: &CardDb, pos: &State, me: PlayerId) -> f32 {
    if judge.rounds_sabotage_search_value {
        return quick
            .last_value
            .unwrap_or(0.0)
            .clamp(-ROUND_CLIP, ROUND_CLIP);
    }
    let clip = clip_net(judge, db, pos, me);
    let terminal = is_terminal(pos);
    let mix_now = judge.roundown != 0.0
        && ((!terminal && acting_player(pos) == me) || (judge.rounds_sabotage_mix_won && terminal));
    if !mix_now {
        return clip;
    }
    let who = if judge.rounds_sabotage_own_view {
        me
    } else {
        me.opponent()
    };
    let Some(u) = judge.endpts_own(db, pos, who) else {
        return clip;
    };
    let u = u as f32;
    let own = if judge.rounds_sabotage_own_sign {
        u.clamp(-ROUND_CLIP, ROUND_CLIP)
    } else {
        (-u).clamp(-ROUND_CLIP, ROUND_CLIP)
    };
    (1.0 - judge.roundown) * clip + judge.roundown * own
}

/// One continuation: deal, apply the plan, play `rounds` of quick turns, score.
pub fn continuation_value(
    judge: &H0,
    quick: &mut H0,
    db: &CardDb,
    origin: &State,
    me: PlayerId,
    plan: &[Action],
    plan_seed: u64,
    world: u32,
    mix_plan: Option<u32>,
) -> (f32, u32) {
    let (v, searches, _) = continuation_value_end(
        judge, quick, db, origin, me, plan, plan_seed, world, mix_plan,
    );
    (v, searches)
}

/// Same as [`continuation_value`], plus the position after the continuation.
pub fn continuation_value_end(
    judge: &H0,
    quick: &mut H0,
    db: &CardDb,
    origin: &State,
    me: PlayerId,
    plan: &[Action],
    plan_seed: u64,
    world: u32,
    mix_plan: Option<u32>,
) -> (f32, u32, State) {
    continuation_value_end_adapt(
        judge, quick, db, origin, me, plan, plan_seed, world, mix_plan, mix_plan,
    )
}

fn continuation_value_end_adapt(
    judge: &H0,
    quick: &mut H0,
    db: &CardDb,
    origin: &State,
    me: PlayerId,
    plan: &[Action],
    plan_seed: u64,
    world: u32,
    mix_plan: Option<u32>,
    adapt_ix: Option<u32>,
) -> (f32, u32, State) {
    reset_quick(quick);
    let mut pos = deal_round_world(judge, origin, me, plan_seed, world, mix_plan);
    if judge.planadapt && !judge.planadapt_sabotage_skip_rounds {
        let seed = planadapt_seed_of(judge, plan_seed, world, PLANADAPT_ROUND_SALT, adapt_ix);
        apply_plan_adapt(judge, db, &mut pos, plan, me, seed);
    } else {
        apply_plan(db, &mut pos, plan, me, judge.plans_sabotage_illegal_ends);
    }
    if let Some(v) = maybe_end_value(judge, &pos, me) {
        return (v, 0, pos);
    }
    let cont_seed = continuation_seed(plan_seed, world, mix_plan);
    let mut turn_ix = 0u64;
    let mut searches = 0u32;
    let rounds = judge.rounds.max(1);
    for k in 0..rounds {
        if !is_terminal(&pos) && acting_player(&pos) != me {
            let (s, _) = play_quick_turn(db, &mut pos, quick, mix_seed(cont_seed, turn_ix));
            searches += s;
            turn_ix += 1;
        }
        if let Some(v) = maybe_end_value(judge, &pos, me) {
            return (v, searches, pos);
        }
        if k + 1 < rounds {
            if !is_terminal(&pos) && acting_player(&pos) == me {
                let (s, _) = play_quick_turn(db, &mut pos, quick, mix_seed(cont_seed, turn_ix));
                searches += s;
                turn_ix += 1;
            }
            if let Some(v) = maybe_end_value(judge, &pos, me) {
                return (v, searches, pos);
            }
        }
    }
    let v = score_continuation(judge, quick, db, &pos, me);
    (v, searches, pos)
}

fn score_of(c: f32, look: f32, cont: f32) -> f32 {
    (1.0 - c) * look + c * cont
}

fn share_c(share: f32, n: f32, n0: f32) -> f32 {
    share * n / (n + n0)
}

fn best_by_score(scores: &[Option<f32>], live: &[usize]) -> usize {
    live.iter()
        .copied()
        .max_by(|&a, &b| {
            let sa = scores[a].unwrap_or(f32::NEG_INFINITY);
            let sb = scores[b].unwrap_or(f32::NEG_INFINITY);
            sa.partial_cmp(&sb)
                .unwrap_or(std::cmp::Ordering::Equal)
                .then(b.cmp(&a))
        })
        .unwrap_or(live[0])
}

fn select_round_plans(
    cands: &[Cand],
    look: &LookResult,
    roundin: f32,
    roundp: usize,
    allow_single: bool,
) -> Vec<usize> {
    if look.live.len() < 2 && !allow_single {
        return Vec::new();
    }
    let best_l = look
        .live
        .iter()
        .map(|&q| look.means[q])
        .fold(f32::NEG_INFINITY, f32::max);
    if !best_l.is_finite() || best_l.abs() >= EXTREME {
        return Vec::new();
    }
    let mut eligible: Vec<usize> = look
        .live
        .iter()
        .copied()
        .filter(|&q| look.means[q] >= best_l - roundin)
        .collect();
    eligible.sort_by(|&a, &b| {
        look.means[b]
            .partial_cmp(&look.means[a])
            .unwrap_or(std::cmp::Ordering::Equal)
            .then(a.cmp(&b))
    });
    eligible.truncate(roundp.max(1));
    if let Some((own, _)) = cands.iter().enumerate().find(|(_, c)| c.carried) {
        if look.counts.get(own).copied().unwrap_or(0) > 0
            && look.means.get(own).copied().unwrap_or(f32::NEG_INFINITY) >= best_l - roundin
            && !eligible.contains(&own)
        {
            eligible.push(own);
        }
    }
    if eligible.len() < 2 && !allow_single {
        return Vec::new();
    }
    eligible
}

struct TaskOut {
    v: f32,
    searches: u32,
}

fn run_batch(
    h: &H0,
    db: &CardDb,
    origin: &State,
    me: PlayerId,
    cands: &[Cand],
    live: &[usize],
    worlds: &[u32],
    plan_seed: u64,
    bots: &mut [H0],
) -> Vec<TaskOut> {
    let n_worlds = worlds.len();
    let n_tasks = live.len() * n_worlds;
    let mix_plan_flag = h.rounds_sabotage_mix_plan;
    let run_task = |li: usize, wi: usize, bot: &mut H0| {
        let q = live[li];
        let world = worlds[wi];
        let mix = if mix_plan_flag { Some(q as u32) } else { None };
        let (v, searches, _) = continuation_value_end_adapt(
            h,
            bot,
            db,
            origin,
            me,
            &cands[q].actions,
            plan_seed,
            world,
            mix,
            Some(q as u32),
        );
        (v, searches)
    };
    let mut results = Vec::with_capacity(n_tasks);
    results.resize_with(n_tasks, || TaskOut {
        v: 0.0,
        searches: 0,
    });
    #[cfg(not(target_arch = "wasm32"))]
    {
        if bots.len() > 1 && n_tasks > 1 {
            use std::sync::atomic::{AtomicUsize, Ordering};
            let slots: Vec<std::sync::Mutex<Option<TaskOut>>> =
                (0..n_tasks).map(|_| std::sync::Mutex::new(None)).collect();
            let next = AtomicUsize::new(0);
            let workers = bots.len().min(n_tasks).max(1);
            std::thread::scope(|s| {
                for bot in bots.iter_mut().take(workers) {
                    s.spawn(|| {
                        let bot = bot;
                        loop {
                            let t = next.fetch_add(1, Ordering::Relaxed);
                            if t >= n_tasks {
                                break;
                            }
                            let li = t / n_worlds;
                            let wi = t % n_worlds;
                            let (v, searches) = run_task(li, wi, bot);
                            *slots[t].lock().unwrap() = Some(TaskOut { v, searches });
                        }
                    });
                }
            });
            for (t, slot) in slots.into_iter().enumerate() {
                results[t] = slot.lock().unwrap().take().expect("task");
            }
            return results;
        }
    }
    let bot = bots.first_mut().expect("quick bot");
    for li in 0..live.len() {
        for wi in 0..n_worlds {
            let (v, searches) = run_task(li, wi, bot);
            results[li * n_worlds + wi] = TaskOut { v, searches };
        }
    }
    results
}

#[derive(Clone, Debug)]
pub(crate) struct RoundsResult {
    pub chosen: usize,
    pub score: f32,
    pub explain: RoundsExplain,
    pub means: Vec<Option<f32>>,
    pub counts: Vec<u32>,
    pub sds: Vec<Option<f32>>,
    pub scores: Vec<Option<f32>>,
    pub cont: Vec<Vec<f32>>,
    #[allow(dead_code)]
    pub live: Vec<usize>,
}

/// Compare surviving look plans by playing them on. `None` = the look decides.
#[allow(dead_code)]
pub(crate) fn after_look(
    h: &mut H0,
    db: &CardDb,
    origin: &State,
    me: PlayerId,
    cands: &[Cand],
    plan_seed: u64,
    look: &LookResult,
) -> Option<RoundsResult> {
    after_look_held(
        h,
        db,
        origin,
        me,
        cands,
        plan_seed,
        look,
        &[],
        None,
        false,
        &[],
    )
}

pub(crate) fn after_look_held(
    h: &mut H0,
    db: &CardDb,
    origin: &State,
    me: PlayerId,
    cands: &[Cand],
    plan_seed: u64,
    look: &LookResult,
    held: &[usize],
    existing_cont: Option<&[Vec<f32>]>,
    allow_single: bool,
    news: &[usize],
) -> Option<RoundsResult> {
    if h.rounds == 0 {
        return None;
    }
    let quick = h.roundbot.as_deref()?;
    let selected = select_round_plans(
        cands,
        look,
        h.roundin,
        h.roundp.max(1) as usize,
        allow_single,
    );
    if selected.is_empty() || (selected.len() < 2 && !allow_single) {
        return None;
    }
    let phase = endpts_phase(origin, me) as usize;
    let share = h.roundshare.get(phase).copied().unwrap_or(0.0);
    let n0 = if h.roundn0 > 0.0 {
        h.roundn0
    } else {
        DEFAULT_ROUNDN0
    };
    let roundw = h.roundw.max(1);
    let n_cands = cands.len();
    let mut cont: Vec<Vec<f32>> = existing_cont
        .map(|e| {
            let mut v = e.to_vec();
            v.resize(n_cands, Vec::new());
            v
        })
        .unwrap_or_else(|| vec![Vec::new(); n_cands]);
    let mut live = selected;
    if !news.is_empty() {
        live.retain(|q| news.contains(q));
        if live.is_empty() {
            return None;
        }
    }
    for &q in held {
        if q < n_cands && !live.contains(&q) {
            live.push(q);
        }
    }
    let mut n_cont = 0u32;
    let mut n_search = 0u32;
    let mut w = 0u32;
    let mut batch_ix = 0u32;
    #[cfg(not(target_arch = "wasm32"))]
    let n_workers = (h.threads as usize).max(1);
    #[cfg(target_arch = "wasm32")]
    let n_workers = 1usize;
    let mut bots: Vec<H0> = (0..n_workers)
        .map(|_| {
            let mut b = quick.clone();
            b.capture_line = true;
            b.threads = 1;
            b
        })
        .collect();
    while w < roundw {
        let batch = if batch_ix == 0 {
            FIRST_BATCH
        } else {
            NEXT_BATCH
        };
        let batch_end = (w + batch).min(roundw);
        let worlds: Vec<u32> = (w..batch_end).collect();
        let play: Vec<usize> = live
            .iter()
            .copied()
            .filter(|&q| (cont[q].len() as u32) < batch_end)
            .collect();
        if !play.is_empty() {
            let n_worlds = worlds.len();
            let out = run_batch(
                h, db, origin, me, cands, &play, &worlds, plan_seed, &mut bots,
            );
            for li in 0..play.len() {
                let q = play[li];
                for wi in 0..n_worlds {
                    let world = worlds[wi];
                    if (cont[q].len() as u32) != world {
                        continue;
                    }
                    let t = &out[li * n_worlds + wi];
                    cont[q].push(t.v);
                    n_cont += 1;
                    n_search += t.searches;
                }
            }
        }
        w = batch_end;
        batch_ix += 1;
        if w >= roundw || live.len() <= 1 {
            break;
        }
        live = drop_live(
            look,
            &live,
            &cont,
            n_cands,
            share,
            n0,
            h.roundk,
            held,
            h.planvar_sabotage_drop_held,
        );
        if !news.is_empty()
            && !live.iter().any(|q| news.contains(q))
            && !h.planrace_sabotage_keep_going
        {
            h.stats.rounds_continuations_run += u64::from(n_cont);
            return None;
        }
        if live.len() <= 1 {
            break;
        }
    }
    h.stats.rounds_continuations_run += u64::from(n_cont);
    let carried = cands.iter().position(|c| c.carried);
    let fin = finalize_live(&look.means, &cont, &live, carried, share, n0)?;
    Some(RoundsResult {
        chosen: fin.chosen,
        score: fin.score,
        explain: RoundsExplain {
            share: fin.share,
            look_changed: fin.chosen != look.chosen,
            continuations: n_cont,
            searches: n_search,
        },
        means: fin.means,
        counts: fin.counts,
        sds: fin.sds,
        scores: fin.scores,
        cont,
        live,
    })
}

/// Score every plan that has continuations with `c` of its own `n`.
/// Choose only among `live` (still in after the last drop). The carried plan
/// keeps its margin of 2 only if it is still in.
fn finalize_live(
    look_means: &[f32],
    cont: &[Vec<f32>],
    live: &[usize],
    carried: Option<usize>,
    share: f32,
    n0: f32,
) -> Option<Finalize> {
    if live.is_empty() {
        return None;
    }
    let n_cands = look_means.len().max(cont.len());
    let mut scores = vec![None; n_cands];
    let mut means = vec![None; n_cands];
    let mut sds = vec![None; n_cands];
    let mut counts = vec![0u32; n_cands];
    for q in 0..n_cands {
        let xs = cont.get(q).map(|v| v.as_slice()).unwrap_or(&[]);
        if xs.is_empty() {
            continue;
        }
        counts[q] = xs.len() as u32;
        means[q] = Some(mean_f32(xs));
        if xs.len() >= 2 {
            sds[q] = Some(sample_sd(xs));
        }
        let cq = share_c(share, counts[q] as f32, n0);
        let l = look_means.get(q).copied().unwrap_or(0.0);
        scores[q] = Some(score_of(cq, l, means[q].unwrap()));
    }
    if live
        .iter()
        .any(|&q| scores.get(q).copied().flatten().is_none())
    {
        return None;
    }
    let best = best_by_score(&scores, live);
    let best_s = scores[best].unwrap_or(0.0);
    let mut chosen = best;
    if let Some(own) = carried {
        if live.contains(&own) {
            if let Some(os) = scores[own] {
                if os >= best_s - CARRIED_SLACK {
                    chosen = own;
                }
            }
        }
    }
    let n = cont.get(live[0]).map(|v| v.len() as f32).unwrap_or(0.0);
    Some(Finalize {
        chosen,
        score: scores[chosen].unwrap_or(look_means.get(chosen).copied().unwrap_or(0.0)),
        share: share_c(share, n, n0),
        means,
        counts,
        sds,
        scores,
    })
}

struct Finalize {
    chosen: usize,
    score: f32,
    share: f32,
    means: Vec<Option<f32>>,
    counts: Vec<u32>,
    sds: Vec<Option<f32>>,
    scores: Vec<Option<f32>>,
}

fn drop_live(
    look: &LookResult,
    live: &[usize],
    cont: &[Vec<f32>],
    n_cands: usize,
    share: f32,
    n0: f32,
    drop_k: f32,
    held: &[usize],
    sabotage_drop_held: bool,
) -> Vec<usize> {
    if live.len() <= 1 {
        return live.to_vec();
    }
    let n = cont[live[0]].len() as f32;
    if n < 1.0 {
        return live.to_vec();
    }
    let c = share_c(share, n, n0);
    let mut scores = vec![None; n_cands];
    for &q in live {
        scores[q] = Some(score_of(c, look.means[q], mean_f32(&cont[q])));
    }
    let top = best_by_score(&scores, live);
    let mut keep = Vec::new();
    for &q in live {
        if q == top {
            keep.push(q);
            continue;
        }
        if held.contains(&q) && !sabotage_drop_held {
            keep.push(q);
            continue;
        }
        let d: Vec<f32> = cont[top]
            .iter()
            .zip(cont[q].iter())
            .map(|(x, y)| x - y)
            .collect();
        let sd = sample_sd(&d);
        let lim = drop_k * c * (sd + 5.0) / n.sqrt();
        let gap = scores[top].unwrap_or(0.0) - scores[q].unwrap_or(0.0);
        if gap <= lim {
            keep.push(q);
        }
    }
    keep
}

pub(crate) const ROUNDS_STAGE: u32 = 2;

pub(crate) fn is_rounds_look_stage(stage: u32) -> bool {
    stage >= 2 && stage.is_multiple_of(2)
}

pub(crate) fn var_rounds_stage(gen: u32) -> u32 {
    2 * gen + 2
}

thread_local! {
    static CACHED_QUICK: RefCell<Option<Box<(String, H0, H0)>>> = const { RefCell::new(None) };
}

/// One continuation world: deal, apply the plan, play `rounds`, score.
pub fn rounds_look_world(
    spec: &str,
    db: &CardDb,
    origin: &State,
    plan: &[Action],
    plan_seed: u64,
    world: u32,
) -> Result<f32, String> {
    CACHED_QUICK.with(|slot| {
        let mut g = slot.borrow_mut();
        if g.as_ref().map(|b| b.0.as_str()) != Some(spec) {
            let h = cached_h0(spec)?;
            let mut q = h
                .roundbot
                .as_deref()
                .ok_or_else(|| "rounds look needs roundbot=".to_string())?
                .clone();
            q.capture_line = true;
            q.threads = 1;
            *g = Some(Box::new((spec.to_string(), h, q)));
        }
        let Some((_, h, q)) = g.as_deref_mut() else {
            unreachable!();
        };
        let me = acting_player(origin);
        let (v, _) = continuation_value(h, q, db, origin, me, plan, plan_seed, world, None);
        Ok(v)
    })
}

pub(super) struct JobRounds {
    cands: Vec<Cand>,
    look: LookResult,
    plan_seed: u64,
    live: Vec<usize>,
    cont: Vec<Vec<f32>>,
    next_world: u32,
    roundw: u32,
    share: f32,
    n0: f32,
    current: Vec<(u32, u32)>,
    batch_ix: u32,
    n_cont: u32,
    held: Vec<usize>,
    news: Vec<usize>,
    abandoned: bool,
    stage: u32,
    sabotage_drop_held: bool,
    sabotage_keep_going: bool,
    drop_k: f32,
}

impl JobRounds {
    pub fn try_from_look(
        h: &H0,
        origin: &State,
        me: PlayerId,
        cands: Vec<Cand>,
        look: LookResult,
        plan_seed: u64,
        allow_single: bool,
    ) -> Option<Self> {
        if h.rounds == 0 {
            return None;
        }
        h.roundbot.as_deref()?;
        let selected = select_round_plans(
            &cands,
            &look,
            h.roundin,
            h.roundp.max(1) as usize,
            allow_single,
        );
        if selected.is_empty() || (selected.len() < 2 && !allow_single) {
            return None;
        }
        let phase = endpts_phase(origin, me) as usize;
        let share = h.roundshare.get(phase).copied().unwrap_or(0.0);
        let n0 = if h.roundn0 > 0.0 {
            h.roundn0
        } else {
            DEFAULT_ROUNDN0
        };
        let n_cands = cands.len();
        Some(Self {
            cands,
            look,
            plan_seed,
            live: selected,
            cont: vec![Vec::new(); n_cands],
            next_world: 0,
            roundw: h.roundw.max(1),
            share,
            n0,
            current: Vec::new(),
            batch_ix: 0,
            n_cont: 0,
            held: Vec::new(),
            news: Vec::new(),
            abandoned: false,
            stage: ROUNDS_STAGE,
            sabotage_drop_held: h.planvar_sabotage_drop_held,
            sabotage_keep_going: h.planrace_sabotage_keep_going,
            drop_k: h.roundk,
        })
    }

    pub fn seed_held(
        &mut self,
        held: &[usize],
        existing: Option<&[Vec<f32>]>,
        stage: u32,
        news: &[usize],
    ) {
        self.stage = stage;
        self.held = held.to_vec();
        self.news = news.to_vec();
        self.abandoned = false;
        if let Some(e) = existing {
            let n = self.cands.len();
            let mut cont = e.to_vec();
            cont.resize(n, Vec::new());
            self.cont = cont;
            self.n_cont = 0;
        }
        if !news.is_empty() {
            self.live.retain(|q| news.contains(q));
            if self.live.is_empty() {
                self.abandoned = true;
                return;
            }
        }
        for &q in held {
            if q < self.cands.len() && !self.live.contains(&q) {
                self.live.push(q);
            }
        }
    }

    pub fn plan_seed(&self) -> u64 {
        self.plan_seed
    }

    pub fn plan_actions(&self) -> Vec<Vec<Action>> {
        self.cands.iter().map(|c| c.actions.clone()).collect()
    }

    pub fn next_tasks(&mut self) -> Vec<(u32, u32)> {
        if self.abandoned {
            return Vec::new();
        }
        let batch = if self.batch_ix == 0 {
            FIRST_BATCH
        } else {
            NEXT_BATCH
        };
        let end = (self.next_world + batch).min(self.roundw);
        let mut tasks = Vec::new();
        for w in self.next_world..end {
            for &q in &self.live {
                if (self.cont[q].len() as u32) > w {
                    continue;
                }
                tasks.push((q as u32, w));
            }
        }
        self.current = tasks.clone();
        tasks
    }

    pub fn provide(&mut self, values: &[f32], abort: bool) -> Result<LookAdvance, String> {
        if values.len() != self.current.len() {
            return Err(format!(
                "rounds provide {} values for {} tasks",
                values.len(),
                self.current.len()
            ));
        }
        for ((q, _), &v) in self.current.iter().zip(values.iter()) {
            let qi = *q as usize;
            self.cont[qi].push(v);
            self.n_cont += 1;
        }
        let batch_end = self
            .current
            .iter()
            .map(|(_, w)| *w + 1)
            .max()
            .unwrap_or(self.next_world);
        self.next_world = if self.current.is_empty() {
            self.roundw
        } else {
            batch_end.max(self.next_world)
        };
        self.batch_ix += 1;
        self.current.clear();
        if self.live.len() > 1 && self.next_world < self.roundw && !self.live.is_empty() {
            self.live = drop_live(
                &self.look,
                &self.live,
                &self.cont,
                self.cands.len(),
                self.share,
                self.n0,
                self.drop_k,
                &self.held,
                self.sabotage_drop_held,
            );
            if !self.news.is_empty()
                && !self.live.iter().any(|q| self.news.contains(q))
                && !self.sabotage_keep_going
            {
                self.abandoned = true;
            }
        }
        if self.abandoned
            || abort
            || self.next_world >= self.roundw
            || (self.live.len() <= 1 && self.held.is_empty())
        {
            return Ok(LookAdvance::Choose);
        }
        let tasks = self.next_tasks();
        if tasks.is_empty() {
            return Ok(LookAdvance::Choose);
        }
        Ok(LookAdvance::Tasks {
            stage: if is_rounds_look_stage(self.stage) {
                self.stage
            } else {
                ROUNDS_STAGE
            },
            tasks,
        })
    }

    pub fn finish(self) -> Option<RoundsResult> {
        if self.abandoned {
            return None;
        }
        let carried = self.cands.iter().position(|c| c.carried);
        let fin = finalize_live(
            &self.look.means,
            &self.cont,
            &self.live,
            carried,
            self.share,
            self.n0,
        )?;
        Some(RoundsResult {
            chosen: fin.chosen,
            score: fin.score,
            explain: RoundsExplain {
                share: fin.share,
                look_changed: fin.chosen != self.look.chosen,
                continuations: self.n_cont,
                searches: 0,
            },
            means: fin.means,
            counts: fin.counts,
            sds: fin.sds,
            scores: fin.scores,
            cont: self.cont,
            live: self.live,
        })
    }
}

/// Old (buggy) choice: every plan with any continuation, all scored with the
/// survivors' `c`. Used only to prove a dropped plan can steal the pick.
#[cfg(test)]
#[allow(clippy::needless_range_loop)]
fn stale_shared_c_choice(
    look_means: &[f32],
    cont: &[Vec<f32>],
    live: &[usize],
    carried: Option<usize>,
    share: f32,
    n0: f32,
) -> Option<usize> {
    let n = live
        .first()
        .and_then(|&q| cont.get(q))
        .map(|v| v.len() as f32)
        .unwrap_or(0.0);
    let c = share_c(share, n, n0);
    let n_cands = look_means.len().max(cont.len());
    let mut scores = vec![None; n_cands];
    for q in 0..n_cands {
        let xs = cont.get(q).map(|v| v.as_slice()).unwrap_or(&[]);
        if xs.is_empty() {
            continue;
        }
        let l = look_means.get(q).copied().unwrap_or(0.0);
        scores[q] = Some(score_of(c, l, mean_f32(xs)));
    }
    let scored: Vec<usize> = (0..n_cands).filter(|&q| scores[q].is_some()).collect();
    if scored.is_empty() {
        return None;
    }
    let best = best_by_score(&scores, &scored);
    let best_s = scores[best].unwrap_or(0.0);
    let mut chosen = best;
    if let Some(own) = carried {
        if let Some(os) = scores[own] {
            if os >= best_s - CARRIED_SLACK {
                chosen = own;
            }
        }
    }
    Some(chosen)
}

#[cfg(test)]
mod finalize_tests {
    use super::*;

    #[test]
    fn dropped_plan_stale_score_cannot_win() {
        // Live plan 0: 16 worlds, mean 10. Dropped plan 1: 8 lucky worlds, mean 80.
        // Scored with the survivors' c, 1 beats 0. Choice must still be 0.
        let look = vec![0.0f32, 0.0];
        let cont = vec![vec![10.0; 16], vec![80.0; 8]];
        let live = vec![0usize];
        let share = 0.7;
        let n0 = 8.0;
        let stale = stale_shared_c_choice(&look, &cont, &live, None, share, n0);
        assert_eq!(stale, Some(1), "old choice must pick the dropped plan");
        let fin = finalize_live(&look, &cont, &live, None, share, n0).expect("live");
        assert_eq!(fin.chosen, 0, "dropped plan must not be chosen");
        assert!(
            fin.scores[1].unwrap() > fin.scores[0].unwrap(),
            "dropped plan's own-n score is still above the winner; choice ignores it"
        );
    }

    #[test]
    fn dropped_carried_does_not_keep_margin() {
        // Live 0 scores 10. Carried 1 dropped after 8 worlds, own-n score 9.5
        // (within 2 of 10). Slack must not apply.
        let look = vec![10.0f32, 10.0];
        let cont = vec![vec![10.0; 16], vec![8.5; 8]];
        let live = vec![0usize];
        let share = 0.65;
        let n0 = 8.0;
        let stale = stale_shared_c_choice(&look, &cont, &live, Some(1), share, n0);
        let fin = finalize_live(&look, &cont, &live, Some(1), share, n0).expect("live");
        assert_eq!(fin.chosen, 0);
        assert!(
            (fin.scores[0].unwrap() - fin.scores[1].unwrap()).abs() < 2.0 || stale == Some(1),
            "carried would steal with slack if still considered"
        );
        assert_eq!(
            stale,
            Some(1),
            "old choice keeps carried slack on a dropped plan"
        );
    }

    fn dummy_look(means: Vec<f32>) -> LookResult {
        let n = means.len();
        LookResult {
            chosen: 0,
            means,
            counts: vec![8; n],
            live: (0..n).collect(),
            adapted: vec![0; n],
            values: vec![Vec::new(); n],
        }
    }

    #[test]
    fn held_plans_survive_drop_unless_sabotaged() {
        // Plan 0 is clearly best; plan 1 is far behind and would drop. Plan 2
        // is close enough to stay. Holding 1 must keep it, and sabotage must
        // drop it so a regression turns this red.
        let look = dummy_look(vec![10.0, 0.0, 9.0]);
        let cont = vec![vec![10.0; 16], vec![-40.0; 16], vec![9.0; 16]];
        let live = vec![0usize, 1, 2];
        let held = [1usize];
        let kept = drop_live(&look, &live, &cont, 3, 0.7, 8.0, 1.6, &held, false);
        assert!(kept.contains(&0), "{kept:?}");
        assert!(kept.contains(&1), "held plan 1 must stay: {kept:?}");
        assert_eq!(cont[1].len(), 16, "held plan must not lose worlds");
        let sabotaged = drop_live(&look, &live, &cont, 3, 0.7, 8.0, 1.6, &held, true);
        assert!(
            !sabotaged.contains(&1),
            "sabotage flag must drop the held plan so this test can catch a miss: {sabotaged:?}"
        );
        assert!(sabotaged.contains(&0), "{sabotaged:?}");
    }

    #[test]
    fn larger_roundk_never_drops_more() {
        let look = dummy_look(vec![10.0, 0.0, 9.0]);
        let cont = vec![vec![10.0; 16], vec![-40.0; 16], vec![9.0; 16]];
        let live = vec![0usize, 1, 2];
        let tight = drop_live(&look, &live, &cont, 3, 0.7, 8.0, 1.6, &[], false);
        let loose = drop_live(&look, &live, &cont, 3, 0.7, 8.0, 2.2, &[], false);
        assert!(tight.contains(&0), "{tight:?}");
        assert!(!tight.contains(&1), "far line still drops: {tight:?}");
        assert!(
            !tight.contains(&2),
            "close line drops at 1.6 so this case is live: {tight:?}"
        );
        assert!(loose.contains(&2), "close line stays at 2.2: {loose:?}");
        for &q in &tight {
            assert!(
                loose.contains(&q),
                "{q} kept at 1.6 must stay at 2.2: {loose:?}"
            );
        }
        assert!(loose.len() >= tight.len());
    }

    #[test]
    fn planrace_news_can_beat_held_on_final_score() {
        let look = dummy_look(vec![0.0, 0.0, 0.0]);
        let cont = vec![vec![10.0; 8], vec![9.0; 8], vec![40.0; 8]];
        let live = vec![0usize, 1, 2];
        let fin = finalize_live(&look.means, &cont, &live, None, 0.7, 8.0).expect("live");
        assert_eq!(fin.chosen, 2, "new line with the best score must win");
        let dropped = drop_live(&look, &live, &cont, 3, 0.7, 8.0, 1.6, &[0, 1], false);
        assert!(dropped.contains(&0), "{dropped:?}");
        assert!(dropped.contains(&1), "held stay: {dropped:?}");
        assert!(dropped.contains(&2), "strong news stays: {dropped:?}");
        let weak = vec![vec![10.0; 8], vec![9.0; 8], vec![-40.0; 8]];
        let after = drop_live(&look, &live, &weak, 3, 0.7, 8.0, 1.6, &[0, 1], false);
        assert!(!after.contains(&2), "hopeless news must drop: {after:?}");
        assert!(after.contains(&0) && after.contains(&1), "{after:?}");
    }
}

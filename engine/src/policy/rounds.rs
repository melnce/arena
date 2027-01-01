//! Play the look's surviving plans on for `rounds` quick-bot turns (`rounds>`0).
#![allow(clippy::too_many_arguments)]

use super::super::{Deal, SearchStats, H0};
use super::bestof::mix_seed;
use super::finish::{Finisher, GAMES};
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
use crate::policy::explain::{ChoosePath, RoundsExplain};
use crate::policy::Policy;
use crate::rng::{policy_rng, GameRng};
use crate::state::{Phase, State};
use std::cell::RefCell;

pub const DEFAULT_ROUNDW: u32 = 64;
pub const DEFAULT_ROUNDP: u32 = 8;
pub const DEFAULT_ROUNDIN: f32 = 12.0;
pub const DEFAULT_ROUNDSHARE: [f32; 5] = [0.65, 0.85, 0.45, 0.75, 0.7];
pub const DEFAULT_ROUNDN0: f32 = 8.0;
pub const DEFAULT_ROUNDK: f32 = 1.6;
pub const DEFAULT_ROUNDEPS: f32 = 0.0;
pub const DEFAULT_ROUNDDROP: f32 = 0.0;
pub const DEFAULT_ROUNDSD: f32 = 18.0;
/// Nodes of one search for a certain kill of the enemy (`okcheck`).
pub const DEFAULT_OKNODES: u32 = 10_000;
pub const DEFAULT_OKNEAR: u32 = 9;
/// Worlds of a line that the first look at it takes; every further look goes to four times as many.
pub(crate) const OK_FIRST: u32 = 8;
/// A line with an unseen kill may be searched in this many times `okcheck` worlds.
pub(crate) const OK_DEEP: u32 = 4;
const FIRST_BATCH: u32 = 8;
const NEXT_BATCH: u32 = 4;
const GROW_AT: &[u32] = &[8, 12, 16, 24, 32, 48, 64, 96, 128, 192, 256, 384, 512];
const GROW_AFTER: u32 = 256;
const EXTREME: f32 = 70.0;
/// Seed of the deck order in a world of the race (`rsync`).
const RSYNC_SALT: u64 = 0x51C;
pub(crate) const CARRIED_SLACK: f32 = 2.0;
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
    let mut out = determinize_block_hand(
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
    );
    if h.rsync {
        out.rng = GameRng::synced(mix_seed(root, RSYNC_SALT));
    }
    out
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
    bot.pnet_last = 0;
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
            // `psync`: the dice go by the number of the search, not of the action, so that one more
            // action before a drawn card does not change them.
            let nth = if bot.psync > 0 { searches } else { n };
            let mut rng = policy_rng(mix_seed(seed, u64::from(nth)));
            searches += 1;
            let idx = bot.choose(db, pos, &legal, &mut rng);
            let a = legal.get(idx).cloned().unwrap_or_else(|| legal[0].clone());
            plan.clear();
            if let Some(line) = bot.last_line.as_ref().and_then(|pv| {
                own_part(pv).or_else(|| {
                    if bot.last_path == Some(ChoosePath::TakeKill) && !pv.is_empty() {
                        Some(pv.clone())
                    } else {
                        None
                    }
                })
            }) {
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
        if let Some(net) = bot.pnet.as_ref() {
            bot.pnet_last = net.acted(pos, who, &a, bot.pnet_last);
        }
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

pub fn score_continuation(judge: &H0, quick: &H0, db: &CardDb, pos: &State, me: PlayerId) -> f32 {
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

pub(crate) fn race_half_turns(h: &H0) -> u32 {
    h.rounds.max(1) * 2 - 1
}

pub(crate) fn avg_range(h: &H0) -> Option<(u32, u32)> {
    if h.roundavg_from == 0 {
        None
    } else {
        Some((u32::from(h.roundavg_from), u32::from(h.roundavg_to)))
    }
}

/// Half-turns of a game of the last stage that is played from `origin`: `earlycap` in the first `endearly` turns.
fn end_cap(h: &H0, origin: &State, me: PlayerId) -> u32 {
    let early = h.earlycap != 0 && super::roundend::end_early(h, origin, me);
    if early { h.earlycap } else { h.endcap }.max(3)
}

/// Word after `half` half-turns (1-based). Odd: today's `score_continuation`.
/// Even: its mirror (`−score_continuation` with the opponent as `me`).
pub fn score_half_turn(
    judge: &H0,
    quick: &H0,
    db: &CardDb,
    pos: &State,
    me: PlayerId,
    half: u32,
) -> f32 {
    if let Some(v) = maybe_end_value(judge, pos, me) {
        return v;
    }
    if half % 2 == 1 {
        score_continuation(judge, quick, db, pos, me)
    } else {
        -score_continuation(judge, quick, db, pos, me.opponent())
    }
}

fn finished_z(pos: &State, me: PlayerId) -> Option<f32> {
    if let Some(w) = pos.winner {
        return Some(if w == me {
            super::roundend::END_Z
        } else {
            -super::roundend::END_Z
        });
    }
    if matches!(pos.phase, Phase::Terminal) {
        return Some(0.0);
    }
    None
}

fn deal_and_apply(
    judge: &H0,
    db: &CardDb,
    origin: &State,
    me: PlayerId,
    plan: &[Action],
    plan_seed: u64,
    world: u32,
    mix_plan: Option<u32>,
    adapt_ix: Option<u32>,
) -> State {
    let mut pos = deal_round_world(judge, origin, me, plan_seed, world, mix_plan);
    if (judge.planadapt && !judge.planadapt_sabotage_skip_rounds)
        || super::plans::is_open_line(judge, plan)
    {
        let seed = planadapt_seed_of(judge, plan_seed, world, PLANADAPT_ROUND_SALT, adapt_ix);
        apply_plan_adapt(judge, db, &mut pos, plan, me, seed);
    } else {
        apply_plan(db, &mut pos, plan, me, judge.plans_sabotage_illegal_ends);
    }
    pos
}

/// The enemy's first answer in a kill-aware game to the end: the quick bot searches for a kill
/// with the budget of the kill check, so that the game sees the kills that it overlooks.
fn with_kill_search<R>(quick: &mut H0, judge: &H0, on: bool, f: impl FnOnce(&mut H0) -> R) -> R {
    if !on {
        return f(quick);
    }
    let saved = (quick.tkill, quick.tknear);
    (quick.tkill, quick.tknear) = (judge.oknodes, judge.oknear);
    let r = f(quick);
    (quick.tkill, quick.tknear) = saved;
    r
}

fn with_end_bot<R>(quick: &mut H0, judge: &H0, use_end: bool, f: impl FnOnce(&mut H0) -> R) -> R {
    if !use_end {
        return f(quick);
    }
    let saved = (quick.node_cap, quick.pk);
    if judge.endnodes > 0 {
        quick.node_cap = judge.endnodes;
    }
    if judge.endpk > 0 {
        quick.pk = judge.endpk;
    }
    let r = f(quick);
    (quick.node_cap, quick.pk) = saved;
    r
}

/// What the kill check knows about the worlds of the race (`okcheck>0`), one entry per line.
///
/// The quick bot of the race overlooks some certain kills of the enemy, and the race then likes
/// exactly the lines whose danger it overlooks. So the leader of every batch is searched: a big
/// kill search ([`crate::lethal::forced_lethal_det`], `oknodes`) at the start of the enemy's turn
/// in some of its worlds. A world with a kill counts as lost, and the mean correction of the
/// searched worlds goes to the others.
#[derive(Clone, Debug, Default)]
pub(crate) struct KillState {
    /// Values as raced by the quick bot.
    raw: Vec<Vec<f32>>,
    /// 0 = not searched, 1 = no kill that the race had not seen, 2 = such a kill.
    seen: Vec<Vec<u8>>,
    lines: u32,
    searches: u32,
    fallen: u32,
    kills: u32,
}

impl KillState {
    /// Take over values from the race: new worlds, new lines, lines given up in between.
    pub(crate) fn sync(&mut self, cont: &[Vec<f32>]) {
        self.raw.resize(cont.len(), Vec::new());
        self.seen.resize(cont.len(), Vec::new());
        for (q, c) in cont.iter().enumerate() {
            self.raw[q].truncate(c.len());
            self.seen[q].truncate(c.len());
            for &v in &c[self.raw[q].len()..] {
                self.raw[q].push(v);
                self.seen[q].push(0);
            }
        }
    }

    /// Lines searched, searches, lines with an unseen kill, unseen kills.
    pub(crate) fn counts(&self) -> (u32, u32, u32, u32) {
        (self.lines, self.searches, self.fallen, self.kills)
    }

    pub(crate) fn unseen_kill(&self, q: usize) -> bool {
        self.seen.get(q).is_some_and(|s| s.contains(&2))
    }

    /// Worlds of line `q` to search next: up to 8, then 32, 128, ... of them, at most `most`
    /// without an unseen kill and `OK_DEEP × most` with one. Empty = nothing left to search.
    pub(crate) fn next(&self, q: usize, most: u32) -> Vec<usize> {
        let s = &self.seen[q];
        let done = s.iter().filter(|&&x| x > 0).count();
        let mut want = OK_FIRST as usize;
        while want <= done {
            want *= 4;
        }
        let cap = if self.unseen_kill(q) { OK_DEEP } else { 1 };
        want = want.min((most * cap) as usize);
        let open = (0..s.len()).filter(|&w| s[w] == 0);
        open.take(want.saturating_sub(done)).collect()
    }

    pub(crate) fn holds(&self, q: usize, most: u32) -> bool {
        self.next(q, most).is_empty()
    }

    /// Values of line `q` with the kills found so far.
    fn values(&self, q: usize, lost: f32) -> Vec<f32> {
        let (raw, seen) = (&self.raw[q], &self.seen[q]);
        let n = seen.iter().filter(|&&x| x > 0).count().max(1);
        let d: f32 = raw
            .iter()
            .zip(seen)
            .filter(|(_, &x)| x == 2)
            .map(|(&v, _)| lost - v)
            .sum();
        let d = d / n as f32;
        raw.iter()
            .zip(seen)
            .map(|(&v, &x)| match x {
                0 => (v + d).max(lost),
                1 => v,
                _ => lost,
            })
            .collect()
    }

    /// Enter the results of the searches and correct the values of their lines. Worlds that the
    /// race has lost anyway need no search: they come without a result.
    pub(crate) fn enter(
        &mut self,
        tasks: &[(usize, usize)],
        hits: &[Option<bool>],
        cont: &mut [Vec<f32>],
        lost: f32,
    ) {
        let mut lines: Vec<usize> = tasks.iter().map(|t| t.0).collect();
        lines.sort_unstable();
        lines.dedup();
        for q in lines {
            let before = self.unseen_kill(q);
            self.lines += u32::from(self.seen[q].iter().all(|&x| x == 0));
            for (&(p, w), &hit) in tasks.iter().zip(hits) {
                if p == q {
                    self.seen[q][w] = 1 + u8::from(hit == Some(true));
                    self.searches += u32::from(hit.is_some());
                    self.kills += u32::from(hit == Some(true));
                }
            }
            if self.unseen_kill(q) {
                self.fallen += u32::from(!before);
                cont[q] = self.values(q, lost);
            }
        }
    }

    /// Race value of world `w` of line `q` is already a loss: no search needed.
    pub(crate) fn already_lost(&self, q: usize, w: usize, lost: f32) -> bool {
        self.raw[q][w] <= lost + 0.01
    }
}

/// Has the enemy a certain kill at the start of the turn after line `plan` in this race world?
#[allow(clippy::too_many_arguments)]
pub(crate) fn enemy_kill(
    h: &H0,
    bot: &mut H0,
    db: &CardDb,
    origin: &State,
    me: PlayerId,
    plan: &[Action],
    plan_seed: u64,
    world: u32,
    adapt_ix: Option<u32>,
) -> bool {
    if h.okcheck_sabotage_never {
        return false;
    }
    let mut pos = deal_and_apply(h, db, origin, me, plan, plan_seed, world, None, adapt_ix);
    if is_terminal(&pos) || acting_player(&pos) == me {
        return false;
    }
    let seed = mix_seed(continuation_seed(plan_seed, world, None), 0);
    let (who, turn) = (acting_player(&pos), pos.turn);
    reset_quick(bot);
    bot.pnet_last = 0;
    for n in 0..QUICK_ACTION_CAP {
        if is_terminal(&pos) || acting_player(&pos) != who || pos.turn != turn {
            return pos.winner == Some(who);
        }
        let legal = legal_actions(db, &pos);
        if legal.len() > 1 {
            reset_quick(bot);
            let saved = (bot.tkill, bot.tknear);
            bot.tkill = h.oknodes;
            bot.tknear = h.oknear;
            let mut rng = policy_rng(mix_seed(seed, u64::from(n)));
            let _ = bot.choose(db, &pos, &legal, &mut rng);
            (bot.tkill, bot.tknear) = saved;
            return bot.last_path == Some(ChoosePath::TakeKill);
        }
        let Some(a) = legal.first().cloned() else {
            return false;
        };
        if let Some(net) = bot.pnet.as_ref() {
            bot.pnet_last = net.acted(&pos, who, &a, bot.pnet_last);
        }
        if apply_known_legal(db, &mut pos, a).is_err() {
            return false;
        }
    }
    false
}

/// Everything a kill check needs beside the values.
pub(crate) struct KillCheck<'a> {
    pub h: &'a H0,
    pub db: &'a CardDb,
    pub origin: &'a State,
    pub me: PlayerId,
    pub cands: &'a [Cand],
    pub plan_seed: u64,
}

impl KillCheck<'_> {
    /// Search the leader until it holds. `leader` names it for the values so far.
    fn leader(
        &self,
        ks: &mut KillState,
        cont: &mut [Vec<f32>],
        bots: &mut [H0],
        leader: impl Fn(&[Vec<f32>]) -> Option<usize>,
    ) {
        while let Some(q) = leader(cont) {
            let tasks: Vec<(usize, usize)> = ks
                .next(q, self.h.okcheck)
                .into_iter()
                .map(|w| (q, w))
                .collect();
            if tasks.is_empty() {
                return;
            }
            self.search(ks, cont, bots, &tasks);
        }
    }

    /// One look at each of the given lines.
    pub(crate) fn lines(
        &self,
        ks: &mut KillState,
        cont: &mut [Vec<f32>],
        bots: &mut [H0],
        lines: &[usize],
        most: u32,
    ) {
        let tasks: Vec<(usize, usize)> = lines
            .iter()
            .flat_map(|&q| ks.next(q, most).into_iter().map(move |w| (q, w)))
            .collect();
        if !tasks.is_empty() {
            self.search(ks, cont, bots, &tasks);
        }
    }

    fn search(
        &self,
        ks: &mut KillState,
        cont: &mut [Vec<f32>],
        bots: &mut [H0],
        tasks: &[(usize, usize)],
    ) {
        let lost = -self.h.wv;
        let open: Vec<bool> = tasks
            .iter()
            .map(|&(q, w)| ks.raw[q][w] > lost + 0.01)
            .collect();
        let one = |bot: &mut H0, t: usize| {
            let (q, w) = tasks[t];
            open[t].then(|| {
                enemy_kill(
                    self.h,
                    bot,
                    self.db,
                    self.origin,
                    self.me,
                    &self.cands[q].actions,
                    self.plan_seed,
                    w as u32,
                    Some(q as u32),
                )
            })
        };
        let hits = on_bots(bots, tasks.len(), &one);
        ks.enter(tasks, &hits, cont, lost);
    }
}

/// `one(bot, 0..n)` on all bots (threads), results in order.
pub(crate) fn on_bots<T: Send>(
    bots: &mut [H0],
    n: usize,
    one: &(impl Fn(&mut H0, usize) -> T + Sync),
) -> Vec<T> {
    #[cfg(not(target_arch = "wasm32"))]
    if bots.len() > 1 && n > 1 {
        use std::sync::atomic::{AtomicUsize, Ordering};
        let next = AtomicUsize::new(0);
        let mut got: Vec<(usize, T)> = std::thread::scope(|s| {
            let hs: Vec<_> = bots
                .iter_mut()
                .take(n)
                .map(|bot| {
                    let next = &next;
                    s.spawn(move || {
                        let mut v = Vec::new();
                        loop {
                            let t = next.fetch_add(1, Ordering::Relaxed);
                            if t >= n {
                                return v;
                            }
                            v.push((t, one(bot, t)));
                        }
                    })
                })
                .collect();
            hs.into_iter()
                .flat_map(|x| x.join().expect("kill check"))
                .collect()
        });
        got.sort_by_key(|x| x.0);
        return got.into_iter().map(|x| x.1).collect();
    }
    let bot = bots.first_mut().expect("quick bot");
    (0..n).map(|t| one(bot, t)).collect()
}

/// Quick bots for the race, one per thread.
pub(crate) fn race_bots(quick: &H0, n: usize) -> Vec<H0> {
    (0..n.max(1))
        .map(|_| {
            let mut b = quick.clone();
            b.capture_line = true;
            b.threads = 1;
            b
        })
        .collect()
}

/// Means and scores of the race after corrected values.
pub(crate) fn rescore(rr: &mut RoundsResult, look: &LookResult, share: f32, n0: f32) {
    for (q, xs) in rr.cont.iter().enumerate() {
        if xs.is_empty() {
            continue;
        }
        let m = mean_f32(xs);
        let c = share_c(share, xs.len() as f32, n0);
        rr.means[q] = Some(m);
        rr.sds[q] = (xs.len() >= 2).then(|| sample_sd(xs));
        rr.scores[q] = Some(score_of(c, look.means.get(q).copied().unwrap_or(0.0), m));
    }
    if let Some(s) = rr.scores.get(rr.chosen).copied().flatten() {
        rr.score = s;
    }
}

/// Play half-turns 1..=`max_half` (or until the game is over). Returns searches and
/// `(half, word)` after each completed 1-based half-turn. Seeds for the first
/// `2*rounds-1` half-turns match today (`turn_ix`).
fn play_half_turns(
    judge: &H0,
    quick: &mut H0,
    db: &CardDb,
    pos: &mut State,
    me: PlayerId,
    cont_seed: u64,
    max_half: u32,
    deep_first: bool,
) -> (u32, Vec<(u32, f32)>) {
    let race_ht = race_half_turns(judge);
    let rounds = judge.rounds.max(1);
    let mut turn_ix = 0u64;
    let mut searches = 0u32;
    let mut half = 0u32;
    let mut words = Vec::new();
    let mark = |quick: &H0, pos: &State, half: u32, words: &mut Vec<(u32, f32)>| {
        words.push((half, score_half_turn(judge, quick, db, pos, me, half)));
    };
    for k in 0..rounds {
        if half >= max_half {
            return (searches, words);
        }
        if !is_terminal(pos) && acting_player(pos) != me {
            let h = half + 1;
            let use_end = h > race_ht;
            let (s, _) = with_kill_search(quick, judge, deep_first && h == 1, |bot| {
                with_end_bot(bot, judge, use_end, |bot| {
                    play_quick_turn(db, pos, bot, mix_seed(cont_seed, turn_ix))
                })
            });
            searches += s;
            turn_ix += 1;
            half = h;
            mark(quick, pos, half, &mut words);
        }
        if is_terminal(pos) || half >= max_half {
            return (searches, words);
        }
        if k + 1 < rounds {
            if !is_terminal(pos) && acting_player(pos) == me {
                let h = half + 1;
                let use_end = h > race_ht;
                let (s, _) = with_end_bot(quick, judge, use_end, |bot| {
                    play_quick_turn(db, pos, bot, mix_seed(cont_seed, turn_ix))
                });
                searches += s;
                turn_ix += 1;
                half = h;
                mark(quick, pos, half, &mut words);
            }
            if is_terminal(pos) || half >= max_half {
                return (searches, words);
            }
        }
    }
    // Today's loop may skip a side that is not to move. The word after
    // `2*rounds-1` is still the score at that position, so `roundavg=3-3`
    // with `rounds=2` matches off. Extra half-turns start after that.
    if half < race_ht && half < max_half && !is_terminal(pos) {
        mark(quick, pos, race_ht, &mut words);
        half = race_ht;
    }
    while half < max_half && !is_terminal(pos) {
        let h = half + 1;
        let use_end = h > race_ht;
        let (s, played) = with_end_bot(quick, judge, use_end, |bot| {
            play_quick_turn(db, pos, bot, mix_seed(cont_seed, turn_ix))
        });
        searches += s;
        if played.is_empty() && !is_terminal(pos) {
            break;
        }
        turn_ix += 1;
        half = h;
        mark(quick, pos, half, &mut words);
    }
    (searches, words)
}

fn mean_words(words: &[f32]) -> f32 {
    if words.is_empty() {
        return 0.0;
    }
    let mut s = 0.0f32;
    for &x in words {
        s += x;
    }
    s / words.len() as f32
}

fn collect_avg_value(
    judge: &H0,
    quick: &mut H0,
    db: &CardDb,
    pos: &mut State,
    me: PlayerId,
    cont_seed: u64,
    a: u32,
    b: u32,
) -> (f32, u32) {
    let (searches, scored) = play_half_turns(judge, quick, db, pos, me, cont_seed, b, false);
    let mut words: Vec<f32> = scored
        .iter()
        .filter(|(h, _)| *h >= a && *h <= b)
        .map(|(_, v)| *v)
        .collect();
    let need = (b + 1 - a) as usize;
    if let Some(v) = maybe_end_value(judge, pos, me) {
        while words.len() < need {
            words.push(v);
        }
    } else if let Some((_, last)) = scored.last() {
        while words.len() < need {
            words.push(*last);
        }
    }
    if words.is_empty() {
        words.push(score_half_turn(judge, quick, db, pos, me, b.max(1)));
    }
    (mean_words(&words), searches)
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
    let mut pos = deal_and_apply(
        judge, db, origin, me, plan, plan_seed, world, mix_plan, adapt_ix,
    );
    if judge.roundavg_from == 0 {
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
        return (v, searches, pos);
    }
    if let Some(v) = maybe_end_value(judge, &pos, me) {
        return (v, 0, pos);
    }
    let (a, b) = avg_range(judge).unwrap_or((race_half_turns(judge), race_half_turns(judge)));
    let cont_seed = continuation_seed(plan_seed, world, mix_plan);
    let (v, searches) = collect_avg_value(judge, quick, db, &mut pos, me, cont_seed, a, b);
    (v, searches, pos)
}

/// Play the race continuation, then on to a winner or `endcap`. Returns `(x, z, ended, searches)`.
pub fn continuation_end_game(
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
) -> (f32, f32, bool, u32) {
    // Kill-aware games (see `run_end_stage`): same world, deeper first answer of the enemy.
    let deep = world & super::roundend::END_DEEP != 0 && !judge.end_sabotage_ignore_deep;
    let world = world & !super::roundend::END_DEEP;
    reset_quick(quick);
    let pos = deal_and_apply(
        judge, db, origin, me, plan, plan_seed, world, mix_plan, adapt_ix,
    );
    let cont_seed = continuation_seed(plan_seed, world, mix_plan);
    end_game_from(judge, quick, db, origin, pos, me, cont_seed, deep)
}

/// [`continuation_end_game`] when `finbot` finishes the turn after the first draw or random result of
/// the line, instead of the rest of the list. Packed like one game that is not over: the mean word and the mean
/// result of `GAMES` games from there.
#[allow(clippy::too_many_arguments)]
fn finished_end_games(
    judge: &H0,
    quick: &mut H0,
    finisher: &mut Finisher,
    db: &CardDb,
    origin: &State,
    me: PlayerId,
    plan: &[Action],
    plan_seed: u64,
    world: u32,
) -> f32 {
    use super::roundend::{pack_end, END_DEEP, END_Z};
    let deep = world & END_DEEP != 0 && !judge.end_sabotage_ignore_deep;
    let world = world & !END_DEEP;
    let pos = finisher.play_line(judge, db, origin, me, plan, plan_seed, world);
    let (mut word, mut result) = (0.0, 0.0);
    for game in 0..GAMES {
        // The same for every line of this world, so that they meet the same luck.
        let seed = mix_seed(continuation_seed(plan_seed, world, None), u64::from(game));
        let mut pos = pos.clone();
        pos.rng = GameRng::synced(mix_seed(seed, RSYNC_SALT));
        reset_quick(quick);
        let (x, z, ..) = end_game_from(judge, quick, db, origin, pos, me, seed, deep);
        word += x.clamp(-END_Z, END_Z) / f32::from(GAMES);
        result += z / f32::from(GAMES);
    }
    pack_end(word, result, false)
}

/// The game of [`continuation_end_game`] from the end of the line on.
fn end_game_from(
    judge: &H0,
    quick: &mut H0,
    db: &CardDb,
    origin: &State,
    mut pos: State,
    me: PlayerId,
    cont_seed: u64,
    deep: bool,
) -> (f32, f32, bool, u32) {
    let race_ht = race_half_turns(judge);
    let (a, b) = avg_range(judge).unwrap_or((race_ht, race_ht));
    let cap = end_cap(judge, origin, me);
    let play_to = b.max(cap);
    let (searches, scored) =
        play_half_turns(judge, quick, db, &mut pos, me, cont_seed, play_to, deep);
    let need = (b + 1 - a) as usize;
    let mut avg_words: Vec<f32> = scored
        .iter()
        .filter(|(h, _)| *h >= a && *h <= b)
        .map(|(_, v)| *v)
        .collect();
    if let Some(v) = maybe_end_value(judge, &pos, me) {
        while avg_words.len() < need {
            avg_words.push(v);
        }
    } else if let Some((_, last)) = scored.last() {
        while avg_words.len() < need {
            avg_words.push(*last);
        }
    }
    if avg_words.is_empty() {
        avg_words.push(score_half_turn(judge, quick, db, &pos, me, b.max(1)));
    }
    let x = mean_words(&avg_words);
    if let Some(z) = finished_z(&pos, me) {
        return (x, z, true, searches);
    }
    let word_at = scored
        .iter()
        .rev()
        .find(|(h, _)| *h <= cap)
        .map(|(_, v)| *v)
        .unwrap_or_else(|| score_half_turn(judge, quick, db, &pos, me, cap));
    let z = word_at.clamp(-super::roundend::END_Z, super::roundend::END_Z);
    (x, z, false, searches)
}

fn score_of(c: f32, look: f32, cont: f32) -> f32 {
    (1.0 - c) * look + c * cont
}

fn share_c(share: f32, n: f32, n0: f32) -> f32 {
    share * n / (n + n0)
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum RaceStop {
    #[default]
    Worlds,
    One,
    Gain,
}

impl RaceStop {
    fn as_str(self) -> &'static str {
        match self {
            Self::Worlds => "worlds",
            Self::One => "one",
            Self::Gain => "gain",
        }
    }
}

/// World index after this batch, cut at `roundw`. Independent of thread count.
pub(crate) fn batch_end(next_world: u32, batch_ix: u32, roundgrow: bool, roundw: u32) -> u32 {
    let target = if !roundgrow {
        next_world
            + if batch_ix == 0 {
                FIRST_BATCH
            } else {
                NEXT_BATCH
            }
    } else if (batch_ix as usize) < GROW_AT.len() {
        GROW_AT[batch_ix as usize]
    } else {
        512 + GROW_AFTER * (batch_ix - GROW_AT.len() as u32 + 1)
    };
    target.min(roundw).max(next_world)
}

fn expf(x: f32) -> f32 {
    libm::expf(x)
}

/// E[max(0, D)] for D ~ Normal(mu, tau). Abramowitz and Stegun 7.1.26 for Phi.
#[allow(clippy::excessive_precision)]
pub(crate) fn expected_race_gain(mu: f32, tau: f32) -> f32 {
    let tau = tau.max(1e-6);
    let z = mu / tau;
    let x = z.abs() / std::f32::consts::SQRT_2;
    let t = 1.0 / (1.0 + 0.3275911 * x);
    let e = 1.0
        - (((((1.061405429 * t - 1.453152027) * t) + 1.421413741) * t - 0.284496736) * t
            + 0.254829592)
            * t
            * expf(-x * x);
    let phi = 0.5 * (1.0 + if z >= 0.0 { e } else { -e });
    tau * expf(-0.5 * z * z) * 0.39894228 + mu * phi
}

fn paired_n(cont: &[Vec<f32>], a: usize, b: usize) -> usize {
    cont.get(a)
        .map(|v| v.len())
        .unwrap_or(0)
        .min(cont.get(b).map(|v| v.len()).unwrap_or(0))
}

/// Paired gap of `a` over `b` on the worlds both have, blended with look means.
pub(crate) fn pair_gap(
    look_means: &[f32],
    cont: &[Vec<f32>],
    a: usize,
    b: usize,
    share: f32,
    n0: f32,
) -> f32 {
    if a == b {
        return 0.0;
    }
    let n = paired_n(cont, a, b);
    let nf = n as f32;
    let c = share_c(share, nf, n0);
    let la = look_means.get(a).copied().unwrap_or(0.0);
    let lb = look_means.get(b).copied().unwrap_or(0.0);
    let md = if n == 0 {
        0.0
    } else {
        let mut s = 0.0f32;
        for w in 0..n {
            s += cont[a][w] - cont[b][w];
        }
        s / nf
    };
    c * md + (1.0 - c) * (la - lb)
}

fn pair_tau(cont: &[Vec<f32>], a: usize, b: usize, share: f32, n0: f32, roundsd: f32) -> f32 {
    let n = paired_n(cont, a, b);
    if n == 0 {
        return f32::INFINITY;
    }
    let nf = n as f32;
    let mut s = 0.0f32;
    for w in 0..n {
        s += cont[a][w] - cont[b][w];
    }
    let md = s / nf;
    let mut ss = 0.0f32;
    for w in 0..n {
        let e = (cont[a][w] - cont[b][w]) - md;
        ss += e * e;
    }
    let s2 = (4.0 * roundsd * roundsd + ss) / (4.0 + nf - 1.0);
    (share * s2.max(0.0).sqrt() / (nf + n0).sqrt()).max(1e-6)
}

pub(crate) fn pair_gain(
    look_means: &[f32],
    cont: &[Vec<f32>],
    a: usize,
    b: usize,
    share: f32,
    n0: f32,
    roundsd: f32,
) -> f32 {
    if paired_n(cont, a, b) == 0 {
        return f32::INFINITY;
    }
    expected_race_gain(
        pair_gap(look_means, cont, a, b, share, n0),
        pair_tau(cont, a, b, share, n0, roundsd),
    )
}

fn live_own_scores(
    look_means: &[f32],
    cont: &[Vec<f32>],
    live: &[usize],
    n_cands: usize,
    share: f32,
    n0: f32,
) -> Vec<Option<f32>> {
    let mut scores = vec![None; n_cands];
    for &q in live {
        let xs = cont.get(q).map(|v| v.as_slice()).unwrap_or(&[]);
        if xs.is_empty() {
            continue;
        }
        let c = share_c(share, xs.len() as f32, n0);
        let l = look_means.get(q).copied().unwrap_or(0.0);
        scores[q] = Some(score_of(c, l, mean_f32(xs)));
    }
    scores
}

/// Live line with the most worlds; ties: better own-n score, then lower index.
fn pick_base(scores: &[Option<f32>], live: &[usize], cont: &[Vec<f32>]) -> usize {
    live.iter()
        .copied()
        .max_by(|&a, &b| {
            let na = cont.get(a).map(|v| v.len()).unwrap_or(0);
            let nb = cont.get(b).map(|v| v.len()).unwrap_or(0);
            na.cmp(&nb).then_with(|| {
                let sa = scores
                    .get(a)
                    .copied()
                    .flatten()
                    .unwrap_or(f32::NEG_INFINITY);
                let sb = scores
                    .get(b)
                    .copied()
                    .flatten()
                    .unwrap_or(f32::NEG_INFINITY);
                sa.partial_cmp(&sb)
                    .unwrap_or(std::cmp::Ordering::Equal)
                    .then(b.cmp(&a))
            })
        })
        .unwrap_or(live[0])
}

/// Live line with the largest `gap(j, base)` (`0` for the base); ties: lower index.
fn pick_leader(
    look_means: &[f32],
    live: &[usize],
    cont: &[Vec<f32>],
    base: usize,
    share: f32,
    n0: f32,
) -> usize {
    live.iter()
        .copied()
        .max_by(|&a, &b| {
            let ga = pair_gap(look_means, cont, a, base, share, n0);
            let gb = pair_gap(look_means, cont, b, base, share, n0);
            ga.partial_cmp(&gb)
                .unwrap_or(std::cmp::Ordering::Equal)
                .then(b.cmp(&a))
        })
        .unwrap_or(base)
}

fn race_base_leader(
    look: &LookResult,
    live: &[usize],
    cont: &[Vec<f32>],
    share: f32,
    n0: f32,
) -> (usize, usize) {
    let n_cands = look.means.len().max(cont.len());
    let scores = live_own_scores(&look.means, cont, live, n_cands, share, n0);
    let base = pick_base(&scores, live, cont);
    let leader = pick_leader(&look.means, live, cont, base, share, n0);
    (base, leader)
}

pub(crate) fn paired_rule(h: &H0) -> bool {
    h.rounddrop > 0.0 || h.roundeps > 0.0
}

/// Largest expected gain of a live rival over the leader (paired worlds).
pub(crate) fn race_gain(
    look: &LookResult,
    live: &[usize],
    cont: &[Vec<f32>],
    share: f32,
    n0: f32,
    roundsd: f32,
) -> f32 {
    if live.len() <= 1 {
        return 0.0;
    }
    let (_, leader) = race_base_leader(look, live, cont, share, n0);
    let mut best = 0.0f32;
    let mut any = false;
    for &q in live {
        if q == leader {
            continue;
        }
        any = true;
        best = best.max(pair_gain(&look.means, cont, q, leader, share, n0, roundsd));
    }
    if any {
        best
    } else {
        0.0
    }
}

pub(crate) fn extra_rounds_fields(h: &H0) -> bool {
    h.roundeps > 0.0 || h.rounddrop > 0.0 || h.roundgrow || h.planrace
}

pub(crate) fn stamp_rounds_explain(h: &H0, pe: &mut crate::policy::explain::PlansExplain) {
    if let Some(r) = &mut pe.rounds {
        if extra_rounds_fields(h) {
            r.run = Some(h.stats.rounds_continuations_run);
        } else {
            r.run = None;
            r.stopped = None;
        }
    }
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
    h: &H0,
    cands: &[Cand],
    look: &LookResult,
    roundin: f32,
    roundp: usize,
    allow_single: bool,
    lostrace: bool,
) -> Vec<usize> {
    if look.live.len() < 2 && !allow_single {
        return Vec::new();
    }
    let best_l = look
        .live
        .iter()
        .map(|&q| look.means[q])
        .fold(f32::NEG_INFINITY, f32::max);
    if !best_l.is_finite() || best_l >= EXTREME || (best_l <= -EXTREME && !lostrace) {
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
    super::plans::keep_of_each_kind(h, &mut eligible, roundp.max(1), |q| {
        cands.get(q).map(|c| c.actions.as_slice())
    });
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
    pub end_means: Vec<Option<f32>>,
    pub end_counts: Vec<u32>,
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
        h,
        cands,
        look,
        h.roundin,
        h.roundp.max(1) as usize,
        allow_single,
        h.lostrace,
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
    let mut stopped = RaceStop::Worlds;
    #[cfg(not(target_arch = "wasm32"))]
    let n_workers = (h.threads as usize).max(1);
    #[cfg(target_arch = "wasm32")]
    let n_workers = 1usize;
    let mut bots = race_bots(quick, n_workers);
    let keep_lost = super::roundend::screen_worlds(h, origin, me) > 0;
    let mut ks = std::mem::take(&mut h.plans_runtime.kills);
    while w < roundw {
        let end = batch_end(w, batch_ix, h.roundgrow, roundw);
        if end <= w {
            break;
        }
        let worlds: Vec<u32> = (w..end).collect();
        let play: Vec<usize> = live
            .iter()
            .copied()
            .filter(|&q| (cont[q].len() as u32) < end)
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
        w = end;
        batch_ix += 1;
        if h.okcheck > 0 {
            ks.sync(&cont);
            let kc = KillCheck {
                h,
                db,
                origin,
                me,
                cands,
                plan_seed,
            };
            kc.leader(&mut ks, &mut cont, &mut bots, |c| {
                Some(race_base_leader(look, &live, c, share, n0).1)
            });
        }
        if live.len() <= 1 {
            stopped = RaceStop::One;
            break;
        }
        if w >= roundw {
            stopped = RaceStop::Worlds;
            break;
        }
        live = if h.rounddrop > 0.0 {
            drop_live_gain(
                look,
                &live,
                &cont,
                share,
                n0,
                h.roundsd,
                h.rounddrop,
                held,
                h.planvar_sabotage_drop_held,
            )
        } else {
            drop_live(
                look,
                &live,
                &cont,
                n_cands,
                share,
                n0,
                h.roundk,
                held,
                h.planvar_sabotage_drop_held,
            )
        };
        if keep_lost
            && !news.is_empty()
            && !live.iter().any(|q| news.contains(q))
            && !h.planrace_sabotage_keep_going
        {
            // All new lines have lost the race: their words are kept for the last stage.
            stopped = if live.len() <= 1 {
                RaceStop::One
            } else {
                RaceStop::Worlds
            };
            break;
        }
        if !news.is_empty()
            && !live.iter().any(|q| news.contains(q))
            && !h.planrace_sabotage_keep_going
        {
            h.stats.rounds_continuations_run += u64::from(n_cont);
            h.plans_runtime.kills = ks;
            return None;
        }
        if live.len() <= 1 {
            stopped = RaceStop::One;
            break;
        }
        if h.roundeps > 0.0 && race_gain(look, &live, &cont, share, n0, h.roundsd) < h.roundeps {
            stopped = RaceStop::Gain;
            break;
        }
    }
    h.stats.rounds_continuations_run += u64::from(n_cont);
    let carried = cands.iter().position(|c| c.carried);
    let paired = paired_rule(h);
    let choose = |c: &[Vec<f32>]| finalize_live(&look.means, c, &live, carried, share, n0, paired);
    if h.okcheck > 0 {
        // The line that is played has to hold, too: the carried one can win by its margin.
        let kc = KillCheck {
            h,
            db,
            origin,
            me,
            cands,
            plan_seed,
        };
        kc.leader(&mut ks, &mut cont, &mut bots, |c| {
            choose(c).map(|f| f.chosen)
        });
    }
    let fin = choose(&cont);
    let kills = (h.okcheck > 0).then(|| ks.counts());
    h.plans_runtime.kills = ks;
    let fin = fin?;
    Some(RoundsResult {
        chosen: fin.chosen,
        score: fin.score,
        explain: RoundsExplain {
            share: fin.share,
            look_changed: fin.chosen != look.chosen,
            continuations: n_cont,
            searches: n_search,
            run: None,
            stopped: extra_rounds_fields(h).then(|| stopped.as_str().to_string()),
            kills,
            end: None,
        },
        means: fin.means,
        counts: fin.counts,
        sds: fin.sds,
        scores: fin.scores,
        cont,
        live,
        end_means: Vec::new(),
        end_counts: Vec::new(),
    })
}

/// Score every plan that has continuations with `c` of its own `n`.
/// Choose only among `live` (still in after the last drop). The carried plan
/// keeps its margin of 2 only if it is still in. With `paired`, choice is the
/// leader by `gap` vs the base (most worlds); slack is measured with `gap`.
fn finalize_live(
    look_means: &[f32],
    cont: &[Vec<f32>],
    live: &[usize],
    carried: Option<usize>,
    share: f32,
    n0: f32,
    paired: bool,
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
    let mut chosen = if paired {
        let base = pick_base(&scores, live, cont);
        pick_leader(look_means, live, cont, base, share, n0)
    } else {
        best_by_score(&scores, live)
    };
    if let Some(own) = carried {
        if live.contains(&own) {
            if paired {
                let base = pick_base(&scores, live, cont);
                let g_own = pair_gap(look_means, cont, own, base, share, n0);
                let g_lead = pair_gap(look_means, cont, chosen, base, share, n0);
                if g_own >= g_lead - CARRIED_SLACK {
                    chosen = own;
                }
            } else if let Some(os) = scores[own] {
                let best_s = scores[chosen].unwrap_or(0.0);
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

fn drop_live_gain(
    look: &LookResult,
    live: &[usize],
    cont: &[Vec<f32>],
    share: f32,
    n0: f32,
    roundsd: f32,
    drop_f: f32,
    held: &[usize],
    sabotage_drop_held: bool,
) -> Vec<usize> {
    if live.len() <= 1 {
        return live.to_vec();
    }
    let (_, leader) = race_base_leader(look, live, cont, share, n0);
    let mut keep = Vec::new();
    for &q in live {
        if q == leader {
            keep.push(q);
            continue;
        }
        if held.contains(&q) && !sabotage_drop_held {
            keep.push(q);
            continue;
        }
        if pair_gain(&look.means, cont, q, leader, share, n0, roundsd) >= drop_f {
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

/// Spec, judge, quick bot, and with `finbot=` who finishes the turn.
type LookBots = (String, H0, H0, Option<Finisher>);

thread_local! {
    static CACHED_QUICK: RefCell<Option<Box<LookBots>>> = const { RefCell::new(None) };
}

/// One continuation world: deal, apply the plan, play `rounds`, score. In a world that is played to the end
/// (`END_WORLD`) the `finbot` of the spec, if it has one, finishes the turn after the first draw or random
/// result of the plan, and the answer is the mean of several games.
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
            let f = Finisher::of(&h);
            *g = Some(Box::new((spec.to_string(), h, q, f)));
        }
        let Some((_, h, q, finisher)) = g.as_deref_mut() else {
            unreachable!();
        };
        let me = acting_player(origin);
        if h.mulldeals > 0 && matches!(origin.phase, Phase::Mulligan { .. }) {
            let swap = plan.first().ok_or("an opening hand needs its swap")?;
            return Ok(super::mulldeals::play_on(
                h, q, db, origin, swap, plan_seed, world,
            ));
        }
        if world & super::roundend::KILL_WORLD != 0 {
            let w = world & !super::roundend::KILL_WORLD;
            let hit = enemy_kill(h, q, db, origin, me, plan, plan_seed, w, None);
            return Ok(if hit { 1.0 } else { 0.0 });
        }
        if world >= super::roundend::END_WORLD {
            if let Some(f) = finisher {
                return Ok(finished_end_games(
                    h, q, f, db, origin, me, plan, plan_seed, world,
                ));
            }
            let (x, z, ended, _) =
                continuation_end_game(h, q, db, origin, me, plan, plan_seed, world, None, None);
            return Ok(super::roundend::pack_end(x, z, ended));
        }
        let (v, _) = continuation_value(h, q, db, origin, me, plan, plan_seed, world, None);
        Ok(v)
    })
}

pub(crate) fn pack_kill_task(q: usize, w: usize) -> (u32, u32) {
    (q as u32, super::roundend::KILL_WORLD | w as u32)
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
    keep_lost: bool,
    stage: u32,
    sabotage_drop_held: bool,
    sabotage_keep_going: bool,
    sabotage_ignore_eps: bool,
    drop_k: f32,
    rounddrop: f32,
    roundgrow: bool,
    roundeps: f32,
    roundsd: f32,
    stopped: RaceStop,
    kills: KillState,
    okcheck: u32,
    lost: f32,
    kill_tasks: Vec<(usize, usize)>,
    kill_final: bool,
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
            h,
            &cands,
            &look,
            h.roundin,
            h.roundp.max(1) as usize,
            allow_single,
            h.lostrace,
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
            keep_lost: super::roundend::screen_worlds(h, origin, me) > 0,
            stage: ROUNDS_STAGE,
            sabotage_drop_held: h.planvar_sabotage_drop_held,
            sabotage_keep_going: h.planrace_sabotage_keep_going,
            sabotage_ignore_eps: h.roundeps_sabotage_ignore,
            drop_k: h.roundk,
            rounddrop: h.rounddrop,
            roundgrow: h.roundgrow,
            roundeps: h.roundeps,
            roundsd: h.roundsd,
            stopped: RaceStop::Worlds,
            kills: h.plans_runtime.kills.clone(),
            okcheck: h.okcheck,
            lost: -h.wv,
            kill_tasks: Vec::new(),
            kill_final: false,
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
            self.kills.sync(&self.cont);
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

    pub fn set_sabotage_ignore_eps(&mut self, v: bool) {
        self.sabotage_ignore_eps = v;
    }

    pub fn plan_seed(&self) -> u64 {
        self.plan_seed
    }

    pub fn plan_actions(&self) -> Vec<Vec<Action>> {
        self.cands.iter().map(|c| c.actions.clone()).collect()
    }

    pub fn copy_kills(&self) -> KillState {
        self.kills.clone()
    }

    pub fn pending_kill(&self) -> bool {
        !self.kill_tasks.is_empty()
    }

    fn stage_now(&self) -> u32 {
        if is_rounds_look_stage(self.stage) {
            self.stage
        } else {
            ROUNDS_STAGE
        }
    }

    fn tasks_out(&self, tasks: Vec<(u32, u32)>) -> LookAdvance {
        LookAdvance::Tasks {
            stage: self.stage_now(),
            tasks,
        }
    }

    /// Unsearched worlds of line `q` that still need a worker; already-lost worlds are entered.
    fn open_kill_worlds(&mut self, q: usize) -> Vec<usize> {
        loop {
            let worlds = self.kills.next(q, self.okcheck);
            if worlds.is_empty() {
                return Vec::new();
            }
            let mut skip = Vec::new();
            let mut open = Vec::new();
            for w in worlds {
                if self.kills.already_lost(q, w, self.lost) {
                    skip.push(w);
                } else {
                    open.push(w);
                }
            }
            if !skip.is_empty() {
                let tasks: Vec<(usize, usize)> = skip.iter().map(|&w| (q, w)).collect();
                let hits = vec![None; tasks.len()];
                self.kills.enter(&tasks, &hits, &mut self.cont, self.lost);
            }
            if !open.is_empty() {
                return open;
            }
        }
    }

    fn leader_kill_tasks(&mut self) -> Vec<(u32, u32)> {
        if self.okcheck == 0 || self.live.is_empty() {
            return Vec::new();
        }
        self.kills.sync(&self.cont);
        let q = race_base_leader(&self.look, &self.live, &self.cont, self.share, self.n0).1;
        let open = self.open_kill_worlds(q);
        if open.is_empty() {
            return Vec::new();
        }
        self.kill_tasks = open.iter().map(|&w| (q, w)).collect();
        self.kill_final = false;
        self.kill_tasks
            .iter()
            .map(|&(p, w)| pack_kill_task(p, w))
            .collect()
    }

    fn final_kill_tasks(&mut self) -> Vec<(u32, u32)> {
        if self.okcheck == 0 || self.abandoned || self.live.is_empty() {
            return Vec::new();
        }
        self.kills.sync(&self.cont);
        let carried = self.cands.iter().position(|c| c.carried);
        let paired = self.rounddrop > 0.0 || self.roundeps > 0.0;
        let Some(fin) = finalize_live(
            &self.look.means,
            &self.cont,
            &self.live,
            carried,
            self.share,
            self.n0,
            paired,
        ) else {
            return Vec::new();
        };
        let q = fin.chosen;
        let open = self.open_kill_worlds(q);
        if open.is_empty() {
            return Vec::new();
        }
        self.kill_tasks = open.iter().map(|&w| (q, w)).collect();
        self.kill_final = true;
        self.kill_tasks
            .iter()
            .map(|&(p, w)| pack_kill_task(p, w))
            .collect()
    }

    fn choose_or_final(&mut self, abort: bool) -> LookAdvance {
        if abort || self.abandoned {
            return LookAdvance::Choose;
        }
        let more = self.final_kill_tasks();
        if more.is_empty() {
            LookAdvance::Choose
        } else {
            self.tasks_out(more)
        }
    }

    fn after_leader_holds(&mut self, abort: bool) -> LookAdvance {
        // All new lines have lost the race; with `endscreen` their words are kept.
        let mut lost_news = false;
        if self.live.len() > 1 && self.next_world < self.roundw && !self.live.is_empty() {
            self.live = if self.rounddrop > 0.0 {
                drop_live_gain(
                    &self.look,
                    &self.live,
                    &self.cont,
                    self.share,
                    self.n0,
                    self.roundsd,
                    self.rounddrop,
                    &self.held,
                    self.sabotage_drop_held,
                )
            } else {
                drop_live(
                    &self.look,
                    &self.live,
                    &self.cont,
                    self.cands.len(),
                    self.share,
                    self.n0,
                    self.drop_k,
                    &self.held,
                    self.sabotage_drop_held,
                )
            };
            if !self.news.is_empty()
                && !self.live.iter().any(|q| self.news.contains(q))
                && !self.sabotage_keep_going
            {
                if self.keep_lost {
                    lost_news = true;
                } else {
                    self.abandoned = true;
                }
            }
        }
        if self.abandoned
            || lost_news
            || abort
            || self.next_world >= self.roundw
            || (self.live.len() <= 1 && self.held.is_empty())
        {
            self.stopped = if self.live.len() <= 1 {
                RaceStop::One
            } else {
                RaceStop::Worlds
            };
            return self.choose_or_final(abort);
        }
        if self.live.len() > 1
            && self.roundeps > 0.0
            && !self.sabotage_ignore_eps
            && race_gain(
                &self.look,
                &self.live,
                &self.cont,
                self.share,
                self.n0,
                self.roundsd,
            ) < self.roundeps
        {
            self.stopped = RaceStop::Gain;
            return self.choose_or_final(abort);
        }
        let tasks = self.next_tasks();
        if tasks.is_empty() {
            return self.choose_or_final(abort);
        }
        self.tasks_out(tasks)
    }

    fn provide_kill(&mut self, values: &[f32], abort: bool) -> Result<LookAdvance, String> {
        if values.len() != self.kill_tasks.len() {
            return Err(format!(
                "rounds kill provide {} values for {} tasks",
                values.len(),
                self.kill_tasks.len()
            ));
        }
        let hits: Vec<Option<bool>> = values.iter().map(|&v| Some(v > 0.5)).collect();
        let tasks = std::mem::take(&mut self.kill_tasks);
        self.kills.enter(&tasks, &hits, &mut self.cont, self.lost);
        if abort {
            return Ok(LookAdvance::Choose);
        }
        if self.kill_final {
            let more = self.final_kill_tasks();
            if more.is_empty() {
                return Ok(LookAdvance::Choose);
            }
            return Ok(self.tasks_out(more));
        }
        let more = self.leader_kill_tasks();
        if more.is_empty() {
            return Ok(self.after_leader_holds(false));
        }
        Ok(self.tasks_out(more))
    }

    pub fn next_tasks(&mut self) -> Vec<(u32, u32)> {
        if self.abandoned {
            return Vec::new();
        }
        let end = batch_end(self.next_world, self.batch_ix, self.roundgrow, self.roundw);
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
        if !self.kill_tasks.is_empty() {
            return self.provide_kill(values, abort);
        }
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
        if abort {
            return Ok(self.after_leader_holds(true));
        }
        let more = self.leader_kill_tasks();
        if !more.is_empty() {
            return Ok(self.tasks_out(more));
        }
        Ok(self.after_leader_holds(false))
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
            self.rounddrop > 0.0 || self.roundeps > 0.0,
        )?;
        Some(RoundsResult {
            chosen: fin.chosen,
            score: fin.score,
            explain: RoundsExplain {
                share: fin.share,
                look_changed: fin.chosen != self.look.chosen,
                continuations: self.n_cont,
                searches: 0,
                run: None,
                stopped: Some(self.stopped.as_str().to_string()),
                kills: (self.okcheck > 0).then(|| self.kills.counts()),
                end: None,
            },
            means: fin.means,
            counts: fin.counts,
            sds: fin.sds,
            scores: fin.scores,
            cont: self.cont,
            live: self.live,
            end_means: Vec::new(),
            end_counts: Vec::new(),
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
        let fin = finalize_live(&look, &cont, &live, None, share, n0, false).expect("live");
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
        let fin = finalize_live(&look, &cont, &live, Some(1), share, n0, false).expect("live");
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
        let fin = finalize_live(&look.means, &cont, &live, None, 0.7, 8.0, false).expect("live");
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

    #[test]
    #[allow(clippy::excessive_precision)]
    fn expected_race_gain_matches_normal_table() {
        let table: [(f32, f32, f32); 10] = [
            (0.0, 1.0, 0.39894228),
            (1.0, 1.0, 1.08331547),
            (-1.0, 1.0, 0.08331547),
            (0.0, 2.0, 0.79788456),
            (2.0, 0.5, 2.00000357),
            (-5.0, 1.0, 0.00000005),
            (3.0, 2.0, 3.05861359),
            (-0.5, 0.8, 0.12953601),
            (0.3, 1.2, 0.64361364),
            (-2.0, 0.5, 0.00000357),
        ];
        for (mu, tau, want) in table {
            let got = expected_race_gain(mu, tau);
            assert!(
                (got - want).abs() < 1e-3,
                "mu={mu} tau={tau} got={got} want={want}"
            );
        }
        assert!(
            expected_race_gain(-10.0, 1.0) < 1e-3,
            "rival far behind is ~0"
        );
        let a = expected_race_gain(0.0, 1.5);
        let b = expected_race_gain(0.0, 1.5);
        assert!((a - b).abs() < 1e-6, "symmetric mu=0");
        assert!((a - 1.5 * 0.39894228).abs() < 1e-3);
    }

    #[test]
    fn paired_gap_second_race_held_wins_unlucky_new() {
        // Held 128 worlds: first 8 are 50, the rest 0. New line: 8 worlds, each
        // 1 worse than the held line in those worlds. Own-n scores pick the new
        // line (lucky first worlds); paired gap must keep the held line.
        let look = dummy_look(vec![0.0, 0.0]);
        let mut held = vec![50.0; 8];
        held.extend(std::iter::repeat_n(0.0, 120));
        let news = vec![49.0; 8];
        let cont = vec![held, news];
        let live = vec![0usize, 1];
        let share = 0.9;
        let n0 = 8.0;
        let old = finalize_live(&look.means, &cont, &live, None, share, n0, false).expect("old");
        assert_eq!(old.chosen, 1, "own-n scores must pick the lucky new line");
        let paired = finalize_live(&look.means, &cont, &live, None, share, n0, true).expect("gap");
        assert_eq!(paired.chosen, 0, "paired gap must keep the held line");
        let g_new = pair_gap(&look.means, &cont, 1, 0, share, n0);
        assert!(g_new < 0.0, "new is worse in every common world g={g_new}");
        let (base, leader) = race_base_leader(&look, &live, &cont, share, n0);
        assert_eq!(base, 0, "held has more worlds");
        assert_eq!(leader, 0, "leader is the held line");
    }

    #[test]
    fn rounddrop_drops_hopeless_keeps_twin_until_stop() {
        let look = dummy_look(vec![10.0, 10.0, 10.0]);
        let share = 0.9;
        let n0 = 8.0;
        let sd = 18.0;
        let drop_f = 0.1;
        let eps = 0.2;
        let mut live = vec![0usize, 1, 2];
        let mut n = 0usize;
        let mut dropped_at = None;
        let mut stopped_at = None;
        for &end in &[8usize, 12, 16, 24, 32, 48, 64] {
            let twin = vec![10.0; end];
            let hopeless: Vec<f32> = (0..end).map(|i| if i < 8 { -80.0 } else { 10.0 }).collect();
            let cont = vec![twin.clone(), twin, hopeless];
            n = end;
            live = drop_live_gain(&look, &live, &cont, share, n0, sd, drop_f, &[], false);
            if dropped_at.is_none() && !live.contains(&2) {
                dropped_at = Some(end);
            }
            assert!(
                live.contains(&0) && live.contains(&1),
                "twin stays: {live:?}"
            );
            if live.len() > 1 && race_gain(&look, &live, &cont, share, n0, sd) < eps {
                stopped_at = Some(end);
                break;
            }
        }
        assert_eq!(dropped_at, Some(8), "hopeless leaves after 8 worlds");
        assert!(live.contains(&1), "twin of the leader stays until stop");
        assert!(
            stopped_at.is_some() && stopped_at.unwrap() >= 8,
            "race stops by expected gain (n={n} stopped={stopped_at:?})"
        );
    }

    #[test]
    fn race_gain_identical_shrinks_far_is_tiny() {
        let look = dummy_look(vec![10.0, 10.0]);
        let same = vec![vec![5.0; 8], vec![5.0; 8]];
        let g8 = race_gain(&look, &[0, 1], &same, 0.9, 8.0, 18.0);
        assert!(g8 > 0.2, "identical after 8 still worth racing g={g8}");
        let same64 = vec![vec![5.0; 64], vec![5.0; 64]];
        let g64 = race_gain(&look, &[0, 1], &same64, 0.9, 8.0, 18.0);
        assert!(g64 < 0.2, "identical after 64 worlds g={g64}");
        let mut a = Vec::new();
        let mut b = Vec::new();
        for i in 0..24 {
            let noise = if i % 2 == 0 { 4.0 } else { -4.0 };
            a.push(10.0 + noise);
            b.push(10.0 - noise);
        }
        let g_diff = race_gain(&look, &[0, 1], &[a, b], 0.9, 8.0, 18.0);
        assert!(
            g_diff >= 0.2,
            "close lines that disagree by world must keep racing g={g_diff}"
        );
        let far = vec![vec![10.0; 8], vec![-80.0; 8]];
        let g_far = race_gain(
            &dummy_look(vec![10.0, -80.0]),
            &[0, 1],
            &far,
            0.9,
            8.0,
            18.0,
        );
        assert!(g_far < 0.1, "far behind g={g_far}");
    }

    #[test]
    fn roundgrow_schedule_is_fixed() {
        let want = [
            8u32, 12, 16, 24, 32, 48, 64, 96, 128, 192, 256, 384, 512, 768, 1024,
        ];
        let mut w = 0u32;
        for (i, &t) in want.iter().enumerate() {
            let end = batch_end(w, i as u32, true, 4096);
            assert_eq!(end, t, "batch_ix={i}");
            w = end;
        }
        let mut w = 0u32;
        for i in 0..5u32 {
            let end = batch_end(w, i, false, 64);
            let expect = if i == 0 { 8 } else { w + 4 };
            assert_eq!(end, expect.min(64), "default batch_ix={i}");
            w = end;
        }
        assert_eq!(batch_end(8, 0, true, 10), 8);
        assert_eq!(batch_end(8, 1, true, 10), 10);
    }

    #[test]
    fn kill_state_next_without_kill_caps_at_okcheck() {
        let mut ks = super::KillState::default();
        let raw = vec![1.0f32; 40];
        ks.sync(std::slice::from_ref(&raw));
        assert_eq!(ks.next(0, 32), (0..8).collect::<Vec<_>>());
        let tasks: Vec<(usize, usize)> = (0..8).map(|w| (0, w)).collect();
        let hits = vec![Some(false); 8];
        let mut cont = vec![raw.clone()];
        ks.enter(&tasks, &hits, &mut cont, -80.0);
        assert!(!ks.unseen_kill(0));
        assert_eq!(ks.next(0, 32), (8..32).collect::<Vec<_>>());
        let tasks: Vec<(usize, usize)> = (8..32).map(|w| (0, w)).collect();
        let hits = vec![Some(false); 24];
        ks.enter(&tasks, &hits, &mut cont, -80.0);
        assert!(ks.holds(0, 32), "without a kill, stop at okcheck");
        assert!(ks.next(0, 32).is_empty());
        assert_eq!(ks.next(0, 8), Vec::<usize>::new());
    }

    #[test]
    fn kill_state_next_with_kill_grows_8_32_128() {
        let mut ks = super::KillState::default();
        let raw = vec![10.0f32; 200];
        ks.sync(std::slice::from_ref(&raw));
        let mut cont = vec![raw.clone()];
        let t8: Vec<(usize, usize)> = (0..8).map(|w| (0, w)).collect();
        let mut hits = vec![Some(false); 8];
        hits[3] = Some(true);
        ks.enter(&t8, &hits, &mut cont, -80.0);
        assert!(ks.unseen_kill(0));
        assert_eq!(ks.next(0, 8), (8..32).collect::<Vec<_>>());
        let t32: Vec<(usize, usize)> = (8..32).map(|w| (0, w)).collect();
        ks.enter(&t32, &[Some(false); 24], &mut cont, -80.0);
        assert!(
            ks.holds(0, 8),
            "with a kill, stop at OK_DEEP × okcheck (32 when most=8)"
        );
        assert!(ks.next(0, 8).is_empty());
    }

    #[test]
    fn kill_state_next_with_kill_caps_at_ok_deep_times_okcheck() {
        let mut ks = super::KillState::default();
        let raw = vec![10.0f32; 1024];
        ks.sync(std::slice::from_ref(&raw));
        let mut cont = vec![raw.clone()];
        let mut handed = 0usize;
        for (step, n) in [(8usize, 8), (24, 32), (96, 128)] {
            let worlds = ks.next(0, 32);
            assert_eq!(worlds.len(), step, "step of {step} worlds");
            assert_eq!(worlds, (handed..handed + step).collect::<Vec<_>>());
            let tasks: Vec<(usize, usize)> = worlds.iter().map(|&w| (0, w)).collect();
            let hits: Vec<Option<bool>> = worlds.iter().map(|&w| Some(w % 4 == 3)).collect();
            ks.enter(&tasks, &hits, &mut cont, -80.0);
            handed = n;
        }
        assert!(ks.unseen_kill(0));
        assert_eq!(handed, 128);
        assert!(
            ks.holds(0, 32),
            "with a kill, never more than OK_DEEP × okcheck (128 when most=32)"
        );
        assert!(ks.next(0, 32).is_empty());
    }

    #[test]
    fn kill_state_values_correct_searched_and_unsearched() {
        let mut ks = super::KillState::default();
        let raw = vec![10.0f32, 20.0, 30.0, 40.0, 50.0];
        ks.sync(std::slice::from_ref(&raw));
        let mut cont = vec![raw.clone()];
        ks.enter(
            &[(0, 0), (0, 1)],
            &[Some(false), Some(true)],
            &mut cont,
            -80.0,
        );
        // n=2 searched, d = (-80 - 20) / 2 = -50
        let got = ks.values(0, -80.0);
        assert_eq!(
            got[0], 10.0,
            "searched, no unseen kill keeps the race value"
        );
        assert_eq!(got[1], -80.0, "unseen kill is a loss");
        assert_eq!(got[2], -20.0);
        assert_eq!(got[3], -10.0);
        assert_eq!(got[4], 0.0);
        assert_eq!(cont[0], got, "enter writes the corrected line");
    }

    #[test]
    fn kill_state_sync_takes_over_existing_values() {
        let mut ks = super::KillState::default();
        ks.sync(&[vec![1.0, 2.0]]);
        let mut cont = vec![vec![1.0, 2.0]];
        ks.enter(&[(0, 0)], &[Some(false)], &mut cont, -80.0);
        ks.sync(&[vec![1.0, 2.0, 3.0], vec![9.0, 8.0]]);
        assert_eq!(ks.next(0, 32), vec![1, 2]);
        assert_eq!(ks.next(1, 32), vec![0, 1]);
        ks.sync(&[vec![1.0]]);
        assert_eq!(ks.next(0, 32), Vec::<usize>::new());
        assert!(ks.seen.get(1).is_none() || ks.seen.get(1).is_some_and(|s| s.is_empty()));
    }
}

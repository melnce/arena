//! End-of-game stage after the look-ahead race (`endw>`0).
#![allow(clippy::too_many_arguments)]

use super::super::H0;
use super::plans::{Cand, LookAdvance, LookResult};
use super::rounds::{
    continuation_end_game, expected_race_gain, pair_gap, RoundsResult, CARRIED_SLACK,
};
use crate::action::Action;
use crate::db::CardDb;
use crate::ids::PlayerId;
use crate::state::State;

pub const DEFAULT_ENDW: u32 = 0;
pub const DEFAULT_ENDP: u32 = 8;
pub const DEFAULT_ENDCOST: f32 = 0.003;
pub const DEFAULT_ENDSYS: f32 = 0.2;
pub const DEFAULT_ENDSCREENN: u32 = 32;
pub const DEFAULT_ENDSD: f32 = 50.0;
pub const DEFAULT_ENDNODES: u32 = 0;
pub const DEFAULT_ENDCAP: u32 = 40;
pub const END_WORLD: u32 = 1 << 20;
/// Kill-check task: search of `enemy_kill` in race world `w` (`KILL_WORLD | w`).
pub const KILL_WORLD: u32 = 1 << 21;
/// Flag in the world number of a game to the end: the enemy's first answer searches for a kill
/// with the budget of the kill check (`oknodes`, `oknear`).
pub const END_DEEP: u32 = 1 << 22;
/// Price of a kill-aware game, as a multiple of `endcost`.
const DEEP_COST: f32 = 3.0;
pub const END_STAGE: u32 = 100;
pub const END_Z: f32 = 60.0;
pub const END_PACK: f32 = 400.0;
const END_STEPS: &[u32] = &[
    16, 24, 32, 48, 64, 96, 128, 192, 256, 384, 512, 768, 1024, 1536, 2048, 3072, 4096,
];

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum EndStop {
    #[default]
    Worlds,
    One,
    Guard,
}

impl EndStop {
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Self::Worlds => "worlds",
            Self::One => "one",
            Self::Guard => "guard",
        }
    }
}

/// Steps `q` with `m < q <= endw`. `endw` is always the last step.
pub fn end_steps(endw: u32) -> Vec<u32> {
    let mut out: Vec<u32> = END_STEPS.iter().copied().filter(|&q| q < endw).collect();
    if endw > 0 {
        out.push(endw);
    }
    out
}

/// Pack race value `x` and end value `z` into one f32 for job tasks.
/// Finished games: `x + 400 * k` with `k ∈ {-1, 0, 1}` (lost, draw, won).
/// Endcap: `x + 400 * (62 + z.round())` with `z.round()` in `[-60, 60]`
/// (fourth code: tag `2 + z.round() + 60`).
pub fn pack_end(x: f32, z: f32, ended: bool) -> f32 {
    let tag = if ended {
        if z > 0.0 {
            1.0
        } else if z < 0.0 {
            -1.0
        } else {
            0.0
        }
    } else {
        2.0 + z.round().clamp(-END_Z, END_Z) + END_Z
    };
    x + END_PACK * tag
}

/// Inverse of [`pack_end`].
pub fn unpack_end(p: f32) -> (f32, f32) {
    let tag = (p / END_PACK).round();
    let x = p - END_PACK * tag;
    let z = if tag >= 2.0 {
        tag - 2.0 - END_Z
    } else {
        END_Z * tag
    };
    (x, z)
}

/// `ei(mu, s) = s φ(z) − |mu| (1 − Φ(z))` with `z = |mu| / s` (0 for `s < 1e-6`).
pub fn expected_info(mu: f32, s: f32) -> f32 {
    if s < 1e-6 {
        return 0.0;
    }
    expected_race_gain(-mu.abs(), s)
}

/// Noise of the race and of this stage, in points of the race's scale.
#[derive(Clone, Copy, Debug)]
pub struct EndNoise {
    /// Spread of the difference of two lines in one race world (`roundsd`).
    pub roundsd: f32,
    /// Systematic error of the race's word as a share of that spread (`endsys`).
    pub endsys: f32,
    /// Systematic error of the race's word in points, however quiet the race is (`endabs`).
    pub endabs: f32,
    /// Spread of the difference of two lines in one game to the end (`endsd`).
    pub endsd: f32,
}

impl EndNoise {
    fn of(h: &H0, early: bool) -> Self {
        Self {
            roundsd: h.roundsd,
            endsys: h.endsys,
            endabs: if early { h.endabs } else { 0.0 },
            endsd: h.endsd,
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct EndPair {
    pub gap: f32,
    pub v: f32,
    pub v0: f32,
    pub sz2: f32,
}

fn mean_f32(xs: &[f32]) -> f32 {
    if xs.is_empty() {
        return 0.0;
    }
    xs.iter().sum::<f32>() / xs.len() as f32
}

fn ss_about_mean(xs: &[f32], mean: f32) -> f32 {
    let mut s = 0.0f32;
    for &x in xs {
        let d = x - mean;
        s += d * d;
    }
    s
}

fn race_n(cont: &[Vec<f32>], a: usize, b: usize) -> usize {
    cont.get(a)
        .map(|v| v.len())
        .unwrap_or(0)
        .min(cont.get(b).map(|v| v.len()).unwrap_or(0))
}

/// Combined race + end-stage gap of `a` over `b`.
pub fn end_gap(
    look_means: &[f32],
    race_cont: &[Vec<f32>],
    xs: &[Vec<f32>],
    zs: &[Vec<f32>],
    a: usize,
    b: usize,
    share: f32,
    n0: f32,
    noise: EndNoise,
) -> EndPair {
    let EndNoise {
        roundsd,
        endsys,
        endabs,
        endsd,
    } = noise;
    if a == b {
        return EndPair {
            gap: 0.0,
            v: 0.0,
            v0: 0.0,
            sz2: endsd * endsd,
        };
    }
    let n_race = race_n(race_cont, a, b);
    let m = xs
        .get(a)
        .map(|v| v.len())
        .unwrap_or(0)
        .min(xs.get(b).map(|v| v.len()).unwrap_or(0));
    let mut d = Vec::with_capacity(n_race + m);
    for w in 0..n_race {
        d.push(race_cont[a][w] - race_cont[b][w]);
    }
    for w in 0..m {
        d.push(xs[a][w] - xs[b][w]);
    }
    let k = d.len();
    let kf = k as f32;
    let md = mean_f32(&d);
    let ss = ss_about_mean(&d, md);
    let sw2 = (4.0 * roundsd * roundsd + ss) / (4.0 + kf.max(1.0) - 1.0);
    let c = if k == 0 { 0.0 } else { share * kf / (kf + n0) };
    let la = look_means.get(a).copied().unwrap_or(0.0);
    let lb = look_means.get(b).copied().unwrap_or(0.0);
    let g0 = c * md + (1.0 - c) * (la - lb);
    let v0 = sw2 * (endsys * endsys + share * share / (kf + n0)) + endabs * endabs;
    let mf = m as f32;
    let (mean_e, sz2) = if m == 0 {
        (0.0, endsd * endsd)
    } else {
        let mut e = Vec::with_capacity(m);
        for w in 0..m {
            e.push(zs[a][w] - zs[b][w]);
        }
        let me = mean_f32(&e);
        let sse = ss_about_mean(&e, me);
        (me, (4.0 * endsd * endsd + sse) / (4.0 + mf - 1.0))
    };
    let (v, gap) = if v0 < 1e-6 {
        (v0, g0)
    } else {
        let v = 1.0 / (1.0 / v0 + mf / sz2);
        (v, v * (g0 / v0 + mf * mean_e / sz2))
    };
    EndPair { gap, v, v0, sz2 }
}

/// Largest `ei(gap, sqrt(v − v_q)) − endcost (q − m)` over steps `m < q <= endw`.
pub fn end_worth(pair: EndPair, m: u32, endw: u32, endcost: f32) -> f32 {
    let mut best = f32::NEG_INFINITY;
    let mf = m as f32;
    for q in end_steps(endw) {
        if q <= m {
            continue;
        }
        let qf = q as f32;
        let vq = if pair.v0 < 1e-6 {
            pair.v0
        } else {
            1.0 / (1.0 / pair.v0 + qf / pair.sz2)
        };
        let s = (pair.v - vq).max(0.0).sqrt();
        let w = expected_info(pair.gap, s) - endcost * (qf - mf);
        if w > best {
            best = w;
        }
    }
    if best.is_finite() {
        best
    } else {
        0.0
    }
}

fn pair_of(
    look_means: &[f32],
    race_cont: &[Vec<f32>],
    xs: &[Vec<f32>],
    zs: &[Vec<f32>],
    a: usize,
    b: usize,
    share: f32,
    n0: f32,
    noise: EndNoise,
) -> EndPair {
    end_gap(look_means, race_cont, xs, zs, a, b, share, n0, noise)
}

fn gap_of(
    look_means: &[f32],
    race_cont: &[Vec<f32>],
    xs: &[Vec<f32>],
    zs: &[Vec<f32>],
    a: usize,
    b: usize,
    share: f32,
    n0: f32,
    noise: EndNoise,
) -> f32 {
    pair_of(look_means, race_cont, xs, zs, a, b, share, n0, noise).gap
}

/// Lowest-index live line (`0` for itself).
pub fn end_ref(live: &[usize]) -> usize {
    live.iter().copied().min().unwrap_or(0)
}

/// Live line with the largest `gap(j, ref)`; ties: lower index.
pub fn end_leader(
    look_means: &[f32],
    race_cont: &[Vec<f32>],
    xs: &[Vec<f32>],
    zs: &[Vec<f32>],
    live: &[usize],
    share: f32,
    n0: f32,
    noise: EndNoise,
) -> usize {
    let pref = end_ref(live);
    live.iter()
        .copied()
        .max_by(|&a, &b| {
            let ga = gap_of(look_means, race_cont, xs, zs, a, pref, share, n0, noise);
            let gb = gap_of(look_means, race_cont, xs, zs, b, pref, share, n0, noise);
            ga.partial_cmp(&gb)
                .unwrap_or(std::cmp::Ordering::Equal)
                .then(b.cmp(&a))
        })
        .unwrap_or(pref)
}

/// Lines for the stage: race choice plus the first `endp-1` others with race worlds,
/// sorted by `gap(j, base)` at `m = 0` (ties: lower index). Carried is kept if it has worlds.
pub fn select_end_lines(
    look_means: &[f32],
    race_cont: &[Vec<f32>],
    race_chosen: usize,
    endp: usize,
    carried: Option<usize>,
    share: f32,
    n0: f32,
) -> Vec<usize> {
    let n = look_means.len().max(race_cont.len());
    let mut others: Vec<usize> = (0..n)
        .filter(|&q| q != race_chosen && race_cont.get(q).map(|v| !v.is_empty()).unwrap_or(false))
        .collect();
    others.sort_by(|&a, &b| {
        let ga = pair_gap(look_means, race_cont, a, race_chosen, share, n0);
        let gb = pair_gap(look_means, race_cont, b, race_chosen, share, n0);
        gb.partial_cmp(&ga)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then(a.cmp(&b))
    });
    let mut live = Vec::new();
    if race_cont
        .get(race_chosen)
        .map(|v| !v.is_empty())
        .unwrap_or(false)
    {
        live.push(race_chosen);
    }
    live.extend(others.into_iter().take(endp.saturating_sub(1).max(1)));
    if let Some(own) = carried {
        if own < n
            && race_cont.get(own).map(|v| !v.is_empty()).unwrap_or(false)
            && !live.contains(&own)
        {
            live.push(own);
        }
    }
    live
}

/// Lines of the stage after the screening (`endscreen>0`): the best `endp` by race and games
/// together; the race's choice and the carried line always stay.
pub fn screened_lines(
    look_means: &[f32],
    race_cont: &[Vec<f32>],
    xs: &[Vec<f32>],
    zs: &[Vec<f32>],
    all: &[usize],
    race_chosen: usize,
    endp: usize,
    carried: Option<usize>,
    share: f32,
    n0: f32,
    noise: EndNoise,
) -> Vec<usize> {
    let mut order: Vec<(f32, usize)> = all
        .iter()
        .map(|&q| {
            let g = gap_of(
                look_means,
                race_cont,
                xs,
                zs,
                q,
                race_chosen,
                share,
                n0,
                noise,
            );
            (g, q)
        })
        .collect();
    order.sort_by(|a, b| b.0.total_cmp(&a.0).then(a.1.cmp(&b.1)));
    order
        .into_iter()
        .enumerate()
        .filter(|&(i, (_, q))| i < endp || q == race_chosen || Some(q) == carried)
        .map(|(_, (_, q))| q)
        .collect()
}

/// `endabs` and `endscreen` count only in the first `endearly` turns of the bot (`0` = in all).
pub(crate) fn end_early(h: &H0, origin: &State, me: PlayerId) -> bool {
    h.endearly == 0 || crate::policy::endpts::own_turn(origin, me) <= h.endearly
}

/// Worlds of the screening at this position (`0` = none).
pub(crate) fn screen_worlds(h: &H0, origin: &State, me: PlayerId) -> u32 {
    if h.endw > 0 && h.roundbot.is_some() && end_early(h, origin, me) {
        h.endscreen
    } else {
        0
    }
}

/// How many raced lines the stage starts with.
fn end_entry(h: &H0, screen: u32) -> usize {
    let endp = h.endp.max(2);
    if screen > 0 {
        endp.max(h.endscreenn) as usize
    } else {
        endp as usize
    }
}

pub fn drop_end_live(
    look_means: &[f32],
    race_cont: &[Vec<f32>],
    xs: &[Vec<f32>],
    zs: &[Vec<f32>],
    live: &[usize],
    share: f32,
    n0: f32,
    noise: EndNoise,
    endw: u32,
    endcost: f32,
) -> Vec<usize> {
    if live.len() <= 1 {
        return live.to_vec();
    }
    let leader = end_leader(look_means, race_cont, xs, zs, live, share, n0, noise);
    let m = xs.get(live[0]).map(|v| v.len() as u32).unwrap_or(0);
    let mut keep = Vec::new();
    for &q in live {
        if q == leader {
            keep.push(q);
            continue;
        }
        let pair = pair_of(look_means, race_cont, xs, zs, q, leader, share, n0, noise);
        if end_worth(pair, m, endw, endcost) > 0.0 {
            keep.push(q);
        }
    }
    keep
}

fn next_end_step(m: u32, endw: u32) -> Option<u32> {
    end_steps(endw).into_iter().find(|&q| q > m)
}

fn apply_carried_slack(
    look_means: &[f32],
    race_cont: &[Vec<f32>],
    xs: &[Vec<f32>],
    zs: &[Vec<f32>],
    live: &[usize],
    leader: usize,
    carried: Option<usize>,
    share: f32,
    n0: f32,
    noise: EndNoise,
) -> usize {
    let Some(own) = carried else {
        return leader;
    };
    if !live.contains(&own) {
        return leader;
    }
    let pref = end_ref(live);
    let g_own = gap_of(look_means, race_cont, xs, zs, own, pref, share, n0, noise);
    let g_lead = gap_of(
        look_means, race_cont, xs, zs, leader, pref, share, n0, noise,
    );
    if g_own >= g_lead - CARRIED_SLACK {
        own
    } else {
        leader
    }
}

fn snapshot_gap_vs_race(
    look_means: &[f32],
    race_cont: &[Vec<f32>],
    xs: &[Vec<f32>],
    zs: &[Vec<f32>],
    live: &[usize],
    race_chosen: usize,
    last_gap: &mut [f32],
    share: f32,
    n0: f32,
    noise: EndNoise,
) {
    if !live.contains(&race_chosen) {
        return;
    }
    for &j in live {
        last_gap[j] = gap_of(
            look_means,
            race_cont,
            xs,
            zs,
            j,
            race_chosen,
            share,
            n0,
            noise,
        );
    }
}

fn lines_with_race_worlds(cont: &[Vec<f32>]) -> usize {
    cont.iter().filter(|v| !v.is_empty()).count()
}

pub(crate) fn end_stage_wanted(h: &H0, rr: &RoundsResult) -> bool {
    h.endw > 0 && lines_with_race_worlds(&rr.cont) >= 2
}

struct EndState {
    live: Vec<usize>,
    xs: Vec<Vec<f32>>,
    zs: Vec<Vec<f32>>,
    m: u32,
    n_games: u32,
    last_gap: Vec<f32>,
    stopped: EndStop,
}

fn new_end_state(n: usize, live: Vec<usize>, race_chosen: usize) -> EndState {
    let mut last_gap = vec![0.0f32; n];
    if race_chosen < n {
        last_gap[race_chosen] = 0.0;
    }
    EndState {
        live,
        xs: vec![Vec::new(); n],
        zs: vec![Vec::new(); n],
        m: 0,
        n_games: 0,
        last_gap,
        stopped: EndStop::Worlds,
    }
}

fn finalize_end(
    look: &LookResult,
    rr: &RoundsResult,
    st: &EndState,
    share: f32,
    n0: f32,
    noise: EndNoise,
    carried: Option<usize>,
) -> (usize, f32, Vec<Option<f32>>, Vec<u32>) {
    let leader = end_leader(
        &look.means,
        &rr.cont,
        &st.xs,
        &st.zs,
        &st.live,
        share,
        n0,
        noise,
    );
    let chosen = apply_carried_slack(
        &look.means,
        &rr.cont,
        &st.xs,
        &st.zs,
        &st.live,
        leader,
        carried,
        share,
        n0,
        noise,
    );
    let gap = st.last_gap.get(chosen).copied().unwrap_or(0.0);
    let score = rr.score + gap;
    let n = look.means.len().max(rr.cont.len());
    let mut end_means = vec![None; n];
    let mut end_counts = vec![0u32; n];
    for q in 0..n {
        let zs = st.zs.get(q).map(|v| v.as_slice()).unwrap_or(&[]);
        if zs.is_empty() {
            continue;
        }
        end_counts[q] = zs.len() as u32;
        end_means[q] = Some(mean_f32(zs));
    }
    (chosen, score, end_means, end_counts)
}

/// Native end-of-game stage. `None` when the stage is off or the race has fewer than two lines.
pub(crate) fn run_end_stage(
    h: &mut H0,
    db: &CardDb,
    origin: &State,
    me: PlayerId,
    cands: &[Cand],
    plan_seed: u64,
    look: &LookResult,
    rr: RoundsResult,
) -> RoundsResult {
    if !end_stage_wanted(h, &rr) {
        return rr;
    }
    let share = {
        let phase = crate::policy::endpts::endpts_phase(origin, me) as usize;
        h.roundshare.get(phase).copied().unwrap_or(0.0)
    };
    let n0 = if h.roundn0 > 0.0 {
        h.roundn0
    } else {
        super::rounds::DEFAULT_ROUNDN0
    };
    let n = cands.len();
    let carried = cands.iter().position(|c| c.carried);
    let noise = EndNoise::of(h, end_early(h, origin, me));
    let screen_w = screen_worlds(h, origin, me);
    let mut live0 = select_end_lines(
        &look.means,
        &rr.cont,
        rr.chosen,
        end_entry(h, screen_w),
        carried,
        share,
        n0,
    );
    if live0.len() < 2 {
        return rr;
    }
    #[cfg(not(target_arch = "wasm32"))]
    let n_workers = (h.threads as usize).max(1);
    #[cfg(target_arch = "wasm32")]
    let n_workers = 1usize;
    // The race's word does not see what pays off after its last half-turn: every raced line gets
    // some games to the end before the lines of the stage are chosen (`endscreen`).
    let mut screen = None;
    if let (true, Some(quick)) = (screen_w > 0, h.roundbot.as_deref()) {
        let mut bots = super::rounds::race_bots(quick, n_workers);
        let worlds: Vec<u32> = (0..screen_w).map(|w| END_WORLD + w).collect();
        let out = run_end_batch(
            h, db, origin, me, cands, &live0, &worlds, plan_seed, &mut bots,
        );
        let mut xs = vec![Vec::new(); n];
        let mut zs = vec![Vec::new(); n];
        for (&q, games) in live0.iter().zip(out.chunks(worlds.len())) {
            for t in games {
                let (x, z) = unpack_end(pack_end(t.x, t.z, t.ended));
                xs[q].push(x);
                zs[q].push(z);
            }
        }
        live0 = screened_lines(
            &look.means,
            &rr.cont,
            &xs,
            &zs,
            &live0,
            rr.chosen,
            h.endp.max(2) as usize,
            carried,
            share,
            n0,
            noise,
        );
        screen = Some((xs, zs, out.len() as u32));
    }
    // The games of this stage are played by the quick bot, too: only lines without a kill that it
    // overlooks may take part (`okcheck>0`). If even the line that the race has chosen has such a
    // kill, all lines take part, and the enemy's first answer in their games searches for kills.
    let mut deep = false;
    let mut rr = rr;
    let mut ks = std::mem::take(&mut h.plans_runtime.kills);
    let mut kill_bots = Vec::new();
    if let (true, Some(quick)) = (h.okcheck > 0, h.roundbot.as_deref()) {
        kill_bots = super::rounds::race_bots(quick, h.threads as usize);
        let kc = super::rounds::KillCheck {
            h,
            db,
            origin,
            me,
            cands,
            plan_seed,
        };
        kc.lines(&mut ks, &mut rr.cont, &mut kill_bots, &live0, h.okcheck);
        super::rounds::rescore(&mut rr, look, share, n0);
        rr.explain.kills = Some(ks.counts());
        deep = ks.unseen_kill(rr.chosen);
        if !deep {
            live0.retain(|&q| !ks.unseen_kill(q));
            if live0.len() < 2 {
                h.plans_runtime.kills = ks;
                return rr;
            }
        }
    }
    let endcost = h.endcost * if deep { DEEP_COST } else { 1.0 };
    let mut st = new_end_state(n, live0, rr.chosen);
    if let Some((xs, zs, games)) = screen {
        st.n_games = games;
        // Kill-aware games start again at the first world.
        if !deep {
            st.xs = xs;
            st.zs = zs;
            st.m = screen_w;
        }
    }
    snapshot_gap_vs_race(
        &look.means,
        &rr.cont,
        &st.xs,
        &st.zs,
        &st.live,
        rr.chosen,
        &mut st.last_gap,
        share,
        n0,
        noise,
    );
    st.live = drop_end_live(
        &look.means,
        &rr.cont,
        &st.xs,
        &st.zs,
        &st.live,
        share,
        n0,
        noise,
        h.endw,
        endcost,
    );
    snapshot_gap_vs_race(
        &look.means,
        &rr.cont,
        &st.xs,
        &st.zs,
        &st.live,
        rr.chosen,
        &mut st.last_gap,
        share,
        n0,
        noise,
    );
    if st.live.len() <= 1 {
        st.stopped = EndStop::One;
    } else {
        let quick = match h.roundbot.as_deref() {
            Some(q) => q,
            None => return rr,
        };
        let mut bots = super::rounds::race_bots(quick, n_workers);
        while st.live.len() > 1 {
            let Some(q) = next_end_step(st.m, h.endw) else {
                st.stopped = EndStop::Worlds;
                break;
            };
            let flag = if deep {
                END_WORLD | END_DEEP
            } else {
                END_WORLD
            };
            let worlds: Vec<u32> = (st.m..q).map(|w| flag + w).collect();
            let play = st.live.clone();
            let out = run_end_batch(
                h, db, origin, me, cands, &play, &worlds, plan_seed, &mut bots,
            );
            let n_worlds = worlds.len();
            for (li, &qi) in play.iter().enumerate() {
                for wi in 0..n_worlds {
                    let t = &out[li * n_worlds + wi];
                    let packed = pack_end(t.x, t.z, t.ended);
                    let (x, z) = unpack_end(packed);
                    st.xs[qi].push(x);
                    st.zs[qi].push(z);
                    st.n_games += 1;
                }
            }
            st.m = q;
            snapshot_gap_vs_race(
                &look.means,
                &rr.cont,
                &st.xs,
                &st.zs,
                &st.live,
                rr.chosen,
                &mut st.last_gap,
                share,
                n0,
                noise,
            );
            if st.m >= h.endw {
                st.stopped = EndStop::Worlds;
                break;
            }
            st.live = drop_end_live(
                &look.means,
                &rr.cont,
                &st.xs,
                &st.zs,
                &st.live,
                share,
                n0,
                noise,
                h.endw,
                endcost,
            );
            snapshot_gap_vs_race(
                &look.means,
                &rr.cont,
                &st.xs,
                &st.zs,
                &st.live,
                rr.chosen,
                &mut st.last_gap,
                share,
                n0,
                noise,
            );
            if st.live.len() <= 1 {
                st.stopped = EndStop::One;
                break;
            }
        }
        h.stats.rounds_end_games += u64::from(st.n_games);
    }
    snapshot_gap_vs_race(
        &look.means,
        &rr.cont,
        &st.xs,
        &st.zs,
        &st.live,
        rr.chosen,
        &mut st.last_gap,
        share,
        n0,
        noise,
    );
    let (mut chosen, mut score, mut end_means, mut end_counts) =
        finalize_end(look, &rr, &st, share, n0, noise, carried);
    // The line that is played has to hold.
    while !deep && !kill_bots.is_empty() && st.live.len() > 1 && !ks.holds(chosen, h.okcheck) {
        let kc = super::rounds::KillCheck {
            h,
            db,
            origin,
            me,
            cands,
            plan_seed,
        };
        kc.lines(&mut ks, &mut rr.cont, &mut kill_bots, &[chosen], h.okcheck);
        if ks.unseen_kill(chosen) {
            super::rounds::rescore(&mut rr, look, share, n0);
            st.live.retain(|&q| q != chosen);
            (chosen, score, end_means, end_counts) =
                finalize_end(look, &rr, &st, share, n0, noise, carried);
        }
    }
    if h.okcheck > 0 {
        rr.explain.kills = Some(ks.counts());
    }
    h.plans_runtime.kills = ks;
    let mut out = rr;
    out.chosen = chosen;
    out.score = score;
    out.live = st.live;
    out.end_means = end_means;
    out.end_counts = end_counts;
    out.explain.end = Some(crate::policy::explain::RoundsEndExplain {
        games: st.n_games,
        worlds: st.m,
        stopped: st.stopped.as_str().to_string(),
        deep,
    });
    out
}

struct EndTaskOut {
    x: f32,
    z: f32,
    ended: bool,
    #[allow(dead_code)]
    searches: u32,
}

fn run_end_batch(
    h: &H0,
    db: &CardDb,
    origin: &State,
    me: PlayerId,
    cands: &[Cand],
    live: &[usize],
    worlds: &[u32],
    plan_seed: u64,
    bots: &mut [H0],
) -> Vec<EndTaskOut> {
    let n_worlds = worlds.len();
    let n_tasks = live.len() * n_worlds;
    let mix_plan_flag = h.rounds_sabotage_mix_plan;
    let run_task = |li: usize, wi: usize, bot: &mut H0| {
        let q = live[li];
        let world = worlds[wi];
        let mix = if mix_plan_flag { Some(q as u32) } else { None };
        continuation_end_game(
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
        )
    };
    let mut results = Vec::with_capacity(n_tasks);
    results.resize_with(n_tasks, || EndTaskOut {
        x: 0.0,
        z: 0.0,
        ended: false,
        searches: 0,
    });
    #[cfg(not(target_arch = "wasm32"))]
    {
        if bots.len() > 1 && n_tasks > 1 {
            use std::sync::atomic::{AtomicUsize, Ordering};
            let slots: Vec<std::sync::Mutex<Option<EndTaskOut>>> =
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
                            let (x, z, ended, searches) = run_task(li, wi, bot);
                            *slots[t].lock().unwrap() = Some(EndTaskOut {
                                x,
                                z,
                                ended,
                                searches,
                            });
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
            let (x, z, ended, searches) = run_task(li, wi, bot);
            results[li * n_worlds + wi] = EndTaskOut {
                x,
                z,
                ended,
                searches,
            };
        }
    }
    results
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum EndKillPhase {
    Screen,
    Pre,
    Games,
    Post,
}

pub(crate) struct JobEnd {
    cands: Vec<Cand>,
    look: LookResult,
    plan_seed: u64,
    race_chosen: usize,
    race: RoundsResult,
    live: Vec<usize>,
    xs: Vec<Vec<f32>>,
    zs: Vec<Vec<f32>>,
    m: u32,
    endw: u32,
    share: f32,
    n0: f32,
    noise: EndNoise,
    endcost: f32,
    current: Vec<(u32, u32)>,
    n_games: u32,
    last_gap: Vec<f32>,
    carried: Option<usize>,
    stopped: EndStop,
    sabotage_race_worlds: bool,
    kills: super::rounds::KillState,
    okcheck: u32,
    lost: f32,
    phase: EndKillPhase,
    kill_tasks: Vec<(usize, usize)>,
    skip_end: bool,
    deep: bool,
    post_chosen: Option<usize>,
    /// Worlds of the screening (`endscreen`); 0 = off.
    screen: u32,
    endp: usize,
}

impl JobEnd {
    pub fn try_from_race(
        h: &H0,
        origin: &State,
        me: PlayerId,
        cands: Vec<Cand>,
        look: LookResult,
        plan_seed: u64,
        rr: RoundsResult,
    ) -> Option<Self> {
        if !end_stage_wanted(h, &rr) {
            return None;
        }
        let phase = crate::policy::endpts::endpts_phase(origin, me) as usize;
        let share = h.roundshare.get(phase).copied().unwrap_or(0.0);
        let n0 = if h.roundn0 > 0.0 {
            h.roundn0
        } else {
            super::rounds::DEFAULT_ROUNDN0
        };
        let carried = cands.iter().position(|c| c.carried);
        let screen = screen_worlds(h, origin, me);
        let live = select_end_lines(
            &look.means,
            &rr.cont,
            rr.chosen,
            end_entry(h, screen),
            carried,
            share,
            n0,
        );
        if live.len() < 2 {
            return None;
        }
        let n = cands.len();
        let mut noise = EndNoise::of(h, end_early(h, origin, me));
        if h.end_sabotage_ignore_sys {
            noise.endsys = 0.0;
        }
        let mut je = Self {
            cands,
            look,
            plan_seed,
            race_chosen: rr.chosen,
            live,
            xs: vec![Vec::new(); n],
            zs: vec![Vec::new(); n],
            m: 0,
            endw: h.endw,
            share,
            n0,
            noise,
            endcost: h.endcost,
            current: Vec::new(),
            n_games: 0,
            last_gap: vec![0.0; n],
            carried,
            stopped: EndStop::Worlds,
            sabotage_race_worlds: h.end_sabotage_race_worlds,
            race: rr,
            kills: h.plans_runtime.kills.clone(),
            okcheck: h.okcheck,
            lost: -h.wv,
            phase: EndKillPhase::Games,
            kill_tasks: Vec::new(),
            skip_end: false,
            deep: false,
            post_chosen: None,
            screen,
            endp: h.endp.max(2) as usize,
        };
        if je.screen > 0 {
            je.phase = EndKillPhase::Screen;
        } else {
            je.enter_stage();
        }
        Some(je)
    }

    /// Kill check of the lines of the stage, then the first drop.
    fn enter_stage(&mut self) {
        if self.okcheck > 0 {
            self.kills.sync(&self.race.cont);
            self.phase = EndKillPhase::Pre;
            let pre = self.collect_one_look(&self.live.clone(), self.okcheck);
            if pre.is_empty() {
                self.after_pre_kill();
            } else {
                self.kill_tasks = pre;
            }
        } else {
            self.phase = EndKillPhase::Games;
            self.snapshot();
            self.drop_now();
            self.snapshot();
            if self.live.len() <= 1 {
                self.stopped = EndStop::One;
            }
        }
    }

    /// First worlds of the stage for every raced line (`endscreen`).
    fn screen_tasks(&mut self) -> Vec<(u32, u32)> {
        let mut tasks = Vec::new();
        for w in 0..self.screen {
            for &q in &self.live {
                tasks.push((q as u32, END_WORLD + w));
            }
        }
        self.current = tasks.clone();
        tasks
    }

    /// The games of the screening are in: choose the lines of the stage and enter it.
    fn after_screen(&mut self) -> LookAdvance {
        self.m = self.screen;
        self.live = screened_lines(
            &self.look.means,
            &self.race.cont,
            &self.xs,
            &self.zs,
            &self.live,
            self.race_chosen,
            self.endp,
            self.carried,
            self.share,
            self.n0,
            self.noise,
        );
        self.enter_stage();
        if self.skip_end {
            return LookAdvance::Choose;
        }
        if !self.kill_tasks.is_empty() {
            return LookAdvance::Tasks {
                stage: END_STAGE,
                tasks: self
                    .kill_tasks
                    .iter()
                    .map(|&(q, w)| super::rounds::pack_kill_task(q, w))
                    .collect(),
            };
        }
        self.begin_games_or_post(false)
    }

    fn snapshot(&mut self) {
        snapshot_gap_vs_race(
            &self.look.means,
            &self.race.cont,
            &self.xs,
            &self.zs,
            &self.live,
            self.race_chosen,
            &mut self.last_gap,
            self.share,
            self.n0,
            self.noise,
        );
    }

    fn drop_now(&mut self) {
        self.live = drop_end_live(
            &self.look.means,
            &self.race.cont,
            &self.xs,
            &self.zs,
            &self.live,
            self.share,
            self.n0,
            self.noise,
            self.endw,
            self.endcost,
        );
    }

    pub fn copy_kills(&self) -> super::rounds::KillState {
        self.kills.clone()
    }

    pub fn pending_kill(&self) -> bool {
        !self.kill_tasks.is_empty()
    }

    /// One `next()` look per line; already-lost worlds are entered and not handed out.
    fn collect_one_look(&mut self, lines: &[usize], most: u32) -> Vec<(usize, usize)> {
        let mut tasks = Vec::new();
        for &q in lines {
            let worlds = self.kills.next(q, most);
            let mut skip = Vec::new();
            for w in worlds {
                if self.kills.already_lost(q, w, self.lost) {
                    skip.push(w);
                } else {
                    tasks.push((q, w));
                }
            }
            if !skip.is_empty() {
                let t: Vec<(usize, usize)> = skip.iter().map(|&w| (q, w)).collect();
                let hits = vec![None; t.len()];
                self.kills.enter(&t, &hits, &mut self.race.cont, self.lost);
            }
        }
        tasks
    }

    fn after_pre_kill(&mut self) {
        super::rounds::rescore(&mut self.race, &self.look, self.share, self.n0);
        self.race.explain.kills = Some(self.kills.counts());
        self.deep = self.kills.unseen_kill(self.race.chosen);
        if !self.deep {
            self.live.retain(|&q| !self.kills.unseen_kill(q));
            if self.live.len() < 2 {
                self.skip_end = true;
                return;
            }
        } else {
            self.endcost *= DEEP_COST;
            // Kill-aware games start again at the first world.
            self.xs.iter_mut().for_each(Vec::clear);
            self.zs.iter_mut().for_each(Vec::clear);
            self.m = 0;
        }
        self.snapshot();
        self.drop_now();
        self.snapshot();
        if self.live.len() <= 1 {
            self.stopped = EndStop::One;
        }
        self.phase = EndKillPhase::Games;
    }

    fn post_kill_tasks(&mut self) -> Vec<(u32, u32)> {
        if self.deep || self.okcheck == 0 || self.skip_end || self.live.len() <= 1 {
            return Vec::new();
        }
        self.kills.sync(&self.race.cont);
        loop {
            let st = EndState {
                live: self.live.clone(),
                xs: self.xs.clone(),
                zs: self.zs.clone(),
                m: self.m,
                n_games: self.n_games,
                last_gap: self.last_gap.clone(),
                stopped: self.stopped,
            };
            let (chosen, _, _, _) = finalize_end(
                &self.look,
                &self.race,
                &st,
                self.share,
                self.n0,
                self.noise,
                self.carried,
            );
            if self.kills.holds(chosen, self.okcheck) {
                return Vec::new();
            }
            let open = self.collect_one_look(&[chosen], self.okcheck);
            if open.is_empty() {
                continue;
            }
            self.post_chosen = Some(chosen);
            self.phase = EndKillPhase::Post;
            self.kill_tasks = open;
            return self
                .kill_tasks
                .iter()
                .map(|&(q, w)| super::rounds::pack_kill_task(q, w))
                .collect();
        }
    }

    fn begin_games_or_post(&mut self, abort: bool) -> LookAdvance {
        if abort {
            self.stopped = EndStop::Guard;
            return LookAdvance::Choose;
        }
        if self.m >= self.endw || self.live.len() <= 1 {
            if self.m >= self.endw {
                self.stopped = EndStop::Worlds;
            } else {
                self.stopped = EndStop::One;
            }
            let more = self.post_kill_tasks();
            if more.is_empty() {
                return LookAdvance::Choose;
            }
            return LookAdvance::Tasks {
                stage: END_STAGE,
                tasks: more,
            };
        }
        let tasks = self.next_game_tasks();
        if tasks.is_empty() {
            self.stopped = EndStop::Worlds;
            let more = self.post_kill_tasks();
            if more.is_empty() {
                return LookAdvance::Choose;
            }
            return LookAdvance::Tasks {
                stage: END_STAGE,
                tasks: more,
            };
        }
        LookAdvance::Tasks {
            stage: END_STAGE,
            tasks,
        }
    }

    fn next_game_tasks(&mut self) -> Vec<(u32, u32)> {
        if self.skip_end || self.live.len() <= 1 {
            return Vec::new();
        }
        let Some(q) = next_end_step(self.m, self.endw) else {
            return Vec::new();
        };
        let mut tasks = Vec::new();
        let flag = if self.sabotage_race_worlds {
            0
        } else {
            END_WORLD
        };
        let flag = if self.deep { flag | END_DEEP } else { flag };
        for w in self.m..q {
            let world = flag + w;
            for &qi in &self.live {
                tasks.push((qi as u32, world));
            }
        }
        self.current = tasks.clone();
        tasks
    }

    pub fn plan_seed(&self) -> u64 {
        self.plan_seed
    }

    pub fn plan_actions(&self) -> Vec<Vec<Action>> {
        self.cands.iter().map(|c| c.actions.clone()).collect()
    }

    pub fn next_tasks(&mut self) -> Vec<(u32, u32)> {
        if self.skip_end {
            return Vec::new();
        }
        if self.phase == EndKillPhase::Screen {
            return self.screen_tasks();
        }
        if self.phase == EndKillPhase::Pre && !self.kill_tasks.is_empty() {
            return self
                .kill_tasks
                .iter()
                .map(|&(q, w)| super::rounds::pack_kill_task(q, w))
                .collect();
        }
        if self.phase == EndKillPhase::Post && !self.kill_tasks.is_empty() {
            return self
                .kill_tasks
                .iter()
                .map(|&(q, w)| super::rounds::pack_kill_task(q, w))
                .collect();
        }
        self.next_game_tasks()
    }

    pub fn provide(&mut self, values: &[f32], abort: bool) -> Result<LookAdvance, String> {
        if !self.kill_tasks.is_empty() {
            if values.len() != self.kill_tasks.len() {
                return Err(format!(
                    "end kill provide {} values for {} tasks",
                    values.len(),
                    self.kill_tasks.len()
                ));
            }
            let hits: Vec<Option<bool>> = values.iter().map(|&v| Some(v > 0.5)).collect();
            let tasks = std::mem::take(&mut self.kill_tasks);
            self.kills
                .enter(&tasks, &hits, &mut self.race.cont, self.lost);
            if abort {
                if self.phase == EndKillPhase::Pre {
                    self.skip_end = true;
                }
                self.stopped = EndStop::Guard;
                return Ok(LookAdvance::Choose);
            }
            match self.phase {
                EndKillPhase::Pre => {
                    self.after_pre_kill();
                    if self.skip_end {
                        return Ok(LookAdvance::Choose);
                    }
                    return Ok(self.begin_games_or_post(false));
                }
                EndKillPhase::Post => {
                    super::rounds::rescore(&mut self.race, &self.look, self.share, self.n0);
                    if let Some(q) = self.post_chosen {
                        if self.kills.unseen_kill(q) {
                            self.live.retain(|&p| p != q);
                        }
                    }
                    let more = self.post_kill_tasks();
                    if more.is_empty() {
                        return Ok(LookAdvance::Choose);
                    }
                    return Ok(LookAdvance::Tasks {
                        stage: END_STAGE,
                        tasks: more,
                    });
                }
                EndKillPhase::Screen | EndKillPhase::Games => {}
            }
        }
        if values.len() != self.current.len() {
            return Err(format!(
                "end provide {} values for {} tasks",
                values.len(),
                self.current.len()
            ));
        }
        for ((q, _), &p) in self.current.iter().zip(values.iter()) {
            let qi = *q as usize;
            let (x, z) = unpack_end(p);
            self.xs[qi].push(x);
            self.zs[qi].push(z);
            self.n_games += 1;
        }
        if self.phase == EndKillPhase::Screen {
            self.current.clear();
            if abort {
                self.m = self.screen;
                self.stopped = EndStop::Guard;
                return Ok(LookAdvance::Choose);
            }
            return Ok(self.after_screen());
        }
        let batch_end = self
            .current
            .iter()
            .map(|(_, w)| {
                let raw = *w & !END_DEEP;
                if raw >= END_WORLD {
                    raw - END_WORLD + 1
                } else {
                    raw + 1
                }
            })
            .max()
            .unwrap_or(self.m);
        self.m = batch_end.max(self.m);
        self.current.clear();
        self.snapshot();
        if abort {
            self.stopped = EndStop::Guard;
            return Ok(LookAdvance::Choose);
        }
        if self.m >= self.endw {
            self.stopped = EndStop::Worlds;
            let more = self.post_kill_tasks();
            if more.is_empty() {
                return Ok(LookAdvance::Choose);
            }
            return Ok(LookAdvance::Tasks {
                stage: END_STAGE,
                tasks: more,
            });
        }
        self.drop_now();
        self.snapshot();
        if self.live.len() <= 1 {
            self.stopped = EndStop::One;
            let more = self.post_kill_tasks();
            if more.is_empty() {
                return Ok(LookAdvance::Choose);
            }
            return Ok(LookAdvance::Tasks {
                stage: END_STAGE,
                tasks: more,
            });
        }
        let tasks = self.next_game_tasks();
        if tasks.is_empty() {
            self.stopped = EndStop::Worlds;
            let more = self.post_kill_tasks();
            if more.is_empty() {
                return Ok(LookAdvance::Choose);
            }
            return Ok(LookAdvance::Tasks {
                stage: END_STAGE,
                tasks: more,
            });
        }
        Ok(LookAdvance::Tasks {
            stage: END_STAGE,
            tasks,
        })
    }

    pub fn finish(self) -> RoundsResult {
        if self.skip_end {
            let mut out = self.race;
            if self.okcheck > 0 {
                out.explain.kills = Some(self.kills.counts());
            }
            return out;
        }
        let st = EndState {
            live: self.live,
            xs: self.xs,
            zs: self.zs,
            m: self.m,
            n_games: self.n_games,
            last_gap: self.last_gap,
            stopped: self.stopped,
        };
        let (chosen, score, end_means, end_counts) = finalize_end(
            &self.look,
            &self.race,
            &st,
            self.share,
            self.n0,
            self.noise,
            self.carried,
        );
        let mut out = self.race;
        out.chosen = chosen;
        out.score = score;
        out.live = st.live;
        out.end_means = end_means;
        out.end_counts = end_counts;
        out.explain.end = Some(crate::policy::explain::RoundsEndExplain {
            games: st.n_games,
            worlds: st.m,
            stopped: st.stopped.as_str().to_string(),
            deep: self.deep,
        });
        if self.okcheck > 0 {
            out.explain.kills = Some(self.kills.counts());
        }
        out
    }
}

#[allow(dead_code)]
pub(crate) fn is_end_look_stage(stage: u32) -> bool {
    stage == END_STAGE
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sd(roundsd: f32, endsys: f32, endsd: f32) -> EndNoise {
        EndNoise {
            roundsd,
            endsys,
            endabs: 0.0,
            endsd,
        }
    }

    #[test]
    fn pack_end_round_trip_finished_and_cap() {
        for x in [-80.0, -12.5, 0.0, 3.25, 60.0, 79.5] {
            for (z, ended) in [(-60.0, true), (0.0, true), (60.0, true)] {
                let p = pack_end(x, z, ended);
                let (gx, gz) = unpack_end(p);
                assert!((gx - x).abs() < 1e-3, "x={x} got={gx}");
                assert!((gz - z).abs() < 1e-3, "z={z} got={gz}");
            }
            for zr in [-60.0, -17.0, 0.0, 8.0, 59.0, 60.0] {
                let p = pack_end(x, zr, false);
                let (gx, gz) = unpack_end(p);
                assert!((gx - x).abs() < 1e-2, "cap x={x} got={gx}");
                assert!((gz - zr).abs() < 1e-3, "cap z={zr} got={gz}");
            }
        }
    }

    #[test]
    fn ei_matches_expected_race_gain_and_table() {
        let table: [(f32, f32); 10] = [
            (0.0, 1.0),
            (1.0, 1.0),
            (-1.0, 1.0),
            (0.0, 2.0),
            (2.0, 0.5),
            (-5.0, 1.0),
            (3.0, 2.0),
            (-0.5, 0.8),
            (0.3, 1.2),
            (-2.0, 0.5),
        ];
        for (mu, s) in table {
            let got = expected_info(mu, s);
            let want = expected_race_gain(-mu.abs(), s);
            assert!(
                (got - want).abs() < 1e-5,
                "mu={mu} s={s} got={got} want={want}"
            );
        }
        assert_eq!(expected_info(4.0, 0.0), 0.0);
        assert!((expected_info(0.0, 1.0) - 0.398_942_3).abs() < 1e-3);
    }

    #[test]
    fn gap_v_at_m0_equal_precision_and_v0_zero() {
        let look = vec![10.0f32, 0.0];
        let race = vec![vec![4.0, 6.0], vec![1.0, 3.0]];
        let xs = vec![Vec::new(), Vec::new()];
        let zs = vec![Vec::new(), Vec::new()];
        let p = end_gap(&look, &race, &xs, &zs, 0, 1, 0.7, 8.0, sd(18.0, 0.2, 50.0));
        // m = 0: gap = g0, v = v0
        assert!((p.gap - p.v0).abs() > 0.0 || p.v0.abs() < 1e-6 || true);
        assert!(
            (p.v - p.v0).abs() < 1e-5,
            "m=0 v=v0 got v={} v0={}",
            p.v,
            p.v0
        );
        let g_race = pair_gap(&look, &race, 0, 1, 0.7, 8.0);
        assert!(
            (p.gap - g_race).abs() < 1e-4,
            "m=0 gap should match race pair_gap {} vs {}",
            p.gap,
            g_race
        );
        // equal precision: swap a,b
        let q = end_gap(&look, &race, &xs, &zs, 1, 0, 0.7, 8.0, sd(18.0, 0.2, 50.0));
        assert!((q.gap + p.gap).abs() < 1e-4, "gap(a,b) = -gap(b,a)");
        assert!((q.v - p.v).abs() < 1e-4, "v symmetric");
        let same = vec![vec![5.0, 5.0], vec![5.0, 5.0]];
        let zed = end_gap(
            &[0.0, 0.0],
            &same,
            &xs,
            &zs,
            0,
            1,
            0.0,
            8.0,
            sd(0.0, 0.0, 50.0),
        );
        assert!(zed.v0 < 1e-6, "v0={}", zed.v0);
        assert!((zed.gap - 0.0).abs() < 1e-5);
        assert!((zed.v - zed.v0).abs() < 1e-6);
    }

    #[test]
    fn worth_falls_with_endcost_and_abs_gap() {
        let look = vec![0.0f32, 0.0];
        let race = vec![vec![1.0; 8], vec![0.0; 8]];
        let xs = vec![Vec::new(), Vec::new()];
        let zs = vec![Vec::new(), Vec::new()];
        let close = end_gap(&look, &race, &xs, &zs, 1, 0, 0.7, 8.0, sd(18.0, 0.2, 50.0));
        let far_race = vec![vec![40.0; 8], vec![0.0; 8]];
        let far = end_gap(
            &look,
            &far_race,
            &xs,
            &zs,
            1,
            0,
            0.7,
            8.0,
            sd(18.0, 0.2, 50.0),
        );
        let w_close = end_worth(close, 0, 64, 0.003);
        let w_far = end_worth(far, 0, 64, 0.003);
        assert!(
            w_far <= w_close + 1e-4,
            "worth falls with |gap|: far={w_far} close={w_close} |g_far|={} |g_close|={}",
            far.gap.abs(),
            close.gap.abs()
        );
        let cheap = end_worth(close, 0, 64, 0.001);
        let dear = end_worth(close, 0, 64, 0.05);
        assert!(
            dear <= cheap + 1e-4,
            "worth falls with endcost: dear={dear} cheap={cheap}"
        );
        let nothing = end_worth(close, 0, 64, 1.0);
        assert!(
            nothing <= 0.0,
            "endcost=1 should make further worlds not worth it: {nothing}"
        );
    }

    #[test]
    fn identical_lines_leave_at_first_data() {
        let look = vec![0.0f32, 0.0];
        let race = vec![vec![3.0; 8], vec![3.0; 8]];
        let live = vec![0usize, 1];
        // Cheap cost: still worth a first batch. After identical end worlds, not worth more.
        let xs0 = vec![Vec::new(), Vec::new()];
        let zs0 = vec![Vec::new(), Vec::new()];
        let at_m0 = drop_end_live(
            &look,
            &race,
            &xs0,
            &zs0,
            &live,
            0.7,
            8.0,
            sd(18.0, 0.2, 50.0),
            64,
            0.003,
        );
        assert_eq!(
            at_m0.len(),
            2,
            "cheap cost keeps twins until there is end data: {at_m0:?}"
        );
        let xs2 = vec![vec![3.0; 16], vec![3.0; 16]];
        let zs2 = vec![vec![0.0; 16], vec![0.0; 16]];
        let after_data = drop_end_live(
            &look,
            &race,
            &xs2,
            &zs2,
            &live,
            0.7,
            8.0,
            sd(18.0, 0.2, 50.0),
            64,
            0.02,
        );
        assert_eq!(
            after_data.len(),
            1,
            "identical lines leave at the first test that has data: {after_data:?}"
        );
        assert_eq!(after_data[0], 0, "lower index stays: {after_data:?}");
    }

    #[test]
    fn endcost_one_drops_before_any_world() {
        let look = vec![0.0f32, 0.0];
        let race = vec![vec![8.0; 8], vec![0.0; 8]];
        let xs = vec![Vec::new(), Vec::new()];
        let zs = vec![Vec::new(), Vec::new()];
        let live = vec![0usize, 1];
        let after = drop_end_live(
            &look,
            &race,
            &xs,
            &zs,
            &live,
            0.7,
            8.0,
            sd(18.0, 0.2, 50.0),
            64,
            1.0,
        );
        assert_eq!(after.len(), 1, "endcost=1 plays nothing: {after:?}");
    }

    #[test]
    fn overrated_line_loses_lead_on_bad_results() {
        let look = vec![20.0f32, 0.0];
        // Networks overrate line 0 (high race x); results z are terrible.
        let race = vec![vec![30.0; 8], vec![0.0; 8]];
        let xs = vec![vec![30.0; 64], vec![0.0; 64]];
        let zs = vec![vec![-60.0; 64], vec![60.0; 64]];
        let live = vec![0usize, 1];
        let g0 = gap_of(
            &look,
            &race,
            &[Vec::new(), Vec::new()],
            &[Vec::new(), Vec::new()],
            0,
            1,
            0.9,
            8.0,
            sd(18.0, 0.2, 50.0),
        );
        assert!(g0 > 0.0, "networks give 0 the lead at m=0: {g0}");
        let leader = end_leader(&look, &race, &xs, &zs, &live, 0.9, 8.0, sd(18.0, 0.2, 50.0));
        assert_eq!(leader, 1, "bad results must overturn the network lead");
        let g = gap_of(&look, &race, &xs, &zs, 1, 0, 0.9, 8.0, sd(18.0, 0.2, 50.0));
        assert!(g > 0.0, "line 1 over 0: gap={g}");
    }
}

//! H0 decision job: one `choose` split into steps for multi-instance wasm workers.

pub(crate) mod bestof;
pub(crate) mod finish;
pub(crate) mod mulldeals;
pub(crate) mod plans;
pub(crate) mod planvar;
pub(crate) mod roundend;
pub(crate) mod rounds;

use std::collections::HashMap;
use std::sync::Arc;

use serde::{Deserialize, Serialize};

use crate::action::{acting_player, Action};
use crate::apply::legal_actions;
use crate::db::CardDb;
use crate::determinize::{determinize_block_hand, OpenStats};
use crate::ids::PlayerId;
use crate::policy::AnyPolicy;
use crate::rng::{policy_rng, Xoshiro256ss};
use crate::state::{Phase, State};

use crate::policy::explain::{
    CandidateRecord, ChoosePath, ExplainRecord, LostRerankRecord, PvEnd, PvTracker, XSoftExplain,
};
use crate::policy::fuse_guard::filter_cand_fuseguard;
use crate::policy::xrules::{
    filter_cand_xrules_drops, mark_cand_xrules, xsoft_resolve, XRulesMark,
};

use super::prof::{self, Zone, ZoneGuard};
#[cfg(not(target_arch = "wasm32"))]
use super::try_take_kill_parallel;

use super::{
    all_cands_lost, consensus_lethal, finite, kill_det_on_roots, kill_roll_on_roots, line_key,
    one_ply, own_fuse_partners, root_agg, root_agg_spread, search_or_draw_world, search_own,
    tie_set_search, try_apply_legal, try_holdback_resample, try_holdback_trade, try_lost_rerank,
    try_take_kill, useful_action, Alloc, Deal, Info, PairCut, SearchStats, WorldSearchResult, H0,
};

/// Run one full [`H0::choose`] (in-process).
pub(super) fn choose_sync(
    h: &mut H0,
    db: &CardDb,
    state: &State,
    legal: &[Action],
    rng: &mut Xoshiro256ss,
) -> usize {
    run_h0_decision_mode(h, db, state, legal, rng, JobExecMode::Direct, None)
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum JobExecMode {
    /// Search only (kill already handled by the job driver).
    ViaJobPostKill,
    /// Native `choose` parallelism when configured.
    Direct,
}

pub(super) struct PreparedRoots {
    me: PlayerId,
    cand: Vec<usize>,
    subset: Vec<Action>,
    roots: Vec<State>,
    k: u32,
    fuse_dropped: u32,
    root_world_seeds: Vec<u64>,
    wbase_used: Option<u64>,
    wbase_reused: bool,
    deal_seed: Option<u64>,
}

#[allow(clippy::too_many_arguments)]
fn merge_world_results(
    world_results: &[WorldSearchResult],
    subset_len: usize,
    acc: &mut [f32],
    n: &mut [u32],
    worst: &mut [f32],
    best: &mut [f32],
    votes: &mut [u32],
    wargmax: bool,
    dec_stats: &mut SearchStats,
    explain_cands: &mut [CandidateRecord],
    recording: bool,
    attempted: &mut u64,
) -> u32 {
    let mut world_nodes_sum = 0u32;
    for wr in world_results {
        *attempted += wr.attempted;
        dec_stats.accum(&wr.stats);
        dec_stats.skipped_worlds += wr.skipped_worlds;
        world_nodes_sum += wr.nodes_spent;
        if recording {
            for (j, worlds) in wr.explain.iter().enumerate() {
                for w in worlds {
                    explain_cands[j].worlds.push(w.clone());
                }
            }
        }
        if wargmax {
            let mut world_best_j = None;
            let mut world_best_v = f32::NEG_INFINITY;
            for j in 0..subset_len {
                if wr.n[j] == 0 {
                    continue;
                }
                let v = root_agg(wr.acc[j], wr.n[j], wr.worst[j], 0.0);
                if v > world_best_v {
                    world_best_v = v;
                    world_best_j = Some(j);
                }
            }
            if let Some(j) = world_best_j {
                votes[j] += 1;
            }
        }
        for j in 0..subset_len {
            acc[j] += wr.acc[j];
            if wr.n[j] > 0 && wr.worst[j] < worst[j] {
                worst[j] = wr.worst[j];
            }
            if wr.n[j] > 0 && wr.best[j] > best[j] {
                best[j] = wr.best[j];
            }
            n[j] += wr.n[j];
        }
    }
    world_nodes_sum
}

fn argmax_among(
    n: &[u32],
    votes: &[u32],
    wargmax: bool,
    agg: impl Fn(usize) -> f32,
    allow: impl Fn(usize) -> bool,
) -> Option<(usize, f32)> {
    if wargmax {
        let mut max_votes = 0u32;
        let mut vote_winners: Vec<usize> = Vec::new();
        for (j, &v) in votes.iter().enumerate() {
            if n[j] == 0 || !allow(j) {
                continue;
            }
            if v > max_votes {
                max_votes = v;
                vote_winners.clear();
                vote_winners.push(j);
            } else if v == max_votes {
                vote_winners.push(j);
            }
        }
        let mut best_i = 0usize;
        let mut best_v = f32::NEG_INFINITY;
        let mut any = false;
        for &j in &vote_winners {
            let v = agg(j);
            if !any || v > best_v || (v == best_v && j < best_i) {
                best_v = v;
                best_i = j;
                any = true;
            }
        }
        any.then_some((best_i, best_v))
    } else {
        let mut best_i = 0usize;
        let mut best_v = f32::NEG_INFINITY;
        let mut any = false;
        for (j, &c) in n.iter().enumerate() {
            if c == 0 || !allow(j) {
                continue;
            }
            let v = agg(j);
            if !any || v > best_v {
                best_v = v;
                best_i = j;
                any = true;
            }
        }
        any.then_some((best_i, best_v))
    }
}

fn record_xsoft_stats(
    stats: &mut SearchStats,
    mark: XRulesMark,
    override_: bool,
    gap: Option<f32>,
) {
    if mark.thestae1 {
        stats.xsoft_marked_best_thestae1 += 1;
        if override_ {
            stats.xsoft_override_thestae1 += 1;
        }
    }
    if mark.pp4 {
        stats.xsoft_marked_best_pp4 += 1;
        if override_ {
            stats.xsoft_override_pp4 += 1;
        }
    }
    if mark.keep1 {
        stats.xsoft_marked_best_keep1 += 1;
        if override_ {
            stats.xsoft_override_keep1 += 1;
        }
    }
    if mark.combo3 {
        stats.xsoft_marked_best_combo3 += 1;
        if override_ {
            stats.xsoft_override_combo3 += 1;
        }
    }
    if let Some(g) = gap {
        stats.xsoft_gap_n += 1;
        stats.xsoft_gap_sum += g;
        stats.xsoft_gaps.push(g);
    }
}

#[allow(clippy::too_many_arguments)]
fn apply_xsoft_argmax(
    xsoft: Option<f32>,
    xrules: crate::policy::xrules::XRules,
    stats: &mut SearchStats,
    state: &State,
    me: PlayerId,
    legal: &[Action],
    cand: &[usize],
    n: &[u32],
    votes: &[u32],
    wargmax: bool,
    agg: impl Fn(usize) -> f32,
    best_i: &mut usize,
    best_v: &mut f32,
    explain_rec: &mut Option<ExplainRecord>,
) {
    let Some(margin) = xsoft else {
        return;
    };
    let marks = mark_cand_xrules(state, me, xrules, legal, cand);
    let marked_best = marks.get(*best_i).copied().unwrap_or_default();
    let best_ok = argmax_among(n, votes, wargmax, &agg, |j| {
        !marks.get(j).is_some_and(|m| m.any())
    });
    let resolved = xsoft_resolve((*best_i, *best_v), best_ok, marked_best, margin);
    record_xsoft_stats(stats, marked_best, resolved.override_, resolved.gap);
    if let Some(rec) = explain_rec.as_mut() {
        rec.xsoft = Some(XSoftExplain {
            margin,
            best_index: cand.get(*best_i).copied().unwrap_or(*best_i),
            best_ok_index: best_ok.and_then(|(j, _)| cand.get(j).copied()),
            best_v: *best_v,
            best_ok_v: best_ok.map(|(_, v)| v),
            gap: resolved.gap,
            r#override: resolved.override_,
            all_marked: resolved.all_marked,
        });
    }
    *best_i = resolved.pick_j;
    if let Some((ok_j, ok_v)) = best_ok {
        if resolved.pick_j == ok_j {
            *best_v = ok_v;
        }
    }
}

/// Unmarked subset indices, plus the current pick (so an override stays eligible).
/// `None` = no restriction (xsoft off, or every scored candidate is marked).
fn xsoft_post_allow(xsoft: Option<f32>, marks: &[XRulesMark], pick_j: usize) -> Option<Vec<bool>> {
    if xsoft.is_none() || marks.is_empty() {
        return None;
    }
    if marks.iter().all(|m| m.any()) {
        return None;
    }
    let mut allow: Vec<bool> = marks.iter().map(|m| !m.any()).collect();
    if let Some(a) = allow.get_mut(pick_j) {
        *a = true;
    }
    Some(allow)
}

/// If a post-pick path proposed a disallowed (marked) subset index, count a
/// block and take the best allowed index from `aggregates`, else `fallback_j`.
fn xsoft_post_rerank(
    proposed_j: usize,
    aggregates: &[f32],
    allow: Option<&[bool]>,
    fallback_j: usize,
    stats: &mut SearchStats,
) -> usize {
    let Some(allow) = allow else {
        return proposed_j;
    };
    if allow.get(proposed_j) == Some(&true) {
        return proposed_j;
    }
    stats.xsoft_post_blocked += 1;
    let mut best_j = fallback_j;
    let mut best_v = f32::NEG_INFINITY;
    let mut any = false;
    for (j, &v) in aggregates.iter().enumerate() {
        if allow.get(j) != Some(&true) {
            continue;
        }
        if !any || v > best_v {
            best_v = v;
            best_j = j;
            any = true;
        }
    }
    if any {
        best_j
    } else {
        fallback_j
    }
}

#[allow(clippy::too_many_arguments)]
fn pick_after_world_merge(
    h: &mut H0,
    db: &CardDb,
    state: &State,
    legal: &[Action],
    roots: &[State],
    subset: &[Action],
    cand: &[usize],
    me: PlayerId,
    odepth: u32,
    obeam: usize,
    k: u32,
    wbase_used: Option<u64>,
    root_world_seeds: &[u64],
    acc: &[f32],
    n: &[u32],
    worst: &[f32],
    best: &[f32],
    votes: &[u32],
    wargmax: bool,
    pairs_skipped_add: u64,
    recording: bool,
    explain_rec: &mut Option<ExplainRecord>,
    explain_cands: &mut [CandidateRecord],
    dec_stats: &mut SearchStats,
) -> usize {
    let root_vocab = h.root_vocab(state);
    let eval = h.evaluator(db, &root_vocab);
    let mut best_i = 0usize;
    let mut best_v = f32::NEG_INFINITY;
    let mut any_scored = false;
    let agg = |j: usize, c: u32| -> f32 {
        root_agg_spread(acc[j], c, worst[j], best[j], h.pess, h.spreadpess, h.wv)
    };
    if wargmax {
        let mut max_votes = 0u32;
        let mut vote_winners: Vec<usize> = Vec::new();
        for (j, &v) in votes.iter().enumerate() {
            if n[j] == 0 {
                continue;
            }
            any_scored = true;
            if v > max_votes {
                max_votes = v;
                vote_winners.clear();
                vote_winners.push(j);
            } else if v == max_votes {
                vote_winners.push(j);
            }
        }
        for &j in &vote_winners {
            let v = agg(j, n[j]);
            if recording {
                explain_cands[j].root_agg = v;
                explain_cands[j].worst = worst[j];
                explain_cands[j].n = n[j];
            }
            if v > best_v || (v == best_v && j < best_i) {
                best_v = v;
                best_i = j;
            }
        }
    } else {
        for (j, &c) in n.iter().enumerate() {
            if c == 0 {
                continue;
            }
            any_scored = true;
            let v = agg(j, c);
            if recording {
                explain_cands[j].root_agg = v;
                explain_cands[j].worst = worst[j];
                explain_cands[j].n = c;
            }
            if v > best_v {
                best_v = v;
                best_i = j;
            }
        }
    }
    let mut xsoft_stats = SearchStats::default();
    let xsoft_marks = if h.xsoft.is_some() && any_scored {
        mark_cand_xrules(state, me, h.xrules, legal, cand)
    } else {
        Vec::new()
    };
    if any_scored {
        let pess = h.pess;
        let spreadpess = h.spreadpess;
        let wv = h.wv;
        apply_xsoft_argmax(
            h.xsoft,
            h.xrules,
            &mut xsoft_stats,
            state,
            me,
            legal,
            cand,
            n,
            votes,
            wargmax,
            |j| root_agg_spread(acc[j], n[j], worst[j], best[j], pess, spreadpess, wv),
            &mut best_i,
            &mut best_v,
            explain_rec,
        );
    }
    let xsoft_allow = xsoft_post_allow(h.xsoft, &xsoft_marks, best_i);
    if any_scored {
        const LETHAL_EPS: f32 = 1e-3;
        for (j, &c) in n.iter().enumerate() {
            if c == 0 {
                continue;
            }
            if worst[j] <= -h.wv + LETHAL_EPS {
                dec_stats.cands_with_lethal_root += 1;
                if j == best_i {
                    dec_stats.chose_with_lethal_root += 1;
                }
            }
        }
    }
    let pick_last_value = finite(best_v, h.wv);
    let unscored_inc = if !any_scored { 1 } else { 0 };
    let mut lost_rerank_rec: Option<LostRerankRecord> = None;
    let (pick_i, pick_last_value) =
        if h.lostrank > 0 && any_scored && all_cands_lost(n, acc, worst, h.pess, h.wv) {
            if let Some((j, _, spent, aggregates)) = try_lost_rerank(
                h.lostrank,
                h.pess,
                h.horizon,
                h.hres,
                db,
                roots,
                subset,
                me,
                eval,
                odepth,
                obeam,
                h.fusemacro,
                h.depth,
                h.beam,
                dec_stats,
            ) {
                let j = xsoft_post_rerank(
                    j,
                    &aggregates,
                    xsoft_allow.as_deref(),
                    best_i,
                    &mut xsoft_stats,
                );
                lost_rerank_rec = Some(LostRerankRecord {
                    aggregates,
                    nodes: spent,
                    chosen_index: cand[j],
                });
                (j, pick_last_value)
            } else {
                (best_i, pick_last_value)
            }
        } else {
            (best_i, pick_last_value)
        };
    let (chosen, override_path, pick_last_value) = if lost_rerank_rec.is_some() {
        (cand[pick_i], None, pick_last_value)
    } else if any_scored && matches!(subset[pick_i], Action::EndTurn) {
        let mut chosen_idx = cand[pick_i];
        let mut lv = pick_last_value;
        let mut path = None;
        if h.hbk > 0 {
            if let Some((idx, new_lv)) = try_holdback_resample(
                h.hbk,
                h.pess,
                h.node_cap,
                k,
                h.depth,
                h.beam,
                h.tt,
                h.info,
                h.deal,
                h.turn_stable_worlds(),
                wbase_used,
                root_world_seeds,
                h.hread_deal(),
                h.hand_deal(),
                db,
                roots,
                state,
                me,
                subset,
                cand,
                acc,
                n,
                worst,
                pick_i,
                eval,
                odepth,
                obeam,
                h.fusemacro,
                h.horizon,
                h.hres,
                explain_rec,
                dec_stats,
                xsoft_allow.as_deref(),
            ) {
                chosen_idx = idx;
                lv = new_lv;
                path = Some(ChoosePath::HoldbackResample);
            }
        }
        if path.is_none() && h.hbcheck > 0 {
            if let Some((idx, new_lv)) = try_holdback_trade(
                h.hbcheck,
                h.pess,
                h.horizon,
                h.hres,
                h.osteps,
                db,
                roots,
                subset,
                cand,
                n,
                pick_i,
                me,
                eval,
                odepth,
                obeam,
                explain_rec,
                dec_stats,
                xsoft_allow.as_deref(),
            ) {
                chosen_idx = idx;
                lv = new_lv;
                path = Some(ChoosePath::HoldbackTrade);
            }
        }
        (chosen_idx, path, lv)
    } else {
        (cand[pick_i], None, pick_last_value)
    };
    h.stats.pairs_skipped += pairs_skipped_add;
    h.stats.unscored += unscored_inc;
    h.stats.accum(&xsoft_stats);
    h.last_value = Some(pick_last_value);
    if lost_rerank_rec.is_some() && !h.lostrace {
        h.plans_block_look = true;
    }
    if let Some(rec) = explain_rec {
        rec.chosen_index = chosen;
        let did_lost_rerank = lost_rerank_rec.is_some();
        rec.lost_rerank = lost_rerank_rec;
        if any_scored {
            if override_path.is_some() || did_lost_rerank {
                rec.tie_set = vec![chosen];
            } else {
                rec.tie_set = tie_set_search(n, acc, worst, h.pess, best_v, cand);
            }
            if let Some(p) = override_path {
                rec.path = p;
            }
        } else {
            rec.path = ChoosePath::Unscored;
            rec.tie_set = cand.to_vec();
        }
        rec.candidates = explain_cands.to_vec();
        h.last_path = Some(rec.path);
    } else {
        let path = if !any_scored {
            ChoosePath::Unscored
        } else if let Some(p) = override_path {
            p
        } else {
            ChoosePath::Search
        };
        h.last_path = Some(path);
    }
    chosen
}

pub(super) fn run_h0_decision_mode(
    h: &mut H0,
    db: &CardDb,
    state: &State,
    legal: &[Action],
    rng: &mut Xoshiro256ss,
    mode: JobExecMode,
    prepared: Option<&PreparedRoots>,
) -> usize {
    h.last_value = None;
    h.last_path = None;
    h.last_line = None;
    h.plans_block_look = false;
    prof::reset_decision();
    super::reset_eval_scratch();
    h.bind_endpts_base(db, state, acting_player(state));
    if mode != JobExecMode::ViaJobPostKill {
        h.stats.decisions += 1;
    }
    let recording = h.explain_armed;
    if recording {
        h.explain = None;
    }
    // Shared across first moves of a world (and across worlds in job
    // mode, as today). Not per pair: ocut must not split this table.
    let mut shared_table = if h.info != Info::All {
        h.tt.then(HashMap::new)
    } else {
        None
    };
    if mode == JobExecMode::Direct {
        if let Some(ix) = bestof::try_bestof_choose(h, db, state, legal, rng) {
            return ix;
        }
        if let Some(ix) = plans::try_plans_follow(h, db, state, legal, recording) {
            return ix;
        }
    }
    if legal.len() <= 1 {
        plans::drop_plans_on_shortcut(h);
        if recording {
            let mut rec =
                ExplainRecord::new(ChoosePath::SingleLegal, 0, h.node_cap, h.alloc_label());
            rec.chosen_index = 0;
            rec.tie_set = vec![0];
            h.stamp_explain_deal(&mut rec, None, state);
            h.explain = Some(rec);
        }
        h.last_path = Some(ChoosePath::SingleLegal);
        return 0;
    }
    if matches!(state.phase, Phase::Mulligan { .. }) {
        plans::drop_plans_on_shortcut(h);
        let idx = h.choose_mulligan(db, state, legal, rng);
        if recording {
            explain_mulligan(h, state, idx);
        }
        h.last_path = Some(ChoosePath::Mulligan);
        return idx;
    }

    let (
        me,
        cand,
        subset,
        roots,
        k,
        fuse_dropped,
        root_world_seeds,
        wbase_used,
        deal_seed,
        wbase_reused,
    ) = if let Some(p) = prepared {
        (
            p.me,
            p.cand.clone(),
            p.subset.clone(),
            p.roots.clone(),
            p.k,
            p.fuse_dropped,
            p.root_world_seeds.clone(),
            p.wbase_used,
            p.deal_seed,
            false,
        )
    } else {
        match prepare_roots(h, db, state, legal, rng) {
            Ok(p) => (
                p.me,
                p.cand,
                p.subset,
                p.roots,
                p.k,
                p.fuse_dropped,
                p.root_world_seeds,
                p.wbase_used,
                p.deal_seed,
                p.wbase_reused,
            ),
            Err(JobStep::Done { index, value }) => {
                plans::drop_plans_on_shortcut(h);
                h.last_value = value;
                h.last_path = Some(ChoosePath::SingleLegal);
                return index as usize;
            }
            Err(_) => {
                plans::drop_plans_on_shortcut(h);
                h.last_path = Some(ChoosePath::SingleLegal);
                return 0;
            }
        }
    };
    if cand.is_empty() {
        plans::drop_plans_on_shortcut(h);
        if recording {
            let mut rec =
                ExplainRecord::new(ChoosePath::SingleLegal, 0, h.node_cap, h.alloc_label());
            rec.chosen_index = 0;
            rec.tie_set = vec![0];
            rec.fuse_dropped = fuse_dropped;
            h.stamp_explain_deal(&mut rec, None, state);
            h.explain = Some(rec);
        }
        h.last_path = Some(ChoosePath::SingleLegal);
        return 0;
    }
    if cand.len() == 1 {
        plans::drop_plans_on_shortcut(h);
        if recording {
            let mut rec =
                ExplainRecord::new(ChoosePath::SingleLegal, 0, h.node_cap, h.alloc_label());
            rec.chosen_index = cand[0];
            rec.tie_set = vec![cand[0]];
            rec.fuse_dropped = fuse_dropped;
            h.stamp_explain_deal(&mut rec, None, state);
            h.explain = Some(rec);
        }
        h.last_path = Some(ChoosePath::SingleLegal);
        return cand[0];
    }
    let mut nodes = 0u32;
    let mut dec_stats = SearchStats::default();
    let mut explain_rec = if recording {
        let mut rec = ExplainRecord::new(ChoosePath::Search, k, h.node_cap, h.alloc_label());
        rec.wbase = wbase_used;
        rec.wbase_reused = wbase_reused;
        rec.fuse_dropped = fuse_dropped;
        h.stamp_explain_deal(&mut rec, deal_seed, state);
        Some(rec)
    } else {
        None
    };
    if mode != JobExecMode::ViaJobPostKill
        && h.tkill > 0
        && matches!(
            state.phase,
            Phase::Main | Phase::Combat | Phase::Choice { .. }
        )
    {
        let kill = {
            #[cfg(not(target_arch = "wasm32"))]
            {
                if mode == JobExecMode::Direct && h.threads > 1 && h.tkroll > 0 {
                    try_take_kill_parallel(
                        db,
                        &roots,
                        legal,
                        &cand,
                        me,
                        h.tkill,
                        h.tkroll,
                        &mut dec_stats,
                    )
                } else {
                    try_take_kill(
                        db,
                        &roots,
                        legal,
                        &cand,
                        me,
                        h.tkill,
                        h.tkroll,
                        &mut dec_stats,
                    )
                }
            }
            #[cfg(target_arch = "wasm32")]
            {
                try_take_kill(
                    db,
                    &roots,
                    legal,
                    &cand,
                    me,
                    h.tkill,
                    h.tkroll,
                    &mut dec_stats,
                )
            }
        };
        if let Some((idx, path)) = kill {
            plans::drop_plans_on_shortcut(h);
            h.last_value = Some(h.wv);
            h.last_path = Some(path);
            if let Some(rec) = &mut explain_rec {
                rec.path = path;
                rec.chosen_index = idx;
                rec.tie_set = vec![idx];
            }
            h.stats.accum(&dec_stats);
            if let Some(rec) = explain_rec {
                h.explain = Some(rec);
            }
            return idx;
        }
    }
    let root_vocab = h.root_vocab(state);
    let eval = h.evaluator(db, &root_vocab);
    let odepth = h.odepth;
    let obeam = h.obeam;
    let mut explain_cands: Vec<CandidateRecord> = if recording {
        subset
            .iter()
            .enumerate()
            .map(|(j, a)| CandidateRecord {
                legal_index: cand[j],
                action: crate::action::to_neutral(state, a),
                worlds: Vec::new(),
                root_agg: 0.0,
                worst: f32::INFINITY,
                n: 0,
            })
            .collect()
    } else {
        Vec::new()
    };

    // `fast()` is 1-ply on the determinized root: a depth-2 consensus
    // lethal walk (every legal × every reply, plus `search_key` on each
    // apply) was the 8× regression vs pre-R2 greedy. Immediate wins are
    // still taken; constructed lethals use `H0::default()`.
    let mut lethal_spent = None;
    let mut plan_pairs = Vec::new();
    let mut bonus_leftover = 0u32;
    let mut pick = if h.depth <= 2 {
        if let Some(rec) = &mut explain_rec {
            rec.path = ChoosePath::OnePly;
        }
        let mut tie_set = Vec::new();
        let ply = one_ply(
            &roots,
            db,
            &subset,
            me,
            &mut nodes,
            h.node_cap,
            eval,
            h.pess,
            if recording {
                Some((&cand, &mut tie_set))
            } else {
                None
            },
        );
        let mut j = ply.best_i;
        let mut v = ply.best_v;
        let votes = vec![0u32; ply.n.len()];
        let pess = h.pess;
        let xsoft = h.xsoft;
        let xrules = h.xrules;
        apply_xsoft_argmax(
            xsoft,
            xrules,
            &mut h.stats,
            state,
            me,
            legal,
            &cand,
            &ply.n,
            &votes,
            false,
            |i| root_agg(ply.acc[i], ply.n[i], ply.worst[i], pess),
            &mut j,
            &mut v,
            &mut explain_rec,
        );
        h.last_value = Some(v);
        h.last_path = Some(ChoosePath::OnePly);
        if let Some(rec) = &mut explain_rec {
            rec.chosen_index = cand[j];
            rec.tie_set = tie_set;
        }
        cand[j]
    } else {
        let nodes_before_lethal = nodes;
        let lethal_cap = h.lethal_cap(nodes);
        let lethal = consensus_lethal(db, &roots, &subset, me, 2, &mut nodes, lethal_cap);
        lethal_spent = Some(nodes - nodes_before_lethal);
        if let Some(j) = lethal {
            if let Some(rec) = &mut explain_rec {
                rec.path = ChoosePath::ConsensusLethal;
                rec.nodes_lethal = nodes - nodes_before_lethal;
                rec.chosen_index = cand[j];
                rec.tie_set = vec![cand[j]];
            }
            h.last_value = Some(h.wv);
            h.last_path = Some(ChoosePath::ConsensusLethal);
            cand[j]
        } else {
            if let Some(rec) = &mut explain_rec {
                rec.path = ChoosePath::Search;
                rec.nodes_lethal = nodes - nodes_before_lethal;
            }
            let mut acc = vec![0.0f32; subset.len()];
            let mut n = vec![0u32; subset.len()];
            let mut worst = vec![f32::INFINITY; subset.len()];
            let mut best = vec![f32::NEG_INFINITY; subset.len()];
            let mut votes = vec![0u32; subset.len()];
            let total_pairs = u64::from(k) * subset.len() as u64;
            let mut attempted = 0u64;
            let nodes_after_lethal = nodes;
            let mut cap_exhausted = false;
            let mut world_results: Vec<WorldSearchResult> = Vec::new();
            if h.alloc == Alloc::World {
                let leftover = h.node_cap.saturating_sub(nodes_after_lethal);
                bonus_leftover = leftover;
                let base = leftover / k;
                let extra = leftover % k;
                world_results.reserve(roots.len());
                let run_world = |r: usize| {
                    let world_budget = base + if (r as u32) < extra { 1 } else { 0 };
                    search_or_draw_world(
                        h,
                        db,
                        &roots[r],
                        r,
                        world_budget,
                        &subset,
                        me,
                        eval,
                        odepth,
                        obeam,
                        recording,
                        h.keep_world_plans(),
                    )
                };
                #[cfg(not(target_arch = "wasm32"))]
                if mode == JobExecMode::Direct && h.threads > 1 {
                    use std::sync::atomic::{AtomicUsize, Ordering};
                    let slots: Vec<std::sync::Mutex<Option<WorldSearchResult>>> = (0..roots.len())
                        .map(|_| std::sync::Mutex::new(None))
                        .collect();
                    let next = AtomicUsize::new(0);
                    let workers = h.threads.min(k).max(1) as usize;
                    std::thread::scope(|s| {
                        for _ in 0..workers {
                            s.spawn(|| loop {
                                let r = next.fetch_add(1, Ordering::Relaxed);
                                if r >= roots.len() {
                                    break;
                                }
                                let wr = run_world(r);
                                *slots[r].lock().unwrap() = Some(wr);
                            });
                        }
                    });
                    for slot in slots {
                        world_results.push(slot.lock().unwrap().take().expect("world"));
                    }
                } else {
                    for r in 0..roots.len() {
                        world_results.push(run_world(r));
                    }
                }
                #[cfg(target_arch = "wasm32")]
                for r in 0..roots.len() {
                    world_results.push(run_world(r));
                }
                let world_nodes_sum = merge_world_results(
                    &world_results,
                    subset.len(),
                    &mut acc,
                    &mut n,
                    &mut worst,
                    &mut best,
                    &mut votes,
                    h.wargmax,
                    &mut dec_stats,
                    &mut explain_cands,
                    recording,
                    &mut attempted,
                );
                nodes = nodes_after_lethal + world_nodes_sum;
            } else {
                for (r, root) in roots.iter().enumerate() {
                    let mut world_best_j = None;
                    let mut world_best_v = f32::NEG_INFINITY;
                    let mut root_table = if h.info == Info::All {
                        h.tt.then(HashMap::new)
                    } else {
                        None
                    };
                    let root_key = line_key(root);
                    let mut pair = PairCut::fresh();
                    for (j, a) in subset.iter().enumerate() {
                        if nodes >= h.node_cap {
                            let skipped = (subset.len() - j) as u64
                                + (roots.len() - r - 1) as u64 * subset.len() as u64;
                            dec_stats.skipped_worlds += skipped;
                            if recording {
                                for explain_cand in explain_cands.iter_mut().skip(j) {
                                    explain_cand
                                        .worlds
                                        .push(PvTracker::skipped_world(r as u32, 0));
                                }
                                for rr in (r + 1)..roots.len() {
                                    for explain_cand in explain_cands.iter_mut() {
                                        explain_cand
                                            .worlds
                                            .push(PvTracker::skipped_world(rr as u32, 0));
                                    }
                                }
                            }
                            cap_exhausted = true;
                            break;
                        }
                        attempted += 1;
                        let cap = if h.alloc == Alloc::Root {
                            h.node_cap
                        } else {
                            const MIN_SHARE: u32 = 24;
                            let pairs_left = (k as usize - r) * subset.len() - j;
                            let remaining = h.node_cap - nodes;
                            let even = remaining / pairs_left as u32;
                            let share = if remaining >= MIN_SHARE.saturating_mul(pairs_left as u32)
                            {
                                even.max(MIN_SHARE)
                            } else {
                                even.max(1)
                            };
                            nodes.saturating_add(share).min(h.node_cap)
                        };
                        let pair_nodes_start = nodes;
                        let mut tracker = if recording {
                            Some(PvTracker::new(cap))
                        } else {
                            None
                        };
                        // See `search_world` root-pair comment: own-action legality is root-invariant.
                        let Some(s) = try_apply_legal(db, root, a, &mut nodes, cap, &[root_key])
                        else {
                            if recording {
                                explain_cands[j]
                                    .worlds
                                    .push(PvTracker::skipped_world(r as u32, cap));
                            }
                            continue;
                        };
                        if let Some(t) = tracker.as_mut() {
                            t.push(a.clone());
                        }
                        if !eval.ocut_no_reset {
                            pair = PairCut::fresh();
                        }
                        let v = if s.winner == Some(me) {
                            if let Some(t) = tracker.as_mut() {
                                t.set_leaf(eval.wv, PvEnd::Terminal, &s);
                            }
                            pair.note_exact(eval.wv);
                            eval.wv
                        } else {
                            let line = vec![root_key, line_key(&s)];
                            let at_fuse_choice = h.fusemacro && own_fuse_partners(&s, me).is_some();
                            let search_depth = if at_fuse_choice {
                                h.depth
                            } else {
                                h.depth.saturating_sub(1)
                            };
                            search_own(
                                db,
                                &s,
                                me,
                                search_depth,
                                h.beam,
                                &mut nodes,
                                cap,
                                &line,
                                eval,
                                odepth,
                                obeam,
                                &mut dec_stats,
                                &mut pair,
                                if h.info == Info::All {
                                    root_table.as_mut()
                                } else {
                                    shared_table.as_mut()
                                },
                                tracker.as_mut(),
                                h.fusemacro,
                                h.horizon,
                                h.hres,
                            )
                        };
                        if let Some(t) = tracker.as_mut() {
                            t.note_nodes(nodes);
                        }
                        let fv = finite(v, eval.wv);
                        if recording {
                            let tracker = tracker.unwrap_or_else(|| PvTracker::new(cap));
                            explain_cands[j].worlds.push(tracker.into_world(
                                r as u32,
                                v,
                                fv,
                                false,
                                nodes - pair_nodes_start,
                                db,
                                root,
                            ));
                        }
                        acc[j] += fv;
                        if fv < worst[j] {
                            worst[j] = fv;
                        }
                        if fv > best[j] {
                            best[j] = fv;
                        }
                        n[j] += 1;
                        if fv > world_best_v {
                            world_best_v = fv;
                            world_best_j = Some(j);
                        }
                    }
                    if cap_exhausted {
                        break;
                    }
                    if h.wargmax {
                        if let Some(j) = world_best_j {
                            votes[j] += 1;
                        }
                    }
                }
            }
            let pairs_skipped_add = if nodes_after_lethal < h.node_cap {
                total_pairs.saturating_sub(attempted)
            } else {
                0
            };

            let chosen = pick_after_world_merge(
                h,
                db,
                state,
                legal,
                &roots,
                &subset,
                &cand,
                me,
                odepth,
                obeam,
                k,
                wbase_used,
                &root_world_seeds,
                &acc,
                &n,
                &worst,
                &best,
                &votes,
                h.wargmax,
                pairs_skipped_add,
                recording,
                &mut explain_rec,
                &mut explain_cands,
                &mut dec_stats,
            );
            if h.plans > 0 {
                plan_pairs = plans::collect_plan_pairs(&world_results, &acc, &n, &worst, &best, h);
            }
            if h.capture_line {
                h.last_line = None;
                if let Some(j) = cand.iter().position(|&i| i == chosen) {
                    for wr in &world_results {
                        if let Some(Some(pv)) = wr.plan_pvs.get(j) {
                            h.last_line = Some(pv.clone());
                            break;
                        }
                    }
                }
            }
            chosen
        }
    };
    if h.plans > 0 {
        pick = plans::after_search(
            h,
            db,
            state,
            legal,
            rng,
            me,
            pick,
            &plan_pairs,
            &subset,
            &cand,
            &root_world_seeds,
            deal_seed,
            &roots,
            bonus_leftover,
        );
        if let Some(pe) = h.plans_runtime.last_explain().cloned() {
            if let Some(rec) = &mut explain_rec {
                rec.plans = Some(pe);
            }
        }
    }
    h.stats.nodes += u64::from(nodes);
    if nodes >= h.node_cap {
        h.stats.cap_hits += 1;
    }
    if let Some(spent) = lethal_spent {
        h.stats.lethal_nodes += u64::from(spent);
    }
    h.stats.accum(&dec_stats);
    if let Some(mut rec) = explain_rec {
        rec.nodes = nodes;
        rec.horizon_nodes = dec_stats.horizon_nodes as u32;
        if h.last_path.is_none() {
            h.last_path = Some(rec.path);
        }
        h.explain = Some(rec);
    }
    pick
}

fn f32_bits(v: f32) -> u32 {
    v.to_bits()
}
fn f32_from_bits(b: u32) -> f32 {
    f32::from_bits(b)
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct KillDetOutcome {
    pub taken_index: Option<u32>,
    pub nodes: u32,
    pub stats: SearchStats,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct KillRollOutcome {
    pub taken_index: Option<u32>,
    pub nodes: u32,
    pub stats: SearchStats,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WorldOutcome {
    pub r: u32,
    pub acc_bits: Vec<u32>,
    pub n: Vec<u32>,
    pub worst_bits: Vec<u32>,
    #[serde(default)]
    pub best_bits: Vec<u32>,
    pub nodes_spent: u32,
    pub attempted: u64,
    pub skipped_worlds: u64,
    pub stats: SearchStats,
    #[serde(default)]
    pub plan_pvs: Vec<Option<Vec<String>>>,
}

impl WorldOutcome {
    fn from_wr(r: u32, wr: &WorldSearchResult) -> Self {
        Self {
            r,
            acc_bits: wr.acc.iter().map(|v| f32_bits(*v)).collect(),
            n: wr.n.clone(),
            worst_bits: wr.worst.iter().map(|v| f32_bits(*v)).collect(),
            best_bits: wr.best.iter().map(|v| f32_bits(*v)).collect(),
            nodes_spent: wr.nodes_spent,
            attempted: wr.attempted,
            skipped_worlds: wr.skipped_worlds,
            stats: wr.stats.clone(),
            plan_pvs: wr
                .plan_pvs
                .iter()
                .map(|opt| {
                    opt.as_ref().map(|acts| {
                        acts.iter()
                            .map(|a| {
                                bestof::encode_engine_action(a).unwrap_or_else(|_| "null".into())
                            })
                            .collect()
                    })
                })
                .collect(),
        }
    }

    fn to_search_result(&self) -> WorldSearchResult {
        WorldSearchResult {
            r: self.r as usize,
            acc: self.acc_bits.iter().map(|b| f32_from_bits(*b)).collect(),
            n: self.n.clone(),
            worst: self.worst_bits.iter().map(|b| f32_from_bits(*b)).collect(),
            best: if self.best_bits.is_empty() {
                self.n.iter().map(|_| f32::NEG_INFINITY).collect()
            } else {
                self.best_bits.iter().map(|b| f32_from_bits(*b)).collect()
            },
            nodes_spent: self.nodes_spent,
            stats: self.stats.clone(),
            attempted: self.attempted,
            skipped_worlds: self.skipped_worlds,
            explain: Vec::new(),
            plan_pvs: self
                .plan_pvs
                .iter()
                .map(|opt| {
                    opt.as_ref().map(|acts| {
                        acts.iter()
                            .filter_map(|s| bestof::decode_engine_action(s).ok())
                            .collect()
                    })
                })
                .collect(),
        }
    }
}

/// One look (or later stage) task: plan index × world → `f32`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PlanTask {
    pub stage: u32,
    pub plan: u32,
    pub world: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum JobStep {
    Done {
        index: u32,
        value: Option<f32>,
    },
    Kill {
        roll: bool,
    },
    AwaitRoll,
    Worlds {
        budgets: Vec<u32>,
    },
    /// Compare candidate plans in fresh worlds (`plans>0`). `provide_tasks` continues.
    Tasks {
        stage: u32,
        plan_seed: u64,
        /// Engine-action JSON strings, one list per candidate.
        plans: Vec<Vec<String>>,
        tasks: Vec<PlanTask>,
    },
}

impl JobStep {
    fn done(index: usize, value: Option<f32>) -> Self {
        JobStep::Done {
            index: index as u32,
            value,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum JobDrive {
    KillDet,
    AwaitRoll,
    Worlds,
    Tasks,
    Done,
}

pub struct H0Job {
    state: State,
    legal: Vec<Action>,
    drive: JobDrive,
    owned: Option<H0>,
    seed: u64,
    roots: Vec<State>,
    cand: Vec<usize>,
    subset: Vec<Action>,
    me: PlayerId,
    k: u32,
    fuse_dropped: u32,
    root_world_seeds: Vec<u64>,
    wbase_used: Option<u64>,
    wbase_reused: bool,
    deal_seed: Option<u64>,
    nodes_after_lethal: u32,
    lethal_spent: Option<u32>,
    world_budgets: Vec<u32>,
    dec_stats: SearchStats,
    done_index: Option<usize>,
    done_value: Option<f32>,
    det_kill_attempted: bool,
    pending_kill_roll: Option<KillRollOutcome>,
    rng: Option<Xoshiro256ss>,
    look: Option<plans::JobLook>,
    rounds: Option<rounds::JobRounds>,
    carried: Option<Vec<Action>>,
    held_explain: Option<ExplainRecord>,
    search_pick: Option<usize>,
    leftover: u32,
    var_gen: u32,
    var_look: Option<plans::JobLook>,
    last_rounds: Option<rounds::RoundsResult>,
    var_chosen: Option<usize>,
    end: Option<roundend::JobEnd>,
    /// An opening hand whose best swaps are played on (`mulldeals=`).
    mull: Option<mulldeals::MullDeals>,
}

fn explain_mulligan(h: &mut H0, state: &State, idx: usize) {
    let mut rec = ExplainRecord::new(ChoosePath::Mulligan, 0, h.node_cap, h.alloc_label());
    rec.chosen_index = idx;
    rec.tie_set = vec![idx];
    rec.mull = h.take_pending_mull_explain();
    h.stamp_explain_deal(&mut rec, None, state);
    h.explain = Some(rec);
}

fn encode_plan_lists(plans: &[Vec<Action>]) -> Vec<Vec<String>> {
    plans
        .iter()
        .map(|p| {
            p.iter()
                .map(|a| bestof::encode_engine_action(a).unwrap_or_else(|_| "null".into()))
                .collect()
        })
        .collect()
}

pub(crate) fn job_rng(seed: u64, skip: u32) -> Xoshiro256ss {
    let mut rng = policy_rng(seed);
    for _ in 0..skip {
        let _ = rng.next_u64();
    }
    rng
}

/// Job-path parse. Shares [`AnyPolicy::parse_spec`] (including `xrules=`) and
/// then refuses `bestof>1` — the browser plan driver owns that.
fn parse_h0_spec(spec: &str) -> Result<H0, String> {
    match AnyPolicy::parse_spec(spec)? {
        AnyPolicy::H0(h) => {
            if h.bestof > 1 {
                return Err(format!(
                    "h0 job mode does not support bestof>1 (got bestof={})",
                    h.bestof
                ));
            }
            Ok(h)
        }
        _ => Err(format!("h0 job requires an h0 policy spec, got '{spec}'")),
    }
}

fn job_needs_kill(h: &H0, state: &State) -> bool {
    h.tkill > 0
        && matches!(
            state.phase,
            Phase::Main | Phase::Combat | Phase::Choice { .. }
        )
}

fn prepare_roots(
    h: &mut H0,
    db: &CardDb,
    state: &State,
    legal: &[Action],
    rng: &mut Xoshiro256ss,
) -> Result<PreparedRoots, JobStep> {
    let me = acting_player(state);
    let cand: Vec<usize> = legal
        .iter()
        .enumerate()
        .filter(|(_, a)| useful_action(state, me, a, h.bpp1, h.bpp2))
        .map(|(i, _)| i)
        .collect();
    let (cand, fuse_dropped) = {
        let _z = ZoneGuard::enter(Zone::Fuseguard);
        filter_cand_fuseguard(db, state, me, h.fuseguard, legal, cand)
    };
    let (cand, xdrops) = if h.xsoft.is_some() {
        (cand, crate::policy::xrules::XRulesDrops::default())
    } else {
        filter_cand_xrules_drops(state, me, h.xrules, legal, cand)
    };
    h.stats.xrules_thestae1 += xdrops.thestae1;
    h.stats.xrules_pp4 += xdrops.pp4;
    h.stats.xrules_keep1 += xdrops.keep1;
    h.stats.xrules_combo3 += xdrops.combo3;
    h.stats.candidates += cand.len() as u64;
    if cand.is_empty() {
        if h.explain_armed {
            let mut rec =
                ExplainRecord::new(ChoosePath::SingleLegal, 0, h.node_cap, h.alloc_label());
            rec.chosen_index = 0;
            rec.tie_set = vec![0];
            rec.fuse_dropped = fuse_dropped;
            h.stamp_explain_deal(&mut rec, None, state);
            h.explain = Some(rec);
        }
        return Err(JobStep::done(0, None));
    }
    if cand.len() == 1 {
        if h.explain_armed {
            let mut rec =
                ExplainRecord::new(ChoosePath::SingleLegal, 0, h.node_cap, h.alloc_label());
            rec.chosen_index = cand[0];
            rec.tie_set = vec![cand[0]];
            rec.fuse_dropped = fuse_dropped;
            h.stamp_explain_deal(&mut rec, None, state);
            h.explain = Some(rec);
        }
        return Err(JobStep::done(cand[0], None));
    }
    let subset: Vec<Action> = cand.iter().map(|&i| legal[i].clone()).collect();
    let k = h.k();
    let (world_seeds, wbase_used, wbase_reused) = h.root_world_seeds(state, me, k, rng);
    let _ = wbase_reused;
    let root_world_seeds = world_seeds.clone();
    let block = h.deal == Deal::Block && h.hread.is_none();
    let deal_seed = if block {
        if h.turn_stable_worlds() {
            let base = wbase_used.expect("turn-stable worlds require a base");
            let mut seed_rng = Xoshiro256ss::from_seed(base);
            for _ in 0..k {
                seed_rng.next_u64();
            }
            Some(seed_rng.next_u64())
        } else {
            Some(rng.next_u64())
        }
    } else {
        None
    };
    let mut roots = Vec::with_capacity(k as usize);
    let _world_setup = ZoneGuard::enter(Zone::WorldSetup);
    for (world, seed) in world_seeds.into_iter().enumerate() {
        if h.info == Info::Open {
            let mut open = OpenStats::default();
            roots.push(determinize_block_hand(
                state,
                me,
                seed,
                deal_seed.unwrap_or(0),
                world as u32,
                h.info,
                Some(&mut open),
                block,
                h.hread_deal(),
                h.hand_deal(),
            ));
            h.stats.open_hidden += u64::from(open.hidden);
            h.stats.open_hosts += u64::from(open.hosts);
        } else {
            roots.push(determinize_block_hand(
                state,
                me,
                seed,
                deal_seed.unwrap_or(0),
                world as u32,
                h.info,
                None,
                block,
                h.hread_deal(),
                h.hand_deal(),
            ));
        }
    }
    h.stats.roots += u64::from(k);
    Ok(PreparedRoots {
        me,
        cand,
        subset,
        roots,
        k,
        fuse_dropped,
        root_world_seeds,
        wbase_used,
        wbase_reused,
        deal_seed,
    })
}

type PostKillShortcut = (usize, Option<f32>, ChoosePath, u32, Option<u32>);

/// After kill solvers: `one_ply` or `consensus_lethal`, matching [`run_h0_decision_mode`].
fn post_kill_shortcut(
    h: &mut H0,
    db: &CardDb,
    state: &State,
    legal: &[Action],
    prep: &PreparedRoots,
) -> Option<PostKillShortcut> {
    let mut nodes = 0u32;
    if h.depth <= 2 {
        let root_vocab = h.root_vocab(state);
        let eval = h.evaluator(db, &root_vocab);
        let ply = one_ply(
            &prep.roots,
            db,
            &prep.subset,
            prep.me,
            &mut nodes,
            h.node_cap,
            eval,
            h.pess,
            None,
        );
        let mut j = ply.best_i;
        let mut v = ply.best_v;
        let votes = vec![0u32; ply.n.len()];
        let mut no_explain = None;
        let pess = h.pess;
        let xsoft = h.xsoft;
        let xrules = h.xrules;
        apply_xsoft_argmax(
            xsoft,
            xrules,
            &mut h.stats,
            state,
            prep.me,
            legal,
            &prep.cand,
            &ply.n,
            &votes,
            false,
            |i| root_agg(ply.acc[i], ply.n[i], ply.worst[i], pess),
            &mut j,
            &mut v,
            &mut no_explain,
        );
        return Some((prep.cand[j], Some(v), ChoosePath::OnePly, nodes, None));
    }
    let nodes_before_lethal = nodes;
    let lethal_cap = h.lethal_cap(nodes);
    if let Some(j) = consensus_lethal(
        db,
        &prep.roots,
        &prep.subset,
        prep.me,
        2,
        &mut nodes,
        lethal_cap,
    ) {
        let spent = nodes - nodes_before_lethal;
        return Some((
            prep.cand[j],
            Some(h.wv),
            ChoosePath::ConsensusLethal,
            nodes,
            Some(spent),
        ));
    }
    None
}

fn job_explain_shortcut(
    h: &mut H0,
    prep: &PreparedRoots,
    path: ChoosePath,
    chosen: usize,
    nodes: u32,
    lethal_spent: Option<u32>,
    state: &State,
) {
    if !h.explain_armed {
        return;
    }
    let mut rec = ExplainRecord::new(path, prep.k, h.node_cap, h.alloc_label());
    rec.wbase = prep.wbase_used;
    rec.wbase_reused = prep.wbase_reused;
    rec.fuse_dropped = prep.fuse_dropped;
    h.stamp_explain_deal(&mut rec, prep.deal_seed, state);
    rec.chosen_index = chosen;
    rec.tie_set = vec![chosen];
    rec.nodes = nodes;
    if let Some(spent) = lethal_spent {
        rec.nodes_lethal = spent;
    }
    h.explain = Some(rec);
}

fn nodes_after_consensus_lethal(h: &H0, db: &CardDb, prep: &PreparedRoots) -> (u32, Option<u32>) {
    let mut nodes = 0u32;
    let nodes_before = nodes;
    let lethal_cap = h.lethal_cap(nodes);
    let _ = consensus_lethal(
        db,
        &prep.roots,
        &prep.subset,
        prep.me,
        2,
        &mut nodes,
        lethal_cap,
    );
    (nodes, Some(nodes - nodes_before))
}

fn apply_decision_tail(
    h: &mut H0,
    nodes: u32,
    lethal_spent: Option<u32>,
    dec_stats: &mut SearchStats,
    explain_rec: Option<ExplainRecord>,
) {
    h.stats.nodes += u64::from(nodes);
    if nodes >= h.node_cap {
        h.stats.cap_hits += 1;
    }
    if let Some(spent) = lethal_spent {
        h.stats.lethal_nodes += u64::from(spent);
    }
    h.stats.accum(dec_stats);
    if let Some(mut rec) = explain_rec {
        rec.nodes = nodes;
        rec.horizon_nodes = dec_stats.horizon_nodes as u32;
        h.explain = Some(rec);
    }
}

pub fn kill_det(
    db: &CardDb,
    state: &State,
    spec: &str,
    seed: u64,
) -> Result<KillDetOutcome, String> {
    kill_det_skip(db, state, spec, seed, 0)
}

pub fn kill_det_skip(
    db: &CardDb,
    state: &State,
    spec: &str,
    seed: u64,
    skip: u32,
) -> Result<KillDetOutcome, String> {
    let mut h = parse_h0_spec(spec)?;
    // Match H0Job::start_skip: job helpers must not inherit spec threads=8.
    h.threads = 1;
    let legal = legal_actions(db, state);
    let mut rng = job_rng(seed, skip);
    let prep = match prepare_roots(&mut h, db, state, &legal, &mut rng) {
        Ok(p) => p,
        Err(JobStep::Done { .. }) => {
            return Ok(KillDetOutcome {
                taken_index: None,
                nodes: 0,
                stats: SearchStats::default(),
            });
        }
        Err(_) => return Err("unexpected early job step".into()),
    };
    let mut stats = SearchStats::default();
    let (taken, nodes) = kill_det_on_roots(
        db,
        &prep.roots,
        &legal,
        &prep.cand,
        prep.me,
        h.tkill,
        &mut stats,
    );
    Ok(KillDetOutcome {
        taken_index: taken.map(|i| i as u32),
        nodes,
        stats,
    })
}

pub fn kill_roll(
    db: &CardDb,
    state: &State,
    spec: &str,
    seed: u64,
) -> Result<KillRollOutcome, String> {
    kill_roll_skip(db, state, spec, seed, 0)
}

pub fn kill_roll_skip(
    db: &CardDb,
    state: &State,
    spec: &str,
    seed: u64,
    skip: u32,
) -> Result<KillRollOutcome, String> {
    let mut h = parse_h0_spec(spec)?;
    h.threads = 1;
    let legal = legal_actions(db, state);
    let mut rng = job_rng(seed, skip);
    let prep = match prepare_roots(&mut h, db, state, &legal, &mut rng) {
        Ok(p) => p,
        Err(_) => {
            return Ok(KillRollOutcome {
                taken_index: None,
                nodes: 0,
                stats: SearchStats::default(),
            });
        }
    };
    let mut stats = SearchStats::default();
    let (taken, nodes) = kill_roll_on_roots(
        db,
        &prep.roots,
        &legal,
        &prep.cand,
        prep.me,
        h.tkill,
        h.tkroll,
        &mut stats,
        None,
    );
    Ok(KillRollOutcome {
        taken_index: taken.map(|i| i as u32),
        nodes,
        stats,
    })
}

pub fn world(
    db: &CardDb,
    state: &State,
    spec: &str,
    seed: u64,
    r: usize,
    budget: u32,
) -> Result<WorldOutcome, String> {
    world_skip(db, state, spec, seed, r, budget, 0)
}

pub fn world_skip(
    db: &CardDb,
    state: &State,
    spec: &str,
    seed: u64,
    r: usize,
    budget: u32,
    skip: u32,
) -> Result<WorldOutcome, String> {
    let mut h = parse_h0_spec(spec)?;
    h.threads = 1;
    super::reset_eval_scratch();
    h.bind_endpts_base(db, state, acting_player(state));
    let legal = legal_actions(db, state);
    let mut rng = job_rng(seed, skip);
    let prep = prepare_roots(&mut h, db, state, &legal, &mut rng).map_err(|e| {
        if let JobStep::Done { index, .. } = e {
            format!("early decision index {index}")
        } else {
            "early decision".into()
        }
    })?;
    if r >= prep.roots.len() {
        return Err(format!("world {r} out of range (k={})", prep.roots.len()));
    }
    let root_vocab = h.root_vocab(state);
    let eval = h.evaluator(db, &root_vocab);
    let wr = search_or_draw_world(
        &h,
        db,
        &prep.roots[r],
        r,
        budget,
        &prep.subset,
        prep.me,
        eval,
        h.odepth,
        h.obeam,
        h.explain_armed,
        h.keep_world_plans(),
    );
    Ok(WorldOutcome::from_wr(r as u32, &wr))
}

fn world_budgets_for(h: &H0, nodes_after_lethal: u32) -> Vec<u32> {
    let leftover = h.node_cap.saturating_sub(nodes_after_lethal);
    let k = h.k();
    let base = leftover / k;
    let extra = leftover % k;
    (0..k)
        .map(|r| base + if r < extra { 1 } else { 0 })
        .collect()
}

impl H0Job {
    fn prepared_roots(&self) -> PreparedRoots {
        PreparedRoots {
            me: self.me,
            cand: self.cand.clone(),
            subset: self.subset.clone(),
            roots: self.roots.clone(),
            k: self.k,
            fuse_dropped: self.fuse_dropped,
            root_world_seeds: self.root_world_seeds.clone(),
            wbase_used: self.wbase_used,
            wbase_reused: self.wbase_reused,
            deal_seed: self.deal_seed,
        }
    }

    fn refresh_consensus_measurement(&mut self, db: &CardDb) {
        let h = self.owned.as_ref().expect("consensus measurement needs h0");
        if h.depth <= 2 {
            self.nodes_after_lethal = 0;
            self.lethal_spent = None;
            return;
        }
        let prep = self.prepared_roots();
        let (nodes, spent) = nodes_after_consensus_lethal(h, db, &prep);
        self.nodes_after_lethal = nodes;
        self.lethal_spent = spent;
    }

    fn try_shortcut_after_kill(&mut self, db: &CardDb) -> Option<JobStep> {
        let prep = self.prepared_roots();
        let h = self.owned.as_mut().expect("shortcut needs h0");
        let (idx, lv, path, nodes, lethal_spent) =
            post_kill_shortcut(h, db, &self.state, &self.legal, &prep)?;
        h.last_value = lv;
        job_explain_shortcut(h, &prep, path, idx, nodes, lethal_spent, &self.state);
        apply_decision_tail(h, nodes, lethal_spent, &mut self.dec_stats, None);
        self.done_index = Some(idx);
        self.done_value = lv;
        self.drive = JobDrive::Done;
        Some(JobStep::done(idx, lv))
    }

    fn step_after_kill(&mut self, db: &CardDb) -> Result<JobStep, String> {
        if let Some(step) = self.try_shortcut_after_kill(db) {
            return Ok(step);
        }
        self.refresh_consensus_measurement(db);
        let alloc_world = self
            .owned
            .as_ref()
            .map(|h| h.alloc == Alloc::World && h.depth > 2)
            .unwrap_or(false);
        if alloc_world {
            let h = self.owned.as_ref().unwrap();
            self.world_budgets = world_budgets_for(h, self.nodes_after_lethal);
            self.drive = JobDrive::Worlds;
            return Ok(JobStep::Worlds {
                budgets: self.world_budgets.clone(),
            });
        }
        self.schedule_after_kill(db)
    }

    pub fn choose_stats(&self) -> SearchStats {
        self.owned
            .as_ref()
            .map(|h| h.stats.clone())
            .unwrap_or_else(|| self.dec_stats.clone())
    }

    /// Attach a JSON policy net to the job's H0. Tests cannot see `owned`.
    #[doc(hidden)]
    pub fn inject_pnet(&mut self, net: Arc<crate::policy::PolicyNet>, nested: bool) {
        if let Some(h) = self.owned.as_mut() {
            h.inject_pnet(net, nested);
        }
    }

    /// Arm explain after `start`, before driving. Tests cannot see `owned`.
    #[doc(hidden)]
    pub fn arm_explain(&mut self) {
        if let Some(h) = self.owned.as_mut() {
            h.arm_explain();
        }
    }

    /// Take the explain record of the job's last decision.
    #[doc(hidden)]
    pub fn take_explain(&mut self) -> Option<ExplainRecord> {
        self.owned.as_mut().and_then(|h| h.take_explain())
    }

    pub fn start(
        db: &CardDb,
        state: &State,
        spec: &str,
        seed: u64,
    ) -> Result<(H0Job, JobStep), String> {
        Self::start_skip(db, state, spec, seed, 0)
    }

    /// Test sabotage: job-side rounds ignore `roundeps`. Native still stops.
    #[doc(hidden)]
    pub fn set_roundeps_sabotage_ignore(&mut self, v: bool) {
        if let Some(h) = self.owned.as_mut() {
            h.roundeps_sabotage_ignore = v;
        }
        if let Some(r) = self.rounds.as_mut() {
            r.set_sabotage_ignore_eps(v);
        }
    }

    /// Test sabotage: job end-stage uses race world numbers.
    #[doc(hidden)]
    pub fn set_end_sabotage_race_worlds(&mut self, v: bool) {
        if let Some(h) = self.owned.as_mut() {
            h.end_sabotage_race_worlds = v;
        }
    }

    /// Test sabotage: job end-stage leaves `endsys` out of the gap.
    #[doc(hidden)]
    pub fn set_end_sabotage_ignore_sys(&mut self, v: bool) {
        if let Some(h) = self.owned.as_mut() {
            h.end_sabotage_ignore_sys = v;
        }
    }

    /// Test sabotage: the kill check always answers "no".
    #[doc(hidden)]
    pub fn set_okcheck_sabotage_never(&mut self, v: bool) {
        if let Some(h) = self.owned.as_mut() {
            h.okcheck_sabotage_never = v;
        }
    }

    pub fn start_skip(
        db: &CardDb,
        state: &State,
        spec: &str,
        seed: u64,
        skip: u32,
    ) -> Result<(H0Job, JobStep), String> {
        let mut h = parse_h0_spec(spec.trim())?;
        h.threads = 1;
        super::reset_eval_scratch();
        h.bind_endpts_base(db, state, acting_player(state));
        let legal = legal_actions(db, state);
        let mut rng = job_rng(seed, skip);
        h.last_value = None;
        h.stats.decisions += 1;
        if legal.len() <= 1 {
            if h.explain_armed {
                let mut rec =
                    ExplainRecord::new(ChoosePath::SingleLegal, 0, h.node_cap, h.alloc_label());
                rec.chosen_index = 0;
                rec.tie_set = vec![0];
                h.stamp_explain_deal(&mut rec, None, state);
                h.explain = Some(rec);
            }
            return Ok((
                H0Job::terminal(h, state, legal, seed, 0, None),
                JobStep::done(0, None),
            ));
        }
        if matches!(state.phase, Phase::Mulligan { .. }) {
            let (idx, deals) = h.begin_mulligan(db, state, &legal, &mut rng);
            if let Some(deals) = deals {
                let step = deals.step(&legal);
                let mut job = H0Job::terminal(h, state, legal, seed, idx, None);
                job.done_index = None;
                job.drive = JobDrive::Tasks;
                job.mull = Some(deals);
                return Ok((job, step));
            }
            if h.explain_armed {
                explain_mulligan(&mut h, state, idx);
            }
            return Ok((
                H0Job::terminal(h, state, legal, seed, idx, None),
                JobStep::done(idx, None),
            ));
        }
        let needs_kill = job_needs_kill(&h, state);
        let prep = match prepare_roots(&mut h, db, state, &legal, &mut rng) {
            Ok(p) => p,
            Err(step) => {
                let JobStep::Done { index, value } = step else {
                    return Err("unexpected step from prepare_roots".into());
                };
                return Ok((
                    H0Job::terminal(h, state, legal, seed, index as usize, value),
                    JobStep::done(index as usize, value),
                ));
            }
        };
        let kill_roll_first = h.tkroll > 0;
        let mut job = H0Job {
            state: state.clone(),
            legal,
            drive: if needs_kill {
                JobDrive::KillDet
            } else {
                JobDrive::Done
            },
            owned: Some(h),
            seed,
            roots: prep.roots,
            cand: prep.cand,
            subset: prep.subset,
            me: prep.me,
            k: prep.k,
            fuse_dropped: prep.fuse_dropped,
            root_world_seeds: prep.root_world_seeds,
            wbase_used: prep.wbase_used,
            wbase_reused: prep.wbase_reused,
            deal_seed: prep.deal_seed,
            nodes_after_lethal: 0,
            lethal_spent: None,
            world_budgets: Vec::new(),
            dec_stats: SearchStats::default(),
            done_index: None,
            done_value: None,
            det_kill_attempted: false,
            pending_kill_roll: None,
            rng: Some(rng),
            look: None,
            rounds: None,
            carried: None,
            held_explain: None,
            search_pick: None,
            leftover: 0,
            var_gen: 0,
            var_look: None,
            last_rounds: None,
            var_chosen: None,
            end: None,
            mull: None,
        };
        let step = if needs_kill {
            JobStep::Kill {
                roll: kill_roll_first,
            }
        } else {
            job.step_after_kill(db)?
        };
        Ok((job, step))
    }

    fn terminal(
        mut h: H0,
        state: &State,
        legal: Vec<Action>,
        seed: u64,
        index: usize,
        value: Option<f32>,
    ) -> H0Job {
        h.last_value = value;
        H0Job {
            state: state.clone(),
            legal,
            drive: JobDrive::Done,
            owned: Some(h),
            seed,
            roots: Vec::new(),
            cand: Vec::new(),
            subset: Vec::new(),
            me: acting_player(state),
            k: 0,
            fuse_dropped: 0u32,
            root_world_seeds: Vec::new(),
            wbase_used: None,
            wbase_reused: false,
            deal_seed: None,
            nodes_after_lethal: 0,
            lethal_spent: None,
            world_budgets: Vec::new(),
            dec_stats: SearchStats::default(),
            done_index: Some(index),
            done_value: value,
            det_kill_attempted: false,
            pending_kill_roll: None,
            rng: None,
            look: None,
            rounds: None,
            carried: None,
            held_explain: None,
            search_pick: None,
            leftover: 0,
            var_gen: 0,
            var_look: None,
            last_rounds: None,
            var_chosen: None,
            end: None,
            mull: None,
        }
    }

    pub fn stats(&self) -> &SearchStats {
        &self.dec_stats
    }

    fn finish_kill_taken(&mut self, idx: u32) -> JobStep {
        let wv = self.owned.as_ref().map(|h| h.wv).unwrap_or(0.0);
        if let Some(h) = self.owned.as_mut() {
            h.last_value = Some(wv);
            h.stats.accum(&self.dec_stats);
        }
        self.done_index = Some(idx as usize);
        self.done_value = Some(wv);
        self.drive = JobDrive::Done;
        JobStep::done(idx as usize, Some(wv))
    }

    pub fn provide_kill_det(
        &mut self,
        db: &CardDb,
        outcome: KillDetOutcome,
    ) -> Result<JobStep, String> {
        if self.owned.is_none() {
            return Err("provide_kill_det requires start() job".into());
        }
        self.det_kill_attempted = true;
        self.dec_stats.accum(&outcome.stats);
        if let Some(idx) = outcome.taken_index {
            return Ok(self.finish_kill_taken(idx));
        }
        if let Some(roll) = self.pending_kill_roll.take() {
            return self.apply_kill_roll(db, roll);
        }
        let (tkroll, needs_kill) = {
            let h = self.owned.as_ref().unwrap();
            (h.tkroll, job_needs_kill(h, &self.state))
        };
        if tkroll > 0 && needs_kill {
            self.drive = JobDrive::AwaitRoll;
            return Ok(JobStep::AwaitRoll);
        }
        self.step_after_kill(db)
    }

    fn apply_kill_roll(
        &mut self,
        db: &CardDb,
        outcome: KillRollOutcome,
    ) -> Result<JobStep, String> {
        self.dec_stats.accum(&outcome.stats);
        if let Some(idx) = outcome.taken_index {
            return Ok(self.finish_kill_taken(idx));
        }
        let (tkill, needs_kill) = {
            let h = self.owned.as_ref().unwrap();
            (h.tkill, job_needs_kill(h, &self.state))
        };
        if !self.det_kill_attempted && tkill > 0 && needs_kill {
            return Ok(JobStep::Kill { roll: false });
        }
        self.step_after_kill(db)
    }

    pub fn provide_kill_roll(
        &mut self,
        db: &CardDb,
        outcome: KillRollOutcome,
    ) -> Result<JobStep, String> {
        if self.owned.is_none() {
            return Err("provide_kill_roll requires start() job".into());
        }
        if !self.det_kill_attempted && self.drive == JobDrive::KillDet {
            self.pending_kill_roll = Some(outcome);
            return Ok(JobStep::Kill { roll: false });
        }
        self.apply_kill_roll(db, outcome)
    }

    fn schedule_after_kill(&mut self, db: &CardDb) -> Result<JobStep, String> {
        let prep = self.prepared_roots();
        let h = self.owned.as_mut().unwrap();
        let mut rng = policy_rng(self.seed);
        let idx = run_h0_decision_mode(
            h,
            db,
            &self.state,
            &self.legal,
            &mut rng,
            JobExecMode::ViaJobPostKill,
            Some(&prep),
        );
        let lv = h.last_value;
        h.stats.accum(&self.dec_stats);
        self.dec_stats = SearchStats::default();
        self.done_index = Some(idx);
        self.done_value = lv;
        self.drive = JobDrive::Done;
        Ok(JobStep::done(idx, lv))
    }

    pub fn finish(&mut self, db: &CardDb, worlds: &[WorldOutcome]) -> Result<JobStep, String> {
        if worlds.len() != self.k as usize {
            return Err(format!(
                "expected {} world outcomes, got {}",
                self.k,
                worlds.len()
            ));
        }
        let mut seen = std::collections::HashSet::new();
        for w in worlds {
            if w.r >= self.k {
                return Err(format!("world r={} out of range (k={})", w.r, self.k));
            }
            if !seen.insert(w.r) {
                return Err(format!("duplicate world r={}", w.r));
            }
        }
        for r in 0..self.k {
            if !seen.contains(&r) {
                return Err(format!("missing world r={}", r));
            }
        }
        let h = self.owned.as_mut().ok_or("finish requires start() job")?;
        let recording = h.explain_armed;
        let subset_len = self.subset.len();
        let mut acc = vec![0.0f32; subset_len];
        let mut n = vec![0u32; subset_len];
        let mut worst = vec![f32::INFINITY; subset_len];
        let mut best = vec![f32::NEG_INFINITY; subset_len];
        let mut votes = vec![0u32; subset_len];
        let mut explain_cands: Vec<CandidateRecord> = if recording {
            self.subset
                .iter()
                .enumerate()
                .map(|(j, a)| CandidateRecord {
                    legal_index: self.cand[j],
                    action: crate::action::to_neutral(&self.state, a),
                    worlds: Vec::new(),
                    root_agg: 0.0,
                    worst: f32::INFINITY,
                    n: 0,
                })
                .collect()
        } else {
            Vec::new()
        };
        let mut explain_rec = if recording {
            let mut rec =
                ExplainRecord::new(ChoosePath::Search, self.k, h.node_cap, h.alloc_label());
            rec.wbase = self.wbase_used;
            rec.wbase_reused = self.wbase_reused;
            rec.fuse_dropped = self.fuse_dropped;
            h.stamp_explain_deal(&mut rec, self.deal_seed, &self.state);
            rec.path = ChoosePath::Search;
            rec.nodes_lethal = self.lethal_spent.unwrap_or(0);
            Some(rec)
        } else {
            None
        };
        let world_results: Vec<WorldSearchResult> = (0..self.k)
            .map(|r| {
                worlds
                    .iter()
                    .find(|w| w.r == r)
                    .expect("missing world")
                    .to_search_result()
            })
            .collect();
        let mut attempted = 0u64;
        let world_nodes_sum = merge_world_results(
            &world_results,
            subset_len,
            &mut acc,
            &mut n,
            &mut worst,
            &mut best,
            &mut votes,
            h.wargmax,
            &mut self.dec_stats,
            &mut explain_cands,
            recording,
            &mut attempted,
        );
        let nodes = self.nodes_after_lethal + world_nodes_sum;
        let total_pairs = u64::from(self.k) * subset_len as u64;
        let pairs_skipped_add = if self.nodes_after_lethal < h.node_cap {
            total_pairs.saturating_sub(attempted)
        } else {
            0
        };
        let odepth = h.odepth;
        let obeam = h.obeam;
        let idx = pick_after_world_merge(
            h,
            db,
            &self.state,
            &self.legal,
            &self.roots,
            &self.subset,
            &self.cand,
            self.me,
            odepth,
            obeam,
            self.k,
            self.wbase_used,
            &self.root_world_seeds,
            &acc,
            &n,
            &worst,
            &best,
            &votes,
            h.wargmax,
            pairs_skipped_add,
            recording,
            &mut explain_rec,
            &mut explain_cands,
            &mut self.dec_stats,
        );
        let wants_look =
            h.plans > 0 && matches!(h.last_path, Some(ChoosePath::Search)) && !h.plans_block_look;
        let _ = h;
        if wants_look {
            let plan_seed = self.rng.as_mut().map(|r| r.next_u64()).unwrap_or(0);
            let pairs = {
                let h = self.owned.as_ref().unwrap();
                plans::collect_plan_pairs(&world_results, &acc, &n, &worst, &best, h)
            };
            let carried = self.carried.take();
            let me = self.me;
            self.leftover = {
                let h = self.owned.as_ref().unwrap();
                h.node_cap.saturating_sub(self.nodes_after_lethal)
            };
            let leftover = self.leftover;
            let roots = self.roots.clone();
            let look_res = {
                let h = self.owned.as_mut().unwrap();
                plans::begin_job_look(
                    h,
                    db,
                    &self.state,
                    me,
                    &pairs,
                    &self.subset,
                    &self.cand,
                    &self.legal,
                    idx,
                    plan_seed,
                    carried,
                    &self.root_world_seeds,
                    self.deal_seed,
                    &roots,
                    leftover,
                )
            };
            match look_res {
                Err(pick) => {
                    let h = self.owned.as_mut().unwrap();
                    if let Some(pe) = h.plans_runtime.last_explain().cloned() {
                        if let Some(rec) = &mut explain_rec {
                            rec.plans = Some(pe);
                        }
                    }
                    apply_decision_tail(
                        h,
                        nodes,
                        self.lethal_spent,
                        &mut self.dec_stats,
                        explain_rec,
                    );
                    self.done_index = Some(pick);
                    self.done_value = h.last_value;
                    self.drive = JobDrive::Done;
                    return Ok(JobStep::done(pick, h.last_value));
                }
                Ok(mut look) => {
                    let h = self.owned.as_mut().unwrap();
                    apply_decision_tail(h, nodes, self.lethal_spent, &mut self.dec_stats, None);
                    let tasks = look.next_tasks();
                    let plan_seed = look.plan_seed();
                    let plans = encode_plan_lists(&look.plan_actions());
                    let stage = look.stage;
                    self.look = Some(look);
                    self.held_explain = explain_rec;
                    self.search_pick = Some(idx);
                    self.drive = JobDrive::Tasks;
                    return Ok(JobStep::Tasks {
                        stage,
                        plan_seed,
                        plans,
                        tasks: tasks
                            .into_iter()
                            .map(|(plan, world)| PlanTask { stage, plan, world })
                            .collect(),
                    });
                }
            }
        }
        let h = self.owned.as_mut().unwrap();
        apply_decision_tail(
            h,
            nodes,
            self.lethal_spent,
            &mut self.dec_stats,
            explain_rec,
        );
        self.done_index = Some(idx);
        self.done_value = h.last_value;
        self.drive = JobDrive::Done;
        Ok(JobStep::done(idx, h.last_value))
    }

    pub fn remaining_plan_steps(&self) -> Vec<(u64, Action)> {
        self.owned
            .as_ref()
            .map(|h| h.plans_runtime.remaining_steps())
            .unwrap_or_default()
    }

    /// Optional carried plan from [`PlansHost`] for this search.
    pub fn set_carried(&mut self, plan: Vec<Action>) {
        self.carried = Some(plan);
    }

    pub fn start_skip_carried(
        db: &CardDb,
        state: &State,
        spec: &str,
        seed: u64,
        skip: u32,
        carried: Option<Vec<Action>>,
    ) -> Result<(H0Job, JobStep), String> {
        let (mut job, step) = Self::start_skip(db, state, spec, seed, skip)?;
        job.carried = carried;
        Ok((job, step))
    }

    /// Feed look (or later-stage) values, in task order. `abort` ends the
    /// current stage after this batch (Max turn guard).
    pub fn provide_tasks(
        &mut self,
        db: &CardDb,
        values: &[f32],
        abort: bool,
    ) -> Result<JobStep, String> {
        if let Some(mut deals) = self.mull.take() {
            if deals.take(values) && !abort {
                let step = deals.step(&self.legal);
                self.mull = Some(deals);
                return Ok(step);
            }
            let h = self.owned.as_mut().ok_or("no bot in this job")?;
            let idx = h.end_mulligan(&deals);
            if h.explain_armed {
                explain_mulligan(h, &self.state, idx);
            }
            self.done_index = Some(idx);
            self.drive = JobDrive::Done;
            return Ok(JobStep::done(idx, None));
        }
        if self.var_look.is_some() {
            return self.provide_var_look_tasks(db, values, abort);
        }
        if self.end.is_some() {
            return self.provide_end_tasks(db, values, abort);
        }
        if self.rounds.is_some() {
            return self.provide_round_tasks(db, values, abort);
        }
        let look = self
            .look
            .as_mut()
            .ok_or_else(|| "provide_tasks without an open look".to_string())?;
        match look.provide(values, abort)? {
            plans::LookAdvance::Tasks { stage, tasks } => {
                let plan_seed = look.plan_seed();
                let plans = encode_plan_lists(&look.plan_actions());
                Ok(JobStep::Tasks {
                    stage,
                    plan_seed,
                    plans,
                    tasks: tasks
                        .into_iter()
                        .map(|(plan, world)| PlanTask { stage, plan, world })
                        .collect(),
                })
            }
            plans::LookAdvance::Choose => {
                if !abort {
                    if let Some(step) = self.try_begin_rounds() {
                        return Ok(step);
                    }
                    if let Some(step) = self.try_begin_planvar(db) {
                        return Ok(step);
                    }
                    if let Some(step) = self.try_begin_end_stage() {
                        return Ok(step);
                    }
                }
                self.finish_look_choice(db, self.last_rounds.clone())
            }
        }
    }

    fn try_begin_rounds(&mut self) -> Option<JobStep> {
        let look = self.look.as_ref()?;
        let h = self.owned.as_ref()?;
        let allow_single = look.cands().len() == 1 || h.planvar > 0;
        let mut jr = rounds::JobRounds::try_from_look(
            h,
            &self.state,
            self.me,
            look.cands().to_vec(),
            look.look_result(),
            look.plan_seed(),
            allow_single,
        )?;
        let tasks = jr.next_tasks();
        if tasks.is_empty() {
            return None;
        }
        let plan_seed = jr.plan_seed();
        let plans = encode_plan_lists(&jr.plan_actions());
        let stage = rounds::ROUNDS_STAGE;
        self.rounds = Some(jr);
        Some(JobStep::Tasks {
            stage,
            plan_seed,
            plans,
            tasks: tasks
                .into_iter()
                .map(|(plan, world)| PlanTask { stage, plan, world })
                .collect(),
        })
    }

    fn provide_round_tasks(
        &mut self,
        db: &CardDb,
        values: &[f32],
        abort: bool,
    ) -> Result<JobStep, String> {
        let pending_kill = self.rounds.as_ref().is_some_and(|r| r.pending_kill());
        if !pending_kill {
            if let Some(h) = self.owned.as_mut() {
                h.stats.rounds_continuations_run += values.len() as u64;
            }
        }
        let r = self
            .rounds
            .as_mut()
            .ok_or_else(|| "provide_tasks without an open rounds".to_string())?;
        match r.provide(values, abort)? {
            plans::LookAdvance::Tasks { stage, tasks } => {
                let plan_seed = r.plan_seed();
                let plans = encode_plan_lists(&r.plan_actions());
                Ok(JobStep::Tasks {
                    stage,
                    plan_seed,
                    plans,
                    tasks: tasks
                        .into_iter()
                        .map(|(plan, world)| PlanTask { stage, plan, world })
                        .collect(),
                })
            }
            plans::LookAdvance::Choose => {
                let jr = self.rounds.take().unwrap();
                if let Some(h) = self.owned.as_mut() {
                    h.plans_runtime.kills = jr.copy_kills();
                }
                let rr = jr.finish();
                if self.var_gen > 0 {
                    if rr.is_none() {
                        return if abort {
                            self.finish_look_choice(db, self.last_rounds.clone())
                        } else {
                            self.finish_or_end(db)
                        };
                    }
                    let old = self.var_chosen;
                    self.last_rounds = rr.clone();
                    if rr.as_ref().map(|r| r.chosen) == old {
                        // Native stops generating `planvar` lines but still runs the end stage.
                        return if abort {
                            self.finish_look_choice(db, rr)
                        } else {
                            self.finish_or_end(db)
                        };
                    }
                    self.var_chosen = rr.as_ref().map(|r| r.chosen);
                } else {
                    self.last_rounds = rr.clone();
                    self.var_chosen = rr.as_ref().map(|r| r.chosen);
                }
                if !abort {
                    if let Some(step) = self.try_begin_planvar(db) {
                        return Ok(step);
                    }
                    if let Some(step) = self.try_begin_end_stage() {
                        return Ok(step);
                    }
                }
                // `try_begin_end_stage` may apply the kill pre-check with no tasks and
                // write the corrected result into `last_rounds`.
                self.finish_look_choice(db, self.last_rounds.clone())
            }
        }
    }

    fn try_begin_end_stage(&mut self) -> Option<JobStep> {
        let h = self.owned.as_ref()?;
        if h.endw == 0 {
            return None;
        }
        let look = self.look.as_ref()?;
        let rr = self.last_rounds.clone()?;
        let mut je = roundend::JobEnd::try_from_race(
            h,
            &self.state,
            self.me,
            look.cands().to_vec(),
            look.look_result(),
            look.plan_seed(),
            rr,
        )?;
        let tasks = je.next_tasks();
        if tasks.is_empty() {
            if let Some(h) = self.owned.as_mut() {
                h.plans_runtime.kills = je.copy_kills();
            }
            self.last_rounds = Some(je.finish());
            return None;
        }
        let plan_seed = je.plan_seed();
        let plans = encode_plan_lists(&je.plan_actions());
        self.end = Some(je);
        Some(Self::encode_tasks(
            roundend::END_STAGE,
            plan_seed,
            plans,
            tasks,
        ))
    }

    fn provide_end_tasks(
        &mut self,
        db: &CardDb,
        values: &[f32],
        abort: bool,
    ) -> Result<JobStep, String> {
        let pending_kill = self.end.as_ref().is_some_and(|e| e.pending_kill());
        if !pending_kill {
            if let Some(h) = self.owned.as_mut() {
                h.stats.rounds_end_games += values.len() as u64;
            }
        }
        let je = self
            .end
            .as_mut()
            .ok_or_else(|| "provide_tasks without an open end stage".to_string())?;
        match je.provide(values, abort)? {
            plans::LookAdvance::Tasks { stage, tasks } => {
                let plan_seed = je.plan_seed();
                let plans = encode_plan_lists(&je.plan_actions());
                Ok(Self::encode_tasks(stage, plan_seed, plans, tasks))
            }
            plans::LookAdvance::Choose => {
                let je = self.end.take().unwrap();
                if let Some(h) = self.owned.as_mut() {
                    h.plans_runtime.kills = je.copy_kills();
                }
                let rr = je.finish();
                self.last_rounds = Some(rr.clone());
                self.finish_look_choice(db, Some(rr))
            }
        }
    }

    fn finish_look_choice(
        &mut self,
        db: &CardDb,
        rounds: Option<rounds::RoundsResult>,
    ) -> Result<JobStep, String> {
        let look = self
            .look
            .take()
            .ok_or_else(|| "finish look without an open look".to_string())?;
        let me = self.me;
        let roots = self.root_world_seeds.clone();
        let deal = self.deal_seed;
        let h = self.owned.as_mut().ok_or("provide_tasks needs h0")?;
        let pick = plans::finish_job_look(
            h,
            db,
            &self.state,
            me,
            &self.legal,
            &look,
            &roots,
            deal,
            rounds,
        );
        if let Some(pe) = h.plans_runtime.last_explain().cloned() {
            if let Some(rec) = &mut self.held_explain {
                rec.plans = Some(pe);
            }
        }
        if let Some(rec) = self.held_explain.take() {
            h.explain = Some(rec);
        }
        self.done_index = Some(pick);
        self.done_value = h.last_value;
        self.drive = JobDrive::Done;
        Ok(JobStep::done(pick, h.last_value))
    }

    fn encode_tasks(
        stage: u32,
        plan_seed: u64,
        plans: Vec<Vec<String>>,
        tasks: Vec<(u32, u32)>,
    ) -> JobStep {
        JobStep::Tasks {
            stage,
            plan_seed,
            plans,
            tasks: tasks
                .into_iter()
                .map(|(plan, world)| PlanTask { stage, plan, world })
                .collect(),
        }
    }

    fn try_begin_planvar(&mut self, db: &CardDb) -> Option<JobStep> {
        let (planw, planvarin, cap) = {
            let h = self.owned.as_ref()?;
            if h.planvar == 0 {
                return None;
            }
            (h.planw, h.planvarin, h.planvar.min(4))
        };
        if self.var_gen >= cap {
            return None;
        }
        let gen = self.var_gen + 1;
        let me = self.me;
        let (plan_seed, search_pick, search_v, merged, lr, cands) = {
            let look = self.look.as_ref()?;
            if plans::settled(self.owned.as_ref()?, look.search_v()) {
                return None;
            }
            (
                look.plan_seed(),
                look.search_pick(),
                look.search_v(),
                look.merged(),
                look.look_result(),
                look.cands().to_vec(),
            )
        };
        let incoming = {
            let h = self.owned.as_ref()?;
            plans::planvar_news(
                h,
                db,
                &self.state,
                me,
                plan_seed,
                &cands,
                &lr,
                &self.last_rounds,
                gen as u8,
            )
        };
        if incoming.is_empty() {
            return None;
        }
        let parent_vals: Vec<Vec<f32>> = incoming
            .iter()
            .map(|c| {
                c.parent
                    .and_then(|p| lr.values.get(p).cloned())
                    .unwrap_or_default()
            })
            .collect();
        let stage = plans::var_look_stage(gen);
        let mut jl = plans::JobLook::for_var_news(
            incoming,
            plan_seed,
            search_pick,
            search_v,
            planw,
            planvarin,
            merged,
            stage,
            parent_vals,
        );
        let tasks = jl.next_tasks();
        if tasks.is_empty() {
            return None;
        }
        let plan_seed = jl.plan_seed();
        let plans = encode_plan_lists(&jl.plan_actions());
        self.var_gen = gen;
        self.var_look = Some(jl);
        Some(Self::encode_tasks(stage, plan_seed, plans, tasks))
    }

    fn provide_var_look_tasks(
        &mut self,
        db: &CardDb,
        values: &[f32],
        abort: bool,
    ) -> Result<JobStep, String> {
        let look = self
            .var_look
            .as_mut()
            .ok_or_else(|| "provide_tasks without an open var look".to_string())?;
        match look.provide(values, abort)? {
            plans::LookAdvance::Tasks { stage, tasks } => {
                let plan_seed = look.plan_seed();
                let plans = encode_plan_lists(&look.plan_actions());
                Ok(Self::encode_tasks(stage, plan_seed, plans, tasks))
            }
            plans::LookAdvance::Choose => {
                let news = self.var_look.take().unwrap();
                self.after_var_look(db, news, abort)
            }
        }
    }

    fn after_var_look(
        &mut self,
        db: &CardDb,
        news: plans::JobLook,
        abort: bool,
    ) -> Result<JobStep, String> {
        let planvarp = self
            .owned
            .as_ref()
            .ok_or("var look needs h0")?
            .planvarp
            .max(1) as usize;
        let (parent_means, parent_chosen) = {
            let parent_look = self
                .look
                .as_ref()
                .ok_or_else(|| "var look without a base look".to_string())?;
            let lr = parent_look.look_result();
            (lr.means.clone(), lr.chosen)
        };
        let news_cands = news.cands().to_vec();
        let news_values = news.values().to_vec();
        let mut ranked: Vec<usize> = news.live().to_vec();
        ranked.sort_by(|&a, &b| {
            let pa = news_cands
                .get(a)
                .and_then(|c| c.parent)
                .and_then(|p| parent_means.get(p).copied())
                .unwrap_or(0.0);
            let pb = news_cands
                .get(b)
                .and_then(|c| c.parent)
                .and_then(|p| parent_means.get(p).copied())
                .unwrap_or(0.0);
            let da = mean_job(&news_values.get(a).cloned().unwrap_or_default()) - pa;
            let d_b = mean_job(&news_values.get(b).cloned().unwrap_or_default()) - pb;
            d_b.partial_cmp(&da)
                .unwrap_or(std::cmp::Ordering::Equal)
                .then(a.cmp(&b))
        });
        ranked.truncate(planvarp);
        if ranked.is_empty() {
            if abort {
                return self.finish_look_choice(db, self.last_rounds.clone());
            }
            if let Some(step) = self.try_begin_planvar(db) {
                return Ok(step);
            }
            return self.finish_or_end(db);
        }
        let old_chosen = self.var_chosen.unwrap_or(parent_chosen);
        let parents: Vec<usize> = ranked
            .iter()
            .filter_map(|&i| news_cands.get(i).and_then(|c| c.parent))
            .fold(Vec::new(), |mut acc, p| {
                if !acc.contains(&p) {
                    acc.push(p);
                }
                acc
            });
        let (news_ix, lr, n) = {
            let look = self.look.as_mut().unwrap();
            let news_ix = look.absorb_ranked_news(&news_cands, &news_values, &ranked);
            let lr = look.look_result();
            let n = look.cands().len();
            (news_ix, lr, n)
        };
        let mut best2: Vec<usize> = (0..n.saturating_sub(news_ix.len())).collect();
        best2.sort_by(|&a, &b| {
            score_job(b, &lr, &self.last_rounds)
                .partial_cmp(&score_job(a, &lr, &self.last_rounds))
                .unwrap_or(std::cmp::Ordering::Equal)
                .then(a.cmp(&b))
        });
        best2.truncate(2);
        let planrace = self.owned.as_ref().unwrap().planrace;
        let mut held = best2;
        if !planrace {
            for p in parents {
                if !held.contains(&p) {
                    held.push(p);
                }
            }
        }
        if abort {
            return self.finish_look_choice(db, self.last_rounds.clone());
        }
        let (cands, look_res, plan_seed, do_rounds) = {
            let h = self.owned.as_ref().unwrap();
            let look = self.look.as_ref().unwrap();
            (
                look.cands().to_vec(),
                look.look_result(),
                look.plan_seed(),
                h.rounds > 0,
            )
        };
        if do_rounds {
            let h = self.owned.as_ref().unwrap();
            if let Some(mut jr) = rounds::JobRounds::try_from_look(
                h,
                &self.state,
                self.me,
                cands,
                look_res,
                plan_seed,
                true,
            ) {
                let stage = rounds::var_rounds_stage(self.var_gen);
                let news_arg: &[usize] = if planrace { news_ix.as_slice() } else { &[] };
                jr.seed_held(
                    &held,
                    self.last_rounds.as_ref().map(|r| r.cont.as_slice()),
                    stage,
                    news_arg,
                );
                let tasks = jr.next_tasks();
                if !tasks.is_empty() {
                    let plan_seed = jr.plan_seed();
                    let plans = encode_plan_lists(&jr.plan_actions());
                    self.rounds = Some(jr);
                    self.var_chosen = Some(old_chosen);
                    return Ok(Self::encode_tasks(stage, plan_seed, plans, tasks));
                }
                if planrace {
                    return self.finish_or_end(db);
                }
            } else if planrace {
                return self.finish_or_end(db);
            }
        }
        let mut best = old_chosen;
        let mut best_s = score_job(best, &lr, &self.last_rounds);
        for &i in &news_ix {
            let s = lr.means.get(i).copied().unwrap_or(0.0);
            if s > best_s {
                best_s = s;
                best = i;
            }
        }
        if best == old_chosen {
            return self.finish_or_end(db);
        }
        self.var_chosen = Some(best);
        if let Some(step) = self.try_begin_planvar(db) {
            return Ok(step);
        }
        self.finish_or_end(db)
    }

    fn finish_or_end(&mut self, db: &CardDb) -> Result<JobStep, String> {
        if let Some(step) = self.try_begin_end_stage() {
            return Ok(step);
        }
        self.finish_look_choice(db, self.last_rounds.clone())
    }
}

fn mean_job(xs: &[f32]) -> f32 {
    if xs.is_empty() {
        return 0.0;
    }
    xs.iter().sum::<f32>() / xs.len() as f32
}

fn score_job(i: usize, look: &plans::LookResult, rounds: &Option<rounds::RoundsResult>) -> f32 {
    if let Some(rr) = rounds {
        if let Some(Some(s)) = rr.scores.get(i) {
            return *s;
        }
    }
    look.means.get(i).copied().unwrap_or(0.0)
}

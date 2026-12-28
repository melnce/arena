//! Policy-network turn search (`pnet=`). One dealt world, `pk` walks, unique rows.
#![allow(clippy::too_many_arguments)]

use std::sync::Arc;

use crate::action::{acting_player, to_neutral, Action};
use crate::apply::{apply_known_legal, legal_actions};
use crate::db::CardDb;
use crate::determinize::{determinize_block_hand, OpenStats};
use crate::ids::PlayerId;
use crate::lethal::{forced_lethal_det, LethalVerdict};
use crate::policy::explain::{ChoosePath, DrawnExplain, ExplainRecord};
use crate::policy::fuse_guard::filter_cand_fuseguard;
use crate::policy::mix_seed;
use crate::policy::pnet::{ActionRow, PolicyNet};
use crate::policy::xrules::filter_cand_xrules_drops;
use crate::rng::{GameRng, Xoshiro256ss};
use crate::state::{Phase, State};

use super::{
    bot_turn_still_active, reset_eval_scratch, try_take_kill, useful_action, Deal, Info,
    SearchStats, WorldSearchResult, H0,
};

const MAX_WALK: u32 = 60;
const MASS_EPS: f32 = 1e-9;
/// Seeds of `psync`: order of the decks in the quick bot's own dealt world, dice of the drawn lines.
const PSYNC_ROOT_SALT: u64 = 0x51D;
const PSYNC_LINES_SALT: u64 = 0x51E;

struct Node {
    state: State,
    last: u32,
    actions: Vec<Action>,
    /// Index into this node's `legal_actions` of the first copy of each unique row.
    _legal_ix: Vec<usize>,
    p: Vec<f32>,
    r: Vec<f32>,
    children: Vec<Option<usize>>,
    /// `psync`: name of every action (kind, cards, number among equals) for its dice.
    keys: Vec<u64>,
}

pub(super) fn choose(
    h: &mut H0,
    db: &CardDb,
    state: &State,
    legal: &[Action],
    rng: &mut Xoshiro256ss,
) -> usize {
    h.last_value = None;
    h.last_path = None;
    h.last_line = None;
    reset_eval_scratch();
    h.bind_endpts_base(db, state, acting_player(state));
    h.stats.decisions += 1;
    let recording = h.explain_armed;
    if recording {
        h.explain = None;
    }
    if legal.len() <= 1 {
        h.last_path = Some(ChoosePath::SingleLegal);
        if recording {
            let mut rec =
                ExplainRecord::new(ChoosePath::SingleLegal, 0, h.node_cap, h.alloc_label());
            rec.chosen_index = 0;
            rec.tie_set = vec![0];
            h.stamp_explain_deal(&mut rec, None, state);
            h.explain = Some(rec);
        }
        return 0;
    }
    if matches!(state.phase, Phase::Mulligan { .. }) {
        let idx = h.choose_mulligan(db, state, legal, rng);
        h.last_path = Some(ChoosePath::Mulligan);
        if recording {
            let mut rec = ExplainRecord::new(ChoosePath::Mulligan, 0, h.node_cap, h.alloc_label());
            rec.chosen_index = idx;
            rec.tie_set = vec![idx];
            rec.mull = h.take_pending_mull_explain();
            h.stamp_explain_deal(&mut rec, None, state);
            h.explain = Some(rec);
        }
        return idx;
    }

    let net = h.pnet.clone().expect("pnet search");
    let me = acting_player(state);
    let mut cand: Vec<usize> = legal
        .iter()
        .enumerate()
        .filter(|(_, a)| useful_action(state, me, a, h.bpp1, h.bpp2))
        .map(|(i, _)| i)
        .collect();
    let fuse_dropped;
    (cand, fuse_dropped) = filter_cand_fuseguard(db, state, me, h.fuseguard, legal, cand);
    let xdrops;
    (cand, xdrops) = filter_cand_xrules_drops(state, me, h.xrules, legal, cand);
    h.stats.xrules_thestae1 += xdrops.thestae1;
    h.stats.xrules_pp4 += xdrops.pp4;
    h.stats.xrules_keep1 += xdrops.keep1;
    h.stats.xrules_combo3 += xdrops.combo3;
    h.stats.candidates += cand.len() as u64;
    if cand.is_empty() {
        h.last_path = Some(ChoosePath::SingleLegal);
        if recording {
            let mut rec =
                ExplainRecord::new(ChoosePath::SingleLegal, 0, h.node_cap, h.alloc_label());
            rec.chosen_index = 0;
            rec.tie_set = vec![0];
            rec.fuse_dropped = fuse_dropped;
            h.stamp_explain_deal(&mut rec, None, state);
            h.explain = Some(rec);
        }
        return 0;
    }
    if cand.len() == 1 {
        h.last_path = Some(ChoosePath::SingleLegal);
        if recording {
            let mut rec =
                ExplainRecord::new(ChoosePath::SingleLegal, 0, h.node_cap, h.alloc_label());
            rec.chosen_index = cand[0];
            rec.tie_set = vec![cand[0]];
            rec.fuse_dropped = fuse_dropped;
            h.stamp_explain_deal(&mut rec, None, state);
            h.explain = Some(rec);
        }
        return cand[0];
    }

    let k = 1u32;
    let (world_seeds, wbase_used, wbase_reused) = h.root_world_seeds(state, me, k, rng);
    let block = h.deal == Deal::Block && h.hread.is_none();
    let deal_seed = if block {
        if h.turn_stable_worlds() {
            let base = wbase_used.expect("turn-stable worlds require a base");
            let mut seed_rng = Xoshiro256ss::from_seed(base);
            seed_rng.next_u64();
            Some(seed_rng.next_u64())
        } else {
            Some(rng.next_u64())
        }
    } else {
        None
    };
    let seed = world_seeds[0];
    let mut open = OpenStats::default();
    let mut root_state = if h.info == Info::Open {
        let s = determinize_block_hand(
            state,
            me,
            seed,
            deal_seed.unwrap_or(0),
            0,
            h.info,
            Some(&mut open),
            block,
            h.hread_deal(),
            h.hand_deal(),
        );
        h.stats.open_hidden += u64::from(open.hidden);
        h.stats.open_hosts += u64::from(open.hosts);
        s
    } else {
        determinize_block_hand(
            state,
            me,
            seed,
            deal_seed.unwrap_or(0),
            0,
            h.info,
            None,
            block,
            h.hread_deal(),
            h.hand_deal(),
        )
    };
    h.stats.roots += 1;
    if h.psync > 0 {
        root_state.rng = GameRng::synced(mix_seed(seed, PSYNC_ROOT_SALT));
    }

    if h.tkill > 0
        && h.tknear == 0
        && matches!(
            state.phase,
            Phase::Main | Phase::Combat | Phase::Choice { .. }
        )
    {
        let mut dec_stats = super::SearchStats::default();
        if let Some((idx, path)) = try_take_kill(
            db,
            std::slice::from_ref(&root_state),
            legal,
            &cand,
            me,
            h.tkill,
            h.tkroll,
            &mut dec_stats,
        ) {
            h.stats.add(&dec_stats);
            h.last_value = Some(h.wv);
            h.last_path = Some(path);
            if recording {
                let mut rec = ExplainRecord::new(path, k, h.node_cap, h.alloc_label());
                rec.wbase = wbase_used;
                rec.wbase_reused = wbase_reused;
                rec.fuse_dropped = fuse_dropped;
                rec.chosen_index = idx;
                rec.tie_set = vec![idx];
                h.stamp_explain_deal(&mut rec, deal_seed, state);
                h.explain = Some(rec);
            }
            return idx;
        }
    }

    let last = h.pnet_last;
    let vocab = h.root_vocab(&root_state);
    let mut nodes: Vec<Node> = Vec::new();
    let root_id = make_node(&net, db, root_state, me, last, h, &vocab);
    nodes.push(root_id);

    let pk = h.pk.max(1);
    let mut best_v = f32::NEG_INFINITY;
    let mut best_line: Vec<Action> = Vec::new();
    let mut n_drawn = 0u32;
    let mut low = i32::MAX;
    let dice = (h.psync > 0).then(|| rng.next_u64());
    for walk in 0..pk {
        let mass: f32 = nodes[0]
            .p
            .iter()
            .zip(nodes[0].r.iter())
            .map(|(p, r)| p * r)
            .sum();
        if mass < MASS_EPS {
            break;
        }
        let greedy = walk == 0;
        let mut roll = Roll::of(dice, walk, rng);
        let (line, value, _, life) =
            walk_once(&mut nodes, 0, greedy, &mut roll, &net, db, h, me, &vocab);
        n_drawn += 1;
        low = low.min(life);
        if value > best_v {
            best_v = value;
            best_line = line;
        }
    }

    if h.tkill > 0
        && h.tknear > 0
        && best_v != f32::INFINITY
        && low <= h.tknear as i32
        && matches!(
            state.phase,
            Phase::Main | Phase::Combat | Phase::Choice { .. }
        )
    {
        let mut dec_stats = super::SearchStats::default();
        let verdict = forced_lethal_det(db, &nodes[0].state, h.tkill);
        account_det_kill(&mut dec_stats, &verdict);
        if let LethalVerdict::Lethal { line, .. } = verdict {
            if let Some(idx) = legal.iter().position(|a| a == &line[0]) {
                if cand.contains(&idx) {
                    dec_stats.own_solver_taken += 1;
                    h.stats.add(&dec_stats);
                    h.last_value = Some(h.wv);
                    h.last_path = Some(ChoosePath::TakeKill);
                    h.last_line = Some(line);
                    if recording {
                        let mut rec = ExplainRecord::new(
                            ChoosePath::TakeKill,
                            k,
                            h.node_cap,
                            h.alloc_label(),
                        );
                        rec.wbase = wbase_used;
                        rec.wbase_reused = wbase_reused;
                        rec.fuse_dropped = fuse_dropped;
                        rec.chosen_index = idx;
                        rec.tie_set = vec![idx];
                        h.stamp_explain_deal(&mut rec, deal_seed, state);
                        h.explain = Some(rec);
                    }
                    return idx;
                }
            }
            dec_stats.own_solver_rejected += 1;
        }
        h.stats.add(&dec_stats);
    }

    let first = best_line.first().cloned();
    let chosen = match first {
        Some(ref a) => legal.iter().position(|x| x == a).unwrap_or(cand[0]),
        None => cand[0],
    };
    h.last_value = Some(best_v);
    h.last_path = Some(ChoosePath::Drawn);
    h.last_line = if best_line.is_empty() {
        None
    } else {
        Some(best_line.clone())
    };
    if recording {
        let mut rec = ExplainRecord::new(ChoosePath::Drawn, k, h.node_cap, h.alloc_label());
        rec.wbase = wbase_used;
        rec.wbase_reused = wbase_reused;
        rec.fuse_dropped = fuse_dropped;
        rec.chosen_index = chosen;
        rec.tie_set = vec![chosen];
        rec.nodes = nodes.len() as u32;
        rec.drawn = Some(DrawnExplain {
            n: n_drawn,
            positions: nodes.len() as u32,
            value: best_v,
            line: best_line.iter().map(|a| to_neutral(state, a)).collect(),
        });
        h.stamp_explain_deal(&mut rec, deal_seed, state);
        h.explain = Some(rec);
    }
    chosen
}

fn make_node(
    net: &PolicyNet,
    db: &CardDb,
    state: State,
    me: PlayerId,
    last: u32,
    h: &H0,
    vocab: &[crate::card::CardId],
) -> Node {
    let ptemp = h.ptemp;
    let mut legal = legal_actions(db, &state);
    // As at the root of every search: never switch the bonus point off again, no fusion without effect.
    if legal.len() > 1 {
        let keep: Vec<usize> = (0..legal.len())
            .filter(|&i| useful_action(&state, me, &legal[i], h.bpp1, h.bpp2))
            .collect();
        let (keep, _) = filter_cand_fuseguard(db, &state, me, h.fuseguard, &legal, keep);
        if !keep.is_empty() && keep.len() < legal.len() {
            legal = keep.into_iter().map(|i| legal[i].clone()).collect();
        }
    }
    let (logits, rows, legal_ix, actions) =
        net.unique_rows_vocab(db, &state, me, last, &legal, vocab);
    let keys = if h.psync > 0 {
        action_keys(&rows)
    } else {
        Vec::new()
    };
    let p = softmax(&logits, ptemp);
    let n = actions.len();
    Node {
        state,
        last,
        actions,
        _legal_ix: legal_ix,
        p,
        r: vec![1.0; n],
        children: vec![None; n],
        keys,
    }
}

/// Names of the actions that do not depend on the rest of the position: kind and cards of the row,
/// and its number among rows with the same kind and cards.
fn action_keys(rows: &[ActionRow]) -> Vec<u64> {
    let name = |r: &ActionRow| (r.kind, r.c1, r.c2);
    rows.iter()
        .enumerate()
        .map(|(i, r)| {
            let same = rows[..i].iter().filter(|q| name(q) == name(r)).count() as u64;
            u64::from(r.kind) << 48 | u64::from(r.c1) << 32 | u64::from(r.c2) << 16 | same
        })
        .collect()
}

/// Dice of one drawn turn.
enum Roll<'a> {
    /// One number a step, in the order in which the steps come.
    Stream(&'a mut Xoshiro256ss),
    /// `psync`: noise named by the action, so that like positions get like turns.
    Named(u64),
}

impl<'a> Roll<'a> {
    fn of(dice: Option<u64>, walk: u32, rng: &'a mut Xoshiro256ss) -> Self {
        match dice {
            Some(base) => Self::Named(mix_seed(base, u64::from(walk))),
            None => Self::Stream(rng),
        }
    }

    /// Index drawn with probability `weights[i] / sum`: the largest `ln(weight)` + Gumbel noise.
    fn pick(&mut self, weights: &[f32], keys: &[u64], step: u32, by_step: bool) -> usize {
        let seed = match self {
            Self::Stream(rng) => return sample_weighted(rng, weights),
            Self::Named(d) => mix_seed(*d, if by_step { u64::from(step) } else { 0 }),
        };
        let mut best = (f64::NEG_INFINITY, 0usize);
        for (i, &w) in weights.iter().enumerate() {
            if w <= 0.0 {
                continue;
            }
            let u = ((mix_seed(seed, keys[i]) >> 11) as f64 + 0.5) / ((1u64 << 53) as f64);
            let g = f64::from(w).ln() - (-u.ln()).ln();
            if g > best.0 {
                best = (g, i);
            }
        }
        best.1
    }
}

fn softmax(logits: &[f32], temp: f32) -> Vec<f32> {
    if logits.is_empty() {
        return Vec::new();
    }
    let t = temp.max(1e-6);
    let max = logits.iter().copied().fold(f32::NEG_INFINITY, f32::max);
    let mut p: Vec<f32> = logits.iter().map(|l| ((l - max) / t).exp()).collect();
    let sum: f32 = p.iter().sum();
    if sum > 0.0 {
        for x in &mut p {
            *x /= sum;
        }
    } else {
        let n = p.len() as f32;
        p.fill(1.0 / n);
    }
    p
}

fn turn_over(state: &State, me: PlayerId) -> bool {
    !bot_turn_still_active(state, me)
        || state.winner.is_some()
        || matches!(state.phase, Phase::Terminal)
}

fn opp_leader_life(state: &State, me: PlayerId) -> i32 {
    state.player(me.opponent()).leader_defense
}

fn account_det_kill(stats: &mut SearchStats, verdict: &LethalVerdict) {
    stats.own_solver_calls += 1;
    let nodes = match verdict {
        LethalVerdict::Lethal { nodes, .. }
        | LethalVerdict::None { nodes }
        | LethalVerdict::Unknown { nodes } => *nodes,
    };
    stats.own_solver_nodes += u64::from(nodes);
    stats.own_solver_nodes_max = stats.own_solver_nodes_max.max(u64::from(nodes));
    match verdict {
        LethalVerdict::Lethal { .. } => stats.own_solver_found += 1,
        LethalVerdict::Unknown { .. } => stats.own_solver_unknown += 1,
        LethalVerdict::None { .. } => {}
    }
}

fn walk_once(
    nodes: &mut Vec<Node>,
    root: usize,
    greedy: bool,
    roll: &mut Roll<'_>,
    net: &Arc<PolicyNet>,
    db: &CardDb,
    h: &H0,
    me: PlayerId,
    vocab: &[crate::card::CardId],
) -> (Vec<Action>, f32, bool, i32) {
    let mut path: Vec<(usize, usize)> = Vec::new();
    let mut node = root;
    let mut line: Vec<Action> = Vec::new();
    let mut steps = 0u32;
    loop {
        if nodes[node].actions.is_empty() {
            break;
        }
        let weights: Vec<f32> = nodes[node]
            .p
            .iter()
            .zip(nodes[node].r.iter())
            .map(|(p, r)| p * r)
            .collect();
        let sum: f32 = weights.iter().sum();
        if sum <= 0.0 {
            break;
        }
        let j = if greedy {
            weights
                .iter()
                .enumerate()
                .max_by(|a, b| a.1.partial_cmp(b.1).unwrap_or(std::cmp::Ordering::Equal))
                .map(|(i, _)| i)
                .unwrap_or(0)
        } else {
            roll.pick(&weights, &nodes[node].keys, steps, h.psync == 1)
        };
        let a = nodes[node].actions[j].clone();
        line.push(a.clone());
        path.push((node, j));
        steps += 1;
        if let Some(ch) = nodes[node].children[j] {
            node = ch;
        } else {
            let last = net.acted(&nodes[node].state, me, &a, nodes[node].last);
            let mut next = nodes[node].state.clone();
            if apply_known_legal(db, &mut next, a).is_err() {
                break;
            }
            let finished = turn_over(&next, me);
            let over = finished || steps >= MAX_WALK;
            if over {
                let v = h.pnet_turn_value(db, &nodes[root].state, &next, me);
                bubble_r(nodes, &path);
                return (line, v, finished, opp_leader_life(&next, me));
            }
            let child = make_node(net, db, next, me, last, h, vocab);
            let id = nodes.len();
            nodes[node].children[j] = Some(id);
            nodes.push(child);
            node = id;
            continue;
        }
        let finished = turn_over(&nodes[node].state, me);
        let over = finished || steps >= MAX_WALK;
        if over {
            let v = h.pnet_turn_value(db, &nodes[root].state, &nodes[node].state, me);
            bubble_r(nodes, &path);
            return (line, v, finished, opp_leader_life(&nodes[node].state, me));
        }
    }
    let finished = turn_over(&nodes[node].state, me);
    let v = h.pnet_turn_value(db, &nodes[root].state, &nodes[node].state, me);
    bubble_r(nodes, &path);
    (line, v, finished, opp_leader_life(&nodes[node].state, me))
}

/// Walks of `choose` in a given world: finished turns with their values, best first (stable).
/// A line that ends the game counts; a line without `EndTurn` that hit the 60-action limit is left out.
pub(super) fn draw_lines(
    bot: &H0,
    db: &CardDb,
    root: &State,
    me: PlayerId,
    k: u32,
    seed: u64,
) -> Vec<(f32, Vec<Action>)> {
    let Some(net) = bot.pnet.clone() else {
        return Vec::new();
    };
    let mut rng = Xoshiro256ss::from_seed(seed);
    let vocab = bot.root_vocab(root);
    let mut nodes: Vec<Node> = vec![make_node(&net, db, root.clone(), me, 0, bot, &vocab)];
    let mut out: Vec<(f32, Vec<Action>)> = Vec::new();
    let dice = (bot.psync > 0).then(|| mix_seed(seed, PSYNC_LINES_SALT));
    for walk in 0..k.max(1) {
        let mass: f32 = nodes[0]
            .p
            .iter()
            .zip(nodes[0].r.iter())
            .map(|(p, r)| p * r)
            .sum();
        if mass < MASS_EPS {
            break;
        }
        let mut roll = Roll::of(dice, walk, &mut rng);
        let (line, value, finished, _) = walk_once(
            &mut nodes,
            0,
            walk == 0,
            &mut roll,
            &net,
            db,
            bot,
            me,
            &vocab,
        );
        if finished && !line.is_empty() {
            out.push((value, line));
        }
    }
    out.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap_or(std::cmp::Ordering::Equal));
    out
}

/// The drawn turns of one dealt world in the form of `search_world`:
/// for every first action the finished turn with the best value.
pub(super) fn draw_world(
    h: &H0,
    db: &CardDb,
    root: &State,
    r: usize,
    subset: &[Action],
    me: PlayerId,
) -> WorldSearchResult {
    let n_cand = subset.len();
    let mut out = WorldSearchResult {
        r,
        acc: vec![0.0; n_cand],
        n: vec![0; n_cand],
        worst: vec![f32::INFINITY; n_cand],
        best: vec![f32::NEG_INFINITY; n_cand],
        nodes_spent: 0,
        stats: SearchStats::default(),
        attempted: 0,
        skipped_worlds: 0,
        explain: Vec::new(),
        plan_pvs: vec![None; n_cand],
    };
    let net = h.pnet.clone().expect("pnet");
    let mut rng = Xoshiro256ss::from_seed(
        crate::snapshot::hash(root) ^ (r as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15),
    );
    let vocab = h.root_vocab(root);
    let mut nodes: Vec<Node> = vec![make_node(&net, db, root.clone(), me, 0, h, &vocab)];
    for walk in 0..h.pk.max(1) {
        let mass: f32 = nodes[0]
            .p
            .iter()
            .zip(nodes[0].r.iter())
            .map(|(p, r)| p * r)
            .sum();
        if mass < MASS_EPS {
            break;
        }
        let (line, value, finished, _) = walk_once(
            &mut nodes,
            0,
            walk == 0,
            &mut Roll::Stream(&mut rng),
            &net,
            db,
            h,
            me,
            &vocab,
        );
        if !finished {
            continue;
        }
        let Some(first) = line.first() else { break };
        let Some(j) = subset.iter().position(|a| a == first) else {
            continue;
        };
        let v = value.clamp(-h.wv, h.wv);
        out.attempted += 1;
        if v > out.best[j] {
            out.acc[j] = v;
            out.n[j] = 1;
            out.worst[j] = v;
            out.best[j] = v;
            out.plan_pvs[j] = Some(line);
        }
    }
    out.nodes_spent = nodes.len() as u32;
    out
}

fn bubble_r(nodes: &mut [Node], path: &[(usize, usize)]) {
    if path.is_empty() {
        return;
    }
    let &(leaf_n, leaf_j) = path.last().unwrap();
    nodes[leaf_n].r[leaf_j] = 0.0;
    for &(n, j) in path.iter().rev().skip(1) {
        if let Some(ch) = nodes[n].children[j] {
            let mass: f32 = nodes[ch]
                .p
                .iter()
                .zip(nodes[ch].r.iter())
                .map(|(p, r)| p * r)
                .sum();
            nodes[n].r[j] = mass;
        }
    }
}

fn sample_weighted(rng: &mut Xoshiro256ss, w: &[f32]) -> usize {
    let total: f64 = w.iter().map(|x| *x as f64).sum();
    if total <= 0.0 {
        return 0;
    }
    let u = (rng.next_u64() >> 11) as f64 / ((1u64 << 53) as f64);
    let t = u * total;
    let mut acc = 0.0f64;
    for (i, &wi) in w.iter().enumerate() {
        acc += wi as f64;
        if t < acc {
            return i;
        }
    }
    w.len() - 1
}

#[cfg(test)]
mod named_pick_tests {
    use super::{sample_weighted, Roll};
    use crate::policy::mix_seed;
    use crate::rng::Xoshiro256ss;

    fn chi2(obs: &[u64], n: u64, p: &[f64]) -> f64 {
        obs.iter()
            .zip(p)
            .map(|(&o, &pi)| {
                let e = n as f64 * pi;
                if e <= 0.0 {
                    0.0
                } else {
                    let d = o as f64 - e;
                    d * d / e
                }
            })
            .sum()
    }

    fn sample_named(weights: &[f32], n: u64) -> Vec<u64> {
        let keys: Vec<u64> = (0..weights.len() as u64).collect();
        let mut counts = vec![0u64; weights.len()];
        for i in 0..n {
            let mut roll = Roll::Named(mix_seed(0x51E, i));
            let j = roll.pick(weights, &keys, 0, true);
            counts[j] += 1;
        }
        counts
    }

    fn sample_stream(weights: &[f32], n: u64) -> Vec<u64> {
        let mut counts = vec![0u64; weights.len()];
        for i in 0..n {
            let mut rng = Xoshiro256ss::from_seed(i.wrapping_mul(0x9E37_79B9_7F4A_7C15));
            let j = sample_weighted(&mut rng, weights);
            counts[j] += 1;
        }
        counts
    }

    #[test]
    fn named_pick_matches_sample_weighted_distribution() {
        let n = 20_000u64;
        let cases: [(&[f32], Vec<f64>); 3] = [
            (&[1.0, 1.0, 1.0], vec![1.0 / 3.0, 1.0 / 3.0, 1.0 / 3.0]),
            (&[4.0, 1.0, 1.0], vec![4.0 / 6.0, 1.0 / 6.0, 1.0 / 6.0]),
            (&[1.0, 0.0, 2.0], vec![1.0 / 3.0, 0.0, 2.0 / 3.0]),
        ];
        for (w, p) in cases {
            let named = sample_named(w, n);
            let stream = sample_stream(w, n);
            assert_eq!(
                named[1] == 0,
                w[1] == 0.0,
                "zero weight {w:?} named={named:?}"
            );
            assert_eq!(
                stream[1] == 0,
                w[1] == 0.0,
                "zero weight {w:?} stream={stream:?}"
            );
            let p_live: Vec<f64> = p
                .iter()
                .enumerate()
                .filter(|(i, _)| w[*i] > 0.0)
                .map(|(_, &x)| x)
                .collect();
            let named_live: Vec<u64> = named
                .iter()
                .enumerate()
                .filter(|(i, _)| w[*i] > 0.0)
                .map(|(_, &c)| c)
                .collect();
            let stream_live: Vec<u64> = stream
                .iter()
                .enumerate()
                .filter(|(i, _)| w[*i] > 0.0)
                .map(|(_, &c)| c)
                .collect();
            let c_named = chi2(&named_live, n, &p_live);
            let c_stream = chi2(&stream_live, n, &p_live);
            assert!(
                c_named < 20.0,
                "named chi2={c_named} counts={named:?} weights={w:?}"
            );
            assert!(
                c_stream < 20.0,
                "stream chi2={c_stream} counts={stream:?} weights={w:?}"
            );
        }
    }
}

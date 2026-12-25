//! Policy-network turn search (`pnet=`). One dealt world, `pk` walks, unique rows.
#![allow(clippy::too_many_arguments)]

use std::sync::Arc;

use crate::action::{acting_player, to_neutral, Action};
use crate::apply::{apply_known_legal, legal_actions};
use crate::db::CardDb;
use crate::determinize::{determinize_block_hand, OpenStats};
use crate::ids::PlayerId;
use crate::policy::explain::{ChoosePath, DrawnExplain, ExplainRecord};
use crate::policy::fuse_guard::filter_cand_fuseguard;
use crate::policy::pnet::PolicyNet;
use crate::policy::xrules::filter_cand_xrules_drops;
use crate::rng::Xoshiro256ss;
use crate::state::{Phase, State};

use super::{
    bot_turn_still_active, reset_eval_scratch, try_take_kill, useful_action, Deal, Info, H0,
};

const MAX_WALK: u32 = 60;
const MASS_EPS: f32 = 1e-9;

struct Node {
    state: State,
    last: u32,
    actions: Vec<Action>,
    /// Index into this node's `legal_actions` of the first copy of each unique row.
    _legal_ix: Vec<usize>,
    p: Vec<f32>,
    r: Vec<f32>,
    children: Vec<Option<usize>>,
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
    let root_state = if h.info == Info::Open {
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

    if h.tkill > 0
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
    let mut nodes: Vec<Node> = Vec::new();
    let root_id = make_node(&net, db, &root_state, me, last, h.ptemp);
    nodes.push(root_id);

    let pk = h.pk.max(1);
    let mut best_v = f32::NEG_INFINITY;
    let mut best_line: Vec<Action> = Vec::new();
    let mut n_drawn = 0u32;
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
        let (line, value) = walk_once(&mut nodes, 0, greedy, rng, &net, db, h, me);
        n_drawn += 1;
        if value > best_v {
            best_v = value;
            best_line = line;
        }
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
    state: &State,
    me: PlayerId,
    last: u32,
    ptemp: f32,
) -> Node {
    let legal = legal_actions(db, state);
    let (logits, _rows, legal_ix, actions) = net.unique_rows(db, state, me, last, &legal);
    let p = softmax(&logits, ptemp);
    let n = actions.len();
    Node {
        state: state.clone(),
        last,
        actions,
        _legal_ix: legal_ix,
        p,
        r: vec![1.0; n],
        children: vec![None; n],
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
        for x in &mut p {
            *x = 1.0 / n;
        }
    }
    p
}

fn walk_once(
    nodes: &mut Vec<Node>,
    root: usize,
    greedy: bool,
    rng: &mut Xoshiro256ss,
    net: &Arc<PolicyNet>,
    db: &CardDb,
    h: &H0,
    me: PlayerId,
) -> (Vec<Action>, f32) {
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
            sample_weighted(rng, &weights)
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
            let over = !bot_turn_still_active(&next, me)
                || next.winner.is_some()
                || matches!(next.phase, Phase::Terminal)
                || steps >= MAX_WALK;
            if over {
                let v = h.pnet_turn_value(db, &nodes[root].state, &next, me);
                bubble_r(nodes, &path);
                return (line, v);
            }
            let child = make_node(net, db, &next, me, last, h.ptemp);
            let id = nodes.len();
            nodes[node].children[j] = Some(id);
            nodes.push(child);
            node = id;
            continue;
        }
        let over = !bot_turn_still_active(&nodes[node].state, me)
            || nodes[node].state.winner.is_some()
            || matches!(nodes[node].state.phase, Phase::Terminal)
            || steps >= MAX_WALK;
        if over {
            let v = h.pnet_turn_value(db, &nodes[root].state, &nodes[node].state, me);
            bubble_r(nodes, &path);
            return (line, v);
        }
    }
    let v = h.pnet_turn_value(db, &nodes[root].state, &nodes[node].state, me);
    bubble_r(nodes, &path);
    (line, v)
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

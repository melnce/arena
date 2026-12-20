//! Resample hidden cards according to an information regime.
//!
//! [`encode`](crate::encode::encode) is unchanged and still masks the
//! opponent's hand. [`Info`] governs what the **search** simulates, not
//! what the **leaf** observes. That separation is deliberate.

use std::collections::{BTreeMap, BTreeSet};

use crate::card::{CardId, CardKind};
use crate::hand::{pp_column, HandDeal};
use crate::ids::PlayerId;
use crate::rng::Xoshiro256ss;
use crate::state::{CardInstance, Phase, State, TurnEnd};

/// Distinct from the opponent-hand shuffle stream so the two sides do
/// not correlate under [`Info::Fair`].
const OWN_DECK_SEED_XOR: u64 = 0x9E37_79B9_7F4A_7C15;

/// Distinct from the root shuffle stream for hand-reading SIR candidates.
const HREAD_SEED_XOR: u64 = 0xC2B2_AE3D_27D4_EB4F;

/// Distinct from the root shuffle stream for weighted-hand uniforms.
const HAND_XOR: u64 = 0x85EB_CA77_C2B2_AE35;
/// Distinct from [`HAND_XOR`] so block `perm` and per-world jitter never
/// share a seed when the block index equals the world index (worlds 0, 1, …).
const HAND_JITTER_XOR: u64 = 0xC4CE_B9FE_1A85_EC53;
const MIX_GOLDEN: u64 = 0x9E37_79B9_7F4A_7C15;

/// Hand-reading deal weights (`hread=on` defaults).
pub const HREAD_EPS_FA: f32 = 0.15;
pub const HREAD_EPS_S: f32 = 0.5;
pub const HREAD_DELTA: f32 = 0.8;
pub const HREAD_M_DEFAULT: u32 = 256;

/// Opt-in hand-reading deal parameters (`hread` spec key).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HreadDeal {
    pub eps_fa: f32,
    pub eps_s: f32,
    pub delta: f32,
    pub m: u32,
}

/// How much hidden information a search root is allowed to know.
///
/// This is a search-time knob. [`crate::encode::encode`] still masks the
/// opponent's hand on every leaf; `info` does not change that.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Info {
    /// Deal the opponent only what the bot cannot rule out; own deck is
    /// shuffled (draws pick uniformly at random from the deck, so order
    /// does not affect which card is drawn).
    Open,
    /// A human with open decklists: opponent hand/deck resampled from the
    /// known pool; own deck shuffled (hand untouched). Draws are uniform
    /// random from the deck, so shuffling does not change draw outcomes.
    Fair,
    /// Opponent hand/deck resampled from the known pool; own side untouched.
    #[default]
    Draws,
    /// Hard-mode sparring: true hidden state (opponent hand and both decks'
    /// contents). Only the RNG is reseeded per root — future draws and
    /// random effects stay random.
    All,
}

/// Per-root counters for [`Info::Open`].
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct OpenStats {
    /// Unknown cards dealt from privately removed instances into hand or deck.
    pub hidden: u32,
    /// Revealed fuse hosts held fixed in the opponent hand.
    pub hosts: u32,
}

/// Clone `state` and resample the opponent's hand and deck from their known
/// remaining pool, consistent with `encode(state, perspective)`:
/// hand size is preserved, public tokens stay in hand, the rest are drawn
/// uniformly from the pool, leftover pool cards become the deck. Own side
/// is untouched. `State.rng` is reseeded from `seed`.
///
/// Field `clue_count` and player Engage-history flags
/// (`engaged_amulet_this_turn` / `engaged_clue_amulet_this_turn`) are public
/// and preserved by the state clone — they are not reshuffled or randomized.
///
/// This is the [`Info::Draws`] path and is bit-identical to the pre-`info`
/// function.
pub fn determinize(state: &State, perspective: PlayerId, seed: u64) -> State {
    determinize_with(state, perspective, seed, Info::Draws)
}

/// [`determinize`] with an explicit [`Info`] regime.
pub fn determinize_with(state: &State, perspective: PlayerId, seed: u64, info: Info) -> State {
    determinize_with_stats(state, perspective, seed, info, None)
}

/// Like [`determinize_with`], optionally recording [`OpenStats`] for
/// [`Info::Open`].
pub fn determinize_with_stats(
    state: &State,
    perspective: PlayerId,
    seed: u64,
    info: Info,
    open_stats: Option<&mut OpenStats>,
) -> State {
    determinize_block(
        state,
        perspective,
        seed,
        0,
        0,
        info,
        open_stats,
        false,
        None,
    )
}

/// Block-deal variant: one shared shuffle of the opponent's unknown pool
/// per decision; world `i` takes the `i`th consecutive block of `h` (or
/// `need`) cards. `deal_seed` is ignored when `block` is false.
#[allow(clippy::too_many_arguments)]
pub fn determinize_block(
    state: &State,
    perspective: PlayerId,
    root_seed: u64,
    deal_seed: u64,
    world: u32,
    info: Info,
    open_stats: Option<&mut OpenStats>,
    block: bool,
    hread: Option<HreadDeal>,
) -> State {
    determinize_block_hand(
        state,
        perspective,
        root_seed,
        deal_seed,
        world,
        info,
        open_stats,
        block,
        hread,
        None,
    )
}

/// [`determinize_block`] with an optional weighted opponent-hand table.
#[allow(clippy::too_many_arguments)]
pub fn determinize_block_hand(
    state: &State,
    perspective: PlayerId,
    root_seed: u64,
    deal_seed: u64,
    world: u32,
    info: Info,
    open_stats: Option<&mut OpenStats>,
    block: bool,
    hread: Option<HreadDeal>,
    hand: Option<HandDeal<'_>>,
) -> State {
    match info {
        Info::All => {
            let mut out = state.clone();
            out.rng.reseed(root_seed);
            out
        }
        Info::Draws => {
            determinize_draws_impl(state, perspective, root_seed, deal_seed, world, block, hand)
        }
        Info::Fair => {
            let mut out = determinize_draws_impl(
                state,
                perspective,
                root_seed,
                deal_seed,
                world,
                block,
                hand,
            );
            resample_own_deck(&mut out, perspective, root_seed ^ OWN_DECK_SEED_XOR);
            out
        }
        Info::Open => determinize_open_impl(
            state,
            perspective,
            root_seed,
            deal_seed,
            world,
            open_stats,
            block,
            hread,
            hand,
        ),
    }
}

#[allow(clippy::too_many_arguments)]
fn determinize_open_impl(
    state: &State,
    perspective: PlayerId,
    root_seed: u64,
    deal_seed: u64,
    world: u32,
    open_stats: Option<&mut OpenStats>,
    block: bool,
    hread: Option<HreadDeal>,
    hand: Option<HandDeal<'_>>,
) -> State {
    let mut out = state.clone();
    out.rng.reseed(root_seed);
    resample_own_deck(&mut out, perspective, root_seed ^ OWN_DECK_SEED_XOR);
    let stats = determinize_open_opponent(
        &mut out,
        perspective,
        root_seed,
        deal_seed,
        world,
        block,
        hread,
        hand,
    );
    if let Some(s) = open_stats {
        *s = stats;
    }
    out.rng.reseed(root_seed);
    out
}

#[derive(Clone, Copy)]
enum HiddenZone {
    Cemetery,
    Banished,
}

#[derive(Clone)]
struct HiddenSlot {
    inst: CardInstance,
    zone: HiddenZone,
    index: usize,
}

#[allow(clippy::too_many_arguments)]
fn determinize_open_opponent(
    out: &mut State,
    perspective: PlayerId,
    root_seed: u64,
    deal_seed: u64,
    world: u32,
    block: bool,
    hread: Option<HreadDeal>,
    hand: Option<HandDeal<'_>>,
) -> OpenStats {
    let opp = perspective.opponent();
    out.player_mut(opp).hidden_cemetery_restores.clear();
    let (_, additions) = out.player(opp).derive_public_knowledge();
    let mut add_left = counts(&additions);

    let opp_hand = std::mem::take(&mut out.player_mut(opp).hand);
    let deck = std::mem::take(&mut out.player_mut(opp).deck);

    let mut fixed = Vec::new();
    let mut unknown_hand = Vec::new();
    let mut hosts = 0u32;
    for inst in opp_hand {
        if inst.flags.was_fused {
            fixed.push(inst);
            hosts += 1;
        } else if take_one(&mut add_left, inst.card) {
            fixed.push(inst);
        } else {
            unknown_hand.push(inst);
        }
    }

    let h = unknown_hand.len();
    let d = deck.len();

    let hidden_ids = out.player(opp).hidden_removals.clone();
    let mut seen_ids = BTreeSet::new();
    let mut cemetery_hits: Vec<(usize, u32)> = Vec::new();
    let mut banished_hits: Vec<(usize, u32)> = Vec::new();
    for &id in &hidden_ids {
        if !seen_ids.insert(id) {
            continue;
        }
        if let Some(i) = out.player(opp).cemetery.iter().position(|c| c.id == id) {
            cemetery_hits.push((i, id));
        } else if let Some(i) = out.player(opp).banished.iter().position(|c| c.id == id) {
            banished_hits.push((i, id));
        }
    }
    let mut hidden_slots = Vec::new();
    cemetery_hits.sort_by_key(|hit| std::cmp::Reverse(hit.0));
    for (index, id) in cemetery_hits {
        let Some(pos) = out.player(opp).cemetery.iter().position(|c| c.id == id) else {
            continue;
        };
        let inst = out.player_mut(opp).cemetery.remove(pos);
        hidden_slots.push(HiddenSlot {
            inst,
            zone: HiddenZone::Cemetery,
            index,
        });
    }
    banished_hits.sort_by_key(|hit| std::cmp::Reverse(hit.0));
    for (index, id) in banished_hits {
        let Some(pos) = out.player(opp).banished.iter().position(|c| c.id == id) else {
            continue;
        };
        let inst = out.player_mut(opp).banished.remove(pos);
        hidden_slots.push(HiddenSlot {
            inst,
            zone: HiddenZone::Banished,
            index,
        });
    }

    let r_ids: BTreeSet<u32> = hidden_slots.iter().map(|s| s.inst.id).collect();
    let hidden_meta: Vec<(u32, HiddenZone, usize)> = hidden_slots
        .iter()
        .map(|s| (s.inst.id, s.zone, s.index))
        .collect();

    let slot_hand_since: Vec<u32> = unknown_hand.iter().map(|i| i.hand_since).collect();
    let turn_ends = out.player(opp).turn_ends.clone();

    let mut pool = unknown_hand;
    pool.extend(deck);
    for slot in hidden_slots {
        pool.push(slot.inst);
    }
    canon_sort(&mut pool);

    let effective_block = block && hread.is_none();
    let mulligan = matches!(out.phase, Phase::Mulligan { .. });
    let take = h.min(pool.len());
    let weighted = hand.is_some() && hread.is_none() && !mulligan && take > 0 && take < pool.len();
    let mut block_deal_ran = false;
    let mut hidden_drawn = 0u32;
    if let Some(hd) = hread {
        if h > 0 {
            pool = hread_deal_pool(&pool, h, &slot_hand_since, &turn_ends, root_seed, hd);
        } else if effective_block {
            let mut rng = Xoshiro256ss::from_seed(deal_seed);
            shuffle(&mut pool, &mut rng);
            if !pool.is_empty() {
                let n = pool.len();
                pool.rotate_left((world as usize * h) % n);
            }
            block_deal_ran = true;
        } else {
            let mut rng = Xoshiro256ss::from_seed(root_seed);
            shuffle(&mut pool, &mut rng);
        }
    } else if weighted {
        let hd = hand.expect("weighted");
        let pp_src = if hd.opts.use_own_pp {
            out.player(perspective).pp_max
        } else {
            out.player(opp).pp_max
        };
        let col = pp_column(pp_src);
        let log_w: Vec<f64> = pool
            .iter()
            .map(|inst| {
                let mut lw = hd.table.log_weight(inst.card, inst.base_cost, col);
                if hd.opts.invert {
                    lw = -lw;
                }
                lw
            })
            .collect();
        let picked = sample_weighted_combo(
            &log_w,
            take,
            root_seed,
            deal_seed,
            world,
            effective_block,
            hd.opts.perm_per_world,
        );
        let mut rest = Vec::with_capacity(pool.len() - take);
        let mut dealt_n = 0usize;
        for (inst, keep) in pool.into_iter().zip(picked) {
            if keep {
                if r_ids.contains(&inst.id) {
                    hidden_drawn += 1;
                }
                let mut dealt = inst;
                if dealt_n < slot_hand_since.len() {
                    dealt.hand_since = slot_hand_since[dealt_n];
                }
                fixed.push(dealt);
                dealt_n += 1;
            } else {
                rest.push(inst);
            }
        }
        pool = rest;
        block_deal_ran = true;
    } else if effective_block {
        let mut rng = Xoshiro256ss::from_seed(deal_seed);
        shuffle(&mut pool, &mut rng);
        if !pool.is_empty() {
            let n = pool.len();
            pool.rotate_left((world as usize * h) % n);
        }
        block_deal_ran = true;
    } else {
        let mut rng = Xoshiro256ss::from_seed(root_seed);
        shuffle(&mut pool, &mut rng);
    }

    if !weighted {
        for (s, inst) in pool.drain(..h.min(pool.len())).enumerate() {
            if r_ids.contains(&inst.id) {
                hidden_drawn += 1;
            }
            let mut dealt = inst;
            if s < slot_hand_since.len() {
                dealt.hand_since = slot_hand_since[s];
            }
            fixed.push(dealt);
        }
    }
    out.player_mut(opp).hand = fixed.into();

    if block_deal_ran {
        let mut rng = Xoshiro256ss::from_seed(root_seed);
        shuffle(&mut pool, &mut rng);
    }

    let mut new_deck = Vec::with_capacity(d);
    for inst in pool.drain(..d.min(pool.len())) {
        if r_ids.contains(&inst.id) {
            hidden_drawn += 1;
        }
        new_deck.push(inst);
    }
    out.player_mut(opp).deck = new_deck.into();

    let mut slots: Vec<(HiddenZone, usize)> = hidden_meta
        .iter()
        .map(|(_, zone, index)| (*zone, *index))
        .collect();
    slots.sort_by_key(|(zone, index)| {
        let z = match zone {
            HiddenZone::Cemetery => 0u8,
            HiddenZone::Banished => 1,
        };
        (z, *index)
    });
    let mut cemetery_restores: Vec<(usize, CardInstance)> = Vec::new();
    let mut banished_restores: Vec<(usize, CardInstance)> = Vec::new();
    for (inst, (zone, index)) in pool.into_iter().zip(slots.iter()) {
        match zone {
            HiddenZone::Cemetery => {
                out.player_mut(opp).hidden_cemetery_restores.push(inst.id);
                cemetery_restores.push((*index, inst));
            }
            HiddenZone::Banished => banished_restores.push((*index, inst)),
        }
    }
    cemetery_restores.sort_by_key(|(i, _)| *i);
    banished_restores.sort_by_key(|(i, _)| *i);
    for (i, inst) in cemetery_restores {
        out.player_mut(opp).cemetery.insert(i, inst);
    }
    for (i, inst) in banished_restores {
        out.player_mut(opp).banished.insert(i, inst);
    }

    OpenStats {
        hidden: hidden_drawn,
        hosts,
    }
}

fn determinize_draws_impl(
    state: &State,
    perspective: PlayerId,
    root_seed: u64,
    deal_seed: u64,
    world: u32,
    block: bool,
    hand: Option<HandDeal<'_>>,
) -> State {
    let mut out = state.clone();
    out.rng.reseed(root_seed);
    let opp = perspective.opponent();
    let hand_size = out.player(opp).hand.len();
    let (_, additions) = out.player(opp).derive_public_knowledge();
    let mut add_left = counts(&additions);

    let mut hand_zone = std::mem::take(&mut out.player_mut(opp).hand);
    let mut deck = std::mem::take(&mut out.player_mut(opp).deck);
    // Instance order is not information; sort so the same multiset + seed
    // yields the same deal (needed so H0's roots are observation-stable).
    canon_sort(&mut hand_zone);
    canon_sort(&mut deck);
    let mut stay = Vec::new();
    let mut rest = Vec::new();
    for inst in hand_zone {
        if take_one(&mut add_left, inst.card) {
            stay.push(inst);
        } else {
            rest.push(inst);
        }
    }
    rest.extend(deck);
    canon_sort(&mut stay);
    canon_sort(&mut rest);

    let need = hand_size.saturating_sub(stay.len());
    let mulligan = matches!(state.phase, Phase::Mulligan { .. });
    let take = need.min(rest.len());
    let weighted = hand.is_some() && !mulligan && take > 0 && take < rest.len();
    if weighted {
        let hd = hand.expect("weighted");
        let pp_src = if hd.opts.use_own_pp {
            out.player(perspective).pp_max
        } else {
            out.player(opp).pp_max
        };
        let col = pp_column(pp_src);
        let log_w: Vec<f64> = rest
            .iter()
            .map(|inst| {
                let mut lw = hd.table.log_weight(inst.card, inst.base_cost, col);
                if hd.opts.invert {
                    lw = -lw;
                }
                lw
            })
            .collect();
        let picked = sample_weighted_combo(
            &log_w,
            take,
            root_seed,
            deal_seed,
            world,
            block,
            hd.opts.perm_per_world,
        );
        let mut deck_rest = Vec::with_capacity(rest.len() - take);
        for (inst, keep) in rest.into_iter().zip(picked) {
            if keep {
                stay.push(inst);
            } else {
                deck_rest.push(inst);
            }
        }
        let mut rng = Xoshiro256ss::from_seed(root_seed);
        shuffle(&mut deck_rest, &mut rng);
        out.player_mut(opp).hand = stay.into();
        out.player_mut(opp).deck = deck_rest.into();
        return out;
    }
    if block {
        let mut rng = Xoshiro256ss::from_seed(deal_seed);
        shuffle(&mut rest, &mut rng);
        if !rest.is_empty() {
            let n = rest.len();
            rest.rotate_left((world as usize * need) % n);
        }
    } else {
        let mut rng = Xoshiro256ss::from_seed(root_seed);
        shuffle(&mut rest, &mut rng);
    }

    stay.extend(rest.drain(..take));
    if block {
        let mut rng = Xoshiro256ss::from_seed(root_seed);
        shuffle(&mut rest, &mut rng);
    }
    out.player_mut(opp).hand = stay.into();
    out.player_mut(opp).deck = rest.into();
    out
}

/// Canon-sort then shuffle the perspective player's deck. Hand is not
/// touched. Draws pick uniformly at random from the deck, so this shuffle
/// does not change which card is drawn — it only varies the stored order.
fn resample_own_deck(out: &mut State, perspective: PlayerId, seed: u64) {
    let mut deck = std::mem::take(&mut out.player_mut(perspective).deck);
    canon_sort(&mut deck);
    let mut rng = Xoshiro256ss::from_seed(seed);
    shuffle(&mut deck, &mut rng);
    out.player_mut(perspective).deck = deck;
}

fn counts(ids: &[CardId]) -> BTreeMap<CardId, u32> {
    let mut m = BTreeMap::new();
    for id in ids {
        *m.entry(*id).or_insert(0) += 1;
    }
    m
}

fn take_one(m: &mut BTreeMap<CardId, u32>, id: CardId) -> bool {
    match m.get_mut(&id) {
        Some(n) if *n > 0 => {
            *n -= 1;
            true
        }
        _ => false,
    }
}

fn canon_sort(items: &mut [CardInstance]) {
    items.sort_by(|a, b| a.card.cmp(&b.card).then(a.id.cmp(&b.id)));
}

fn shuffle<T>(items: &mut [T], rng: &mut Xoshiro256ss) {
    if items.len() < 2 {
        return;
    }
    for i in (1..items.len()).rev() {
        let j = rng.gen_range((i + 1) as u32) as usize;
        items.swap(i, j);
    }
}

fn hread_factor(card: &CardInstance, te: &TurnEnd, eps_fa: f32, eps_s: f32, delta: f32) -> f32 {
    let cost = card.base_cost;
    if cost <= te.unspent {
        let playable = card.kind != CardKind::Follower || !te.board_full;
        if playable {
            return match card.kind {
                CardKind::Spell => eps_s,
                CardKind::Follower | CardKind::Amulet => eps_fa,
            };
        }
    }
    if cost <= te.pp_max {
        delta
    } else {
        1.0
    }
}

fn hread_slot_log_weight(
    card: &CardInstance,
    hand_since: u32,
    turn_ends: &[TurnEnd],
    eps_fa: f32,
    eps_s: f32,
    delta: f32,
) -> f32 {
    let mut log_w = 0.0f32;
    for te in turn_ends.iter().skip(hand_since as usize) {
        let f = hread_factor(card, te, eps_fa, eps_s, delta);
        if f != 1.0 {
            log_w += f.ln();
        }
    }
    log_w
}

fn hread_perm_log_weight_indices(perm: &[usize], h: usize, slot_card_log_w: &[Vec<f32>]) -> f32 {
    let mut log_w = 0.0f32;
    for s in 0..h.min(perm.len()).min(slot_card_log_w.len()) {
        log_w += slot_card_log_w[s][perm[s]];
    }
    log_w
}

fn weighted_pick(log_weights: &[f32], rng: &mut Xoshiro256ss) -> usize {
    if log_weights.is_empty() {
        return 0;
    }
    let max_log = log_weights
        .iter()
        .copied()
        .fold(f32::NEG_INFINITY, f32::max);
    let mut weights = Vec::with_capacity(log_weights.len());
    let mut sum = 0.0f64;
    for lw in log_weights {
        let w = (lw - max_log).exp() as f64;
        weights.push(w);
        sum += w;
    }
    if sum <= 0.0 {
        return rng.gen_range(log_weights.len() as u32) as usize;
    }
    let u = (rng.next_u64() as f64) / (u64::MAX as f64) * sum;
    let mut acc = 0.0f64;
    for (i, w) in weights.iter().enumerate() {
        acc += *w;
        if u < acc {
            return i;
        }
    }
    weights.len() - 1
}

fn hread_deal_pool(
    pool: &[CardInstance],
    h: usize,
    slot_hand_since: &[u32],
    turn_ends: &[TurnEnd],
    root_seed: u64,
    hd: HreadDeal,
) -> Vec<CardInstance> {
    assert!(h > 0);
    let n = pool.len();
    if n == 0 {
        return Vec::new();
    }
    let slots = h.min(slot_hand_since.len());
    let mut slot_card_log_w = vec![vec![0.0f32; n]; slots];
    for s in 0..slots {
        for p in 0..n {
            slot_card_log_w[s][p] = hread_slot_log_weight(
                &pool[p],
                slot_hand_since[s],
                turn_ends,
                hd.eps_fa,
                hd.eps_s,
                hd.delta,
            );
        }
    }
    let m = hd.m.max(1) as usize;
    let mut rng = Xoshiro256ss::from_seed(root_seed ^ HREAD_SEED_XOR);
    let mut log_weights = Vec::with_capacity(m);
    let mut perm_indices = Vec::with_capacity(m);
    for _ in 0..m {
        let mut indices: Vec<usize> = (0..n).collect();
        shuffle(&mut indices, &mut rng);
        log_weights.push(hread_perm_log_weight_indices(&indices, h, &slot_card_log_w));
        perm_indices.push(indices);
    }
    let pick = weighted_pick(&log_weights, &mut rng);
    perm_indices[pick]
        .iter()
        .map(|&p| pool[p].clone())
        .collect()
}

fn mix2(a: u64, b: u64) -> u64 {
    a.wrapping_mul(MIX_GOLDEN).wrapping_add(b)
}

fn mix4(a: u64, b: u64, c: u64, d: u64) -> u64 {
    mix2(mix2(mix2(a, b), c), d)
}

fn unit01(rng: &mut Xoshiro256ss) -> f64 {
    (rng.next_u64() as f64) / ((u64::MAX as f64) + 1.0)
}

fn perm8(rng: &mut Xoshiro256ss) -> [u8; 8] {
    let mut p = [0u8, 1, 2, 3, 4, 5, 6, 7];
    for i in (1..8).rev() {
        let j = rng.gen_range((i + 1) as u32) as usize;
        p.swap(i, j);
    }
    p
}

fn combo_suffix(w: &[f64], m: usize) -> Vec<Vec<f64>> {
    let n = w.len();
    let mut e = vec![vec![0.0f64; m + 1]; n + 1];
    e[n][0] = 1.0;
    for i in (0..n).rev() {
        e[i][0] = e[i + 1][0];
        let hi = m.min(n - i);
        for j in 1..=hi {
            e[i][j] = e[i + 1][j] + w[i] * e[i + 1][j - 1];
        }
    }
    e
}

fn shifted_weights(log_w: &[f64]) -> Vec<f64> {
    let max_log = log_w.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    log_w
        .iter()
        .map(|&lw| {
            if !lw.is_finite() {
                0.0
            } else {
                (lw - max_log).exp()
            }
        })
        .collect()
}

/// Exact P(card i is among the `m` drawn) under product-of-weights sampling.
pub fn weighted_hand_inclusion_probs(log_w: &[f64], m: usize) -> Vec<f64> {
    let n = log_w.len();
    if n == 0 {
        return Vec::new();
    }
    let w = shifted_weights(log_w);
    let e = combo_suffix(&w, m);
    let total = e[0][m];
    if total <= 0.0 || m == 0 {
        return vec![0.0; n];
    }
    let mut f = vec![0.0f64; m + 1];
    f[0] = 1.0;
    let mut out = vec![0.0f64; n];
    for i in 0..n {
        let mut acc = 0.0;
        for k in 0..m {
            acc += f[k] * w[i] * e[i + 1][m - 1 - k];
        }
        out[i] = acc / total;
        let mut nf = vec![0.0f64; m + 1];
        nf[0] = f[0];
        for j in 1..=m {
            nf[j] = f[j] + w[i] * f[j - 1];
        }
        f = nf;
    }
    out
}

fn sample_weighted_combo(
    log_w: &[f64],
    m: usize,
    root_seed: u64,
    deal_seed: u64,
    world: u32,
    block: bool,
    perm_per_world: bool,
) -> Vec<bool> {
    let n = log_w.len();
    let mut picked = vec![false; n];
    if m == 0 || n == 0 {
        return picked;
    }
    if m >= n {
        return vec![true; n];
    }
    let w = shifted_weights(log_w);
    let e = combo_suffix(&w, m);
    let mut indep_rng = if block {
        None
    } else {
        Some(Xoshiro256ss::from_seed(root_seed ^ HAND_XOR))
    };
    let mut j = m;
    for i in 0..n {
        if j == 0 {
            break;
        }
        if n - i == j {
            picked[i..n].fill(true);
            break;
        }
        let denom = e[i][j];
        let numer = w[i] * e[i + 1][j - 1];
        let p = if denom > 0.0 {
            (numer / denom).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let u = if block {
            let b = world / 8;
            let q = (world % 8) as usize;
            let perm_key = if perm_per_world { world } else { b };
            let mut perm_rng =
                Xoshiro256ss::from_seed(mix4(deal_seed, HAND_XOR, i as u64, u64::from(perm_key)));
            let perm = perm8(&mut perm_rng);
            let mut jitter_rng = Xoshiro256ss::from_seed(mix4(
                deal_seed,
                HAND_JITTER_XOR,
                i as u64,
                u64::from(world),
            ));
            let jitter = unit01(&mut jitter_rng);
            (f64::from(perm[q]) + jitter) / 8.0
        } else {
            unit01(indep_rng.as_mut().expect("indep rng"))
        };
        if u < p {
            picked[i] = true;
            j -= 1;
        }
    }
    picked
}

//! One search per own turn; distinct plans compared in freshly dealt worlds (`plans>`0).
#![allow(clippy::too_many_arguments)]

use super::super::{
    root_agg_spread, search_or_draw_world, useful_action, Deal, SearchStats, WorldSearchResult, H0,
};
use super::bestof::{bot_plan_view_key, mix_seed, own_turn_bot_decision};
use super::planvar;
use super::roundend;
use super::rounds;
use crate::action::{acting_player, to_neutral, Action};
use crate::apply::{apply, legal_actions};
use crate::db::CardDb;
use crate::determinize::determinize_block_hand;
use crate::ids::PlayerId;
use crate::policy::explain::{
    actions_to_neutral, ChoosePath, ExplainRecord, PlanCandExplain, PlansExplain,
};
use crate::policy::fuse_guard::filter_cand_fuseguard;
use crate::policy::xrules::filter_cand_xrules_drops;
use crate::rng::Xoshiro256ss;
use crate::state::{Phase, State};
use crate::trace::NeutralAction;
use std::cell::{Cell, RefCell};
use std::collections::HashMap;

#[allow(dead_code)]
pub const DEFAULT_PLANW: u32 = 24;
#[allow(dead_code)]
pub const DEFAULT_PLANIN: f32 = 12.0;
const LOOK_BATCH: u32 = 4;
const MERGE_WORLDS: u32 = 4;
const FINISH_CAP: u32 = 20;
const EXTREME: f32 = 70.0;
const CARRIED_SLACK: f32 = 1.0;
pub(crate) const PRUNE_K: f32 = 1.5;
const PLANFIRST_CAP: usize = 48;
const PLANVAR_NEW_CAP: usize = 160;
const PLANFIRST_SALT: u64 = 0x7000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum PlanSrc {
    Search,
    Bonus,
    First,
    Pol,
    Var(u8),
    Carried,
    Open,
}

impl PlanSrc {
    fn label(self) -> Option<&'static str> {
        Some(match self {
            Self::Search => "search",
            Self::Bonus => "bonus",
            Self::First => "first",
            Self::Pol => "pol",
            Self::Var(1) => "var1",
            Self::Var(2) => "var2",
            Self::Var(3) => "var3",
            Self::Var(4) => "var4",
            Self::Var(_) => "var1",
            Self::Carried => "carried",
            Self::Open => "open",
        })
    }
}

#[derive(Clone, Debug)]
pub struct PlanStep {
    pub view_key: u64,
    pub action: Action,
}

#[derive(Clone, Debug)]
struct ActivePlan {
    judged_value: f32,
    steps: Vec<PlanStep>,
    step_ix: usize,
}

#[derive(Clone, Debug)]
pub struct PlansRuntime {
    turn: u32,
    active: PlayerId,
    me: PlayerId,
    plan: Option<ActivePlan>,
    carried: Option<Vec<Action>>,
    last_explain: Option<PlansExplain>,
    last_pairs: Vec<PlanPair>,
    last_plan_seed: u64,
    pub last_search_action: Option<Action>,
    pub(crate) kills: rounds::KillState,
}

impl Default for PlansRuntime {
    fn default() -> Self {
        Self {
            turn: 0,
            active: PlayerId::A,
            me: PlayerId::A,
            plan: None,
            carried: None,
            last_explain: None,
            last_pairs: Vec::new(),
            last_plan_seed: 0,
            last_search_action: None,
            kills: Default::default(),
        }
    }
}

impl PlansRuntime {
    fn sync_turn(&mut self, state: &State, me: PlayerId) {
        if self.turn != state.turn
            || self.active != state.active
            || self.me != me
            || state.winner.is_some()
            || matches!(state.phase, Phase::Terminal)
        {
            self.plan = None;
            self.carried = None;
            self.last_explain = None;
            self.last_pairs.clear();
            self.last_plan_seed = 0;
            self.last_search_action = None;
            self.turn = state.turn;
            self.active = state.active;
            self.me = me;
        }
    }

    pub fn drop_plan(&mut self) {
        self.plan = None;
        self.carried = None;
    }

    pub fn last_pairs(&self) -> &[PlanPair] {
        &self.last_pairs
    }

    pub fn last_plan_seed(&self) -> u64 {
        self.last_plan_seed
    }

    pub fn last_explain(&self) -> Option<&PlansExplain> {
        self.last_explain.as_ref()
    }

    pub fn remaining_steps(&self) -> Vec<(u64, Action)> {
        match &self.plan {
            Some(p) if p.step_ix < p.steps.len() => p.steps[p.step_ix..]
                .iter()
                .map(|s| (s.view_key, s.action.clone()))
                .collect(),
            _ => Vec::new(),
        }
    }
}

#[derive(Clone, Debug)]
pub struct PlanPair {
    pub j: usize,
    pub r: u32,
    pub root_agg: f32,
    pub actions: Vec<Action>,
}

#[derive(Clone, Debug)]
pub(crate) struct Cand {
    score: f32,
    j: usize,
    r: u32,
    worlds: u32,
    pub(crate) actions: Vec<Action>,
    pub(crate) carried: bool,
    src: PlanSrc,
    pub(crate) parent: Option<usize>,
    /// The whole line that an open line was cut from (`planopen`).
    whole: Option<Vec<Action>>,
}

#[derive(Clone, Debug)]
pub(crate) struct LookResult {
    pub chosen: usize,
    pub means: Vec<f32>,
    pub counts: Vec<u32>,
    pub live: Vec<usize>,
    pub adapted: Vec<u32>,
    pub values: Vec<Vec<f32>>,
}

/// Is the value of the search final (no further lines, no race)? With `lostrace` a lost one is not:
/// the search may have overlooked the way out.
pub(super) fn settled(h: &H0, v: f32) -> bool {
    v >= EXTREME || (v <= -EXTREME && !h.lostrace)
}

/// Bot's own actions of a line up to and including `EndTurn`; `None` if the line
/// never ends the turn.
pub fn own_part(actions: &[Action]) -> Option<Vec<Action>> {
    let mut out = Vec::new();
    for a in actions {
        out.push(a.clone());
        if matches!(a, Action::EndTurn) {
            return Some(out);
        }
    }
    None
}

fn action_key(a: &Action) -> String {
    format!("{a:?}")
}

fn plan_multiset_key(actions: &[Action]) -> String {
    let mut keys: Vec<String> = actions.iter().map(action_key).collect();
    keys.sort();
    keys.join("\n")
}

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

fn is_mainish(phase: &Phase) -> bool {
    matches!(phase, Phase::Main | Phase::Combat)
}

/// Apply a plan to a dealt world. Returns `(view_key, action)` for every action
/// that was really applied (including forced first-legal substitutions and the
/// end-of-turn cleanup).
pub fn apply_plan(
    db: &CardDb,
    pos: &mut State,
    plan: &[Action],
    me: PlayerId,
    illegal_ends: bool,
) -> Vec<(u64, Action)> {
    let turn = pos.turn;
    let mut applied = Vec::new();
    for m in plan {
        if pos.winner.is_some() || matches!(pos.phase, Phase::Terminal) {
            return applied;
        }
        if acting_player(pos) != me || pos.turn != turn {
            return applied;
        }
        let legal = legal_actions(db, pos);
        if legal.is_empty() {
            return applied;
        }
        if let Some(ix) = legal.iter().position(|a| a == m) {
            let key = bot_plan_view_key(pos, me);
            let a = legal[ix].clone();
            if apply(db, pos, a.clone()).is_err() {
                return applied;
            }
            applied.push((key, a));
            continue;
        }
        if illegal_ends {
            if let Some(et) = legal.iter().find(|a| matches!(a, Action::EndTurn)).cloned() {
                let key = bot_plan_view_key(pos, me);
                if apply(db, pos, et.clone()).is_ok() {
                    applied.push((key, et));
                }
            }
            return applied;
        }
        let has_end = legal.iter().any(|a| matches!(a, Action::EndTurn));
        if !is_mainish(&pos.phase) && !has_end {
            let key = bot_plan_view_key(pos, me);
            let a = legal[0].clone();
            if apply(db, pos, a.clone()).is_err() {
                return applied;
            }
            applied.push((key, a));
        }
    }
    let mut n = 0u32;
    while !pos.winner.is_some()
        && !matches!(pos.phase, Phase::Terminal)
        && acting_player(pos) == me
        && pos.turn == turn
        && n < FINISH_CAP
    {
        let legal = legal_actions(db, pos);
        if legal.is_empty() {
            break;
        }
        let a = legal
            .iter()
            .find(|x| matches!(x, Action::EndTurn))
            .cloned()
            .unwrap_or_else(|| legal[0].clone());
        let key = bot_plan_view_key(pos, me);
        if apply(db, pos, a.clone()).is_err() {
            break;
        }
        applied.push((key, a));
        n += 1;
    }
    applied
}

/// Look-stage salt for the `planadapt` quick-bot seed (plan seed + world, not the plan).
pub const PLANADAPT_LOOK_SALT: u64 = 0x5000;
/// Rounds-stage salt for the `planadapt` quick-bot seed.
pub const PLANADAPT_ROUND_SALT: u64 = 0x6000;
const PLANADAPT_MARGIN: f64 = 1.0e-3;

/// Seed of the `planadapt` quick bot: plan seed, stage, world. Not the plan.
pub fn planadapt_seed(plan_seed: u64, world: u32, salt: u64) -> u64 {
    mix_seed(plan_seed, salt.wrapping_add(u64::from(world)))
}

pub(crate) fn planadapt_seed_of(
    h: &H0,
    plan_seed: u64,
    world: u32,
    salt: u64,
    plan_ix: Option<u32>,
) -> u64 {
    let mut s = planadapt_seed(plan_seed, world, salt);
    if h.planadapt_sabotage_mix_plan {
        if let Some(p) = plan_ix {
            s = mix_seed(s, u64::from(p));
        }
    }
    s
}

/// Own side's word on a finished turn (both networks, no search); decides between two ends.
pub fn own_word(h: &H0, db: &CardDb, pos: &State, me: PlayerId) -> f64 {
    if let Some(w) = pos.winner {
        return if w == me { 1.0e6 } else { -1.0e6 };
    }
    let t = |x: f64| (x / 60.0).clamp(-0.9995, 0.9995).atanh();
    let v = f64::from(rounds::clip_net(h, db, pos, me));
    match h.endpts_own(db, pos, me) {
        Some(u) => 0.41 * t(u) + 0.58 * t(v),
        None => t(v),
    }
}

/// Per-worker (b) cache and quick bot. Boxed so the thread-local slot is a
/// pointer; an `H0` by value overflows static TLS in the Python extension.
struct AdaptWorker {
    path: String,
    quick: H0,
    cache: HashMap<(u64, u64), State>,
}

thread_local! {
    static ADAPT: RefCell<Option<Box<AdaptWorker>>> = const { RefCell::new(None) };
}

const ADAPT_CACHE_CAP: usize = 256;
/// Other seeds with which an action is repeated to see whether chance decides it.
const CHANCE_TRIES: u64 = 6;
/// Marks the key of a line that is still open after its first chance.
const SPLIT_MARK: u64 = 0x9E37_79B9_7F4A_7C15;

fn with_adapt_worker<R>(h: &H0, f: impl FnOnce(&mut AdaptWorker) -> R) -> Option<R> {
    let q0 = h.roundbot.as_deref()?;
    let path = h.roundbot_path.clone().unwrap_or_default();
    ADAPT.with(|slot| {
        let mut g = slot.borrow_mut();
        let reuse = g
            .as_ref()
            .is_some_and(|w| w.path == path && w.quick.keep_line == q0.keep_line);
        if !reuse {
            let mut quick = q0.clone();
            quick.capture_line = true;
            quick.threads = 1;
            *g = Some(Box::new(AdaptWorker {
                path,
                quick,
                cache: HashMap::new(),
            }));
        }
        Some(f(g.as_mut().expect("adapt worker")))
    })
}

fn play_adapt_b(h: &H0, db: &CardDb, pos: &mut State, seed: u64) -> bool {
    with_adapt_worker(h, |w| {
        let key = (seed, crate::snapshot::hash(pos));
        if let Some(cached) = w.cache.get(&key) {
            *pos = cached.clone();
            return;
        }
        rounds::reset_quick(&mut w.quick);
        rounds::play_quick_turn(db, pos, &mut w.quick, seed);
        if w.cache.len() >= ADAPT_CACHE_CAP {
            w.cache.clear();
        }
        w.cache.insert(key, pos.clone());
    })
    .is_some()
}

/// Play `plan` on `pos` like [`apply_plan`] until the first own draw that leaves
/// the turn open with a legal action other than `EndTurn`. On a split, `pos` is
/// the post-draw position and the return is the remaining actions. `None` means
/// the whole list (and the usual end-of-turn cleanup) was applied.
pub fn planadapt_split<'a>(
    db: &CardDb,
    pos: &mut State,
    plan: &'a [Action],
    me: PlayerId,
    illegal_ends: bool,
    chance: bool,
) -> Option<&'a [Action]> {
    let turn = pos.turn;
    let deck0 = pos.player(me).deck.len();
    for (n, m) in plan.iter().enumerate() {
        let before = chance.then(|| pos.clone());
        if pos.winner.is_some() || matches!(pos.phase, Phase::Terminal) {
            return None;
        }
        if acting_player(pos) != me || pos.turn != turn {
            return None;
        }
        let legal = legal_actions(db, pos);
        if legal.is_empty() {
            return None;
        }
        if let Some(ix) = legal.iter().position(|a| a == m) {
            let a = legal[ix].clone();
            if apply(db, pos, a).is_err() {
                return None;
            }
        } else if illegal_ends {
            if let Some(et) = legal.iter().find(|a| matches!(a, Action::EndTurn)).cloned() {
                let _ = apply(db, pos, et);
            }
            return None;
        } else {
            let has_end = legal.iter().any(|a| matches!(a, Action::EndTurn));
            if !is_mainish(&pos.phase) && !has_end {
                let a = legal[0].clone();
                if apply(db, pos, a).is_err() {
                    return None;
                }
            } else {
                continue;
            }
        }
        let on = pos.winner.is_none()
            && !matches!(pos.phase, Phase::Terminal)
            && acting_player(pos) == me
            && pos.turn == turn;
        if on
            && (pos.player(me).deck.len() < deck0
                || before.is_some_and(|b| up_to_chance(db, &b, m, pos)))
        {
            let more = legal_actions(db, pos)
                .iter()
                .any(|a| !matches!(a, Action::EndTurn));
            if more {
                return Some(&plan[n + 1..]);
            }
        }
    }
    apply_plan(db, pos, &[], me, false);
    None
}

/// Could `a` have ended differently than in `after`? Only asked when the game's own
/// generator was used; an action with one possible target uses it too, so the same
/// action is repeated with other seeds and the positions are compared.
pub(crate) fn up_to_chance(db: &CardDb, before: &State, a: &Action, after: &State) -> bool {
    if before.rng.fingerprint() == after.rng.fingerprint() {
        return false;
    }
    let got = crate::snapshot::hash(after);
    (1..=CHANCE_TRIES).any(|s| {
        let mut p = before.clone();
        p.reseed(s);
        apply(db, &mut p, a.clone()).is_ok() && crate::snapshot::hash(&p) != got
    })
}

/// `planopen`: a line that does not end the turn is open: the quick bot plays on from there in
/// every world with the cards that it then holds.
pub(crate) fn is_open_line(h: &H0, plan: &[Action]) -> bool {
    h.planopen && h.roundbot.is_some() && !matches!(plan.last(), Some(Action::EndTurn))
}

/// Of the lines in `order`, best first, `most` fixed ones and as many open ones (`planopen`): an
/// open line takes no place from the line that it was cut from.
pub(crate) fn keep_of_each_kind<'a>(
    h: &H0,
    order: &mut Vec<usize>,
    most: usize,
    line: impl Fn(usize) -> Option<&'a [Action]>,
) {
    let mut taken = [0usize; 2];
    order.retain(|&q| {
        let open = line(q).is_some_and(|l| is_open_line(h, l));
        let n = &mut taken[usize::from(open)];
        *n += 1;
        *n <= most
    });
}

/// The listed actions, without the end of the turn: how many of them were played.
fn apply_list(db: &CardDb, pos: &mut State, plan: &[Action], me: PlayerId) -> usize {
    let (turn, mut n) = (pos.turn, 0);
    for m in plan {
        if !on_turn(pos, me, turn) {
            break;
        }
        let legal = legal_actions(db, pos);
        let a = match legal.iter().find(|a| *a == m) {
            Some(a) => a.clone(),
            None if !is_mainish(&pos.phase) && !legal.contains(&Action::EndTurn) => {
                match legal.first() {
                    Some(a) => a.clone(),
                    None => break,
                }
            }
            None => continue,
        };
        if apply(db, pos, a).is_err() {
            break;
        }
        n += 1;
    }
    n
}

fn on_turn(pos: &State, me: PlayerId, turn: u32) -> bool {
    pos.winner.is_none()
        && !matches!(pos.phase, Phase::Terminal)
        && acting_player(pos) == me
        && pos.turn == turn
}

/// `planopen`: beside every line with a draw or a random result and something left to decide after
/// it, the same line cut right after that step. Lines with the same cut are one.
fn open_copies(h: &H0, db: &CardDb, world0: &State, me: PlayerId, of: &[Cand]) -> Vec<Cand> {
    if !h.planopen || h.roundbot.is_none() {
        return Vec::new();
    }
    let mut seen = std::collections::HashSet::new();
    let mut out = Vec::new();
    for c in of {
        let mut pos = world0.clone();
        let Some(rest) = planadapt_split(db, &mut pos, &c.actions, me, false, true) else {
            continue;
        };
        let n = c.actions.len() - rest.len();
        if n > 0 && seen.insert(crate::snapshot::hash(&pos)) {
            out.push(Cand {
                actions: c.actions[..n].to_vec(),
                carried: false,
                src: PlanSrc::Open,
                whole: Some(c.actions.clone()),
                ..c.clone()
            });
        }
    }
    out
}

/// `planadapt`: apply a plan to a dealt world. After the first own action that
/// takes a card from the own deck while the turn goes on, the rest is tried two
/// ways: the plan's list, and the quick bot from the cards it now holds. The own
/// side's word on the two finished turns decides. Returns whether the quick bot
/// end was taken.
pub fn apply_plan_adapt(
    h: &H0,
    db: &CardDb,
    pos: &mut State,
    plan: &[Action],
    me: PlayerId,
    seed: u64,
) -> bool {
    if is_open_line(h, plan) {
        let turn = pos.turn;
        apply_list(db, pos, plan, me);
        return on_turn(pos, me, turn) && play_adapt_b(h, db, pos, seed);
    }
    if !h.planadapt || h.roundbot.is_none() {
        apply_plan(db, pos, plan, me, h.plans_sabotage_illegal_ends);
        return false;
    }
    let Some(rest) = planadapt_split(
        db,
        pos,
        plan,
        me,
        h.plans_sabotage_illegal_ends,
        h.planadapt_chance && !h.planadapt_sabotage_no_chance,
    ) else {
        return false;
    };
    let mut other = pos.clone();
    apply_plan(db, pos, rest, me, false);
    if !play_adapt_b(h, db, &mut other, seed) {
        return false;
    }
    let wa = own_word(h, db, pos, me);
    let wb = own_word(h, db, &other, me);
    let take_b = if h.planadapt_sabotage_worse {
        wb < wa - PLANADAPT_MARGIN
    } else {
        wb > wa + PLANADAPT_MARGIN
    };
    if take_b {
        *pos = other;
        true
    } else {
        false
    }
}

fn look_root_seed(plan_seed: u64, world: u32, mix_plan: Option<u32>) -> u64 {
    let w = mix_seed(plan_seed, u64::from(world).wrapping_add(1));
    match mix_plan {
        Some(p) => mix_seed(w, u64::from(p)),
        None => w,
    }
}

fn look_deal_seed(plan_seed: u64) -> u64 {
    mix_seed(plan_seed, 0x2000)
}

/// Deal one look world from the decision position, the same way the search deals.
pub fn deal_plan_world(
    h: &H0,
    state: &State,
    me: PlayerId,
    plan_seed: u64,
    world: u32,
    mix_plan: Option<u32>,
    same_hand: bool,
    search_root: Option<u64>,
    search_deal: Option<u64>,
) -> State {
    let w = if same_hand { 0 } else { world };
    let (root, deal, wnum) = if let Some(sr) = search_root {
        (sr, search_deal.unwrap_or(0), w)
    } else {
        (
            look_root_seed(plan_seed, w, mix_plan),
            look_deal_seed(plan_seed),
            w,
        )
    };
    let block = h.deal == Deal::Block && h.hread.is_none();
    determinize_block_hand(
        state,
        me,
        root,
        deal,
        wnum,
        h.info,
        None,
        block,
        h.hread_deal(),
        h.hand_deal(),
    )
}

fn judge_origin_base(h: &H0, db: &CardDb, origin: &State, me: PlayerId) -> f64 {
    if !h.endpts_judge {
        return 0.0;
    }
    match h.endpts.as_ref() {
        Some(t) => t.points_opts(db, origin, me, h.endpts_opts),
        None => 0.0,
    }
}

fn judge_h0(h: &H0) -> H0 {
    let mut c = h.clone();
    c.bestof = 1;
    c.plans = 0;
    c.bestof_runtime = Default::default();
    c.plans_runtime = PlansRuntime::default();
    if let Some(o) = h.planoopen {
        c.oopen = o;
    }
    if let Some(r) = h.planhres {
        c.hres = r;
    }
    c.reset_turn_world_cache();
    c.stats = SearchStats::default();
    c.last_value = None;
    c.last_path = None;
    c
}

/// Terminal ±`wv` / 0, else `opponent_value_with_base` of the applied end.
pub fn plan_end_value(h: &H0, db: &CardDb, end: &State, me: PlayerId, origin: &State) -> f32 {
    if let Some(w) = end.winner {
        return if w == me { h.wv } else { -h.wv };
    }
    if matches!(end.phase, Phase::Terminal) {
        return 0.0;
    }
    let mut jh = judge_h0(h);
    let base = judge_origin_base(&jh, db, origin, me);
    jh.opponent_value_with_base(db, end, me, base)
}

fn value_one_world(
    h: &H0,
    db: &CardDb,
    origin: &State,
    me: PlayerId,
    plan: &[Action],
    plan_seed: u64,
    world: u32,
    mix_plan: Option<u32>,
    search_root: Option<u64>,
    search_deal: Option<u64>,
    plan_ix: Option<u32>,
) -> (f32, bool) {
    let mut pos = deal_plan_world(
        h,
        origin,
        me,
        plan_seed,
        world,
        mix_plan,
        h.plans_sabotage_same_hand,
        search_root,
        search_deal,
    );
    let seed = planadapt_seed_of(h, plan_seed, world, PLANADAPT_LOOK_SALT, plan_ix);
    let adapted = apply_plan_adapt(h, db, &mut pos, plan, me, seed);
    (plan_end_value(h, db, &pos, me, origin), adapted)
}

fn prune_live(values: &[Vec<f32>], live: &[usize], extra: f32) -> Vec<usize> {
    if live.len() <= 1 {
        return live.to_vec();
    }
    let means: Vec<(usize, f32)> = live.iter().map(|&q| (q, mean_f32(&values[q]))).collect();
    let top = means
        .iter()
        .max_by(|a, b| {
            a.1.partial_cmp(&b.1)
                .unwrap_or(std::cmp::Ordering::Equal)
                .then(b.0.cmp(&a.0))
        })
        .map(|x| x.0)
        .unwrap_or(live[0]);
    let n = values[top].len() as f32;
    if n < 1.0 {
        return live.to_vec();
    }
    let mut keep = Vec::new();
    for &q in live {
        if q == top {
            keep.push(q);
            continue;
        }
        let d: Vec<f32> = values[top]
            .iter()
            .zip(values[q].iter())
            .map(|(x, y)| x - y)
            .collect();
        let md = mean_f32(&d);
        let sd = sample_sd(&d);
        let lim = extra + PRUNE_K * (sd + 1.0) / n.sqrt();
        if md <= lim {
            keep.push(q);
        }
    }
    keep
}

fn build_candidates(
    pairs: &[PlanPair],
    subset: &[Action],
    search_j: Option<usize>,
    search_v: f32,
    planin: f32,
    plans_cap: usize,
    carried: Option<&[Action]>,
    legal: &[Action],
    allow_extreme: bool,
) -> Vec<Cand> {
    let Some(sj) = search_j else {
        return Vec::new();
    };
    if !allow_extreme && search_v.abs() >= EXTREME {
        return Vec::new();
    }
    let mut by_j: Vec<Vec<&PlanPair>> = vec![Vec::new(); subset.len()];
    let mut agg = vec![f32::NEG_INFINITY; subset.len()];
    for p in pairs {
        if p.j >= subset.len() {
            continue;
        }
        by_j[p.j].push(p);
        agg[p.j] = p.root_agg;
    }
    let mut order: Vec<usize> = (0..subset.len()).filter(|&j| !by_j[j].is_empty()).collect();
    order.sort_by(|&a, &b| {
        agg[b]
            .partial_cmp(&agg[a])
            .unwrap_or(std::cmp::Ordering::Equal)
            .then(a.cmp(&b))
    });
    let mut seen = std::collections::HashSet::new();
    let mut found = Vec::new();
    for j in order {
        if agg[j] < search_v - planin {
            break;
        }
        if j != sj && agg[j] < search_v - planin {
            continue;
        }
        let mut worlds = by_j[j].clone();
        worlds.sort_by_key(|p| p.r);
        let mut cnt: std::collections::BTreeMap<String, (u32, usize, u32, Vec<Action>)> =
            std::collections::BTreeMap::new();
        for p in worlds {
            let Some(q) = own_part(&p.actions) else {
                continue;
            };
            if q.first() != subset.get(j) {
                continue;
            }
            let k = plan_multiset_key(&q);
            cnt.entry(k).or_insert_with(|| (0, p.j, p.r, q)).0 += 1;
        }
        for (k, (c, jj, r, q)) in cnt {
            let first = q.first().map(action_key).unwrap_or_default();
            let seen_key = format!("{first}\n{k}");
            if seen.contains(&seen_key) {
                continue;
            }
            seen.insert(seen_key);
            found.push(Cand {
                score: agg[j] + 0.1 * c as f32,
                j: jj,
                r,
                worlds: c,
                actions: q,
                carried: false,
                src: PlanSrc::Search,
                parent: None,
                whole: None,
            });
        }
    }
    found.sort_by(|a, b| {
        b.score
            .partial_cmp(&a.score)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then(a.j.cmp(&b.j))
            .then(a.r.cmp(&b.r))
    });
    found.truncate(plans_cap);
    if let Some(plan) = carried {
        if let Some(first) = plan.first() {
            if legal.iter().any(|a| a == first) {
                found.push(Cand {
                    score: 0.0,
                    j: usize::MAX,
                    r: u32::MAX,
                    worlds: 0,
                    actions: plan.to_vec(),
                    carried: true,
                    src: PlanSrc::Carried,
                    parent: None,
                    whole: None,
                });
            }
        }
    }
    found
}

/// Collapse candidates that end in the same position in look worlds 0..=3.
/// The first of each group stays. If the carried plan is in the group, that
/// survivor is marked carried and keeps the carried plan's own steps.
fn merge_equivalent_plans(
    h: &H0,
    db: &CardDb,
    origin: &State,
    me: PlayerId,
    plan_seed: u64,
    mut cands: Vec<Cand>,
) -> (Vec<Cand>, u32) {
    if cands.len() < 2 && !h.trim {
        return (cands, 0);
    }
    let worlds: Vec<State> = (0..MERGE_WORLDS)
        .map(|w| deal_plan_world(h, origin, me, plan_seed, w, None, false, None, None))
        .collect();
    for c in &mut cands {
        trim_plan(h, db, &worlds, me, &mut c.actions);
    }
    let keys: Vec<[u64; MERGE_WORLDS as usize]> = cands
        .iter()
        .map(|c| cand_end_key(h, db, &worlds, me, &c.actions))
        .collect();
    let n = cands.len();
    let mut used = vec![false; n];
    let mut keep = Vec::new();
    let mut merged = 0u32;
    for i in 0..n {
        if used[i] {
            continue;
        }
        let mut survivor = cands[i].clone();
        for j in i + 1..n {
            if used[j] || keys[j] != keys[i] {
                continue;
            }
            used[j] = true;
            merged += 1;
            if cands[j].carried {
                survivor.carried = true;
                survivor.actions = cands[j].actions.clone();
            }
        }
        // worlds=0 is how explain (and tests) mark the carried plan. Merge
        // keeps the first of the group, which is usually a search candidate
        // with a positive world count; without this the carried rest would
        // still be chosen and judged, but would no longer show as carried.
        if survivor.carried {
            survivor.worlds = 0;
            survivor.src = PlanSrc::Carried;
        }
        used[i] = true;
        keep.push(survivor);
    }
    (keep, merged)
}

fn steps_from_apply(applied: &[(u64, Action)]) -> Vec<PlanStep> {
    applied
        .iter()
        .map(|(k, a)| PlanStep {
            view_key: *k,
            action: a.clone(),
        })
        .collect()
}

fn legal_index(legal: &[Action], a: &Action) -> Option<usize> {
    legal.iter().position(|x| x == a)
}

fn lines_on(h: &H0) -> bool {
    h.planfirst || h.planbonus || h.planvar > 0 || h.planpol > 0
}

fn plan_quick(h: &H0) -> Option<&H0> {
    h.planbot.as_deref().or(h.roundbot.as_deref())
}

fn unique_first_actions(legal: &[Action]) -> Vec<Action> {
    let mut seen = std::collections::HashSet::new();
    let mut out = Vec::new();
    for a in legal {
        if matches!(a, Action::EndTurn) {
            continue;
        }
        let k = action_key(a);
        if !seen.insert(k) {
            continue;
        }
        out.push(a.clone());
    }
    out
}

fn finish_own_with_quick(
    h: &H0,
    db: &CardDb,
    pos: &mut State,
    me: PlayerId,
    seed: u64,
) -> Vec<Action> {
    if pos.winner.is_some() || matches!(pos.phase, Phase::Terminal) || acting_player(pos) != me {
        return Vec::new();
    }
    let Some(q0) = plan_quick(h) else {
        return Vec::new();
    };
    let mut bot = q0.clone();
    bot.capture_line = true;
    bot.threads = 1;
    rounds::reset_quick(&mut bot);
    let (_, played) = rounds::play_quick_turn(db, pos, &mut bot, seed);
    played
}

fn planfirst_cands(
    h: &H0,
    db: &CardDb,
    origin: &State,
    me: PlayerId,
    legal: &[Action],
    plan_seed: u64,
) -> Vec<Cand> {
    if !h.planfirst {
        return Vec::new();
    }
    let mut world0 = deal_plan_world(h, origin, me, plan_seed, 0, None, false, None, None);
    let seed = mix_seed(plan_seed, PLANFIRST_SALT);
    let mut out = Vec::new();
    for first in unique_first_actions(legal) {
        if out.len() >= PLANFIRST_CAP {
            break;
        }
        if matches!(first, Action::BonusPp) {
            let mut after = world0.clone();
            if apply(db, &mut after, Action::BonusPp).is_err() {
                continue;
            }
            if acting_player(&after) != me || after.turn != origin.turn {
                continue;
            }
            let second_legal = legal_actions(db, &after);
            for second in unique_first_actions(&second_legal) {
                if out.len() >= PLANFIRST_CAP {
                    break;
                }
                let mut pos = after.clone();
                if apply(db, &mut pos, second.clone()).is_err() {
                    continue;
                }
                let rest = finish_own_with_quick(h, db, &mut pos, me, seed);
                let mut actions = vec![Action::BonusPp, second];
                actions.extend(rest);
                out.push(Cand {
                    score: 0.0,
                    j: usize::MAX,
                    r: u32::MAX,
                    worlds: 0,
                    actions,
                    carried: false,
                    src: PlanSrc::First,
                    parent: None,
                    whole: None,
                });
            }
            continue;
        }
        let mut pos = world0.clone();
        if apply(db, &mut pos, first.clone()).is_err() {
            continue;
        }
        let rest = finish_own_with_quick(h, db, &mut pos, me, seed);
        let mut actions = vec![first];
        actions.extend(rest);
        out.push(Cand {
            score: 0.0,
            j: usize::MAX,
            r: u32::MAX,
            worlds: 0,
            actions,
            carried: false,
            src: PlanSrc::First,
            parent: None,
            whole: None,
        });
        let _ = &mut world0;
    }
    out
}

fn planpol_cands(h: &H0, db: &CardDb, origin: &State, me: PlayerId, plan_seed: u64) -> Vec<Cand> {
    let mut out: Vec<Cand> = Vec::new();
    let Some(bot) = plan_quick(h).filter(|_| h.planpol > 0) else {
        return out;
    };
    for w in 0..h.planpol {
        // Own worlds: a line must not be judged in the world it was drawn in.
        let root = deal_plan_world(h, origin, me, plan_seed, 5000 + w, None, false, None, None);
        let lines = super::super::psearch::draw_lines(
            bot,
            db,
            &root,
            me,
            h.planpolk,
            mix_seed(plan_seed, 0x7100 + u64::from(w)),
        );
        for (_, actions) in lines.into_iter().take(h.planpoln as usize) {
            if out.iter().any(|c| c.actions == actions) {
                continue;
            }
            out.push(Cand {
                score: 0.0,
                j: usize::MAX,
                r: u32::MAX,
                worlds: 0,
                actions,
                carried: false,
                src: PlanSrc::Pol,
                parent: None,
                whole: None,
            });
        }
    }
    out
}

fn bonus_cands(
    h: &H0,
    db: &CardDb,
    origin: &State,
    me: PlayerId,
    legal: &[Action],
    leftover: u32,
    search_states: &[State],
) -> Vec<Cand> {
    if !h.planbonus || leftover == 0 {
        return Vec::new();
    }
    if !legal.iter().any(|a| matches!(a, Action::BonusPp)) {
        return Vec::new();
    }
    let mut after = origin.clone();
    if apply(db, &mut after, Action::BonusPp).is_err() {
        return Vec::new();
    }
    if after.winner.is_some()
        || matches!(after.phase, Phase::Terminal)
        || acting_player(&after) != me
        || after.turn != origin.turn
    {
        return Vec::new();
    }
    let after_legal = legal_actions(db, &after);
    let cand: Vec<usize> = after_legal
        .iter()
        .enumerate()
        .filter(|(_, a)| useful_action(&after, me, a, h.bpp1, h.bpp2))
        .map(|(i, _)| i)
        .collect();
    let (cand, _) = filter_cand_fuseguard(db, &after, me, h.fuseguard, &after_legal, cand);
    let (cand, _) = filter_cand_xrules_drops(&after, me, h.xrules, &after_legal, cand);
    if cand.is_empty() {
        return Vec::new();
    }
    let subset: Vec<Action> = cand.iter().map(|&i| after_legal[i].clone()).collect();
    let k = search_states.len().max(1) as u32;
    let base = leftover / k;
    let extra = leftover % k;
    let mut roots = Vec::with_capacity(search_states.len());
    for st in search_states {
        let mut r = st.clone();
        if apply(db, &mut r, Action::BonusPp).is_err() {
            continue;
        }
        roots.push(r);
    }
    if roots.is_empty() {
        return Vec::new();
    }
    let root_vocab = h.root_vocab(origin);
    let eval = h.evaluator(db, &root_vocab);
    let n_roots = roots.len();
    let run_world = |r: usize| {
        let world_budget = base + if (r as u32) < extra { 1 } else { 0 };
        search_or_draw_world(
            h,
            db,
            &roots[r],
            r,
            world_budget.max(1),
            &subset,
            me,
            eval,
            h.odepth,
            h.obeam,
            false,
            true,
        )
    };
    let mut world_results: Vec<WorldSearchResult> = Vec::with_capacity(n_roots);
    #[cfg(not(target_arch = "wasm32"))]
    {
        if h.threads > 1 && n_roots > 1 {
            use std::sync::atomic::{AtomicUsize, Ordering};
            let slots: Vec<std::sync::Mutex<Option<WorldSearchResult>>> =
                (0..n_roots).map(|_| std::sync::Mutex::new(None)).collect();
            let next = AtomicUsize::new(0);
            let workers = (h.threads as usize).min(n_roots).max(1);
            std::thread::scope(|s| {
                for _ in 0..workers {
                    s.spawn(|| loop {
                        let r = next.fetch_add(1, Ordering::Relaxed);
                        if r >= n_roots {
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
            for r in 0..n_roots {
                world_results.push(run_world(r));
            }
        }
    }
    #[cfg(target_arch = "wasm32")]
    {
        for r in 0..n_roots {
            world_results.push(run_world(r));
        }
    }
    let n_cand = subset.len();
    let mut acc = vec![0.0f32; n_cand];
    let mut n = vec![0u32; n_cand];
    let mut worst = vec![f32::INFINITY; n_cand];
    let mut best = vec![f32::NEG_INFINITY; n_cand];
    for wr in &world_results {
        for j in 0..n_cand {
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
    let pairs = collect_plan_pairs(&world_results, &acc, &n, &worst, &best, h);
    let mut search_v = f32::NEG_INFINITY;
    let mut search_j = 0usize;
    for j in 0..n_cand {
        if n[j] == 0 {
            continue;
        }
        let v = root_agg_spread(acc[j], n[j], worst[j], best[j], h.pess, h.spreadpess, h.wv);
        if v > search_v {
            search_v = v;
            search_j = j;
        }
    }
    if !search_v.is_finite() {
        return Vec::new();
    }
    let mut built = build_candidates(
        &pairs,
        &subset,
        Some(search_j),
        search_v,
        h.planin,
        h.plans.max(1) as usize,
        None,
        &after_legal,
        true,
    );
    for c in &mut built {
        c.src = PlanSrc::Bonus;
        let mut acts = vec![Action::BonusPp];
        acts.append(&mut c.actions);
        c.actions = acts;
    }
    built
}

fn cand_end_key(
    h: &H0,
    db: &CardDb,
    worlds: &[State],
    me: PlayerId,
    actions: &[Action],
) -> [u64; MERGE_WORLDS as usize] {
    let mut hs = [0u64; MERGE_WORLDS as usize];
    for (w, src) in worlds.iter().enumerate() {
        let mut pos = src.clone();
        if is_open_line(h, actions) {
            apply_list(db, &mut pos, actions, me);
            hs[w] = crate::snapshot::hash(&pos) ^ SPLIT_MARK;
            continue;
        }
        // `planadapt=2`: lines that are the same up to their first chance are one decision;
        // after it the bot thinks again.
        let open = h.planadapt_chance
            && planadapt_split(
                db,
                &mut pos,
                actions,
                me,
                h.plans_sabotage_illegal_ends,
                true,
            )
            .is_some();
        if !h.planadapt_chance {
            apply_plan(db, &mut pos, actions, me, h.plans_sabotage_illegal_ends);
        }
        hs[w] = crate::snapshot::hash(&pos) ^ if open { SPLIT_MARK } else { 0 };
    }
    hs
}

/// An extra play point that is switched on and off again right away changes nothing.
fn drop_double_press(actions: &mut Vec<Action>) {
    let mut i = 1;
    while i < actions.len() {
        if matches!(actions[i - 1..=i], [Action::BonusPp, Action::BonusPp]) {
            actions.drain(i - 1..=i);
            i = i.saturating_sub(1).max(1);
        } else {
            i += 1;
        }
    }
}

/// `trim`: a line loses an extra play point that it does not spend (the position after the turn is
/// the same without it in every look world), and one that it switches on and off again.
fn trim_plan(h: &H0, db: &CardDb, worlds: &[State], me: PlayerId, actions: &mut Vec<Action>) {
    if !h.trim || !actions.contains(&Action::BonusPp) {
        return;
    }
    drop_double_press(actions);
    let bare: Vec<Action> = actions
        .iter()
        .filter(|a| !matches!(a, Action::BonusPp))
        .cloned()
        .collect();
    if !bare.is_empty()
        && cand_end_key(h, db, worlds, me, &bare) == cand_end_key(h, db, worlds, me, actions)
    {
        *actions = bare;
    }
}

fn drop_known_ends(
    h: &H0,
    db: &CardDb,
    origin: &State,
    me: PlayerId,
    plan_seed: u64,
    have: &[Cand],
    incoming: Vec<Cand>,
) -> Vec<Cand> {
    let worlds: Vec<State> = (0..MERGE_WORLDS)
        .map(|w| deal_plan_world(h, origin, me, plan_seed, w, None, false, None, None))
        .collect();
    let mut known = std::collections::HashSet::new();
    for c in have {
        known.insert(cand_end_key(h, db, &worlds, me, &c.actions));
    }
    let mut keep = Vec::new();
    for mut c in incoming {
        trim_plan(h, db, &worlds, me, &mut c.actions);
        let k = cand_end_key(h, db, &worlds, me, &c.actions);
        if known.contains(&k) {
            continue;
        }
        known.insert(k);
        keep.push(c);
        if keep.len() >= PLANVAR_NEW_CAP {
            break;
        }
    }
    keep
}

fn cand_explain(
    db: Option<&CardDb>,
    world0: Option<&State>,
    state: &State,
    cands: &[Cand],
    means: &[Option<(f32, u32)>],
    adapted: &[u32],
    _chosen: usize,
    with_src: bool,
) -> Vec<PlanCandExplain> {
    cands
        .iter()
        .enumerate()
        .map(|(i, c)| {
            let (mean, count) = means.get(i).copied().flatten().unwrap_or((0.0, 0));
            let actions = match (db, world0) {
                (Some(db), Some(root)) if !c.actions.is_empty() => {
                    actions_to_neutral(db, root, &c.actions)
                }
                _ => Vec::new(),
            };
            PlanCandExplain {
                action: c.actions.first().map(|a| to_neutral(state, a)).unwrap_or(
                    NeutralAction::EndTurn {
                        player: String::new(),
                    },
                ),
                n_actions: c.actions.len() as u32,
                worlds: c.worlds,
                mean: if count == 0 { None } else { Some(mean) },
                count,
                round_mean: None,
                round_sd: None,
                round_count: 0,
                score: None,
                end_mean: None,
                end_count: 0,
                actions,
                adapted: adapted.get(i).copied().unwrap_or(0),
                src: if with_src {
                    c.src.label().map(|s| s.to_string())
                } else {
                    None
                },
                parent: if with_src { c.parent } else { None },
            }
        })
        .collect()
}

fn look_world0(
    recording: bool,
    h: &H0,
    state: &State,
    me: PlayerId,
    plan_seed: u64,
) -> Option<State> {
    if !recording && !h.explain_armed {
        return None;
    }
    Some(deal_plan_world(
        h, state, me, plan_seed, 0, None, false, None, None,
    ))
}

fn look_and_choose(
    h: &H0,
    db: &CardDb,
    state: &State,
    me: PlayerId,
    cands: &[Cand],
    plan_seed: u64,
    search_roots: Option<&[u64]>,
    search_deal: Option<u64>,
) -> LookResult {
    let n = cands.len();
    let mut values: Vec<Vec<f32>> = vec![Vec::new(); n];
    let mut adapted: Vec<u32> = vec![0; n];
    let mut live: Vec<usize> = (0..n).collect();
    let planw = h.planw.max(1);
    let mix_plan_flag = h.plans_sabotage_mix_plan;
    let use_search = h.plans_sabotage_search_worlds;
    let mut w = 0u32;
    while w < planw {
        let batch_end = (w + LOOK_BATCH).min(planw);
        let worlds: Vec<u32> = (w..batch_end).collect();
        let n_worlds = worlds.len();
        let n_tasks = live.len() * n_worlds;
        let mut results = vec![(0.0f32, false); n_tasks];
        let task_of = |li: usize, wi: usize| li * n_worlds + wi;
        let run_task = |li: usize, wi: usize| {
            let q = live[li];
            let world = worlds[wi];
            let mix = if mix_plan_flag { Some(q as u32) } else { None };
            let sroot = if use_search {
                search_roots.and_then(|s| s.get(world as usize).copied())
            } else {
                None
            };
            value_one_world(
                h,
                db,
                state,
                me,
                &cands[q].actions,
                plan_seed,
                world,
                mix,
                sroot,
                if use_search { search_deal } else { None },
                Some(q as u32),
            )
        };
        #[cfg(not(target_arch = "wasm32"))]
        {
            if h.threads > 1 && n_tasks > 1 {
                use std::sync::atomic::{AtomicUsize, Ordering};
                let slots: Vec<std::sync::Mutex<Option<(f32, bool)>>> =
                    (0..n_tasks).map(|_| std::sync::Mutex::new(None)).collect();
                let next = AtomicUsize::new(0);
                let workers = (h.threads as usize).min(n_tasks).max(1);
                std::thread::scope(|s| {
                    for _ in 0..workers {
                        s.spawn(|| loop {
                            let t = next.fetch_add(1, Ordering::Relaxed);
                            if t >= n_tasks {
                                break;
                            }
                            let li = t / n_worlds;
                            let wi = t % n_worlds;
                            let v = run_task(li, wi);
                            *slots[t].lock().unwrap() = Some(v);
                        });
                    }
                });
                for (t, slot) in slots.into_iter().enumerate() {
                    results[t] = slot.lock().unwrap().take().expect("task");
                }
            } else {
                for li in 0..live.len() {
                    for wi in 0..n_worlds {
                        results[task_of(li, wi)] = run_task(li, wi);
                    }
                }
            }
        }
        #[cfg(target_arch = "wasm32")]
        {
            for li in 0..live.len() {
                for wi in 0..n_worlds {
                    results[task_of(li, wi)] = run_task(li, wi);
                }
            }
        }
        for li in 0..live.len() {
            let q = live[li];
            for wi in 0..n_worlds {
                let (v, took) = results[task_of(li, wi)];
                values[q].push(v);
                if took {
                    adapted[q] += 1;
                }
            }
        }
        w = batch_end;
        if w < planw && w.is_multiple_of(LOOK_BATCH) {
            let extra = if h.rounds > 0 { h.roundin } else { 0.0 };
            live = prune_live(&values, &live, extra);
            if live.len() <= 1 && h.planvar == 0 {
                break;
            }
        }
    }
    let means: Vec<(usize, f32)> = live.iter().map(|&q| (q, mean_f32(&values[q]))).collect();
    let best = means
        .iter()
        .max_by(|a, b| {
            a.1.partial_cmp(&b.1)
                .unwrap_or(std::cmp::Ordering::Equal)
                .then(b.0.cmp(&a.0))
        })
        .map(|x| x.0)
        .unwrap_or(0);
    let best_m = mean_f32(&values[best]);
    let mut chosen = best;
    if let Some((own, _)) = cands.iter().enumerate().find(|(_, c)| c.carried) {
        if live.contains(&own) {
            let om = mean_f32(&values[own]);
            if om >= best_m - CARRIED_SLACK {
                chosen = own;
            }
        }
    }
    let _ = means;
    let counts: Vec<u32> = values.iter().map(|v| v.len() as u32).collect();
    let ms: Vec<f32> = values.iter().map(|v| mean_f32(v)).collect();
    LookResult {
        chosen,
        means: ms,
        counts,
        live,
        adapted,
        values,
    }
}

fn install_from_world0(
    h: &H0,
    db: &CardDb,
    state: &State,
    me: PlayerId,
    plan: &[Action],
    plan_seed: u64,
    judged: f32,
    search_root0: Option<u64>,
    search_deal: Option<u64>,
) -> Vec<PlanStep> {
    let mut w0 = install_world0(h, state, me, plan_seed, search_root0, search_deal);
    let applied = apply_plan(db, &mut w0, plan, me, h.plans_sabotage_illegal_ends);
    let _ = judged;
    steps_from_apply(&applied)
}

/// The dealt world in which the chosen line becomes the steps that are played.
fn install_world0(
    h: &H0,
    state: &State,
    me: PlayerId,
    plan_seed: u64,
    search_root0: Option<u64>,
    search_deal: Option<u64>,
) -> State {
    let mix = if h.plans_sabotage_mix_plan {
        Some(0)
    } else {
        None
    };
    deal_plan_world(
        h,
        state,
        me,
        plan_seed,
        0,
        mix,
        h.plans_sabotage_same_hand,
        if h.plans_sabotage_search_worlds {
            search_root0
        } else {
            None
        },
        if h.plans_sabotage_search_worlds {
            search_deal
        } else {
            None
        },
    )
}

/// The steps of the line that is played. An open line is played up to its last step; after that the
/// bot thinks again, and the rest of the line that it was cut from is carried into that decision.
#[allow(clippy::too_many_arguments)]
fn install_line(
    h: &H0,
    db: &CardDb,
    state: &State,
    me: PlayerId,
    line: &Cand,
    plan_seed: u64,
    judged: f32,
    search_root: Option<u64>,
    search_deal: Option<u64>,
) -> Vec<PlanStep> {
    let whole = line.whole.as_deref().unwrap_or(&line.actions);
    let mut steps = install_from_world0(
        h,
        db,
        state,
        me,
        whole,
        plan_seed,
        judged,
        search_root,
        search_deal,
    );
    if is_open_line(h, &line.actions) {
        let mut w0 = install_world0(h, state, me, plan_seed, search_root, search_deal);
        let n = apply_list(db, &mut w0, &line.actions, me);
        for step in steps.iter_mut().skip(n) {
            step.view_key = !step.view_key;
        }
    }
    steps
}

/// Worlds in which a line with an earlier draw is compared with the plan.
const DRAW_FIRST_WORLDS: u32 = 8;
/// The mean word (own side) may fall by this much: scale of [`own_word`], points of 60.
const DRAW_FIRST_SLACK_T: f64 = 0.05;
const DRAW_FIRST_SLACK_P: f64 = 0.4;
/// So much may the look fall (points of 60). It also sees the enemy's answer: another order can
/// cost a Ward, and with it the match, while the own side's word stays the same.
const DRAW_FIRST_SLACK_LOOK: f32 = 1.0;

/// `drawfirst`: the chosen plan with its first own draw as early as it goes without a loss by the
/// own side's word. What is drawn is known before the rest is decided: the bot thinks again after
/// a draw and has the rest of the plan as a carried line.
pub(crate) fn draw_first(
    h: &H0,
    db: &CardDb,
    state: &State,
    me: PlayerId,
    plan: &[Action],
    plan_seed: u64,
) -> Option<Vec<Action>> {
    if !h.drawfirst {
        return None;
    }
    draw_earlier(h, db, state, me, plan, plan_seed)
}

/// The line that `drawfirst` plays instead of `plan`, if any.
pub fn earlier_draw(
    spec: &str,
    db: &CardDb,
    state: &State,
    plan: &[Action],
    plan_seed: u64,
) -> Result<Option<Vec<Action>>, String> {
    let h = cached_h0(spec)?;
    let me = acting_player(state);
    Ok(draw_earlier(&h, db, state, me, plan, plan_seed))
}

fn draw_earlier(
    h: &H0,
    db: &CardDb,
    state: &State,
    me: PlayerId,
    plan: &[Action],
    plan_seed: u64,
) -> Option<Vec<Action>> {
    if plan.len() < 3 {
        return None;
    }
    let deal = |w: u32| deal_plan_world(h, state, me, plan_seed, w, None, false, None, None);
    let lines = planvar::draw_earlier_lines(db, &deal(0), me, plan);
    if lines.is_empty() {
        return None;
    }
    // Mean word in the scale of `own_word` and in points of 60.
    let word = |line: &[Action]| -> (f64, f64) {
        let (mut t, mut p) = (0.0, 0.0);
        for w in 0..DRAW_FIRST_WORLDS {
            let mut pos = deal(w);
            apply_plan(db, &mut pos, line, me, false);
            let x = own_word(h, db, &pos, me).clamp(-8.0, 8.0);
            t += x;
            p += 60.0 * x.tanh();
        }
        let n = f64::from(DRAW_FIRST_WORLDS);
        (t / n, p / n)
    };
    let look = |line: &[Action]| -> f32 {
        let one =
            |w| value_one_world(h, db, state, me, line, plan_seed, w, None, None, None, None).0;
        (0..DRAW_FIRST_WORLDS).map(one).sum::<f32>() / DRAW_FIRST_WORLDS as f32
    };
    let (t0, p0) = word(plan);
    let mut l0 = None;
    lines.into_iter().find(|l| {
        let (t, p) = word(l);
        t >= t0 - DRAW_FIRST_SLACK_T
            && p >= p0 - DRAW_FIRST_SLACK_P
            && look(l) >= *l0.get_or_insert_with(|| look(plan)) - DRAW_FIRST_SLACK_LOOK
    })
}

/// Follow a stored plan, or return `None` and leave a carried plan for the look.
pub(super) fn try_plans_follow(
    h: &mut H0,
    _db: &CardDb,
    state: &State,
    legal: &[Action],
    recording: bool,
) -> Option<usize> {
    if h.plans == 0 {
        return None;
    }
    let me = acting_player(state);
    h.plans_runtime.sync_turn(state, me);
    if !own_turn_bot_decision(state, me) {
        return None;
    }
    if legal.len() <= 1 || matches!(state.phase, Phase::Mulligan { .. }) {
        return None;
    }
    let live_key = bot_plan_view_key(state, me);
    let ignore = h.plans_sabotage_ignore_view_key;
    if let Some(plan) = h.plans_runtime.plan.as_mut() {
        let from = plan.step_ix;
        let mut ix = from;
        while ix < plan.steps.len() {
            if ignore || plan.steps[ix].view_key == live_key {
                break;
            }
            ix += 1;
        }
        if h.plans_sabotage_eat_unmatched {
            plan.step_ix = ix;
        }
        if ix < plan.steps.len() && (ignore || plan.steps[ix].view_key == live_key) {
            plan.step_ix = ix;
            let step = &plan.steps[plan.step_ix];
            let is_end = matches!(step.action, Action::EndTurn);
            let other = legal.iter().any(|a| !matches!(a, Action::EndTurn));
            if is_end && other {
                let rest: Vec<Action> = plan.steps[plan.step_ix..]
                    .iter()
                    .map(|s| s.action.clone())
                    .collect();
                h.plans_runtime.carried = Some(rest);
                h.plans_runtime.plan = None;
                return None;
            }
            if let Some(legal_ix) = legal_index(legal, &step.action) {
                h.stats.plans_followed += 1;
                h.last_value = Some(plan.judged_value);
                h.last_path = Some(ChoosePath::Search);
                plan.step_ix += 1;
                if recording {
                    let mut rec =
                        ExplainRecord::new(ChoosePath::Search, 0, h.node_cap, h.alloc_label());
                    rec.chosen_index = legal_ix;
                    rec.tie_set = vec![legal_ix];
                    h.stamp_explain_deal(&mut rec, None, state);
                    let mut pe = h
                        .plans_runtime
                        .last_explain
                        .clone()
                        .unwrap_or(PlansExplain {
                            followed: true,
                            candidates: Vec::new(),
                            chosen: 0,
                            look_changed: false,
                            merged: 0,
                            rounds: None,
                        });
                    pe.followed = true;
                    rec.plans = Some(pe);
                    h.explain = Some(rec);
                }
                return Some(legal_ix);
            }
            let rest: Vec<Action> = plan.steps[plan.step_ix..]
                .iter()
                .map(|s| s.action.clone())
                .collect();
            h.plans_runtime.carried = Some(rest);
            h.plans_runtime.plan = None;
            return None;
        }
        let carry_from = if h.plans_sabotage_eat_unmatched {
            plan.step_ix
        } else {
            from
        };
        let rest: Vec<Action> = plan.steps[carry_from..]
            .iter()
            .map(|s| s.action.clone())
            .collect();
        if !rest.is_empty() {
            h.plans_runtime.carried = Some(rest);
        }
        h.plans_runtime.plan = None;
        return None;
    }
    None
}

pub(super) fn drop_plans_on_shortcut(h: &mut H0) {
    if h.plans > 0 {
        h.plans_runtime.drop_plan();
    }
}

fn final_score(i: usize, look: &LookResult, rounds: &Option<rounds::RoundsResult>) -> f32 {
    if let Some(rr) = rounds {
        if let Some(Some(s)) = rr.scores.get(i) {
            return *s;
        }
    }
    look.means.get(i).copied().unwrap_or(0.0)
}

fn look_new_lines(
    h: &H0,
    db: &CardDb,
    state: &State,
    me: PlayerId,
    news: &[Cand],
    parent_vals: &[Vec<f32>],
    plan_seed: u64,
) -> (Vec<Vec<f32>>, Vec<usize>) {
    let n = news.len();
    let mut values: Vec<Vec<f32>> = vec![Vec::new(); n];
    let mut live: Vec<usize> = (0..n).collect();
    let planw = h.planw.max(1);
    let extra = h.planvarin;
    let mut w = 0u32;
    while w < planw {
        let batch_end = (w + LOOK_BATCH).min(planw);
        let worlds: Vec<u32> = (w..batch_end).collect();
        let n_worlds = worlds.len();
        let n_tasks = live.len() * n_worlds;
        let mut results = vec![0.0f32; n_tasks];
        let task_of = |li: usize, wi: usize| li * n_worlds + wi;
        let run_task = |li: usize, wi: usize| {
            let q = live[li];
            let world = worlds[wi];
            value_one_world(
                h,
                db,
                state,
                me,
                &news[q].actions,
                plan_seed,
                world,
                None,
                None,
                None,
                None,
            )
            .0
        };
        #[cfg(not(target_arch = "wasm32"))]
        {
            if h.threads > 1 && n_tasks > 1 {
                use std::sync::atomic::{AtomicUsize, Ordering};
                let slots: Vec<std::sync::Mutex<Option<f32>>> =
                    (0..n_tasks).map(|_| std::sync::Mutex::new(None)).collect();
                let next = AtomicUsize::new(0);
                let workers = (h.threads as usize).min(n_tasks).max(1);
                std::thread::scope(|s| {
                    for _ in 0..workers {
                        s.spawn(|| loop {
                            let t = next.fetch_add(1, Ordering::Relaxed);
                            if t >= n_tasks {
                                break;
                            }
                            let li = t / n_worlds;
                            let wi = t % n_worlds;
                            *slots[t].lock().unwrap() = Some(run_task(li, wi));
                        });
                    }
                });
                for (t, slot) in slots.into_iter().enumerate() {
                    results[t] = slot.lock().unwrap().take().expect("task");
                }
            } else {
                for li in 0..live.len() {
                    for wi in 0..n_worlds {
                        results[task_of(li, wi)] = run_task(li, wi);
                    }
                }
            }
        }
        #[cfg(target_arch = "wasm32")]
        {
            for li in 0..live.len() {
                for wi in 0..n_worlds {
                    results[task_of(li, wi)] = run_task(li, wi);
                }
            }
        }
        for li in 0..live.len() {
            let q = live[li];
            for wi in 0..n_worlds {
                values[q].push(results[task_of(li, wi)]);
            }
        }
        w = batch_end;
        if w < planw && w.is_multiple_of(LOOK_BATCH) {
            live = prune_vs_parent(parent_vals, &values, &live, extra);
            if live.is_empty() {
                break;
            }
        }
    }
    live = prune_vs_parent(parent_vals, &values, &live, extra);
    (values, live)
}

fn prune_vs_parent(
    parent_vals: &[Vec<f32>],
    values: &[Vec<f32>],
    live: &[usize],
    extra: f32,
) -> Vec<usize> {
    let mut keep = Vec::new();
    for &q in live {
        let child = &values[q];
        if child.is_empty() {
            keep.push(q);
            continue;
        }
        let parent = parent_vals.get(q).map(|v| v.as_slice()).unwrap_or(&[]);
        let n = child.len().min(parent.len()).max(1) as f32;
        let d: Vec<f32> = parent
            .iter()
            .zip(child.iter())
            .map(|(p, c)| p - c)
            .collect();
        if d.is_empty() {
            keep.push(q);
            continue;
        }
        let md = mean_f32(&d);
        let sd = sample_sd(&d);
        let lim = extra + PRUNE_K * (sd + 1.0) / n.sqrt();
        if md <= lim {
            keep.push(q);
        }
    }
    keep
}

pub(super) fn planvar_news(
    h: &H0,
    db: &CardDb,
    state: &State,
    me: PlayerId,
    plan_seed: u64,
    cands: &[Cand],
    look: &LookResult,
    rounds: &Option<rounds::RoundsResult>,
    gen: u8,
) -> Vec<Cand> {
    if cands.is_empty() {
        return Vec::new();
    }
    let world0 = deal_plan_world(h, state, me, plan_seed, 0, None, false, None, None);
    let n = cands.len();
    let mut order: Vec<usize> = (0..n).collect();
    order.sort_by(|&a, &b| {
        final_score(b, look, rounds)
            .partial_cmp(&final_score(a, look, rounds))
            .unwrap_or(std::cmp::Ordering::Equal)
            .then(a.cmp(&b))
    });
    // An open line has the variations of the line that it was cut from.
    order.retain(|&q| !is_open_line(h, &cands[q].actions));
    let k = (h.planvarof.max(1) as usize).min(order.len());
    let mut incoming = Vec::new();
    for &pi in &order[..k] {
        let lines = planvar::local_plan_lines(db, &world0, me, &cands[pi].actions, h.vardraw);
        for actions in lines {
            if actions.is_empty() {
                continue;
            }
            incoming.push(Cand {
                score: 0.0,
                j: usize::MAX,
                r: u32::MAX,
                worlds: 0,
                actions,
                carried: false,
                src: PlanSrc::Var(gen),
                parent: Some(pi),
                whole: None,
            });
        }
    }
    incoming.extend(open_copies(h, db, &world0, me, &incoming));
    drop_known_ends(h, db, state, me, plan_seed, cands, incoming)
}

fn run_planvar(
    h: &mut H0,
    db: &CardDb,
    state: &State,
    me: PlayerId,
    plan_seed: u64,
    cands: &mut Vec<Cand>,
    look: &mut LookResult,
    rounds: &mut Option<rounds::RoundsResult>,
    chosen: &mut usize,
) {
    if h.planvar == 0 || cands.is_empty() {
        return;
    }
    for gen in 1..=h.planvar.min(4) {
        let incoming = planvar_news(h, db, state, me, plan_seed, cands, look, rounds, gen as u8);
        if incoming.is_empty() {
            break;
        }
        let parent_vals: Vec<Vec<f32>> = incoming
            .iter()
            .map(|c| {
                c.parent
                    .and_then(|p| look.values.get(p).cloned())
                    .unwrap_or_default()
            })
            .collect();
        let (new_vals, live) = look_new_lines(h, db, state, me, &incoming, &parent_vals, plan_seed);
        let mut ranked: Vec<usize> = live;
        ranked.sort_by(|&a, &b| {
            let pa = incoming[a]
                .parent
                .and_then(|p| look.means.get(p).copied())
                .unwrap_or(0.0);
            let pb = incoming[b]
                .parent
                .and_then(|p| look.means.get(p).copied())
                .unwrap_or(0.0);
            let da = mean_f32(&new_vals[a]) - pa;
            let d_b = mean_f32(&new_vals[b]) - pb;
            d_b.partial_cmp(&da)
                .unwrap_or(std::cmp::Ordering::Equal)
                .then(a.cmp(&b))
        });
        keep_of_each_kind(h, &mut ranked, h.planvarp.max(1) as usize, |i| {
            incoming.get(i).map(|c| c.actions.as_slice())
        });
        if ranked.is_empty() {
            break;
        }
        let old_n = cands.len();
        let old_chosen = *chosen;
        let mut parents: Vec<usize> = Vec::new();
        for &i in &ranked {
            if let Some(p) = incoming[i].parent {
                if !parents.contains(&p) {
                    parents.push(p);
                }
            }
        }
        for &i in &ranked {
            cands.push(incoming[i].clone());
            look.means.push(mean_f32(&new_vals[i]));
            look.counts.push(new_vals[i].len() as u32);
            look.values.push(new_vals[i].clone());
            look.adapted.push(0);
        }
        look.live.extend(old_n..cands.len());
        let mut best2: Vec<usize> = (0..old_n).collect();
        best2.sort_by(|&a, &b| {
            final_score(b, look, rounds)
                .partial_cmp(&final_score(a, look, rounds))
                .unwrap_or(std::cmp::Ordering::Equal)
                .then(a.cmp(&b))
        });
        best2.truncate(2);
        let mut held = best2;
        if !h.planrace {
            for p in parents {
                if !held.contains(&p) {
                    held.push(p);
                }
            }
        }
        let news_ix: Vec<usize> = (old_n..cands.len()).collect();
        let news_arg: &[usize] = if h.planrace { &news_ix } else { &[] };
        let existing = rounds.as_ref().map(|r| r.cont.clone());
        if h.rounds > 0 {
            if let Some(rr) = rounds::after_look_held(
                h,
                db,
                state,
                me,
                cands,
                plan_seed,
                look,
                &held,
                existing.as_deref(),
                true,
                news_arg,
            ) {
                *chosen = rr.chosen;
                *rounds = Some(rr);
            } else if !h.planrace {
                let mut best = old_n;
                let mut best_m = f32::NEG_INFINITY;
                for (i, &m) in look.means.iter().enumerate().take(cands.len()).skip(old_n) {
                    if m > best_m {
                        best_m = m;
                        best = i;
                    }
                }
                if best_m > final_score(old_chosen, look, rounds) {
                    *chosen = best;
                }
            }
        } else {
            let mut best = *chosen;
            let mut best_s = final_score(best, look, rounds);
            for (i, &s) in look.means.iter().enumerate().take(cands.len()).skip(old_n) {
                if s > best_s {
                    best_s = s;
                    best = i;
                }
            }
            *chosen = best;
        }
        if *chosen == old_chosen {
            break;
        }
    }
}

/// After a Search-path decision: compare plans in fresh worlds, or play the search move.
pub(super) fn after_search(
    h: &mut H0,
    db: &CardDb,
    state: &State,
    legal: &[Action],
    rng: &mut Xoshiro256ss,
    me: PlayerId,
    search_pick: usize,
    pairs: &[PlanPair],
    subset: &[Action],
    cand: &[usize],
    search_roots: &[u64],
    search_deal: Option<u64>,
    search_states: &[State],
    leftover: u32,
) -> usize {
    if h.plans == 0 {
        return search_pick;
    }
    if !own_turn_bot_decision(state, me)
        || h.plans_block_look
        || !matches!(h.last_path, Some(ChoosePath::Search))
    {
        h.plans_runtime.drop_plan();
        return search_pick;
    }
    let plan_seed = rng.next_u64();
    h.plans_runtime.last_plan_seed = plan_seed;
    h.plans_runtime.last_pairs = pairs.to_vec();
    h.plans_runtime.last_search_action = legal.get(search_pick).cloned();
    h.stats.plans_searches += 1;
    let search_v = h.last_value.unwrap_or(0.0);
    let search_j = cand.iter().position(|&i| i == search_pick);
    let carried = h.plans_runtime.carried.take();
    let mut built = build_candidates(
        pairs,
        subset,
        search_j,
        search_v,
        h.planin,
        h.plans.max(1) as usize,
        carried.as_deref(),
        legal,
        h.lostrace && search_v <= -EXTREME,
    );
    if !settled(h, search_v) {
        built.extend(bonus_cands(
            h,
            db,
            state,
            me,
            legal,
            leftover,
            search_states,
        ));
        built.extend(planfirst_cands(h, db, state, me, legal, plan_seed));
        built.extend(planpol_cands(h, db, state, me, plan_seed));
    }
    let (mut cands, merged) = merge_equivalent_plans(h, db, state, me, plan_seed, built);
    if h.planopen {
        let world0 = deal_plan_world(h, state, me, plan_seed, 0, None, false, None, None);
        cands.extend(open_copies(h, db, &world0, me, &cands));
    }
    if cands.is_empty() {
        h.plans_runtime.plan = None;
        h.plans_runtime.last_explain = Some(PlansExplain {
            followed: false,
            candidates: Vec::new(),
            chosen: 0,
            look_changed: false,
            merged,
            rounds: None,
        });
        return search_pick;
    }
    let with_src = lines_on(h);
    let need_look =
        cands.len() > 1 || (h.planvar > 0 && !cands.is_empty() && !settled(h, search_v));
    if !need_look {
        let chosen = 0usize;
        let first = &cands[0].actions[0];
        let ix = legal_index(legal, first).unwrap_or(search_pick);
        let steps = install_from_world0(
            h,
            db,
            state,
            me,
            &cands[0].actions,
            plan_seed,
            search_v,
            search_roots.first().copied(),
            search_deal,
        );
        let judged = search_v;
        if steps.len() > 1 {
            h.plans_runtime.plan = Some(ActivePlan {
                judged_value: judged,
                steps,
                step_ix: 1,
            });
        } else {
            h.plans_runtime.plan = None;
        }
        let look_changed = legal.get(ix) != h.plans_runtime.last_search_action.as_ref();
        let world0 = look_world0(false, h, state, me, plan_seed);
        let pe = PlansExplain {
            followed: false,
            candidates: cand_explain(
                Some(db),
                world0.as_ref(),
                state,
                &cands,
                &[Some((judged, 0))],
                &[],
                chosen,
                with_src,
            ),
            chosen,
            look_changed,
            merged,
            rounds: None,
        };
        h.plans_runtime.last_explain = Some(pe);
        h.last_value = Some(judged);
        return ix;
    }
    h.stats.plans_looks += 1;
    h.plans_runtime.kills = Default::default();
    let mut look = look_and_choose(
        h,
        db,
        state,
        me,
        &cands,
        plan_seed,
        Some(search_roots),
        search_deal,
    );
    let mut chosen = look.chosen;
    let mut judged = look.means.get(chosen).copied().unwrap_or(search_v);
    let mut rr = if h.rounds > 0 {
        rounds::after_look_held(
            h,
            db,
            state,
            me,
            &cands,
            plan_seed,
            &look,
            &[],
            None,
            cands.len() == 1 || h.planvar > 0,
            &[],
        )
    } else {
        None
    };
    if let Some(r) = &rr {
        chosen = r.chosen;
        judged = r.score;
    }
    if !settled(h, search_v) {
        run_planvar(
            h,
            db,
            state,
            me,
            plan_seed,
            &mut cands,
            &mut look,
            &mut rr,
            &mut chosen,
        );
    }
    if let Some(r) = rr.take() {
        let r = roundend::run_end_stage(h, db, state, me, &cands, plan_seed, &look, r);
        judged = r.score;
        chosen = r.chosen;
        rr = Some(r);
    } else {
        judged = look.means.get(chosen).copied().unwrap_or(judged);
    }
    if !is_open_line(h, &cands[chosen].actions) {
        if let Some(l) = draw_first(h, db, state, me, &cands[chosen].actions, plan_seed) {
            cands[chosen].actions = l;
        }
    }
    let mean_opts: Vec<Option<(f32, u32)>> = look
        .means
        .iter()
        .zip(look.counts.iter())
        .map(|(&m, &c)| if c == 0 { None } else { Some((m, c)) })
        .collect();
    let look_ix = legal_index(legal, &cands[chosen].actions[0]).unwrap_or(search_pick);
    let world0 = look_world0(false, h, state, me, plan_seed);
    let mut pe = PlansExplain {
        followed: false,
        candidates: cand_explain(
            Some(db),
            world0.as_ref(),
            state,
            &cands,
            &mean_opts,
            &look.adapted,
            chosen,
            with_src,
        ),
        chosen,
        look_changed: legal.get(look_ix) != h.plans_runtime.last_search_action.as_ref(),
        merged,
        rounds: None,
    };
    if let Some(r) = rr {
        pe.chosen = chosen;
        pe.rounds = Some(r.explain);
        for (i, c) in pe.candidates.iter_mut().enumerate() {
            c.round_mean = r.means.get(i).copied().flatten();
            c.round_sd = r.sds.get(i).copied().flatten();
            c.round_count = r.counts.get(i).copied().unwrap_or(0);
            c.score = r.scores.get(i).copied().flatten();
            c.end_mean = r.end_means.get(i).copied().flatten();
            c.end_count = r.end_counts.get(i).copied().unwrap_or(0);
        }
        h.stats.rounds_continuations +=
            u64::from(pe.rounds.as_ref().map(|x| x.continuations).unwrap_or(0));
        h.stats.rounds_searches += u64::from(pe.rounds.as_ref().map(|x| x.searches).unwrap_or(0));
    }
    rounds::stamp_rounds_explain(h, &mut pe);
    let first = &cands[chosen].actions[0];
    let ix = legal_index(legal, first).unwrap_or(search_pick);
    let steps = install_line(
        h,
        db,
        state,
        me,
        &cands[chosen],
        plan_seed,
        judged,
        search_roots.first().copied(),
        search_deal,
    );
    if steps.len() > 1 {
        h.plans_runtime.plan = Some(ActivePlan {
            judged_value: judged,
            steps,
            step_ix: 1,
        });
    } else {
        h.plans_runtime.plan = None;
    }
    h.plans_runtime.last_explain = Some(pe);
    h.last_value = Some(judged);
    ix
}

pub(super) fn collect_plan_pairs(
    world_results: &[WorldSearchResult],
    acc: &[f32],
    n: &[u32],
    worst: &[f32],
    best: &[f32],
    h: &H0,
) -> Vec<PlanPair> {
    let mut agg = vec![0.0f32; acc.len()];
    for j in 0..acc.len() {
        if n[j] == 0 {
            continue;
        }
        agg[j] = root_agg_spread(acc[j], n[j], worst[j], best[j], h.pess, h.spreadpess, h.wv);
    }
    let mut pairs = Vec::new();
    for wr in world_results {
        for (j, pv) in wr.plan_pvs.iter().enumerate() {
            let Some(actions) = pv else {
                continue;
            };
            if n.get(j).copied().unwrap_or(0) == 0 {
                continue;
            }
            pairs.push(PlanPair {
                j,
                r: wr.r as u32,
                root_agg: agg[j],
                actions: actions.clone(),
            });
        }
    }
    pairs
}

/// Look session for job/wasm workers: batches of `(plan, world)` → `f32`.
#[derive(Clone, Debug)]
pub(super) struct JobLook {
    cands: Vec<Cand>,
    plan_seed: u64,
    search_pick: usize,
    search_v: f32,
    live: Vec<usize>,
    values: Vec<Vec<f32>>,
    next_world: u32,
    planw: u32,
    current: Vec<(u32, u32)>,
    pub stage: u32,
    prune_extra: f32,
    merged: u32,
    parent_vals: Vec<Vec<f32>>,
    allow_single: bool,
    /// When `planvar>0`, keep looking even with one live line (native `look_and_choose`).
    keep_single: bool,
}

pub(crate) enum LookAdvance {
    Tasks { stage: u32, tasks: Vec<(u32, u32)> },
    Choose,
}

/// Look stages 0, 3, 5, …; even stages ≥ 2 are rounds (see [`rounds::is_rounds_look_stage`]).
pub(crate) fn var_look_stage(gen: u32) -> u32 {
    2 * gen + 1
}

impl JobLook {
    fn from_cands(
        cands: Vec<Cand>,
        plan_seed: u64,
        search_pick: usize,
        search_v: f32,
        planw: u32,
        prune_extra: f32,
        merged: u32,
    ) -> Self {
        let n = cands.len();
        Self {
            cands,
            plan_seed,
            search_pick,
            search_v,
            live: (0..n).collect(),
            values: vec![Vec::new(); n],
            next_world: 0,
            planw: planw.max(1),
            current: Vec::new(),
            stage: 0,
            prune_extra,
            merged,
            parent_vals: Vec::new(),
            allow_single: false,
            keep_single: false,
        }
    }

    pub fn for_var_news(
        cands: Vec<Cand>,
        plan_seed: u64,
        search_pick: usize,
        search_v: f32,
        planw: u32,
        prune_extra: f32,
        merged: u32,
        stage: u32,
        parent_vals: Vec<Vec<f32>>,
    ) -> Self {
        let mut s = Self::from_cands(
            cands,
            plan_seed,
            search_pick,
            search_v,
            planw,
            prune_extra,
            merged,
        );
        s.stage = stage;
        s.parent_vals = parent_vals;
        s.allow_single = true;
        s
    }

    pub fn plan_seed(&self) -> u64 {
        self.plan_seed
    }

    pub fn plan_actions(&self) -> Vec<Vec<Action>> {
        self.cands.iter().map(|c| c.actions.clone()).collect()
    }

    pub fn cands(&self) -> &[Cand] {
        &self.cands
    }

    pub fn live(&self) -> &[usize] {
        &self.live
    }

    pub fn values(&self) -> &[Vec<f32>] {
        &self.values
    }

    pub fn search_pick(&self) -> usize {
        self.search_pick
    }

    pub fn search_v(&self) -> f32 {
        self.search_v
    }

    pub fn merged(&self) -> u32 {
        self.merged
    }

    /// Append ranked news (indices into `news`) and return their new global indices.
    pub fn absorb_ranked_news(
        &mut self,
        news: &[Cand],
        news_values: &[Vec<f32>],
        ranked: &[usize],
    ) -> Vec<usize> {
        let mut out = Vec::with_capacity(ranked.len());
        for &i in ranked {
            let ix = self.cands.len();
            self.cands.push(news[i].clone());
            self.values
                .push(news_values.get(i).cloned().unwrap_or_default());
            self.live.push(ix);
            out.push(ix);
        }
        out
    }

    pub fn look_result(&self) -> LookResult {
        let (means, counts) = self.means_counts();
        LookResult {
            chosen: self.choose(),
            means,
            counts,
            live: self.live.clone(),
            adapted: vec![0; self.cands.len()],
            values: self.values.clone(),
        }
    }

    pub fn next_tasks(&mut self) -> Vec<(u32, u32)> {
        let end = (self.next_world + LOOK_BATCH).min(self.planw);
        let mut tasks = Vec::new();
        for w in self.next_world..end {
            for &q in &self.live {
                tasks.push((q as u32, w));
            }
        }
        self.current = tasks.clone();
        tasks
    }

    pub fn provide(&mut self, values: &[f32], abort: bool) -> Result<LookAdvance, String> {
        if values.len() != self.current.len() {
            return Err(format!(
                "expected {} look values, got {}",
                self.current.len(),
                values.len()
            ));
        }
        for (i, &(q, _)) in self.current.iter().enumerate() {
            self.values[q as usize].push(values[i]);
        }
        let batch_end = self
            .current
            .iter()
            .map(|(_, w)| *w + 1)
            .max()
            .unwrap_or(self.next_world);
        self.next_world = batch_end;
        self.current.clear();
        if !abort && self.next_world < self.planw && self.next_world.is_multiple_of(LOOK_BATCH) {
            if !self.parent_vals.is_empty() {
                self.live = prune_vs_parent(
                    &self.parent_vals,
                    &self.values,
                    &self.live,
                    self.prune_extra,
                );
                if self.live.is_empty() {
                    return Ok(LookAdvance::Choose);
                }
            } else {
                self.live = prune_live(&self.values, &self.live, self.prune_extra);
                if self.live.len() <= 1 && !self.keep_single {
                    return Ok(LookAdvance::Choose);
                }
            }
        }
        // Native `look_new_lines` prunes vs the parent after the last world too.
        if !abort && self.next_world >= self.planw && !self.parent_vals.is_empty() {
            self.live = prune_vs_parent(
                &self.parent_vals,
                &self.values,
                &self.live,
                self.prune_extra,
            );
        }
        let dead = if self.allow_single || self.keep_single {
            self.live.is_empty()
        } else {
            self.live.len() <= 1
        };
        if abort || self.next_world >= self.planw || dead {
            return Ok(LookAdvance::Choose);
        }
        let tasks = self.next_tasks();
        Ok(LookAdvance::Tasks {
            stage: self.stage,
            tasks,
        })
    }

    pub fn choose(&self) -> usize {
        let means: Vec<(usize, f32)> = self
            .live
            .iter()
            .filter(|&&q| !self.values[q].is_empty())
            .map(|&q| (q, mean_f32(&self.values[q])))
            .collect();
        let best = means
            .iter()
            .max_by(|a, b| {
                a.1.partial_cmp(&b.1)
                    .unwrap_or(std::cmp::Ordering::Equal)
                    .then(b.0.cmp(&a.0))
            })
            .map(|x| x.0)
            .unwrap_or(0);
        let best_m = mean_f32(&self.values[best]);
        let mut chosen = best;
        if let Some((own, _)) = self.cands.iter().enumerate().find(|(_, c)| c.carried) {
            if self.live.contains(&own) && !self.values[own].is_empty() {
                let om = mean_f32(&self.values[own]);
                if om >= best_m - CARRIED_SLACK {
                    chosen = own;
                }
            }
        }
        chosen
    }

    pub fn means_counts(&self) -> (Vec<f32>, Vec<u32>) {
        let counts: Vec<u32> = self.values.iter().map(|v| v.len() as u32).collect();
        let ms: Vec<f32> = self.values.iter().map(|v| mean_f32(v)).collect();
        (ms, counts)
    }
}

thread_local! {
    static CACHED_SPEC: RefCell<Option<Box<(String, H0)>>> = const { RefCell::new(None) };
}

/// Last-used h0 spec, parsed once per distinct string on this thread.
pub fn cached_h0(spec: &str) -> Result<H0, String> {
    CACHED_SPEC.with(|slot| {
        let mut g = slot.borrow_mut();
        if let Some((s, h)) = g.as_deref() {
            if s == spec {
                return Ok(h.clone());
            }
        }
        let h = match crate::policy::AnyPolicy::parse_spec(spec) {
            Ok(crate::policy::AnyPolicy::H0(h)) => h,
            Ok(_) => return Err("requires an h0 spec".into()),
            Err(e) => return Err(e),
        };
        *g = Some(Box::new((spec.to_string(), h.clone())));
        Ok(h)
    })
}

thread_local! {
    /// Per-thread: cargo test runs this file's tests side by side; a process-wide
    /// count would include other tests that arm explain with `planadapt=1`.
    static COUNT_LOOK_ADAPTED_CALLS: Cell<u32> = const { Cell::new(0) };
}

/// Test hook: how many times the job/pool host replayed look worlds for `adapted`.
#[doc(hidden)]
pub fn take_count_look_adapted_calls() -> u32 {
    COUNT_LOOK_ADAPTED_CALLS.with(|c| c.replace(0))
}

fn count_look_adapted(
    h: &H0,
    db: &CardDb,
    origin: &State,
    me: PlayerId,
    cands: &[Cand],
    plan_seed: u64,
    counts: &[u32],
) -> Vec<u32> {
    COUNT_LOOK_ADAPTED_CALLS.with(|c| c.set(c.get() + 1));
    if !h.planadapt {
        return vec![0; cands.len()];
    }
    let mut out = vec![0u32; cands.len()];
    for (q, c) in cands.iter().enumerate() {
        let n = counts.get(q).copied().unwrap_or(0);
        for w in 0..n {
            let (_, took) = value_one_world(
                h, db, origin, me, &c.actions, plan_seed, w, None, None, None, None,
            );
            if took {
                out[q] += 1;
            }
        }
    }
    out
}

/// One look world: deal, apply the plan, score the end (`plans` judge).
pub fn plans_look_world(
    spec: &str,
    db: &CardDb,
    origin: &State,
    plan: &[Action],
    plan_seed: u64,
    world: u32,
) -> Result<f32, String> {
    let h = cached_h0(spec)?;
    let me = acting_player(origin);
    Ok(value_one_world(
        &h, db, origin, me, plan, plan_seed, world, None, None, None, None,
    )
    .0)
}

/// Whole-turn `plans` host for the browser / job protocol.
#[derive(Clone, Debug, Default)]
pub struct PlansHost {
    runtime: PlansRuntime,
    plans: u32,
}

#[derive(Debug, Clone)]
pub enum PlansHostOutcome {
    Off,
    Follow { index: usize },
    Search { carried: Option<Vec<Action>> },
}

impl PlansHost {
    pub fn from_spec(spec: &str) -> Result<Self, String> {
        let h = match crate::policy::AnyPolicy::parse_spec(spec) {
            Ok(crate::policy::AnyPolicy::H0(h)) => h,
            Ok(_) => return Err("PlansHost requires an h0 spec".into()),
            Err(e) => return Err(e),
        };
        Ok(Self {
            runtime: PlansRuntime::default(),
            plans: h.plans,
        })
    }

    pub fn reset(&mut self) {
        self.runtime = PlansRuntime::default();
    }

    pub fn plans(&self) -> u32 {
        self.plans
    }

    pub fn begin_decision(
        &mut self,
        h: &mut H0,
        db: &CardDb,
        state: &State,
        legal: &[Action],
        recording: bool,
    ) -> PlansHostOutcome {
        if self.plans == 0 {
            return PlansHostOutcome::Off;
        }
        h.plans_runtime = self.runtime.clone();
        if let Some(ix) = try_plans_follow(h, db, state, legal, recording) {
            self.runtime = h.plans_runtime.clone();
            return PlansHostOutcome::Follow { index: ix };
        }
        self.runtime = h.plans_runtime.clone();
        PlansHostOutcome::Search {
            carried: self.runtime.carried.clone(),
        }
    }

    pub fn install_from(&mut self, h: &H0) {
        self.runtime = h.plans_runtime.clone();
    }

    pub fn has_plan(&self) -> bool {
        self.runtime.plan.is_some()
    }

    /// Remaining steps from a finished job (`view_key`, action), as the browser
    /// protocol sends them. Empty `steps` drops the plan (shortcut / no keep).
    pub fn install_remaining(&mut self, steps: Vec<(u64, Action)>, judged: f32) {
        self.runtime.carried = None;
        if steps.is_empty() {
            self.runtime.plan = None;
            return;
        }
        self.runtime.plan = Some(ActivePlan {
            judged_value: judged,
            steps: steps
                .into_iter()
                .map(|(view_key, action)| PlanStep { view_key, action })
                .collect(),
            step_ix: 0,
        });
    }
}

pub(super) fn begin_job_look(
    h: &mut H0,
    db: &CardDb,
    state: &State,
    me: PlayerId,
    pairs: &[PlanPair],
    subset: &[Action],
    cand: &[usize],
    legal: &[Action],
    search_pick: usize,
    plan_seed: u64,
    carried: Option<Vec<Action>>,
    search_roots: &[u64],
    search_deal: Option<u64>,
    search_states: &[State],
    leftover: u32,
) -> Result<JobLook, usize> {
    h.plans_runtime.last_plan_seed = plan_seed;
    h.plans_runtime.last_pairs = pairs.to_vec();
    h.plans_runtime.last_search_action = legal.get(search_pick).cloned();
    h.stats.plans_searches += 1;
    let search_v = h.last_value.unwrap_or(0.0);
    let search_j = cand.iter().position(|&i| i == search_pick);
    let mut built = build_candidates(
        pairs,
        subset,
        search_j,
        search_v,
        h.planin,
        h.plans.max(1) as usize,
        carried.as_deref(),
        legal,
        h.lostrace && search_v <= -EXTREME,
    );
    if !settled(h, search_v) {
        built.extend(bonus_cands(
            h,
            db,
            state,
            me,
            legal,
            leftover,
            search_states,
        ));
        built.extend(planfirst_cands(h, db, state, me, legal, plan_seed));
        built.extend(planpol_cands(h, db, state, me, plan_seed));
    }
    let (mut cands, merged) = merge_equivalent_plans(h, db, state, me, plan_seed, built);
    if h.planopen {
        let world0 = deal_plan_world(h, state, me, plan_seed, 0, None, false, None, None);
        cands.extend(open_copies(h, db, &world0, me, &cands));
    }
    if cands.is_empty() {
        h.plans_runtime.plan = None;
        h.plans_runtime.last_explain = Some(PlansExplain {
            followed: false,
            candidates: Vec::new(),
            chosen: 0,
            look_changed: false,
            merged,
            rounds: None,
        });
        return Err(search_pick);
    }
    let need_look =
        cands.len() > 1 || (h.planvar > 0 && !cands.is_empty() && !settled(h, search_v));
    if !need_look {
        let first = &cands[0].actions[0];
        let ix = legal_index(legal, first).unwrap_or(search_pick);
        let steps = install_from_world0(
            h,
            db,
            state,
            me,
            &cands[0].actions,
            plan_seed,
            search_v,
            search_roots.first().copied(),
            search_deal,
        );
        if steps.len() > 1 {
            h.plans_runtime.plan = Some(ActivePlan {
                judged_value: search_v,
                steps,
                step_ix: 1,
            });
        } else {
            h.plans_runtime.plan = None;
        }
        let look_changed = legal.get(ix) != h.plans_runtime.last_search_action.as_ref();
        let world0 = look_world0(false, h, state, me, plan_seed);
        h.plans_runtime.last_explain = Some(PlansExplain {
            followed: false,
            candidates: cand_explain(
                Some(db),
                world0.as_ref(),
                state,
                &cands,
                &[Some((search_v, 0))],
                &[],
                0,
                lines_on(h),
            ),
            chosen: 0,
            look_changed,
            merged,
            rounds: None,
        });
        h.last_value = Some(search_v);
        return Err(ix);
    }
    h.stats.plans_looks += 1;
    h.plans_runtime.kills = Default::default();
    let mut look = JobLook::from_cands(
        cands,
        plan_seed,
        search_pick,
        search_v,
        h.planw,
        if h.rounds > 0 { h.roundin } else { 0.0 },
        merged,
    );
    look.keep_single = h.planvar > 0;
    Ok(look)
}

pub(super) fn finish_job_look(
    h: &mut H0,
    db: &CardDb,
    state: &State,
    me: PlayerId,
    legal: &[Action],
    look: &JobLook,
    search_roots: &[u64],
    search_deal: Option<u64>,
    rounds: Option<rounds::RoundsResult>,
) -> usize {
    let mut chosen = look.choose();
    // The line that is played, with its first draw early (`drawfirst`).
    let played = rounds.as_ref().map_or(chosen, |r| r.chosen);
    let mut cands = std::borrow::Cow::Borrowed(look.cands.as_slice());
    if !is_open_line(h, &cands[played].actions) {
        if let Some(l) = draw_first(h, db, state, me, &cands[played].actions, look.plan_seed) {
            cands.to_mut()[played].actions = l;
        }
    }
    let (means, counts) = look.means_counts();
    let mut judged = means.get(chosen).copied().unwrap_or(look.search_v);
    let mean_opts: Vec<Option<(f32, u32)>> = means
        .iter()
        .zip(counts.iter())
        .map(|(&m, &c)| if c == 0 { None } else { Some((m, c)) })
        .collect();
    let look_ix = legal_index(legal, &cands[chosen].actions[0]).unwrap_or(look.search_pick);
    let world0 = look_world0(false, h, state, me, look.plan_seed);
    let adapted = if h.explain_armed {
        count_look_adapted(h, db, state, me, &cands, look.plan_seed, &counts)
    } else {
        Vec::new()
    };
    let mut pe = PlansExplain {
        followed: false,
        candidates: cand_explain(
            Some(db),
            world0.as_ref(),
            state,
            &cands,
            &mean_opts,
            &adapted,
            chosen,
            lines_on(h),
        ),
        chosen,
        look_changed: legal.get(look_ix) != h.plans_runtime.last_search_action.as_ref(),
        merged: look.merged,
        rounds: None,
    };
    if let Some(rr) = rounds {
        chosen = rr.chosen;
        judged = rr.score;
        pe.chosen = chosen;
        pe.rounds = Some(rr.explain);
        for (i, c) in pe.candidates.iter_mut().enumerate() {
            c.round_mean = rr.means.get(i).copied().flatten();
            c.round_sd = rr.sds.get(i).copied().flatten();
            c.round_count = rr.counts.get(i).copied().unwrap_or(0);
            c.score = rr.scores.get(i).copied().flatten();
            c.end_mean = rr.end_means.get(i).copied().flatten();
            c.end_count = rr.end_counts.get(i).copied().unwrap_or(0);
        }
        h.stats.rounds_continuations +=
            u64::from(pe.rounds.as_ref().map(|r| r.continuations).unwrap_or(0));
        h.stats.rounds_searches += u64::from(pe.rounds.as_ref().map(|r| r.searches).unwrap_or(0));
    }
    rounds::stamp_rounds_explain(h, &mut pe);
    let first = &cands[chosen].actions[0];
    let ix = legal_index(legal, first).unwrap_or(look.search_pick);
    let steps = install_line(
        h,
        db,
        state,
        me,
        &cands[chosen],
        look.plan_seed,
        judged,
        search_roots.first().copied(),
        search_deal,
    );
    if steps.len() > 1 {
        h.plans_runtime.plan = Some(ActivePlan {
            judged_value: judged,
            steps,
            step_ix: 1,
        });
    } else {
        h.plans_runtime.plan = None;
    }
    let look_changed = legal.get(ix) != h.plans_runtime.last_search_action.as_ref();
    pe.look_changed = look_changed;
    h.plans_runtime.last_explain = Some(pe);
    h.last_value = Some(judged);
    ix
}

#[cfg(test)]
mod double_press {
    use super::*;

    #[test]
    fn pressed_on_and_off_again_leaves_the_line() {
        let line = |s: &str| -> Vec<Action> {
            s.chars()
                .map(|c| {
                    if c == 'x' {
                        Action::BonusPp
                    } else {
                        Action::EndTurn
                    }
                })
                .collect()
        };
        for (before, after) in [
            ("x.", "x."),
            ("xx.", "."),
            ("xxx.", "x."),
            ("xxxx.", "."),
            (".xx.x.", "..x."),
            (".x.x", ".x.x"),
        ] {
            let mut got = line(before);
            drop_double_press(&mut got);
            assert_eq!(got, line(after), "{before}");
        }
    }
}

#[cfg(test)]
mod last_world_prune {
    use super::*;

    fn var_cand() -> Cand {
        Cand {
            score: 0.0,
            j: 0,
            r: 0,
            worlds: 0,
            actions: vec![Action::EndTurn],
            carried: false,
            src: PlanSrc::Var(1),
            parent: Some(0),
            whole: None,
        }
    }

    #[test]
    fn last_look_world_prunes_vs_parent() {
        let cands = vec![var_cand(), var_cand()];
        let parent_vals = vec![vec![0.0; 4], vec![0.0; 4]];
        let mut look = JobLook::for_var_news(cands, 1, 0, 0.0, 4, 12.0, 0, 1, parent_vals);
        let tasks = look.next_tasks();
        assert_eq!(tasks.len(), 8, "2 live × 4 worlds");
        let mut values = vec![0.0f32; 8];
        for (i, &(q, _)) in look.current.iter().enumerate() {
            values[i] = if q == 1 { -100.0 } else { 0.0 };
        }
        let adv = look.provide(&values, false).expect("provide");
        assert!(matches!(adv, LookAdvance::Choose));
        assert_eq!(
            look.live(),
            &[0],
            "last prune must drop the worse var line, live={:?}",
            look.live()
        );
    }
}

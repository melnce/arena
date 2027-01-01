//! Player policies: random-legal, first-legal, and H0 (determinized search).
//!
//! This module (and `encode` / `search_key` / `determinize`) must compile for
//! `wasm32-unknown-unknown`: no `std::time::{Instant, SystemTime}`, threads,
//! rayon, or `getrandom` without the js feature. The built-in value model is
//! `include_str!`-embedded and parsed once through `OnceLock`.
//! `ValueNet::load` / `MulliganTable::load` / `MullCardsTable::load` /
//! `EndptsTable::load` / `HandTable::load` use `std::fs` and are never called from wasm (they
//! compile on wasm32). The node cap is the only search
//! budget. `Policy` is object-safe so WASM can hold `Box<dyn Policy>`.

mod endpts;
mod explain;
mod fuse_guard;
mod h0;
mod mullcards;
mod mulligan;
mod needs;
mod net;
mod pnet;
#[cfg(feature = "h0-prof")]
#[path = "prof.rs"]
mod prof;
#[cfg(not(feature = "h0-prof"))]
#[path = "prof_stub.rs"]
mod prof;
mod record;
mod xrules;

use std::sync::OnceLock;

use crate::determinize::{HREAD_DELTA, HREAD_EPS_FA, HREAD_EPS_S};

pub use crate::hand::{
    builtin_hand, builtin_hand_v2, load_hand, HandOpts, HandTable, BUILTIN_HAND_NAME,
    BUILTIN_HAND_V2_NAME,
};
pub use endpts::{
    builtin_endpts, builtin_endpts_quick, builtin_endpts_quick_v6, builtin_endpts_v2,
    builtin_endpts_v7, endpts_phase, fingerprint_starting, load_endpts, mix_combine, numbers,
    own_turn, phase_from_t, report as endpts_report, EndptsOpts, EndptsReport, EndptsTable,
    BUILTIN_ENDPTS_NAME, BUILTIN_ENDPTS_QUICK_NAME, BUILTIN_ENDPTS_QUICK_V6_NAME,
    BUILTIN_ENDPTS_V2_NAME, BUILTIN_ENDPTS_V7_NAME, NUMBER_NAMES,
};
#[cfg(not(target_arch = "wasm32"))]
pub use endpts::{
    builtin_endpts_quick_v2, builtin_endpts_quick_v3, builtin_endpts_quick_v4,
    builtin_endpts_quick_v5, builtin_endpts_v3, builtin_endpts_v4, builtin_endpts_v5,
    builtin_endpts_v6, BUILTIN_ENDPTS_QUICK_V2_NAME, BUILTIN_ENDPTS_QUICK_V3_NAME,
    BUILTIN_ENDPTS_QUICK_V4_NAME, BUILTIN_ENDPTS_QUICK_V5_NAME, BUILTIN_ENDPTS_V3_NAME,
    BUILTIN_ENDPTS_V4_NAME, BUILTIN_ENDPTS_V5_NAME, BUILTIN_ENDPTS_V6_NAME,
};
pub use explain::{
    choose_path_code, CandidateRecord, ChoosePath, DrawnExplain, ExplainRecord, LostRerankRecord,
    MullExplainRecord, PlanCandExplain, PlansExplain, PvEnd, PvLeaf, RoundsEndExplain,
    RoundsExplain, WorldRecord, CHOOSE_PATH_NONE,
};
pub use fuse_guard::fuse_is_noop;
pub use h0::bot_turn_still_active;
pub use h0::job::bestof::{
    bot_plan_view_eq, bot_plan_view_key, decode_engine_action, encode_engine_action, follow_index,
    judge_deal_seed, judge_end_value_at, judge_plan_end, judge_plan_reduce, judge_plan_terminal,
    judge_plan_world, judge_world_seed, mix_seed, own_turn_bot_decision, parse_h0_policy,
    plan_base_from_spec, plan_deal_base, plan_seed_from_decision_seed, refuse_bestof,
    rollout_continues, rollout_decision_seed, rollout_search_base, rollout_spec, strip_bestof_keys,
    BestofCounters, BestofHost, BestofOutcome, JUDGE_DEAL_SEED_SALT, ROLLOUT_SEED_BUMP,
};
pub use h0::job::plans::{
    apply_plan, apply_plan_adapt, cached_h0, deal_plan_world, earlier_draw, own_part, own_word,
    plan_end_value, planadapt_seed, planadapt_split, plans_look_world,
    take_count_look_adapted_calls, PlanPair, PlansHost, PlansHostOutcome, PLANADAPT_LOOK_SALT,
    PLANADAPT_ROUND_SALT,
};
pub use h0::job::planvar::{local_plan_lines, plan_legal_in_world0};
pub use h0::job::roundend::{pack_end, unpack_end, END_DEEP, END_WORLD, KILL_WORLD};
pub use h0::job::rounds::{
    continuation_end_game, continuation_value, continuation_value_end, deal_round_world,
    play_quick_turn, rounds_look_world, score_continuation, score_half_turn, ROUND_CLIP,
};
pub use h0::job::{
    kill_det, kill_det_skip, kill_roll, kill_roll_skip, world, world_skip, H0Job, JobStep,
    KillDetOutcome, KillRollOutcome, PlanTask, WorldOutcome,
};
pub use h0::{
    builtin_mulligan, builtin_net, builtin_net_by_name, builtin_order, builtin_order_by_name,
    builtin_order_v59, builtin_order_v60, builtin_own_v1, builtin_own_v6, builtin_value_v106,
    builtin_value_v112, fuse_completion_partner_sets, Alloc, Deal, Info, MullMode, SearchStats,
    ValueVersion, Weights, Wseed, BUILTIN_MULLIGAN_NAME, BUILTIN_NET_NAME, BUILTIN_ORDER_NAME,
    BUILTIN_ORDER_V59_NAME, BUILTIN_ORDER_V60_NAME, BUILTIN_OWN_V1_NAME, BUILTIN_OWN_V6_NAME,
    BUILTIN_VALUE_V106_NAME, BUILTIN_VALUE_V112_NAME, H0,
};
#[cfg(not(target_arch = "wasm32"))]
pub use h0::{
    builtin_own_v2, builtin_own_v3, builtin_own_v4, builtin_own_v5, builtin_value_v107,
    builtin_value_v108, builtin_value_v110, builtin_value_v111, builtin_value_v64,
    builtin_value_v65, builtin_value_v66, builtin_value_v69, builtin_value_v73, builtin_value_v75,
    builtin_value_v77, builtin_value_v83, builtin_value_v87, builtin_value_v89, builtin_value_v92,
    builtin_value_v97, BUILTIN_OWN_V2_NAME, BUILTIN_OWN_V3_NAME, BUILTIN_OWN_V4_NAME,
    BUILTIN_OWN_V5_NAME, BUILTIN_VALUE_V107_NAME, BUILTIN_VALUE_V108_NAME, BUILTIN_VALUE_V110_NAME,
    BUILTIN_VALUE_V111_NAME, BUILTIN_VALUE_V64_NAME, BUILTIN_VALUE_V65_NAME,
    BUILTIN_VALUE_V66_NAME, BUILTIN_VALUE_V69_NAME, BUILTIN_VALUE_V73_NAME, BUILTIN_VALUE_V75_NAME,
    BUILTIN_VALUE_V77_NAME, BUILTIN_VALUE_V83_NAME, BUILTIN_VALUE_V87_NAME, BUILTIN_VALUE_V89_NAME,
    BUILTIN_VALUE_V92_NAME, BUILTIN_VALUE_V97_NAME,
};
pub use mullcards::{
    builtin_mullcards, builtin_mullcards_v4, load_mullcards, score_hand, MullCardsDeck,
    MullCardsTable, MullCardsTerms, BUILTIN_MULLCARDS_NAME, BUILTIN_MULLCARDS_V4_NAME,
};
#[cfg(not(target_arch = "wasm32"))]
pub use mullcards::{
    builtin_mullcards_v2, builtin_mullcards_v3, BUILTIN_MULLCARDS_V2_NAME,
    BUILTIN_MULLCARDS_V3_NAME,
};
pub use mulligan::{
    deck_fingerprint_counts, deck_fingerprint_player, mulligan_seat, DeckMulligan, MulliganTable,
};
pub use needs::{CardNeeds, NeedsTable, SkippedAmount};
pub use net::{random_residual_json, NetArch, ValueNet};
#[cfg(not(target_arch = "wasm32"))]
pub use pnet::{builtin_policy, builtin_policy_v2, BUILTIN_POLICY_NAME, BUILTIN_POLICY_V2_NAME};
pub use pnet::{builtin_policy_v3, PolicyNet, BUILTIN_POLICY_V3_NAME};
#[doc(hidden)]
pub use pnet::{
    encode_f16_array, encoding3_zones, encoding3_zones_with_board_strides,
    encoding3_zones_with_hand_boosts, random_policy_json, random_policy_json_with_hand_boosts,
    random_policy_json_with_vocab, random_policy_json_with_zones, ActionRow,
};

/// Sparse first-layer sum. AVX / simd128 / scalar; same bits.
#[doc(hidden)]
pub fn accumulate_hidden(h: &mut [f32], items: &[(u32, f32)], cols: &[f32]) {
    arena_simd::accumulate(h, items, cols);
}

/// Scalar reference for identity tests.
#[doc(hidden)]
pub fn accumulate_hidden_scalar(h: &mut [f32], items: &[(u32, f32)], cols: &[f32]) {
    arena_simd::accumulate_scalar(h, items, cols);
}

/// AVX path when the chip has it.
#[doc(hidden)]
pub fn accumulate_hidden_avx(h: &mut [f32], items: &[(u32, f32)], cols: &[f32]) -> bool {
    arena_simd::accumulate_avx_if_available(h, items, cols)
}
#[cfg(feature = "h0-prof")]
pub use prof::{
    merge_decisions, reset_decision, take_decision, DecisionProf, DupKind, DupRow, Zone, ZoneRow,
};
pub use record::{Recorder, Sample};
pub use xrules::{
    action_plays_printed_one, action_plays_thestae, combo3_applies, filter_cand_xrules,
    filter_cand_xrules_drops, keep1_applies, pp4_applies, thestae1_applies, XRules, XRulesDrops,
    THESTAE, THESTAE_CREST,
};

use crate::action::Action;
use crate::db::CardDb;
use crate::rng::Xoshiro256ss;
use crate::state::State;

/// Object-safe player. WASM holds `Box<dyn Policy>` from [`by_name`].
pub trait Policy {
    fn choose(
        &mut self,
        db: &CardDb,
        state: &State,
        legal: &[Action],
        rng: &mut Xoshiro256ss,
    ) -> usize;

    /// Value the policy computed for the position at its most recent
    /// [`choose`], from the acting player's perspective, on the leaf's
    /// scale (`[-wv, wv]`). `None` when it did not search.
    fn last_value(&self) -> Option<f32> {
        None
    }

    /// Which branch decided at the most recent [`choose`]. `None` for policies
    /// that do not track it (`Random`, `FirstLegal`). `H0` mirrors the explain
    /// record's `path` for that decision.
    fn last_path(&self) -> Option<ChoosePath> {
        None
    }
}

const NAMES: &[&str] = &["random", "first-legal", "h0"];

/// Names [`by_name`] accepts, in announcement order.
pub fn names() -> &'static [&'static str] {
    NAMES
}

/// Construct a policy by the stable WASM / bench name.
///
/// `seed` is accepted so a host can pass the game seed at construction;
/// `Random` / `FirstLegal` / `H0` do not store it — `choose` uses the
/// caller-supplied rng (typically `policy_rng(seed)`). Unknown names and
/// malformed specs return `None` (the WASM client still lists only
/// [`names`]).
pub fn by_name(name: &str, seed: u64) -> Option<Box<dyn Policy>> {
    let _ = seed;
    Some(Box::new(AnyPolicy::parse_spec(name).ok()?))
}

#[derive(Debug, Clone, Copy, Default)]
pub struct Random;

impl Policy for Random {
    fn choose(
        &mut self,
        _db: &CardDb,
        _state: &State,
        legal: &[Action],
        rng: &mut Xoshiro256ss,
    ) -> usize {
        if legal.is_empty() {
            return 0;
        }
        rng.gen_range(legal.len() as u32) as usize
    }
}

#[derive(Debug, Clone, Copy, Default)]
pub struct FirstLegal;

impl Policy for FirstLegal {
    fn choose(
        &mut self,
        _db: &CardDb,
        _state: &State,
        legal: &[Action],
        _rng: &mut Xoshiro256ss,
    ) -> usize {
        let _ = legal;
        0
    }
}

#[derive(Debug, Clone)]
#[allow(clippy::large_enum_variant)]
pub enum AnyPolicy {
    Random(Random),
    FirstLegal(FirstLegal),
    H0(H0),
}

impl AnyPolicy {
    pub fn parse(s: &str) -> Self {
        Self::parse_spec(s).unwrap_or_else(|e| panic!("{e}"))
    }

    /// `"random"` | `"first-legal"` | `"h0"` ([`H0::default`]) | `"h0-fast"`
    /// ([`H0::fast`]) | `"h0:depth=6,beam=4,k=4,nodes=2000"` — any subset of
    /// keys, the rest default; `k` = `determinizations`, `nodes` = `node_cap`.
    /// H0 also accepts `value=v0|v1|net` (default `net` = the built-in
    /// `h0-linear-v4`), `net=<name|path>` or `net=<name|path>+<name|path>+…`
    /// (arithmetic mean of two or more leaves; only
    /// meaningful with `value=net`; `h0:net=<name|path>` alone means
    /// `h0:value=net,net=<name|path>`; members may not contain commas or `+`; a
    /// missing file is a parse error naming the path),
    /// `odepth=` / `obeam=`
    /// (opponent model; `odepth=0` is the greedy line), `ocut=0|1` (stop a
    /// modelled greedy reply once it cannot beat the pair's best exact
    /// value; default `0` is bit-identical to today), `olethal=0|1` (cheap
    /// opponent-lethal sweep on the greedy path; default `1`; `olethal=0`
    /// restores the pre-flip greedy path; ignored when
    /// `odepth≥1`), `oevo=0|1` (extend that sweep with one evolve;
    /// default `1` is the sweep-8b flip; `oevo=0` restores the pre-flip
    /// glance path; only meaningful with `olethal=1` and `odepth=0`;
    /// no hard error for other combinations), `okill=<u32>` (bitmask of
    /// extra kill shapes in the opponent-lethal sweep: bit 1 = Ward break,
    /// 2 = slot-freeing, 4 = play-through; default `0` = off), `omacro=0|1`
    /// (greedy opponent reply credits a `Play` with an evolve on the
    /// just-played slot; default `0` = off), `olsolve=<u32>` (after a
    /// sweep miss, run [`forced_lethal`] with this node budget charged to
    /// the pair cap; default `0` = off), `tkill=<u32>` (on each own-turn
    /// decision — Main, Combat, or Choice — run [`forced_lethal_det`] on the
    /// first determinization before search; default `0` = off),
    /// `tknear=<0..40>` (with `pnet=` only: `0` = `tkill` before the draws;
    /// `n>0` = draw first, then `tkill` only if a drawn turn left the opposing
    /// leader at `n` life or less; default `0`),
    /// `tkroll=<u32>` (after a deterministic miss, run [`forced_lethal`] on the
    /// first determinization and confirm under rerolled dice on every root;
    /// only when `tkill>0`; default `0` = off), `fuseguard=0|1` (drop no-op
    /// fuses from the bot's own root candidates and own-turn search; default
    /// `0` = off), `xrules=<name>+…` (`+`-separated expert root filters;
    /// default empty / off; unknown names are a parse error; canonical
    /// order `thestae1+pp4+keep1+combo3`: `thestae1` holds a lone Thestae
    /// until the evolve-unlock turn, `pp4` keeps Extra PP until that turn
    /// going second, `keep1` holds the last 1-cost card, `combo3` refuses
    /// End Turn while Thestae's crest is up and Combo is below 3), `hbk=<u32>` (after search chooses `EndTurn` with a kill
    /// attack available, re-score `EndTurn` and each kill on fresh
    /// determinizations before `hbcheck`; applies are outside `node_cap`;
    /// default `0` = off), `hbcheck=<u32>` (after search
    /// chooses `EndTurn` with a kill attack available, re-score `EndTurn` per
    /// root with a bounded opponent removal search; applies are outside
    /// `node_cap`; default `0` = off), `osteps=<u32>`
    /// (greedy
    /// forced-`EndTurn` step; default `6`;
    /// hard stop is `osteps+3`), `wv=<f32>` (saturation bound on every
    /// accumulated value; default `80`), `pess=<f32>` (pessimism weight
    /// on the root mean, in `[0, 1]`; default `0` is today's mean;
    /// `1` is the worst determinization), `tt=0|1` (per-decision
    /// transposition table; default `1`), `alloc=root|fair` (how the
    /// node cap is spent across `(root, candidate)` pairs; default
    /// `fair` = per-pair share; `alloc=root` restores the pre-#46
    /// root-major spend), `info=open|fair|draws|all` (what the search is
    /// allowed to know; default `open` = deal the opponent only what the
    /// bot cannot rule out; `fair` = own deck resampled (hand untouched),
    /// opponent resampled — a human with open decklists; `draws` restores
    /// the pre-flip path (own side untouched); `all` is the true hidden
    /// state (opponent hand and deck contents exact; RNG reseeded per root)),
    /// and `w_shadows=`,
    /// `w_earth=`, `w_faith=`, `w_rally=`, `w_boost=`, `w_need=`,
    /// `w_lw=` (f32; only meaningful with `value=v1`),
    /// `lcap=<f>` (consensus-lethal node budget as a fraction of `node_cap`,
    /// in `(0, 1]`; default `0.5` is the sweep-10 flip), and `clip=<c>`
    /// (`c ≥ 0`; standardised-input clamp for the learned leaf; default `5`
    /// is the sweep-10 flip; ignored with `value=v0` / `value=v1`),
    /// `mull=builtin|rule|random|leaf|<path>` (opening keep policy; default
    /// `builtin` is the embedded `mulligan-v3` table; `rule` is cost ≥ 4
    /// send back; `random` draws one `next_u64()` from the rng passed to
    /// `choose` and sends back slot `i` iff bit `i` is set, `i < hand
    /// length`, at most 4 — deterministic for a seed; `leaf` scores each legal
    /// mulligan mask with the value leaf over determinized post-mulligan
    /// positions (`mulls=` sample count, default 32; `mullm=` table margin in
    /// leaf points, default `0`; `mullcards=<name|path>` adds a fitted
    /// per-card score to each mask, default off, only with `mull=leaf`;
    /// built-in name `h0-mullcards-v1`); `<path>` loads a keep table at parse time
    /// like `net=`), `endpts=<name|path>` (measured points at the end of the
    /// bot's own turn, default off, only with a network value; built-in name
    /// `h0-endpts-v1`; optional table `mix.cut` / `mix.own` / `mix.own_net`),
    /// `hand=<name|path>` (weighted opponent-hand deal; default off = uniform
    /// as today; built-in names `h0-hand-v1`, `h0-hand-v2`; refused with `hread=on`; no
    /// effect under `info=all`).
    ///
    /// `Err` names the offending token: unknown policy, unknown key, or bad
    /// number.
    pub fn parse_spec(s: &str) -> Result<AnyPolicy, String> {
        let s = s.trim();
        match s {
            "random" => Ok(AnyPolicy::Random(Random)),
            "first-legal" => Ok(AnyPolicy::FirstLegal(FirstLegal)),
            "h0" => Ok(AnyPolicy::H0(H0::default())),
            "h0-fast" => Ok(AnyPolicy::H0(H0::fast())),
            other if other.starts_with("h0:") => parse_h0_params(&other[3..]).map(AnyPolicy::H0),
            other => Err(format!("unknown policy '{other}'")),
        }
    }

    /// Canonical form: `"random"`, `"first-legal"`, `"h0"`, `"h0-fast"`, or
    /// `"h0:depth=…,beam=…,k=…,nodes=…"` plus `value=v0` / `value=v1` or
    /// `value=net,net=<path>` (the built-in net is the default and is not
    /// printed), non-default
    /// `odepth` / `obeam`, `ocut=1` when the reply cut is on, `olethal=0` / non-default `osteps` when set,
    /// `oevo=0` when the evolve branch is off, non-default `okill`,
    /// `omacro=1` when the greedy reply fuses play→evolve, non-default `olsolve`,
    /// non-default `tkill`, non-default `tkroll`, non-default `hbk`,
    /// non-default `hbcheck`,
    /// `fuseguard=1` when on,
    /// `xrules=<name>+…` when any expert root filter is on,
    /// non-default `wv`,
    /// non-default `pess`, `tt=0` when the table is off, `alloc=root`
    /// when the allocator is the pre-#46 root-major spend, `info=fair`
    /// / `info=draws` / `info=all` when the information regime is not the
    /// default `open`, `mull=rule` / `mull=random` / `mull=leaf` / `mull=<path>` when the
    /// mulligan mode is not the built-in table, `mullcards=<name|path>` when set
    /// (after `mulls` / `mullm`), `endpts=<name|path>` when set, any non-default weight,
    /// non-default `lcap`, non-default `clip`, non-default `horizon`,
    /// non-default `hres`, `deal=block`, `hread=on` or custom weights,
    /// non-default `hreadm`, and `hand=<name|path>` when set.
    /// `"h0"` still round-trips to `"h0"`.
    pub fn spec(&self) -> String {
        match self {
            AnyPolicy::Random(_) => "random".to_string(),
            AnyPolicy::FirstLegal(_) => "first-legal".to_string(),
            AnyPolicy::H0(h) => h0_spec(h),
        }
    }
}

fn h0_spec(h: &H0) -> String {
    if h0_fields_eq(h, &H0::default()) {
        return "h0".to_string();
    }
    if h0_fields_eq(h, &H0::fast()) {
        return "h0-fast".to_string();
    }
    let def = H0::default();
    let mut parts: Vec<String> = Vec::new();
    if h.depth != def.depth
        || h.beam != def.beam
        || h.determinizations != def.determinizations
        || h.node_cap != def.node_cap
    {
        parts.push(format!("depth={}", h.depth));
        parts.push(format!("beam={}", h.beam));
        parts.push(format!("k={}", h.determinizations));
        parts.push(format!("nodes={}", h.node_cap));
    }
    match h.value {
        ValueVersion::V0 => parts.push("value=v0".to_string()),
        ValueVersion::V1 => parts.push("value=v1".to_string()),
        ValueVersion::Net => {
            if let Some(path) = &h.net_path {
                parts.push("value=net".to_string());
                parts.push(format!("net={path}"));
            }
        }
    }
    if let Some(path) = &h.order_path {
        parts.push(format!("order={path}"));
    }
    if let Some(path) = &h.oorder_path {
        parts.push(format!("oorder={path}"));
    } else if h.oorder && h.order_path.is_some() {
        parts.push("oorder=1".to_string());
    }
    if h.odepth != def.odepth {
        parts.push(format!("odepth={}", h.odepth));
    }
    if h.obeam != def.obeam {
        parts.push(format!("obeam={}", h.obeam));
    }
    if h.oopen != def.oopen {
        parts.push(format!("oopen={}", h.oopen));
    }
    if h.ocut {
        parts.push("ocut=1".to_string());
    }
    if h.onext != def.onext {
        parts.push(format!("onext={}", h.onext));
    }
    if h.onextwin != def.onextwin {
        parts.push(format!("onextwin={}", h.onextwin));
    }
    if h.onextleaf != def.onextleaf {
        parts.push(format!("onextleaf={}", u32::from(h.onextleaf)));
    }
    if !h.olethal {
        parts.push("olethal=0".to_string());
    }
    if !h.oevo {
        parts.push("oevo=0".to_string());
    }
    if h.okill != def.okill {
        parts.push(format!("okill={}", h.okill));
    }
    if h.omacro {
        parts.push("omacro=1".to_string());
    }
    if h.olsolve != def.olsolve {
        parts.push(format!("olsolve={}", h.olsolve));
    }
    if h.tkill != def.tkill {
        parts.push(format!("tkill={}", h.tkill));
    }
    if h.tkroll != def.tkroll {
        parts.push(format!("tkroll={}", h.tkroll));
    }
    if h.hbk != def.hbk {
        parts.push(format!("hbk={}", h.hbk));
    }
    if h.hbcheck != def.hbcheck {
        parts.push(format!("hbcheck={}", h.hbcheck));
    }
    if h.fuseguard {
        parts.push("fuseguard=1".to_string());
    }
    if let Some(v) = h.xrules.spec_value() {
        parts.push(format!("xrules={v}"));
    }
    if h.osteps != def.osteps {
        parts.push(format!("osteps={}", h.osteps));
    }
    if h.wv != def.wv {
        parts.push(format!("wv={}", h.wv));
    }
    if h.pess != def.pess {
        parts.push(format!("pess={}", h.pess));
    }
    if h.spreadpess != def.spreadpess {
        parts.push(format!("spreadpess={}", h.spreadpess));
    }
    if h.wargmax {
        parts.push("wargmax=1".to_string());
    }
    if !h.tt {
        parts.push("tt=0".to_string());
    }
    if h.alloc != Alloc::Fair {
        parts.push(format!(
            "alloc={}",
            match h.alloc {
                Alloc::Root => "root",
                Alloc::Fair => unreachable!(),
                Alloc::World => "world",
            }
        ));
    }
    if h.threads != def.threads {
        parts.push(format!("threads={}", h.threads));
    }
    if h.info != Info::Open {
        parts.push(match h.info {
            Info::Fair => "info=fair".to_string(),
            Info::Draws => "info=draws".to_string(),
            Info::All => "info=all".to_string(),
            Info::Open => unreachable!(),
        });
    }
    let w = &h.weights;
    let dw = Weights::default();
    if w.shadows != dw.shadows {
        parts.push(format!("w_shadows={}", w.shadows));
    }
    if w.earth != dw.earth {
        parts.push(format!("w_earth={}", w.earth));
    }
    if w.faith != dw.faith {
        parts.push(format!("w_faith={}", w.faith));
    }
    if w.rally != dw.rally {
        parts.push(format!("w_rally={}", w.rally));
    }
    if w.boost != dw.boost {
        parts.push(format!("w_boost={}", w.boost));
    }
    if w.need != dw.need {
        parts.push(format!("w_need={}", w.need));
    }
    if w.last_words != dw.last_words {
        parts.push(format!("w_lw={}", w.last_words));
    }
    if h.lcap != def.lcap {
        parts.push(format!("lcap={}", h.lcap));
    }
    if h.clip != def.clip {
        parts.push(format!("clip={}", h.clip));
    }
    if !h.fusemacro {
        parts.push("fusemacro=0".to_string());
    }
    if h.bpp1 != def.bpp1 {
        parts.push(format!("bpp1={}", h.bpp1));
    }
    if h.bpp2 != def.bpp2 {
        parts.push(format!("bpp2={}", h.bpp2));
    }
    if h.bppv != def.bppv {
        parts.push(format!("bppv={}", h.bppv));
    }
    if h.horizon != def.horizon {
        parts.push(format!("horizon={}", h.horizon));
    }
    if h.hres != def.hres {
        parts.push(format!("hres={}", h.hres));
    }
    if h.wseed != def.wseed {
        parts.push(match h.wseed {
            Wseed::Off => unreachable!(),
            Wseed::Turn => "wseed=turn".to_string(),
        });
    }
    if h.wbase != def.wbase {
        parts.push(format!("wbase={}", h.wbase.unwrap_or(0)));
    }
    if h.lostrank != def.lostrank {
        parts.push(format!("lostrank={}", h.lostrank));
    }
    if h.deal != def.deal {
        parts.push(match h.deal {
            Deal::Indep => unreachable!(),
            Deal::Block => "deal=block".to_string(),
        });
    }
    if let Some((eps_fa, eps_s, delta)) = h.hread {
        if (eps_fa, eps_s, delta) == (HREAD_EPS_FA, HREAD_EPS_S, HREAD_DELTA) {
            parts.push("hread=on".to_string());
        } else {
            parts.push(format!("hread={eps_fa}/{eps_s}/{delta}"));
        }
    }
    if h.hreadm != def.hreadm {
        parts.push(format!("hreadm={}", h.hreadm));
    }
    if let Some(path) = &h.hand_path {
        parts.push(format!("hand={path}"));
    }
    if h.bestof != def.bestof {
        parts.push(format!("bestof={}", h.bestof));
    }
    if h.bestofk != def.bestofk {
        parts.push(format!("bestofk={}", h.bestofk));
    }
    if h.bestofre != def.bestofre {
        parts.push(format!("bestofre={}", h.bestofre));
    }
    if h.plans != def.plans {
        parts.push(format!("plans={}", h.plans));
    }
    if h.planw != def.planw {
        parts.push(format!("planw={}", h.planw));
    }
    if h.planin != def.planin {
        parts.push(format!("planin={}", h.planin));
    }
    if let Some(v) = h.planoopen {
        parts.push(format!("planoopen={v}"));
    }
    if let Some(v) = h.planhres {
        parts.push(format!("planhres={v}"));
    }
    if h.rounds != def.rounds {
        parts.push(format!("rounds={}", h.rounds));
    }
    if h.roundw != def.roundw {
        parts.push(format!("roundw={}", h.roundw));
    }
    if h.roundp != def.roundp {
        parts.push(format!("roundp={}", h.roundp));
    }
    if h.roundin != def.roundin {
        parts.push(format!("roundin={}", h.roundin));
    }
    if h.roundshare != def.roundshare {
        let [a, b, c, d, e] = h.roundshare;
        parts.push(format!("roundshare={a}/{b}/{c}/{d}/{e}"));
    }
    if h.roundn0 != def.roundn0 {
        parts.push(format!("roundn0={}", h.roundn0));
    }
    if h.roundk != def.roundk {
        parts.push(format!("roundk={}", h.roundk));
    }
    if h.rounddrop != def.rounddrop {
        parts.push(format!("rounddrop={}", h.rounddrop));
    }
    if h.roundeps != def.roundeps {
        parts.push(format!("roundeps={}", h.roundeps));
    }
    if h.roundsd != def.roundsd {
        parts.push(format!("roundsd={}", h.roundsd));
    }
    if h.roundgrow {
        parts.push("roundgrow=1".to_string());
    }
    if h.roundown != def.roundown {
        parts.push(format!("roundown={}", h.roundown));
    }
    if h.roundavg_from != 0 {
        parts.push(format!("roundavg={}-{}", h.roundavg_from, h.roundavg_to));
    }
    if h.okcheck != def.okcheck {
        parts.push(format!("okcheck={}", h.okcheck));
    }
    if h.oknodes != def.oknodes {
        parts.push(format!("oknodes={}", h.oknodes));
    }
    if h.oknear != def.oknear {
        parts.push(format!("oknear={}", h.oknear));
    }
    if h.endw != def.endw {
        parts.push(format!("endw={}", h.endw));
    }
    if h.endp != def.endp {
        parts.push(format!("endp={}", h.endp));
    }
    if h.endcost != def.endcost {
        parts.push(format!("endcost={}", h.endcost));
    }
    if h.endsys != def.endsys {
        parts.push(format!("endsys={}", h.endsys));
    }
    if h.endabs != def.endabs {
        parts.push(format!("endabs={}", h.endabs));
    }
    if h.endscreen != def.endscreen {
        parts.push(format!("endscreen={}", h.endscreen));
    }
    if h.endscreenn != def.endscreenn {
        parts.push(format!("endscreenn={}", h.endscreenn));
    }
    if h.endearly != def.endearly {
        parts.push(format!("endearly={}", h.endearly));
    }
    if h.endsd != def.endsd {
        parts.push(format!("endsd={}", h.endsd));
    }
    if h.endnodes != def.endnodes {
        parts.push(format!("endnodes={}", h.endnodes));
    }
    if h.endpk != def.endpk {
        parts.push(format!("endpk={}", h.endpk));
    }
    if h.endcap != def.endcap {
        parts.push(format!("endcap={}", h.endcap));
    }
    if h.earlycap != 0 {
        parts.push(format!("earlycap={}", h.earlycap));
    }
    if h.planopen {
        parts.push("planopen=1".to_string());
    }
    if h.planadapt {
        parts.push(format!(
            "planadapt={}",
            if h.planadapt_chance { 2 } else { 1 }
        ));
    }
    if h.planfirst {
        parts.push("planfirst=1".to_string());
    }
    if h.planbonus {
        parts.push("planbonus=1".to_string());
    }
    if h.planpol != def.planpol {
        parts.push(format!("planpol={}", h.planpol));
    }
    if h.planpoln != def.planpoln {
        parts.push(format!("planpoln={}", h.planpoln));
    }
    if h.planpolk != def.planpolk {
        parts.push(format!("planpolk={}", h.planpolk));
    }
    if h.lostrace {
        parts.push("lostrace=1".to_string());
    }
    if h.trim {
        parts.push("trim=1".to_string());
    }
    if h.rsync {
        parts.push("rsync=1".to_string());
    }
    if h.planvar != def.planvar {
        parts.push(format!("planvar={}", h.planvar));
    }
    if h.planvarof != def.planvarof {
        parts.push(format!("planvarof={}", h.planvarof));
    }
    if h.planvarp != def.planvarp {
        parts.push(format!("planvarp={}", h.planvarp));
    }
    if h.planvarin != def.planvarin {
        parts.push(format!("planvarin={}", h.planvarin));
    }
    if h.planrace {
        parts.push("planrace=1".to_string());
    }
    if h.vardraw {
        parts.push("vardraw=1".to_string());
    }
    if h.drawfirst {
        parts.push("drawfirst=1".to_string());
    }
    if h.roundline {
        parts.push("roundline=1".to_string());
    }
    if let Some(path) = &h.pnet_path {
        parts.push(format!("pnet={path}"));
        if h.pk != 24 {
            parts.push(format!("pk={}", h.pk));
        }
        if h.ptemp != 1.0 {
            parts.push(format!("ptemp={}", h.ptemp));
        }
        if h.psync != 0 {
            parts.push(format!("psync={}", h.psync));
        }
        if h.tknear != 0 {
            parts.push(format!("tknear={}", h.tknear));
        }
    }
    if let Some(path) = &h.roundbot_path {
        parts.push(format!("roundbot={path}"));
    }
    if let Some(path) = &h.finbot_path {
        parts.push(format!("finbot={path}"));
    }
    if let Some(path) = &h.planbot_path {
        parts.push(format!("planbot={path}"));
    }
    match h.mull {
        MullMode::Rule => parts.push("mull=rule".to_string()),
        MullMode::Random => parts.push("mull=random".to_string()),
        MullMode::Leaf => {
            parts.push("mull=leaf".to_string());
            if h.mulls != 32 {
                parts.push(format!("mulls={}", h.mulls));
            }
            if h.mullm != 0.0 {
                parts.push(format!("mullm={}", h.mullm));
            }
            if let Some(path) = &h.mullcards_path {
                parts.push(format!("mullcards={path}"));
            }
            if h.mulldeals != 0 {
                parts.push(format!("mulldeals={}", h.mulldeals));
            }
        }
        MullMode::Table => {
            if let Some(path) = &h.mull_path {
                parts.push(format!("mull={path}"));
            }
        }
    }
    if let Some(path) = &h.endpts_path {
        parts.push(format!("endpts={path}"));
    }
    format!("h0:{}", parts.join(","))
}

fn h0_fields_eq(a: &H0, b: &H0) -> bool {
    a.depth == b.depth
        && a.beam == b.beam
        && a.determinizations == b.determinizations
        && a.node_cap == b.node_cap
        && a.value == b.value
        && a.odepth == b.odepth
        && a.obeam == b.obeam
        && a.oopen == b.oopen
        && a.ocut == b.ocut
        && a.onext == b.onext
        && a.onextwin == b.onextwin
        && a.onextleaf == b.onextleaf
        && a.olethal == b.olethal
        && a.oevo == b.oevo
        && a.okill == b.okill
        && a.omacro == b.omacro
        && a.olsolve == b.olsolve
        && a.tkill == b.tkill
        && a.tknear == b.tknear
        && a.tkroll == b.tkroll
        && a.hbcheck == b.hbcheck
        && a.hbk == b.hbk
        && a.fuseguard == b.fuseguard
        && a.xrules == b.xrules
        && a.osteps == b.osteps
        && a.wv == b.wv
        && a.pess == b.pess
        && a.spreadpess == b.spreadpess
        && a.wargmax == b.wargmax
        && a.tt == b.tt
        && a.alloc == b.alloc
        && a.threads == b.threads
        && a.info == b.info
        && a.fusemacro == b.fusemacro
        && a.net_path == b.net_path
        && a.leaf_avg.is_none() == b.leaf_avg.is_none()
        && a.leaf_avg
            .as_ref()
            .zip(b.leaf_avg.as_ref())
            .is_none_or(|(x, y)| {
                x.len() == y.len()
                    && x.iter()
                        .zip(y.iter())
                        .all(|(a, b)| std::sync::Arc::ptr_eq(a, b))
            })
        && a.order_path == b.order_path
        && a.oorder_path == b.oorder_path
        && a.oorder == b.oorder
        && a.lcap == b.lcap
        && a.clip == b.clip
        && a.mull == b.mull
        && a.mull_path == b.mull_path
        && a.mulls == b.mulls
        && a.mullm == b.mullm
        && a.mulldeals == b.mulldeals
        && a.mullcards_path == b.mullcards_path
        && a.endpts_path == b.endpts_path
        && a.bpp1 == b.bpp1
        && a.bpp2 == b.bpp2
        && a.bppv == b.bppv
        && a.horizon == b.horizon
        && a.hres == b.hres
        && a.wseed == b.wseed
        && a.wbase == b.wbase
        && a.lostrank == b.lostrank
        && a.deal == b.deal
        && a.hread == b.hread
        && a.hreadm == b.hreadm
        && a.hand_path == b.hand_path
        && a.bestof == b.bestof
        && a.bestofk == b.bestofk
        && a.bestofre == b.bestofre
        && a.plans == b.plans
        && a.planw == b.planw
        && a.planin == b.planin
        && a.planoopen == b.planoopen
        && a.planhres == b.planhres
        && a.rounds == b.rounds
        && a.roundw == b.roundw
        && a.roundp == b.roundp
        && a.roundin == b.roundin
        && a.roundshare == b.roundshare
        && a.roundn0 == b.roundn0
        && a.roundk == b.roundk
        && a.rounddrop == b.rounddrop
        && a.roundeps == b.roundeps
        && a.roundsd == b.roundsd
        && a.roundgrow == b.roundgrow
        && a.roundown == b.roundown
        && a.roundavg_from == b.roundavg_from
        && a.roundavg_to == b.roundavg_to
        && a.okcheck == b.okcheck
        && a.oknodes == b.oknodes
        && a.oknear == b.oknear
        && a.endw == b.endw
        && a.endp == b.endp
        && a.endcost == b.endcost
        && a.endsys == b.endsys
        && a.endabs == b.endabs
        && a.endscreen == b.endscreen
        && a.endscreenn == b.endscreenn
        && a.endearly == b.endearly
        && a.endsd == b.endsd
        && a.endnodes == b.endnodes
        && a.endpk == b.endpk
        && a.endcap == b.endcap
        && a.earlycap == b.earlycap
        && a.planopen == b.planopen
        && a.planadapt == b.planadapt
        && a.planadapt_chance == b.planadapt_chance
        && a.planfirst == b.planfirst
        && a.planbonus == b.planbonus
        && a.planpol == b.planpol
        && a.planpoln == b.planpoln
        && a.planpolk == b.planpolk
        && a.lostrace == b.lostrace
        && a.trim == b.trim
        && a.rsync == b.rsync
        && a.psync == b.psync
        && a.planvar == b.planvar
        && a.planvarof == b.planvarof
        && a.planvarp == b.planvarp
        && a.planvarin == b.planvarin
        && a.planrace == b.planrace
        && a.vardraw == b.vardraw
        && a.drawfirst == b.drawfirst
        && a.roundline == b.roundline
        && a.roundbot_path == b.roundbot_path
        && a.finbot_path == b.finbot_path
        && a.planbot_path == b.planbot_path
        && a.pnet_path == b.pnet_path
        && a.pk == b.pk
        && a.ptemp == b.ptemp
        && weights_eq(&a.weights, &b.weights)
}

fn weights_eq(a: &Weights, b: &Weights) -> bool {
    a.shadows == b.shadows
        && a.earth == b.earth
        && a.faith == b.faith
        && a.rally == b.rally
        && a.boost == b.boost
        && a.need == b.need
        && a.last_words == b.last_words
}

fn parse_h0_params(body: &str) -> Result<H0, String> {
    let mut h = H0::default();
    let mut net_path: Option<String> = None;
    let mut order_path: Option<String> = None;
    let mut oorder_model_path: Option<String> = None;
    let mut mull_path: Option<String> = None;
    let mut mullcards_val: Option<String> = None;
    let mut endpts_val: Option<String> = None;
    let mut hand_val: Option<String> = None;
    let mut pnet_val: Option<String> = None;
    let mut pk_set = false;
    let mut ptemp_set = false;
    let mut tknear_set = false;
    if body.is_empty() {
        return Ok(h);
    }
    for token in body.split(',') {
        let token = token.trim();
        if token.is_empty() {
            return Err("unknown key ''".to_string());
        }
        let Some((key, val)) = token.split_once('=') else {
            return Err(format!("unknown key '{token}'"));
        };
        let key = key.trim();
        let val = val.trim();
        match key {
            "depth" => h.depth = parse_num(val)?,
            "beam" => h.beam = parse_num(val)?,
            "k" => h.determinizations = parse_num(val)?,
            "nodes" => h.node_cap = parse_num(val)?,
            "value" => {
                h.value = match val {
                    "v0" => ValueVersion::V0,
                    "v1" => ValueVersion::V1,
                    "net" => ValueVersion::Net,
                    other => return Err(format!("unknown value '{other}'")),
                }
            }
            "net" => {
                if val.is_empty() {
                    return Err("missing key 'net'".to_string());
                }
                net_path = Some(val.to_string());
            }
            "order" => {
                if val.is_empty() {
                    return Err("missing key 'order'".to_string());
                }
                order_path = Some(val.to_string());
            }
            "oorder" => {
                if val.is_empty() {
                    return Err("missing key 'oorder'".to_string());
                }
                match val {
                    "0" => h.oorder = false,
                    "1" => h.oorder = true,
                    other if other.chars().all(|c| c.is_ascii_digit()) => {
                        return Err(format!("unknown oorder '{other}'"));
                    }
                    other => oorder_model_path = Some(other.to_string()),
                }
            }
            "w_shadows" => h.weights.shadows = parse_num(val)?,
            "w_earth" => h.weights.earth = parse_num(val)?,
            "w_faith" => h.weights.faith = parse_num(val)?,
            "w_rally" => h.weights.rally = parse_num(val)?,
            "w_boost" => h.weights.boost = parse_num(val)?,
            "w_need" => h.weights.need = parse_num(val)?,
            "w_lw" => h.weights.last_words = parse_num(val)?,
            "odepth" => h.odepth = parse_num(val)?,
            "obeam" => h.obeam = parse_num(val)?,
            "oopen" => h.oopen = parse_num(val)?,
            "ocut" => {
                h.ocut = match val {
                    "0" => false,
                    "1" => true,
                    other => return Err(format!("unknown ocut '{other}'")),
                }
            }
            "onext" => h.onext = parse_num(val)?,
            "onextwin" => h.onextwin = parse_num(val)?,
            "onextleaf" => {
                h.onextleaf = match val {
                    "0" => false,
                    "1" => true,
                    other => return Err(format!("unknown onextleaf '{other}'")),
                }
            }
            "osteps" => h.osteps = parse_num(val)?,
            "olethal" => {
                h.olethal = match val {
                    "0" => false,
                    "1" => true,
                    other => return Err(format!("unknown value '{other}'")),
                }
            }
            "oevo" => {
                h.oevo = match val {
                    "0" => false,
                    "1" => true,
                    other => return Err(format!("unknown oevo '{other}'")),
                }
            }
            "okill" => {
                let v: u32 = parse_num(val)?;
                h.okill = v;
            }
            "omacro" => {
                h.omacro = match val {
                    "0" => false,
                    "1" => true,
                    other => return Err(format!("unknown omacro '{other}'")),
                }
            }
            "olsolve" => {
                let v: u32 = parse_num(val)?;
                h.olsolve = v;
            }
            "tkill" => {
                let v: u32 = parse_num(val)?;
                h.tkill = v;
            }
            "tknear" => {
                let v: u32 = parse_num(val)?;
                if v > 40 {
                    return Err(format!("tknear out of range '{val}'"));
                }
                h.tknear = v;
                tknear_set = true;
            }
            "tkroll" => {
                let v: u32 = parse_num(val)?;
                h.tkroll = v;
            }
            "hbcheck" => {
                let v: u32 = parse_num(val)?;
                h.hbcheck = v;
            }
            "hbk" => {
                let v: u32 = parse_num(val)?;
                h.hbk = v;
            }
            "fuseguard" => {
                h.fuseguard = match val {
                    "0" => false,
                    "1" => true,
                    other => return Err(format!("unknown fuseguard '{other}'")),
                };
            }
            "xrules" => {
                h.xrules = xrules::XRules::parse(val)?;
            }
            "wv" => h.wv = parse_num(val)?,
            "pess" => {
                let v: f32 = val.parse().map_err(|_| format!("bad pess '{val}'"))?;
                if !(0.0..=1.0).contains(&v) {
                    return Err(format!("pess out of range '{val}'"));
                }
                h.pess = v;
            }
            "spreadpess" => {
                let v: f32 = val.parse().map_err(|_| format!("bad spreadpess '{val}'"))?;
                if !(0.0..=1.0).contains(&v) {
                    return Err(format!("spreadpess out of range '{val}'"));
                }
                h.spreadpess = v;
            }
            "wargmax" => {
                h.wargmax = match val {
                    "0" => false,
                    "1" => true,
                    other => return Err(format!("unknown wargmax '{other}'")),
                };
            }
            "tt" => {
                h.tt = match val {
                    "0" => false,
                    "1" => true,
                    other => return Err(format!("unknown value '{other}'")),
                }
            }
            "alloc" => {
                h.alloc = match val {
                    "root" => Alloc::Root,
                    "fair" => Alloc::Fair,
                    "world" => Alloc::World,
                    other => return Err(format!("unknown alloc '{other}'")),
                }
            }
            "threads" => {
                let v: u32 = parse_num(val)?;
                if !(1..=64).contains(&v) {
                    return Err(format!("threads out of range '{val}'"));
                }
                h.threads = v;
            }
            "info" => {
                h.info = match val {
                    "open" => Info::Open,
                    "fair" => Info::Fair,
                    "draws" => Info::Draws,
                    "all" => Info::All,
                    other => return Err(format!("unknown info '{other}' (open|fair|draws|all)")),
                }
            }
            "lcap" => {
                let v: f32 = val.parse().map_err(|_| format!("bad lcap '{val}'"))?;
                if !(v.is_finite() && v > 0.0 && v <= 1.0) {
                    return Err(format!("lcap out of range '{val}'"));
                }
                h.lcap = v;
            }
            "clip" => {
                let v: f32 = val.parse().map_err(|_| format!("bad clip '{val}'"))?;
                if !v.is_finite() || v < 0.0 {
                    return Err(format!("clip out of range '{val}'"));
                }
                h.clip = v;
            }
            "fusemacro" => {
                h.fusemacro = match val {
                    "0" => false,
                    "1" => true,
                    other => return Err(format!("unknown fusemacro '{other}'")),
                }
            }
            "bpp1" => {
                let v: u32 = parse_num(val)?;
                if !(1..=6).contains(&v) {
                    return Err(format!("bpp1 out of range '{val}'"));
                }
                h.bpp1 = v;
            }
            "bpp2" => {
                let v: u32 = parse_num(val)?;
                if v < 6 {
                    return Err(format!("bpp2 out of range '{val}'"));
                }
                h.bpp2 = v;
            }
            "bppv" => {
                let v: f32 = val.parse().map_err(|_| format!("bad bppv '{val}'"))?;
                if !v.is_finite() || v < 0.0 {
                    return Err(format!("bppv out of range '{val}'"));
                }
                h.bppv = v;
            }
            "horizon" => {
                let v: u32 = parse_num(val)?;
                if v > 3 {
                    return Err(format!("horizon out of range '{val}'"));
                }
                h.horizon = v;
            }
            "hres" => {
                let v: u32 = parse_num(val)?;
                if v < 1 {
                    return Err(format!("hres out of range '{val}'"));
                }
                h.hres = v;
            }
            "wseed" => {
                h.wseed = match val {
                    "off" => Wseed::Off,
                    "turn" => Wseed::Turn,
                    other => return Err(format!("unknown wseed '{other}'")),
                };
            }
            "wbase" => {
                let v: u64 = parse_num(val)?;
                h.wbase = Some(v);
            }
            "lostrank" => {
                let v: u32 = parse_num(val)?;
                if v > 1_000_000 {
                    return Err(format!("lostrank out of range '{val}'"));
                }
                h.lostrank = v;
            }
            "deal" => {
                h.deal = match val {
                    "indep" => Deal::Indep,
                    "block" => Deal::Block,
                    other => return Err(format!("unknown deal '{other}'")),
                };
            }
            "hread" => {
                if val == "off" {
                    h.hread = None;
                } else if val == "on" {
                    h.hread = Some((HREAD_EPS_FA, HREAD_EPS_S, HREAD_DELTA));
                } else {
                    let parts: Vec<&str> = val.split('/').collect();
                    if parts.len() != 3 {
                        return Err(format!("bad hread '{val}'"));
                    }
                    let eps_fa: f32 = parse_num(parts[0])?;
                    let eps_s: f32 = parse_num(parts[1])?;
                    let delta: f32 = parse_num(parts[2])?;
                    if !(eps_fa > 0.0 && eps_fa <= 1.0)
                        || !(eps_s > 0.0 && eps_s <= 1.0)
                        || !(delta > 0.0 && delta <= 1.0)
                    {
                        return Err(format!("hread out of range '{val}'"));
                    }
                    h.hread = Some((eps_fa, eps_s, delta));
                }
            }
            "hreadm" => {
                let v: u32 = parse_num(val)?;
                if !(1..=4096).contains(&v) {
                    return Err(format!("hreadm out of range '{val}'"));
                }
                h.hreadm = v;
            }
            "hand" => {
                if val.is_empty() {
                    return Err("missing key 'hand'".to_string());
                }
                hand_val = Some(val.to_string());
            }
            "bestof" => {
                let v: u32 = parse_num(val)?;
                if v == 0 {
                    return Err(format!("bestof out of range '{val}'"));
                }
                h.bestof = v;
            }
            "bestofk" => {
                let v: u32 = parse_num(val)?;
                if v == 0 {
                    return Err(format!("bestofk out of range '{val}'"));
                }
                h.bestofk = v;
            }
            "bestofre" => {
                let v: u32 = parse_num(val)?;
                h.bestofre = v;
            }
            "plans" => {
                let v: u32 = parse_num(val)?;
                h.plans = v;
            }
            "planw" => {
                let v: u32 = parse_num(val)?;
                if v == 0 {
                    return Err(format!("planw out of range '{val}'"));
                }
                h.planw = v;
            }
            "planin" => {
                let v: f32 = parse_num(val)?;
                if !v.is_finite() || v < 0.0 {
                    return Err(format!("planin out of range '{val}'"));
                }
                h.planin = v;
            }
            "planoopen" => {
                let v: u32 = parse_num(val)?;
                h.planoopen = Some(v);
            }
            "planhres" => {
                let v: u32 = parse_num(val)?;
                h.planhres = Some(v);
            }
            "rounds" => {
                let v: u32 = parse_num(val)?;
                h.rounds = v;
            }
            "roundw" => {
                let v: u32 = parse_num(val)?;
                if v == 0 {
                    return Err(format!("roundw out of range '{val}'"));
                }
                h.roundw = v;
            }
            "roundp" => {
                let v: u32 = parse_num(val)?;
                if v == 0 {
                    return Err(format!("roundp out of range '{val}'"));
                }
                h.roundp = v;
            }
            "roundin" => {
                let v: f32 = parse_num(val)?;
                if !v.is_finite() || v < 0.0 {
                    return Err(format!("roundin out of range '{val}'"));
                }
                h.roundin = v;
            }
            "roundshare" => {
                h.roundshare = parse_roundshare(val)?;
            }
            "roundn0" => {
                let v: f32 = parse_num(val)?;
                if !v.is_finite() || v < 0.0 {
                    return Err(format!("roundn0 out of range '{val}'"));
                }
                h.roundn0 = v;
            }
            "roundk" => {
                let v: f32 = parse_num(val)?;
                if !v.is_finite() || !(0.5..=6.0).contains(&v) {
                    return Err(format!("roundk out of range '{val}'"));
                }
                h.roundk = v;
            }
            "rounddrop" => {
                let v: f32 = parse_num(val)?;
                if !v.is_finite() || !(0.0..=10.0).contains(&v) {
                    return Err(format!("rounddrop out of range '{val}'"));
                }
                h.rounddrop = v;
            }
            "roundeps" => {
                let v: f32 = parse_num(val)?;
                if !v.is_finite() || !(0.0..=10.0).contains(&v) {
                    return Err(format!("roundeps out of range '{val}'"));
                }
                h.roundeps = v;
            }
            "roundsd" => {
                let v: f32 = parse_num(val)?;
                if !v.is_finite() || !(1.0..=60.0).contains(&v) {
                    return Err(format!("roundsd out of range '{val}'"));
                }
                h.roundsd = v;
            }
            "roundgrow" => {
                h.roundgrow = match val {
                    "0" => false,
                    "1" => true,
                    other => return Err(format!("roundgrow out of range '{other}'")),
                };
            }
            "roundown" => {
                let v: f32 = parse_num(val)?;
                if !v.is_finite() || !(0.0..=1.0).contains(&v) {
                    return Err(format!("roundown out of range '{val}'"));
                }
                h.roundown = v;
            }
            "roundavg" => {
                let (a, b) = parse_roundavg(val)?;
                h.roundavg_from = a;
                h.roundavg_to = b;
            }
            "endw" => {
                let v: u32 = parse_num(val)?;
                if v > 4096 {
                    return Err(format!("endw out of range '{val}'"));
                }
                h.endw = v;
            }
            "okcheck" => {
                let v: u32 = parse_num(val)?;
                if !(0..=4096).contains(&v) {
                    return Err(format!("okcheck out of range '{val}'"));
                }
                h.okcheck = v;
            }
            "oknodes" => {
                let v: u32 = parse_num(val)?;
                if !(1..=1000000).contains(&v) {
                    return Err(format!("oknodes out of range '{val}'"));
                }
                h.oknodes = v;
            }
            "oknear" => {
                let v: u32 = parse_num(val)?;
                if !(0..=40).contains(&v) {
                    return Err(format!("oknear out of range '{val}'"));
                }
                h.oknear = v;
            }
            "endp" => {
                let v: u32 = parse_num(val)?;
                if !(2..=32).contains(&v) {
                    return Err(format!("endp out of range '{val}'"));
                }
                h.endp = v;
            }
            "endcost" => {
                let v: f32 = parse_num(val)?;
                if !v.is_finite() || !(0.0..=1.0).contains(&v) {
                    return Err(format!("endcost out of range '{val}'"));
                }
                h.endcost = v;
            }
            "endsys" => {
                let v: f32 = parse_num(val)?;
                if !v.is_finite() || !(0.0..=2.0).contains(&v) {
                    return Err(format!("endsys out of range '{val}'"));
                }
                h.endsys = v;
            }
            "endabs" => {
                let v: f32 = parse_num(val)?;
                if !v.is_finite() || !(0.0..=60.0).contains(&v) {
                    return Err(format!("endabs out of range '{val}'"));
                }
                h.endabs = v;
            }
            "endscreen" => {
                let v: u32 = parse_num(val)?;
                if v > 1024 {
                    return Err(format!("endscreen out of range '{val}'"));
                }
                h.endscreen = v;
            }
            "endscreenn" => {
                let v: u32 = parse_num(val)?;
                if !(2..=400).contains(&v) {
                    return Err(format!("endscreenn out of range '{val}'"));
                }
                h.endscreenn = v;
            }
            "endearly" => {
                let v: u32 = parse_num(val)?;
                if v > 40 {
                    return Err(format!("endearly out of range '{val}'"));
                }
                h.endearly = v;
            }
            "endsd" => {
                let v: f32 = parse_num(val)?;
                if !v.is_finite() || !(1.0..=120.0).contains(&v) {
                    return Err(format!("endsd out of range '{val}'"));
                }
                h.endsd = v;
            }
            "endnodes" => {
                let v: u32 = parse_num(val)?;
                if v > 100_000 {
                    return Err(format!("endnodes out of range '{val}'"));
                }
                h.endnodes = v;
            }
            "endpk" => {
                let v: u32 = parse_num(val)?;
                if v > 256 {
                    return Err(format!("endpk out of range '{val}'"));
                }
                h.endpk = v;
            }
            "endcap" => {
                let v: u32 = parse_num(val)?;
                if !(3..=60).contains(&v) {
                    return Err(format!("endcap out of range '{val}'"));
                }
                h.endcap = v;
            }
            "earlycap" => {
                let v: u32 = parse_num(val)?;
                if !(3..=60).contains(&v) {
                    return Err(format!("earlycap out of range '{val}'"));
                }
                h.earlycap = v;
            }
            "planopen" => {
                h.planopen = match val {
                    "0" => false,
                    "1" => true,
                    other => return Err(format!("planopen out of range '{other}'")),
                };
            }
            "planadapt" => {
                (h.planadapt, h.planadapt_chance) = match val {
                    "0" => (false, false),
                    "1" => (true, false),
                    "2" => (true, true),
                    other => return Err(format!("planadapt out of range '{other}'")),
                };
            }
            "planfirst" => {
                h.planfirst = match val {
                    "0" => false,
                    "1" => true,
                    other => return Err(format!("planfirst out of range '{other}'")),
                };
            }
            "planbonus" => {
                h.planbonus = match val {
                    "0" => false,
                    "1" => true,
                    other => return Err(format!("planbonus out of range '{other}'")),
                };
            }
            "planpol" => {
                let v: u32 = parse_num(val)?;
                if v > 32 {
                    return Err(format!("planpol out of range '{val}'"));
                }
                h.planpol = v;
            }
            "planpoln" => {
                let v: u32 = parse_num(val)?;
                if !(1..=32).contains(&v) {
                    return Err(format!("planpoln out of range '{val}'"));
                }
                h.planpoln = v;
            }
            "planpolk" => {
                let v: u32 = parse_num(val)?;
                if !(1..=256).contains(&v) {
                    return Err(format!("planpolk out of range '{val}'"));
                }
                h.planpolk = v;
            }
            "planvar" => {
                let v: u32 = parse_num(val)?;
                if v > 4 {
                    return Err(format!("planvar out of range '{val}'"));
                }
                h.planvar = v;
            }
            "planvarof" => {
                let v: u32 = parse_num(val)?;
                if v == 0 {
                    return Err(format!("planvarof out of range '{val}'"));
                }
                h.planvarof = v;
            }
            "planvarp" => {
                let v: u32 = parse_num(val)?;
                if v == 0 {
                    return Err(format!("planvarp out of range '{val}'"));
                }
                h.planvarp = v;
            }
            "planvarin" => {
                let v: f32 = parse_num(val)?;
                if !v.is_finite() || v < 0.0 {
                    return Err(format!("planvarin out of range '{val}'"));
                }
                h.planvarin = v;
            }
            "planrace" => {
                h.planrace = match val {
                    "0" => false,
                    "1" => true,
                    other => return Err(format!("planrace out of range '{other}'")),
                };
            }
            "planbot" => {
                if val.is_empty() {
                    return Err("missing key 'planbot'".to_string());
                }
                let (path, bot) = load_roundbot(val)?;
                h.planbot_path = Some(path);
                h.planbot = Some(bot);
            }
            "roundline" => {
                h.roundline = match val {
                    "0" => false,
                    "1" => true,
                    other => return Err(format!("roundline out of range '{other}'")),
                };
            }
            "roundbot" => {
                if val.is_empty() {
                    return Err("missing key 'roundbot'".to_string());
                }
                let (path, bot) = load_roundbot(val)?;
                h.roundbot_path = Some(path);
                h.roundbot = Some(bot);
            }
            "finbot" => {
                if val.is_empty() {
                    return Err("missing key 'finbot'".to_string());
                }
                let (path, bot) = load_roundbot(val)?;
                h.finbot_path = Some(path);
                h.finbot = Some(bot);
            }
            "mull" => match val {
                "builtin" => {
                    h.mull = MullMode::Table;
                    h.mull_table = Some(crate::policy::h0::builtin_mulligan());
                    h.mull_path = None;
                }
                "rule" => {
                    h.mull = MullMode::Rule;
                    h.mull_table = None;
                    h.mull_path = None;
                }
                "random" => {
                    h.mull = MullMode::Random;
                    h.mull_table = None;
                    h.mull_path = None;
                }
                "leaf" => {
                    h.mull = MullMode::Leaf;
                    h.mull_table = Some(crate::policy::h0::builtin_mulligan());
                    h.mull_path = None;
                }
                "" => return Err("missing key 'mull'".to_string()),
                other => mull_path = Some(other.to_string()),
            },
            "mulls" => {
                if h.mull != MullMode::Leaf {
                    return Err("mulls requires mull=leaf".to_string());
                }
                let v: u32 = parse_num(val)?;
                if !(1..=256).contains(&v) {
                    return Err(format!("mulls out of range '{val}'"));
                }
                h.mulls = v;
            }
            "mullm" => {
                if h.mull != MullMode::Leaf {
                    return Err("mullm requires mull=leaf".to_string());
                }
                let v: f32 = val.parse().map_err(|_| format!("bad mullm '{val}'"))?;
                if !v.is_finite() || v < 0.0 {
                    return Err(format!("mullm out of range '{val}'"));
                }
                h.mullm = v;
            }
            "mulldeals" => {
                if h.mull != MullMode::Leaf {
                    return Err("mulldeals requires mull=leaf".to_string());
                }
                let v: u32 = parse_num(val)?;
                if v > 4096 {
                    return Err(format!("mulldeals out of range '{val}'"));
                }
                h.mulldeals = v;
            }
            "mullcards" => {
                if h.mull != MullMode::Leaf {
                    return Err("mullcards requires mull=leaf".to_string());
                }
                if val.is_empty() {
                    return Err("missing key 'mullcards'".to_string());
                }
                mullcards_val = Some(val.to_string());
            }
            "endpts" => {
                if val.is_empty() {
                    return Err("missing key 'endpts'".to_string());
                }
                endpts_val = Some(val.to_string());
            }
            "pnet" => {
                if val.is_empty() {
                    return Err("missing key 'pnet'".to_string());
                }
                pnet_val = Some(val.to_string());
            }
            "pk" => {
                let v: u32 = parse_num(val)?;
                if !(1..=256).contains(&v) {
                    return Err(format!("pk out of range '{val}'"));
                }
                h.pk = v;
                pk_set = true;
            }
            "lostrace" => {
                h.lostrace = match val {
                    "0" => false,
                    "1" => true,
                    other => return Err(format!("lostrace out of range '{other}'")),
                };
            }
            "vardraw" => {
                h.vardraw = match val {
                    "0" => false,
                    "1" => true,
                    other => return Err(format!("vardraw out of range '{other}'")),
                };
            }
            "drawfirst" => {
                h.drawfirst = match val {
                    "0" => false,
                    "1" => true,
                    other => return Err(format!("drawfirst out of range '{other}'")),
                };
            }
            "trim" => {
                h.trim = match val {
                    "0" => false,
                    "1" => true,
                    other => return Err(format!("trim out of range '{other}'")),
                };
            }
            "rsync" => {
                h.rsync = match val {
                    "0" => false,
                    "1" => true,
                    other => return Err(format!("rsync out of range '{other}'")),
                };
            }
            "psync" => {
                h.psync = match val {
                    "0" => 0,
                    "1" => 1,
                    "2" => 2,
                    other => return Err(format!("psync out of range '{other}'")),
                };
            }
            "ptemp" => {
                let v: f32 = val.parse().map_err(|_| format!("bad ptemp '{val}'"))?;
                if !v.is_finite() || !(0.1..=5.0).contains(&v) {
                    return Err(format!("ptemp out of range '{val}'"));
                }
                h.ptemp = v;
                ptemp_set = true;
            }
            other => return Err(format!("unknown key '{other}'")),
        }
    }
    if let Some(path) = mull_path {
        let table = mulligan::MulliganTable::load(&path)?;
        h.mull = MullMode::Table;
        h.mull_table = Some(table);
        h.mull_path = Some(path);
    }
    if let Some(path) = mullcards_val {
        if h.mull != MullMode::Leaf {
            return Err("mullcards requires mull=leaf".to_string());
        }
        h.mullcards = Some(mullcards::load_mullcards(&path)?);
        h.mullcards_path = Some(path);
    }
    if let Some(path) = endpts_val {
        if h.value != ValueVersion::Net {
            return Err("endpts requires net=".to_string());
        }
        h.endpts = Some(endpts::load_endpts(&path)?);
        h.endpts_path = Some(path);
    }
    match (h.value, net_path) {
        (ValueVersion::Net, Some(path)) => {
            let members = parse_net_members(&path)?;
            if members.len() == 1 {
                let sole = &members[0];
                let net = load_value_net_member(sole)?;
                h.net = Some(net);
                h.net_path = Some(sole.clone());
            } else {
                let mut nets = Vec::with_capacity(members.len());
                for member in &members {
                    nets.push(load_value_net_member(member)?);
                }
                h.leaf_avg = Some(nets);
                h.net_path = Some(path);
            }
        }
        (ValueVersion::Net, None) => {}
        (ValueVersion::V0 | ValueVersion::V1, None) => {
            h.net = None;
        }
        (ValueVersion::V0 | ValueVersion::V1, Some(_)) => {
            return Err("net= requires value=net".to_string());
        }
    }
    if let Some(path) = order_path {
        if let Some(net) = crate::policy::h0::builtin_order_by_name(&path) {
            h.order = Some(net);
            h.order_path = Some(path);
        } else if h.net_path.as_deref() == Some(path.as_str()) {
            h.order = h.net.clone();
            h.order_path = Some(path);
        } else {
            h.order = Some(crate::policy::net::ValueNet::load(&path)?);
            h.order_path = Some(path);
        }
    }
    if let Some(path) = oorder_model_path {
        if let Some(net) = crate::policy::h0::builtin_order_by_name(&path) {
            h.oorder_net = Some(net);
            h.oorder_path = Some(path);
        } else if h.order_path.as_deref() == Some(path.as_str()) {
            h.oorder_net = h.order.clone();
            h.oorder_path = Some(path);
        } else if h.net_path.as_deref() == Some(path.as_str()) {
            h.oorder_net = h.net.clone();
            h.oorder_path = Some(path);
        } else {
            h.oorder_net = Some(crate::policy::net::ValueNet::load(&path)?);
            h.oorder_path = Some(path);
        }
    }
    if h.order.is_none() {
        h.oorder = false;
    }
    if h.bestof > 1 && h.hread.is_some() {
        return Err("bestof>1 with hread enabled".to_string());
    }
    if h.plans > 0 && h.bestof > 1 {
        return Err(format!(
            "plans>0 cannot be combined with bestof>1 (got plans={}, bestof={})",
            h.plans, h.bestof
        ));
    }
    if h.plans > 0 && h.alloc != Alloc::World {
        let alloc = match h.alloc {
            Alloc::Root => "root",
            Alloc::Fair => "fair",
            Alloc::World => "world",
        };
        return Err(format!("plans>0 requires alloc=world (got alloc={alloc})"));
    }
    if h.rounds > 0 && h.plans == 0 {
        return Err(format!(
            "rounds>0 needs plans>0 (got rounds={}, plans=0)",
            h.rounds
        ));
    }
    if h.rounds > 0 && h.roundbot.is_none() {
        return Err(format!(
            "rounds>0 needs roundbot= (got rounds={})",
            h.rounds
        ));
    }
    if h.mulldeals > 0 && h.roundbot.is_none() {
        return Err(format!(
            "mulldeals needs roundbot= (got mulldeals={})",
            h.mulldeals
        ));
    }
    if h.finbot.is_some() && h.rounds == 0 {
        return Err("finbot needs rounds>0 (got rounds=0)".to_string());
    }
    if h.planadapt {
        if h.plans == 0 {
            return Err("planadapt needs plans>0 (got planadapt=1, plans=0)".to_string());
        }
        if h.roundbot.is_none() {
            return Err("planadapt needs roundbot= (got planadapt=1)".to_string());
        }
    }
    fn need_rounds_bot(h: &H0, key: &str, val: String) -> Result<(), String> {
        if h.plans == 0 {
            return Err(format!("{key} needs plans>0 (got {key}={val}, plans=0)"));
        }
        if h.rounds == 0 {
            return Err(format!("{key} needs rounds>0 (got {key}={val}, rounds=0)"));
        }
        if h.roundbot.is_none() {
            return Err(format!("{key} needs roundbot= (got {key}={val})"));
        }
        Ok(())
    }
    if h.planfirst {
        need_rounds_bot(&h, "planfirst", "1".into())?;
    }
    if h.planbonus {
        need_rounds_bot(&h, "planbonus", "1".into())?;
    }
    if h.planpol > 0 {
        need_rounds_bot(&h, "planpol", h.planpol.to_string())?;
        let bot = h.planbot.as_deref().or(h.roundbot.as_deref());
        if bot.is_none_or(|b| b.pnet.is_none()) {
            return Err(format!(
                "planpol needs planbot= or roundbot= with pnet= (got planpol={})",
                h.planpol
            ));
        }
    }
    if h.planpoln != 6 {
        if h.planpol == 0 {
            return Err(format!(
                "planpoln needs planpol>0 (got planpoln={}, planpol=0)",
                h.planpoln
            ));
        }
        need_rounds_bot(&h, "planpoln", h.planpoln.to_string())?;
    }
    if h.planpolk != 32 {
        if h.planpol == 0 {
            return Err(format!(
                "planpolk needs planpol>0 (got planpolk={}, planpol=0)",
                h.planpolk
            ));
        }
        need_rounds_bot(&h, "planpolk", h.planpolk.to_string())?;
    }
    if h.rsync {
        need_rounds_bot(&h, "rsync", "1".to_string())?;
    }
    if h.planvar > 0 {
        need_rounds_bot(&h, "planvar", h.planvar.to_string())?;
    }
    if h.planvarof != 1 {
        need_rounds_bot(&h, "planvarof", h.planvarof.to_string())?;
        if h.planvar == 0 {
            return Err(format!(
                "planvarof needs planvar>0 (got planvarof={}, planvar=0)",
                h.planvarof
            ));
        }
    }
    if h.planvarp != 24 {
        need_rounds_bot(&h, "planvarp", h.planvarp.to_string())?;
        if h.planvar == 0 {
            return Err(format!(
                "planvarp needs planvar>0 (got planvarp={}, planvar=0)",
                h.planvarp
            ));
        }
    }
    if h.planvarin != 12.0 {
        need_rounds_bot(&h, "planvarin", h.planvarin.to_string())?;
        if h.planvar == 0 {
            return Err(format!(
                "planvarin needs planvar>0 (got planvarin={}, planvar=0)",
                h.planvarin
            ));
        }
    }
    if h.planrace {
        need_rounds_bot(&h, "planrace", "1".into())?;
        if h.planvar == 0 {
            return Err("planrace needs planvar>0 (got planrace=1, planvar=0)".to_string());
        }
    }
    if h.planopen && (h.plans == 0 || h.roundbot.is_none()) {
        return Err("planopen needs plans>0 and roundbot=".to_string());
    }
    if h.vardraw && h.planvar == 0 {
        return Err("vardraw needs planvar>0 (got vardraw=1, planvar=0)".to_string());
    }
    if h.drawfirst && h.plans == 0 {
        return Err("drawfirst needs plans>0 (got drawfirst=1, plans=0)".to_string());
    }
    if h.planbot.is_some() {
        need_rounds_bot(&h, "planbot", h.planbot_path.clone().unwrap_or_default())?;
        if !h.planfirst {
            return Err("planbot needs planfirst=1 (got planfirst=0)".to_string());
        }
    }
    if h.roundline {
        match h.roundbot.as_mut() {
            Some(q) => q.keep_line = true,
            None => return Err("roundline needs roundbot= (got roundline=1)".to_string()),
        }
    }
    if h.roundk != h0::job::rounds::DEFAULT_ROUNDK && h.rounds == 0 {
        return Err(format!(
            "roundk needs rounds>0 (got roundk={}, rounds=0)",
            h.roundk
        ));
    }
    if h.rounddrop != h0::job::rounds::DEFAULT_ROUNDDROP {
        need_rounds_bot(&h, "rounddrop", h.rounddrop.to_string())?;
    }
    if h.roundeps != h0::job::rounds::DEFAULT_ROUNDEPS {
        need_rounds_bot(&h, "roundeps", h.roundeps.to_string())?;
    }
    if h.roundsd != h0::job::rounds::DEFAULT_ROUNDSD {
        need_rounds_bot(&h, "roundsd", h.roundsd.to_string())?;
    }
    if h.roundgrow {
        need_rounds_bot(&h, "roundgrow", "1".into())?;
    }
    if h.roundavg_from != 0 {
        need_rounds_bot(
            &h,
            "roundavg",
            format!("{}-{}", h.roundavg_from, h.roundavg_to),
        )?;
    }
    if h.okcheck != 0 {
        need_rounds_bot(&h, "okcheck", h.okcheck.to_string())?;
        if h.roundbot.as_deref().is_some_and(|q| q.pnet.is_none()) {
            return Err("okcheck needs a roundbot with pnet=".to_string());
        }
    }
    if h.endw != h0::job::roundend::DEFAULT_ENDW {
        need_rounds_bot(&h, "endw", h.endw.to_string())?;
    }
    if h.endp != h0::job::roundend::DEFAULT_ENDP {
        need_rounds_bot(&h, "endp", h.endp.to_string())?;
    }
    if h.endcost != h0::job::roundend::DEFAULT_ENDCOST {
        need_rounds_bot(&h, "endcost", h.endcost.to_string())?;
    }
    if h.endsys != h0::job::roundend::DEFAULT_ENDSYS {
        need_rounds_bot(&h, "endsys", h.endsys.to_string())?;
    }
    if h.endabs != 0.0 {
        need_rounds_bot(&h, "endabs", h.endabs.to_string())?;
    }
    if h.endscreen != 0 {
        need_rounds_bot(&h, "endscreen", h.endscreen.to_string())?;
    }
    if h.endscreenn != h0::job::roundend::DEFAULT_ENDSCREENN {
        need_rounds_bot(&h, "endscreenn", h.endscreenn.to_string())?;
    }
    if h.endearly != 0 {
        need_rounds_bot(&h, "endearly", h.endearly.to_string())?;
    }
    if h.endsd != h0::job::roundend::DEFAULT_ENDSD {
        need_rounds_bot(&h, "endsd", h.endsd.to_string())?;
    }
    if h.endnodes != h0::job::roundend::DEFAULT_ENDNODES {
        need_rounds_bot(&h, "endnodes", h.endnodes.to_string())?;
    }
    if h.endpk != 0 {
        need_rounds_bot(&h, "endpk", h.endpk.to_string())?;
        if h.roundbot.as_deref().is_some_and(|q| q.pnet.is_none()) {
            return Err("endpk needs a roundbot with pnet=".to_string());
        }
    }
    if h.endcap != h0::job::roundend::DEFAULT_ENDCAP {
        need_rounds_bot(&h, "endcap", h.endcap.to_string())?;
    }
    if h.earlycap != 0 {
        need_rounds_bot(&h, "earlycap", h.earlycap.to_string())?;
    }
    if h.roundown != 0.0 {
        if h.rounds == 0 {
            return Err(format!(
                "roundown needs rounds>0 (got roundown={}, rounds=0)",
                h.roundown
            ));
        }
        let Some(table) = h.endpts.as_ref() else {
            return Err(format!(
                "roundown needs endpts= with mix.own_net (got roundown={})",
                h.roundown
            ));
        };
        if table.mix_own_net().is_none() {
            return Err(format!(
                "roundown needs mix.own_net (got roundown={}, endpts={})",
                h.roundown,
                h.endpts_path.as_deref().unwrap_or("")
            ));
        }
    }
    if let Some(path) = hand_val {
        if h.hread.is_some() {
            return Err("hand= cannot be combined with hread".to_string());
        }
        h.hand = Some(crate::hand::load_hand(&path)?);
        h.hand_path = Some(path);
    }
    if let Some(path) = pnet_val {
        h.pnet = Some(pnet::PolicyNet::load_named(&path)?);
        h.pnet_path = Some(path);
        if h.plans == 0 && h.determinizations.max(1) != 1 {
            return Err(format!("pnet requires k=1 (got k={})", h.determinizations));
        }
        let Some(table) = h.endpts.as_ref() else {
            return Err("pnet needs endpts= whose mix.value is all 0".to_string());
        };
        if !table.mix_value_all_zero() {
            return Err(format!(
                "pnet needs mix.value all 0 (endpts={})",
                h.endpts_path.as_deref().unwrap_or("")
            ));
        }
    } else if pk_set {
        return Err("pk needs pnet=".to_string());
    } else if ptemp_set {
        return Err("ptemp needs pnet=".to_string());
    } else if tknear_set {
        return Err("tknear needs pnet=".to_string());
    } else if h.psync != 0 {
        return Err("psync needs pnet=".to_string());
    }
    Ok(h)
}

fn parse_num<T: std::str::FromStr>(val: &str) -> Result<T, String> {
    val.parse().map_err(|_| format!("bad number '{val}'"))
}

fn parse_roundavg(val: &str) -> Result<(u8, u8), String> {
    let mut parts = val.split('-');
    let a_s = parts
        .next()
        .ok_or_else(|| format!("roundavg expects A-B (got '{val}')"))?;
    let b_s = parts
        .next()
        .ok_or_else(|| format!("roundavg expects A-B (got '{val}')"))?;
    if parts.next().is_some() {
        return Err(format!("roundavg expects A-B (got '{val}')"));
    }
    let a: u32 = parse_num(a_s.trim())?;
    let b: u32 = parse_num(b_s.trim())?;
    if a < 1 || b < a || b > 12 {
        return Err(format!("roundavg out of range '{val}'"));
    }
    Ok((a as u8, b as u8))
}

fn parse_roundshare(val: &str) -> Result<[f32; 5], String> {
    let parts: Vec<&str> = val.split('/').collect();
    if parts.len() != 5 {
        return Err(format!(
            "roundshare expects five numbers a/b/c/d/e (got '{val}')"
        ));
    }
    let mut out = [0.0f32; 5];
    for (i, p) in parts.iter().enumerate() {
        let v: f32 = parse_num(p.trim())?;
        if !v.is_finite() {
            return Err(format!("roundshare out of range '{val}'"));
        }
        out[i] = v;
    }
    Ok(out)
}

/// Committed name of the built-in quick bot (`roundbot=h0-quick-v1`).
pub const BUILTIN_QUICK_NAME: &str = "h0-quick-v1";
/// Spec body stored under [`BUILTIN_QUICK_NAME`].
pub const BUILTIN_QUICK_SPEC: &str = "h0:nodes=100,horizon=3,k=1,beam=1,tkill=50,okill=0,fuseguard=1,alloc=world,threads=1,order=h0-order-v59,oorder=h0-order-v59,oopen=1,onext=0,deal=block,net=h0-value-v106,osteps=12,xrules=thestae1+pp4+keep1+combo3,endpts=h0-endpts-quick-v1";
static BUILTIN_QUICK: OnceLock<H0> = OnceLock::new();

/// Committed name of the v2 quick bot (`roundbot=h0-quick-v2`).
pub const BUILTIN_QUICK_V2_NAME: &str = "h0-quick-v2";
/// Spec body stored under [`BUILTIN_QUICK_V2_NAME`].
pub const BUILTIN_QUICK_V2_SPEC: &str = "h0:nodes=100,horizon=3,k=1,beam=1,tkill=50,okill=0,fuseguard=1,alloc=world,threads=1,order=h0-order-v59,oorder=h0-order-v59,oopen=1,onext=0,deal=block,net=h0-value-v107,osteps=12,xrules=thestae1+pp4+keep1+combo3,endpts=h0-endpts-quick-v2";
static BUILTIN_QUICK_V2: OnceLock<H0> = OnceLock::new();

/// Committed name of the v3 quick bot (`roundbot=h0-quick-v3`).
pub const BUILTIN_QUICK_V3_NAME: &str = "h0-quick-v3";
/// Spec body stored under [`BUILTIN_QUICK_V3_NAME`].
pub const BUILTIN_QUICK_V3_SPEC: &str = "h0:nodes=100,horizon=3,k=1,beam=1,tkill=50,okill=0,fuseguard=1,alloc=world,threads=1,order=h0-order-v59,oorder=h0-order-v59,oopen=1,onext=0,deal=block,net=h0-value-v108,osteps=12,xrules=thestae1+pp4+keep1+combo3,endpts=h0-endpts-quick-v3";
static BUILTIN_QUICK_V3: OnceLock<H0> = OnceLock::new();

/// Committed name of the v4 quick bot (`roundbot=h0-quick-v4`).
pub const BUILTIN_QUICK_V4_NAME: &str = "h0-quick-v4";
/// Spec body stored under [`BUILTIN_QUICK_V4_NAME`]: [`BUILTIN_QUICK_V3_SPEC`] with `nodes=300`, `beam=2`.
pub const BUILTIN_QUICK_V4_SPEC: &str = "h0:nodes=300,horizon=3,k=1,beam=2,tkill=50,okill=0,fuseguard=1,alloc=world,threads=1,order=h0-order-v59,oorder=h0-order-v59,oopen=1,onext=0,deal=block,net=h0-value-v108,osteps=12,xrules=thestae1+pp4+keep1+combo3,endpts=h0-endpts-quick-v3";
static BUILTIN_QUICK_V4: OnceLock<H0> = OnceLock::new();

/// Committed name of the v5 quick bot (`roundbot=h0-quick-v5`).
pub const BUILTIN_QUICK_V5_NAME: &str = "h0-quick-v5";
/// Spec body stored under [`BUILTIN_QUICK_V5_NAME`]: policy-network search, `nodes=1`.
pub const BUILTIN_QUICK_V5_SPEC: &str = "h0:nodes=1,horizon=3,k=1,beam=2,tkill=300,okill=0,fuseguard=1,alloc=world,threads=1,order=h0-order-v59,oorder=h0-order-v59,oopen=1,onext=0,deal=block,net=h0-value-v108,osteps=12,xrules=thestae1+pp4+keep1+combo3,endpts=h0-endpts-quick-v3,hand=h0-hand-v2,pnet=h0-policy-v1,pk=8,tknear=4";
static BUILTIN_QUICK_V5: OnceLock<H0> = OnceLock::new();

/// Committed name of the v6 quick bot (`roundbot=h0-quick-v6`).
pub const BUILTIN_QUICK_V6_NAME: &str = "h0-quick-v6";
/// Spec body stored under [`BUILTIN_QUICK_V6_NAME`]: [`BUILTIN_QUICK_V5_SPEC`] with set-11 nets.
pub const BUILTIN_QUICK_V6_SPEC: &str = "h0:nodes=1,horizon=3,k=1,beam=2,tkill=300,okill=0,fuseguard=1,alloc=world,threads=1,order=h0-order-v60,oorder=h0-order-v60,oopen=1,onext=0,deal=block,net=h0-value-v110,osteps=12,xrules=thestae1+pp4+keep1+combo3,endpts=h0-endpts-quick-v4,hand=h0-hand-v2,pnet=h0-policy-v2,pk=8,tknear=4";
static BUILTIN_QUICK_V6: OnceLock<H0> = OnceLock::new();

/// Committed name of the v7 quick bot (`roundbot=h0-quick-v7`).
pub const BUILTIN_QUICK_V7_NAME: &str = "h0-quick-v7";
/// Spec body stored under [`BUILTIN_QUICK_V7_NAME`]: [`BUILTIN_QUICK_V6_SPEC`] with the extra-zone nets.
pub const BUILTIN_QUICK_V7_SPEC: &str = "h0:nodes=1,horizon=3,k=1,beam=2,tkill=300,okill=0,fuseguard=1,alloc=world,threads=1,order=h0-order-v60,oorder=h0-order-v60,oopen=1,onext=0,deal=block,net=h0-value-v111,osteps=12,xrules=thestae1+pp4+keep1+combo3,endpts=h0-endpts-quick-v5,hand=h0-hand-v2,pnet=h0-policy-v3,pk=8,tknear=4";
static BUILTIN_QUICK_V7: OnceLock<H0> = OnceLock::new();

/// Committed name of the v8 quick bot (`roundbot=h0-quick-v8`).
pub const BUILTIN_QUICK_V8_NAME: &str = "h0-quick-v8";
/// Spec body stored under [`BUILTIN_QUICK_V8_NAME`]: [`BUILTIN_QUICK_V7_SPEC`] with the million-game nets.
pub const BUILTIN_QUICK_V8_SPEC: &str = "h0:nodes=1,horizon=3,k=1,beam=2,tkill=300,okill=0,fuseguard=1,alloc=world,threads=1,order=h0-order-v60,oorder=h0-order-v60,oopen=1,onext=0,deal=block,net=h0-value-v112,osteps=12,xrules=thestae1+pp4+keep1+combo3,endpts=h0-endpts-quick-v6,hand=h0-hand-v2,pnet=h0-policy-v3,pk=8,tknear=4";
static BUILTIN_QUICK_V8: OnceLock<H0> = OnceLock::new();

/// Committed name of the v9 quick bot (`roundbot=h0-quick-v9`).
pub const BUILTIN_QUICK_V9_NAME: &str = "h0-quick-v9";
/// Spec body stored under [`BUILTIN_QUICK_V9_NAME`]: [`BUILTIN_QUICK_V8_SPEC`] with `psync=2`.
pub const BUILTIN_QUICK_V9_SPEC: &str = "h0:nodes=1,horizon=3,k=1,beam=2,tkill=300,okill=0,fuseguard=1,alloc=world,threads=1,order=h0-order-v60,oorder=h0-order-v60,oopen=1,onext=0,deal=block,net=h0-value-v112,osteps=12,xrules=thestae1+pp4+keep1+combo3,endpts=h0-endpts-quick-v6,hand=h0-hand-v2,pnet=h0-policy-v3,pk=8,tknear=4,psync=2";
static BUILTIN_QUICK_V9: OnceLock<H0> = OnceLock::new();

/// Committed name of the thinking bot that finishes a turn in the review (`finbot=h0-finish-v1`).
pub const BUILTIN_FINISH_V1_NAME: &str = "h0-finish-v1";
/// Spec body stored under [`BUILTIN_FINISH_V1_NAME`]: Full strength of 30 December 2026 with 12 lines, 16
/// worlds in the race and no games to the end. 4 seconds a turn on one core.
pub const BUILTIN_FINISH_V1_SPEC: &str = "h0:nodes=1000,horizon=3,k=2,tkill=2000,tkroll=2,hbcheck=0,fuseguard=1,okill=15,hbk=16,alloc=world,threads=1,lostrank=4000,order=h0-order-v60,oorder=h0-order-v60,oopen=1,ocut=1,onext=0,deal=block,net=h0-value-v112,mull=leaf,mulls=32,mullcards=h0-mullcards-v4,osteps=12,xrules=thestae1+pp4+keep1+combo3,endpts=h0-endpts-v7,hand=h0-hand-v2,plans=12,planw=2,planin=30,planoopen=3,planhres=400,rounds=3,roundavg=4-4,roundw=16,roundp=24,roundin=30,roundshare=0.9/0.9/0.9/0.9/0.9,roundn0=8,roundbot=h0-quick-v9,beam=12,depth=10,roundown=0.4,planfirst=1,planbonus=1,planvar=1,planvarof=1,planbot=h0-quick-v8,roundline=1,planvarp=24,planvarin=60,rounddrop=0.02,roundeps=0.05,roundgrow=0,planrace=1,planpol=8,okcheck=0,endw=0,lostrace=1,trim=1,rsync=1,vardraw=1,drawfirst=1";
static BUILTIN_FINISH_V1: OnceLock<H0> = OnceLock::new();

/// The built-in `h0-quick-v1` bot, parsed once. A parse failure is a build defect.
pub fn builtin_quick() -> H0 {
    BUILTIN_QUICK
        .get_or_init(|| {
            let body = BUILTIN_QUICK_SPEC
                .strip_prefix("h0:")
                .expect("h0-quick-v1 spec");
            parse_h0_params(body).expect("built-in h0-quick-v1 parses")
        })
        .clone()
}

/// The built-in `h0-quick-v2` bot, parsed once. A parse failure is a build defect.
pub fn builtin_quick_v2() -> H0 {
    BUILTIN_QUICK_V2
        .get_or_init(|| {
            let body = BUILTIN_QUICK_V2_SPEC
                .strip_prefix("h0:")
                .expect("h0-quick-v2 spec");
            parse_h0_params(body).expect("built-in h0-quick-v2 parses")
        })
        .clone()
}

/// The built-in `h0-quick-v3` bot, parsed once. A parse failure is a build defect.
pub fn builtin_quick_v3() -> H0 {
    BUILTIN_QUICK_V3
        .get_or_init(|| {
            let body = BUILTIN_QUICK_V3_SPEC
                .strip_prefix("h0:")
                .expect("h0-quick-v3 spec");
            parse_h0_params(body).expect("built-in h0-quick-v3 parses")
        })
        .clone()
}

/// The built-in `h0-quick-v4` bot, parsed once. A parse failure is a build defect.
pub fn builtin_quick_v4() -> H0 {
    BUILTIN_QUICK_V4
        .get_or_init(|| {
            let body = BUILTIN_QUICK_V4_SPEC
                .strip_prefix("h0:")
                .expect("h0-quick-v4 spec");
            parse_h0_params(body).expect("built-in h0-quick-v4 parses")
        })
        .clone()
}

/// The built-in `h0-quick-v5` bot, parsed once. A parse failure is a build defect.
pub fn builtin_quick_v5() -> H0 {
    BUILTIN_QUICK_V5
        .get_or_init(|| {
            let body = BUILTIN_QUICK_V5_SPEC
                .strip_prefix("h0:")
                .expect("h0-quick-v5 spec");
            parse_h0_params(body).expect("built-in h0-quick-v5 parses")
        })
        .clone()
}

/// The built-in `h0-quick-v6` bot, parsed once. A parse failure is a build defect.
pub fn builtin_quick_v6() -> H0 {
    BUILTIN_QUICK_V6
        .get_or_init(|| {
            let body = BUILTIN_QUICK_V6_SPEC
                .strip_prefix("h0:")
                .expect("h0-quick-v6 spec");
            parse_h0_params(body).expect("built-in h0-quick-v6 parses")
        })
        .clone()
}

/// The built-in `h0-quick-v7` bot, parsed once. A parse failure is a build defect.
pub fn builtin_quick_v7() -> H0 {
    BUILTIN_QUICK_V7
        .get_or_init(|| {
            let body = BUILTIN_QUICK_V7_SPEC
                .strip_prefix("h0:")
                .expect("h0-quick-v7 spec");
            parse_h0_params(body).expect("built-in h0-quick-v7 parses")
        })
        .clone()
}

/// The built-in `h0-quick-v8` bot, parsed once. A parse failure is a build defect.
pub fn builtin_quick_v8() -> H0 {
    BUILTIN_QUICK_V8
        .get_or_init(|| {
            let body = BUILTIN_QUICK_V8_SPEC
                .strip_prefix("h0:")
                .expect("h0-quick-v8 spec");
            parse_h0_params(body).expect("built-in h0-quick-v8 parses")
        })
        .clone()
}

/// The built-in `h0-quick-v9` bot, parsed once. A parse failure is a build defect.
pub fn builtin_quick_v9() -> H0 {
    BUILTIN_QUICK_V9
        .get_or_init(|| {
            let body = BUILTIN_QUICK_V9_SPEC
                .strip_prefix("h0:")
                .expect("h0-quick-v9 spec");
            parse_h0_params(body).expect("built-in h0-quick-v9 parses")
        })
        .clone()
}

/// The built-in `h0-finish-v1` bot, parsed once. A parse failure is a build defect.
pub fn builtin_finish_v1() -> H0 {
    BUILTIN_FINISH_V1
        .get_or_init(|| {
            let body = BUILTIN_FINISH_V1_SPEC
                .strip_prefix("h0:")
                .expect("h0-finish-v1 spec");
            parse_h0_params(body).expect("built-in h0-finish-v1 parses")
        })
        .clone()
}

fn load_roundbot(val: &str) -> Result<(String, Box<H0>), String> {
    if val == BUILTIN_QUICK_NAME {
        return Ok((val.to_string(), Box::new(builtin_quick())));
    }
    if val == BUILTIN_QUICK_V2_NAME {
        return Ok((val.to_string(), Box::new(builtin_quick_v2())));
    }
    if val == BUILTIN_QUICK_V3_NAME {
        return Ok((val.to_string(), Box::new(builtin_quick_v3())));
    }
    if val == BUILTIN_QUICK_V4_NAME {
        return Ok((val.to_string(), Box::new(builtin_quick_v4())));
    }
    if val == BUILTIN_QUICK_V5_NAME {
        return Ok((val.to_string(), Box::new(builtin_quick_v5())));
    }
    if val == BUILTIN_QUICK_V6_NAME {
        return Ok((val.to_string(), Box::new(builtin_quick_v6())));
    }
    if val == BUILTIN_QUICK_V7_NAME {
        return Ok((val.to_string(), Box::new(builtin_quick_v7())));
    }
    if val == BUILTIN_QUICK_V8_NAME {
        return Ok((val.to_string(), Box::new(builtin_quick_v8())));
    }
    if val == BUILTIN_QUICK_V9_NAME {
        return Ok((val.to_string(), Box::new(builtin_quick_v9())));
    }
    if val == BUILTIN_FINISH_V1_NAME {
        return Ok((val.to_string(), Box::new(builtin_finish_v1())));
    }
    let spec = if val.starts_with("h0:") {
        val.to_string()
    } else {
        let text = std::fs::read_to_string(val).map_err(|e| format!("roundbot '{val}': {e}"))?;
        let line = text
            .lines()
            .map(str::trim)
            .find(|l| !l.is_empty())
            .unwrap_or("")
            .to_string();
        if line.is_empty() {
            return Err(format!("roundbot '{val}' is empty"));
        }
        line
    };
    let body = spec
        .strip_prefix("h0:")
        .ok_or_else(|| format!("roundbot must be an h0 spec (got '{spec}')"))?;
    let bot = parse_h0_params(body)?;
    Ok((val.to_string(), Box::new(bot)))
}

fn parse_net_members(val: &str) -> Result<Vec<String>, String> {
    if !val.contains('+') {
        return Ok(vec![val.to_string()]);
    }
    let parts: Vec<&str> = val.split('+').collect();
    for (i, part) in parts.iter().enumerate() {
        if part.is_empty() {
            let msg = if i == 0 {
                "empty net member before '+'"
            } else if i + 1 == parts.len() {
                "empty net member after '+'"
            } else {
                "empty net member in 'net='"
            };
            return Err(msg.to_string());
        }
    }
    Ok(parts.into_iter().map(String::from).collect())
}

pub(crate) fn load_value_net_member(
    path: &str,
) -> Result<std::sync::Arc<crate::policy::net::ValueNet>, String> {
    if let Some(net) = crate::policy::h0::builtin_net_by_name(path) {
        Ok(net)
    } else {
        crate::policy::net::ValueNet::load(path)
    }
}

impl PartialEq for AnyPolicy {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Random(_), Self::Random(_)) | (Self::FirstLegal(_), Self::FirstLegal(_)) => true,
            (Self::H0(a), Self::H0(b)) => h0_fields_eq(a, b),
            _ => false,
        }
    }
}

impl Eq for AnyPolicy {}

impl Policy for AnyPolicy {
    fn choose(
        &mut self,
        db: &CardDb,
        state: &State,
        legal: &[Action],
        rng: &mut Xoshiro256ss,
    ) -> usize {
        match self {
            AnyPolicy::Random(p) => p.choose(db, state, legal, rng),
            AnyPolicy::FirstLegal(p) => p.choose(db, state, legal, rng),
            AnyPolicy::H0(p) => p.choose(db, state, legal, rng),
        }
    }

    fn last_value(&self) -> Option<f32> {
        match self {
            AnyPolicy::Random(p) => p.last_value(),
            AnyPolicy::FirstLegal(p) => p.last_value(),
            AnyPolicy::H0(p) => p.last_value(),
        }
    }

    fn last_path(&self) -> Option<ChoosePath> {
        match self {
            AnyPolicy::Random(p) => p.last_path(),
            AnyPolicy::FirstLegal(p) => p.last_path(),
            AnyPolicy::H0(p) => p.last_path(),
        }
    }
}

//! Named expert root-action filters (`xrules=`).
//!
//! The spec value is a `+`-separated list of rule names. Default empty (off).
//! Unknown names are a parse error. Further owner rules add a name here.
//!
//! Canonical order: `thestae1+pp4+keep1+combo3`.

use crate::action::Action;
use crate::card::CardId;
use crate::ids::PlayerId;
use crate::state::{Phase, State};

/// Thestae, Anathema of Distortion. Printed cost 4 (`cards/10007/10714110.json`).
pub const THESTAE: CardId = CardId(10_714_110);

/// Crest granted on Thestae's evolve: `crest:10714110`, Countdown (3).
pub const THESTAE_CREST: &str = "crest:10714110";

/// Parsed `xrules=` set. Default is empty (every decision unchanged).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct XRules {
    /// Hold a lone Thestae until the turn evolve unlocks.
    pub thestae1: bool,
    /// Going second, keep Extra PP until the Thestae evolve turn.
    pub pp4: bool,
    /// Hold the last printed-cost-1 card until the Thestae evolve turn.
    pub keep1: bool,
    /// With Thestae's crest, do not End Turn before Combo 3.
    pub combo3: bool,
}

/// How many root candidates each named rule dropped at one `filter_cand_xrules` call.
/// Zero when the filter fell back to the original list.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct XRulesDrops {
    pub thestae1: u64,
    pub pp4: u64,
    pub keep1: u64,
    pub combo3: u64,
}

impl XRulesDrops {
    pub fn is_zero(self) -> bool {
        self.thestae1 == 0 && self.pp4 == 0 && self.keep1 == 0 && self.combo3 == 0
    }
}

/// Which named rules would drop one candidate. Same `*_applies` logic as the hard filter.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct XRulesMark {
    pub thestae1: bool,
    pub pp4: bool,
    pub keep1: bool,
    pub combo3: bool,
}

impl XRulesMark {
    pub fn any(self) -> bool {
        self.thestae1 || self.pp4 || self.keep1 || self.combo3
    }

    /// Rule names that are set, in canonical spec order.
    pub fn names(self) -> Vec<&'static str> {
        let mut out = Vec::new();
        if self.thestae1 {
            out.push("thestae1");
        }
        if self.pp4 {
            out.push("pp4");
        }
        if self.keep1 {
            out.push("keep1");
        }
        if self.combo3 {
            out.push("combo3");
        }
        out
    }
}

/// Soft-rule pick among a searched argmax (`best`) and the argmax among unmarked
/// candidates (`best_ok`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct XSoftResolve {
    /// Subset index to play.
    pub pick_j: usize,
    /// `best` was marked and chosen over `best_ok` by more than the margin.
    pub override_: bool,
    /// `best.v - best_ok.v` when the two indices differ.
    pub gap: Option<f32>,
    /// Rules that marked `best`. Empty when `best` is unmarked.
    pub marked_best: XRulesMark,
    /// Every scored candidate was marked (hard-filter fallback: play `best`).
    pub all_marked: bool,
}

impl XRules {
    pub fn is_empty(self) -> bool {
        !self.thestae1 && !self.pp4 && !self.keep1 && !self.combo3
    }

    /// Parse a `+`-separated list of rule names. Empty is off.
    pub fn parse(val: &str) -> Result<Self, String> {
        let mut out = Self::default();
        if val.is_empty() {
            return Ok(out);
        }
        for name in val.split('+') {
            let name = name.trim();
            if name.is_empty() {
                return Err("unknown xrules ''".to_string());
            }
            match name {
                "thestae1" => out.thestae1 = true,
                "pp4" => out.pp4 = true,
                "keep1" => out.keep1 = true,
                "combo3" => out.combo3 = true,
                other => return Err(format!("unknown xrules '{other}'")),
            }
        }
        Ok(out)
    }

    /// Canonical `xrules=` value, or `None` when empty (omit the key).
    pub fn spec_value(self) -> Option<String> {
        let mut names = Vec::new();
        if self.thestae1 {
            names.push("thestae1");
        }
        if self.pp4 {
            names.push("pp4");
        }
        if self.keep1 {
            names.push("keep1");
        }
        if self.combo3 {
            names.push("combo3");
        }
        if names.is_empty() {
            None
        } else {
            Some(names.join("+"))
        }
    }
}

fn evolve_unlock_at(is_second: bool) -> u32 {
    if is_second {
        4
    } else {
        5
    }
}

fn evolve_unlocked(is_second: bool, turns_taken: u32) -> bool {
    turns_taken >= evolve_unlock_at(is_second)
}

fn evolve_legal_now(legal: &[Action]) -> bool {
    legal.iter().any(|a| matches!(a, Action::Evolve { .. }))
}

fn thestae_playable(state: &State, me: PlayerId, legal: &[Action]) -> bool {
    legal.iter().any(|a| action_plays_thestae(state, me, a))
}

fn thestae_copies(state: &State, me: PlayerId) -> usize {
    state
        .player(me)
        .hand
        .iter()
        .filter(|c| c.card == THESTAE)
        .count()
}

fn printed_one_count(state: &State, me: PlayerId) -> usize {
    state
        .player(me)
        .hand
        .iter()
        .filter(|c| c.base_cost == 1)
        .count()
}

fn has_thestae_crest(state: &State, me: PlayerId) -> bool {
    state
        .player(me)
        .crests
        .iter()
        .any(|c| c.id == THESTAE_CREST)
}

fn play_legal(legal: &[Action]) -> bool {
    legal.iter().any(|a| matches!(a, Action::Play { .. }))
}

/// True when `action` is a play of card [`THESTAE`] from `me`'s hand.
pub fn action_plays_thestae(state: &State, me: PlayerId, action: &Action) -> bool {
    match action {
        Action::Play { hand } => state
            .player(me)
            .hand
            .get(*hand as usize)
            .is_some_and(|c| c.card == THESTAE),
        _ => false,
    }
}

/// True when `action` is a play of a printed-cost-1 card (`CardInstance::base_cost`).
pub fn action_plays_printed_one(state: &State, me: PlayerId, action: &Action) -> bool {
    match action {
        Action::Play { hand } => state
            .player(me)
            .hand
            .get(*hand as usize)
            .is_some_and(|c| c.base_cost == 1),
        _ => false,
    }
}

/// Probe `_hold_thestae_applies` evolve conditions, plus exactly one Thestae in hand.
///
/// Matches `player_evolve` / `evolve_legal_now` in the Forest Combo probe:
/// evolve is locked this turn (`!unlocked` and no evolve action legal), and
/// unlocks next turn (`turns_taken + 1 >= evolve_at` with `ep > 0`).
pub fn thestae1_applies(state: &State, me: PlayerId, legal: &[Action]) -> bool {
    if matches!(state.phase, Phase::Mulligan { .. } | Phase::Terminal) {
        return false;
    }
    let p = state.player(me);
    if thestae_copies(state, me) != 1 {
        return false;
    }
    if !thestae_playable(state, me, legal) {
        return false;
    }
    if evolve_legal_now(legal) {
        return false;
    }
    let at = evolve_unlock_at(p.is_second);
    let unlocked = p.turns_taken >= at;
    if unlocked {
        return false;
    }
    let next_unlocked = p.turns_taken + 1 >= at;
    next_unlocked && p.ep > 0
}

/// Second player, at least one Thestae in hand, evolve not yet unlocked.
pub fn pp4_applies(state: &State, me: PlayerId) -> bool {
    if matches!(state.phase, Phase::Mulligan { .. } | Phase::Terminal) {
        return false;
    }
    let p = state.player(me);
    if !p.is_second {
        return false;
    }
    if thestae_copies(state, me) == 0 {
        return false;
    }
    !evolve_unlocked(p.is_second, p.turns_taken)
}

/// Exactly one Thestae, evolve not unlocked, exactly one printed-cost-1 card in hand.
pub fn keep1_applies(state: &State, me: PlayerId) -> bool {
    if matches!(state.phase, Phase::Mulligan { .. } | Phase::Terminal) {
        return false;
    }
    let p = state.player(me);
    if thestae_copies(state, me) != 1 {
        return false;
    }
    if evolve_unlocked(p.is_second, p.turns_taken) {
        return false;
    }
    printed_one_count(state, me) == 1
}

/// Thestae crest on our side, Combo below 3, and at least one card play is legal.
pub fn combo3_applies(state: &State, me: PlayerId, legal: &[Action]) -> bool {
    if matches!(state.phase, Phase::Mulligan { .. } | Phase::Terminal) {
        return false;
    }
    if !has_thestae_crest(state, me) {
        return false;
    }
    if state.player(me).combo >= 3 {
        return false;
    }
    play_legal(legal)
}

/// Drop Thestae plays from root candidates when a named rule applies.
/// Never returns an empty list: if every candidate would go, the original is kept.
pub fn filter_cand_xrules(
    state: &State,
    me: PlayerId,
    xrules: XRules,
    legal: &[Action],
    cand: Vec<usize>,
) -> Vec<usize> {
    filter_cand_xrules_drops(state, me, xrules, legal, cand).0
}

/// Which named rules would drop `action` under `xrules` (same `*_applies` as the hard filter).
pub fn mark_action_xrules(
    state: &State,
    me: PlayerId,
    xrules: XRules,
    legal: &[Action],
    action: &Action,
) -> XRulesMark {
    if xrules.is_empty() {
        return XRulesMark::default();
    }
    let mut mark = XRulesMark::default();
    if xrules.thestae1
        && thestae1_applies(state, me, legal)
        && action_plays_thestae(state, me, action)
    {
        mark.thestae1 = true;
    }
    if xrules.pp4 && pp4_applies(state, me) && matches!(action, Action::BonusPp) {
        mark.pp4 = true;
    }
    if xrules.keep1 && keep1_applies(state, me) && action_plays_printed_one(state, me, action) {
        mark.keep1 = true;
    }
    if xrules.combo3 && combo3_applies(state, me, legal) && matches!(action, Action::EndTurn) {
        mark.combo3 = true;
    }
    mark
}

/// Per-candidate marks for `cand` indices into `legal`. Does not apply the empty-list fallback.
pub fn mark_cand_xrules(
    state: &State,
    me: PlayerId,
    xrules: XRules,
    legal: &[Action],
    cand: &[usize],
) -> Vec<XRulesMark> {
    cand.iter()
        .map(|&i| mark_action_xrules(state, me, xrules, legal, &legal[i]))
        .collect()
}

/// Soft pick: play `best` (search argmax among all) over `best_ok` (argmax among
/// unmarked) only when `best` is marked and `best.v > best_ok.v + margin`.
///
/// `best_ok = None` means every scored candidate is marked: same fallback as the
/// hard filter (keep the original list / play `best`).
pub fn xsoft_resolve(
    best: (usize, f32),
    best_ok: Option<(usize, f32)>,
    marked_best: XRulesMark,
    margin: f32,
) -> XSoftResolve {
    let (best_j, best_v) = best;
    let Some((ok_j, ok_v)) = best_ok else {
        return XSoftResolve {
            pick_j: best_j,
            override_: false,
            gap: None,
            marked_best,
            all_marked: true,
        };
    };
    let gap = if best_j != ok_j {
        Some(best_v - ok_v)
    } else {
        None
    };
    let override_ = marked_best.any() && best_v > ok_v + margin;
    XSoftResolve {
        pick_j: if override_ { best_j } else { ok_j },
        override_,
        gap,
        marked_best,
        all_marked: false,
    }
}

/// Like [`filter_cand_xrules`], plus how many candidates each rule removed.
pub fn filter_cand_xrules_drops(
    state: &State,
    me: PlayerId,
    xrules: XRules,
    legal: &[Action],
    cand: Vec<usize>,
) -> (Vec<usize>, XRulesDrops) {
    if xrules.is_empty() || cand.is_empty() {
        return (cand, XRulesDrops::default());
    }
    let marks = mark_cand_xrules(state, me, xrules, legal, &cand);
    if marks.iter().all(|m| !m.any()) {
        return (cand, XRulesDrops::default());
    }
    let mut drops = XRulesDrops::default();
    let kept: Vec<usize> = cand
        .iter()
        .copied()
        .zip(marks.iter())
        .filter_map(|(i, m)| {
            if m.any() {
                if m.thestae1 {
                    drops.thestae1 += 1;
                }
                if m.pp4 {
                    drops.pp4 += 1;
                }
                if m.keep1 {
                    drops.keep1 += 1;
                }
                if m.combo3 {
                    drops.combo3 += 1;
                }
                None
            } else {
                Some(i)
            }
        })
        .collect();
    if kept.is_empty() {
        (cand, XRulesDrops::default())
    } else {
        (kept, drops)
    }
}

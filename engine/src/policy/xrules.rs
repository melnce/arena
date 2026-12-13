//! Named expert root-action filters (`xrules=`).
//!
//! The spec value is a `+`-separated list of rule names. Default empty (off).
//! Unknown names are a parse error. Further owner rules add a name here.

use crate::action::Action;
use crate::card::CardId;
use crate::ids::PlayerId;
use crate::state::{Phase, State};

/// Thestae, Anathema of Distortion.
pub const THESTAE: CardId = CardId(10_714_110);

/// Parsed `xrules=` set. Default is empty (every decision unchanged).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct XRules {
    /// Hold a lone Thestae until the turn evolve unlocks.
    pub thestae1: bool,
}

impl XRules {
    pub fn is_empty(self) -> bool {
        !self.thestae1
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

fn evolve_legal_now(legal: &[Action]) -> bool {
    legal.iter().any(|a| matches!(a, Action::Evolve { .. }))
}

fn thestae_playable(state: &State, me: PlayerId, legal: &[Action]) -> bool {
    legal.iter().any(|a| action_plays_thestae(state, me, a))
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
    let copies = p.hand.iter().filter(|c| c.card == THESTAE).count();
    if copies != 1 {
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

/// Drop Thestae plays from root candidates when a named rule applies.
/// Never returns an empty list: if every candidate would go, the original is kept.
pub fn filter_cand_xrules(
    state: &State,
    me: PlayerId,
    xrules: XRules,
    legal: &[Action],
    cand: Vec<usize>,
) -> Vec<usize> {
    if xrules.is_empty() || cand.is_empty() {
        return cand;
    }
    let drop_thestae = xrules.thestae1 && thestae1_applies(state, me, legal);
    if !drop_thestae {
        return cand;
    }
    let kept: Vec<usize> = cand
        .iter()
        .copied()
        .filter(|&i| !action_plays_thestae(state, me, &legal[i]))
        .collect();
    if kept.is_empty() {
        cand
    } else {
        kept
    }
}

//! Measured points for the position at the end of the bot's own turn (`endpts=`).
//! Default off.
//!
//! Optional table `mix` (`value`, `static`, optional `cut`, `net`, `own`,
//! `own_net`). The live mixture is value, static, own, and an optional cut
//! term, then points minus base. `u` is `own_net` on the reply state from the
//! bot's side, not negated. A missing `cut` or a `null` entry is no cut.
//! Missing `own` is zeros. `mix.value[p] == 0` still skips the modelled reply
//! only when that phase has no cut.
//!
//! The built-in model is `include_str!`-embedded and parsed once through
//! [`OnceLock`]. [`EndptsTable::load`] uses `std::fs::read_to_string`, which
//! compiles for `wasm32-unknown-unknown` and is never called from the WASM
//! client.

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::{Arc, OnceLock};

use crate::card::{CardId, CardKind};
use crate::db::CardDb;
use crate::ids::PlayerId;
use crate::policy::mulligan::deck_fingerprint_counts;
use crate::policy::net::ValueNet;
use crate::state::{CardInstance, PlayerState, State, FIELD_SIZE};

const BUILTIN_JSON: &str = include_str!("../../models/h0-endpts-v1.json");
/// Committed name of the built-in endpts table (`engine/models/h0-endpts-v1.json`).
pub const BUILTIN_ENDPTS_NAME: &str = "h0-endpts-v1";
static BUILTIN: OnceLock<Arc<EndptsTable>> = OnceLock::new();

const BUILTIN_V2_JSON: &str = include_str!("../../models/h0-endpts-v2.json");
/// Committed name of the big-search endpts table (`engine/models/h0-endpts-v2.json`).
pub const BUILTIN_ENDPTS_V2_NAME: &str = "h0-endpts-v2";
static BUILTIN_V2: OnceLock<Arc<EndptsTable>> = OnceLock::new();

const BUILTIN_QUICK_JSON: &str = include_str!("../../models/h0-endpts-quick-v1.json");
/// Committed name of the quick-bot endpts table (`engine/models/h0-endpts-quick-v1.json`).
pub const BUILTIN_ENDPTS_QUICK_NAME: &str = "h0-endpts-quick-v1";
static BUILTIN_QUICK: OnceLock<Arc<EndptsTable>> = OnceLock::new();

#[cfg(not(target_arch = "wasm32"))]
const BUILTIN_V3_JSON: &str = include_str!("../../models/h0-endpts-v3.json");
/// Committed name of the big-search endpts table (`engine/models/h0-endpts-v3.json`).
#[cfg(not(target_arch = "wasm32"))]
pub const BUILTIN_ENDPTS_V3_NAME: &str = "h0-endpts-v3";
#[cfg(not(target_arch = "wasm32"))]
static BUILTIN_V3: OnceLock<Arc<EndptsTable>> = OnceLock::new();

#[cfg(not(target_arch = "wasm32"))]
const BUILTIN_QUICK_V2_JSON: &str = include_str!("../../models/h0-endpts-quick-v2.json");
/// Committed name of the quick-bot endpts table (`engine/models/h0-endpts-quick-v2.json`).
#[cfg(not(target_arch = "wasm32"))]
pub const BUILTIN_ENDPTS_QUICK_V2_NAME: &str = "h0-endpts-quick-v2";
#[cfg(not(target_arch = "wasm32"))]
static BUILTIN_QUICK_V2: OnceLock<Arc<EndptsTable>> = OnceLock::new();

#[cfg(not(target_arch = "wasm32"))]
const BUILTIN_V4_JSON: &str = include_str!("../../models/h0-endpts-v4.json");
/// Committed name of the big-search endpts table (`engine/models/h0-endpts-v4.json`).
#[cfg(not(target_arch = "wasm32"))]
pub const BUILTIN_ENDPTS_V4_NAME: &str = "h0-endpts-v4";
#[cfg(not(target_arch = "wasm32"))]
static BUILTIN_V4: OnceLock<Arc<EndptsTable>> = OnceLock::new();

#[cfg(not(target_arch = "wasm32"))]
const BUILTIN_QUICK_V3_JSON: &str = include_str!("../../models/h0-endpts-quick-v3.json");
/// Committed name of the quick-bot endpts table (`engine/models/h0-endpts-quick-v3.json`).
#[cfg(not(target_arch = "wasm32"))]
pub const BUILTIN_ENDPTS_QUICK_V3_NAME: &str = "h0-endpts-quick-v3";
#[cfg(not(target_arch = "wasm32"))]
static BUILTIN_QUICK_V3: OnceLock<Arc<EndptsTable>> = OnceLock::new();

#[cfg(not(target_arch = "wasm32"))]
const BUILTIN_V5_JSON: &str = include_str!("../../models/h0-endpts-v5.json");
/// Committed name of the big-search endpts table (`engine/models/h0-endpts-v5.json`).
#[cfg(not(target_arch = "wasm32"))]
pub const BUILTIN_ENDPTS_V5_NAME: &str = "h0-endpts-v5";
#[cfg(not(target_arch = "wasm32"))]
static BUILTIN_V5: OnceLock<Arc<EndptsTable>> = OnceLock::new();

#[cfg(not(target_arch = "wasm32"))]
const BUILTIN_QUICK_V4_JSON: &str = include_str!("../../models/h0-endpts-quick-v4.json");
/// Committed name of the quick-bot endpts table (`engine/models/h0-endpts-quick-v4.json`).
#[cfg(not(target_arch = "wasm32"))]
pub const BUILTIN_ENDPTS_QUICK_V4_NAME: &str = "h0-endpts-quick-v4";
#[cfg(not(target_arch = "wasm32"))]
static BUILTIN_QUICK_V4: OnceLock<Arc<EndptsTable>> = OnceLock::new();

#[cfg(not(target_arch = "wasm32"))]
const BUILTIN_V6_JSON: &str = include_str!("../../models/h0-endpts-v6.json");
/// Committed name of the big-search endpts table (`engine/models/h0-endpts-v6.json`).
#[cfg(not(target_arch = "wasm32"))]
pub const BUILTIN_ENDPTS_V6_NAME: &str = "h0-endpts-v6";
#[cfg(not(target_arch = "wasm32"))]
static BUILTIN_V6: OnceLock<Arc<EndptsTable>> = OnceLock::new();

#[cfg(not(target_arch = "wasm32"))]
const BUILTIN_QUICK_V5_JSON: &str = include_str!("../../models/h0-endpts-quick-v5.json");
/// Committed name of the quick-bot endpts table (`engine/models/h0-endpts-quick-v5.json`).
#[cfg(not(target_arch = "wasm32"))]
pub const BUILTIN_ENDPTS_QUICK_V5_NAME: &str = "h0-endpts-quick-v5";
#[cfg(not(target_arch = "wasm32"))]
static BUILTIN_QUICK_V5: OnceLock<Arc<EndptsTable>> = OnceLock::new();

const BUILTIN_V7_JSON: &str = include_str!("../../models/h0-endpts-v7.json");
/// Committed name of the big-search endpts table (`engine/models/h0-endpts-v7.json`).
pub const BUILTIN_ENDPTS_V7_NAME: &str = "h0-endpts-v7";
static BUILTIN_V7: OnceLock<Arc<EndptsTable>> = OnceLock::new();

const BUILTIN_QUICK_V6_JSON: &str = include_str!("../../models/h0-endpts-quick-v6.json");
/// Committed name of the quick-bot endpts table (`engine/models/h0-endpts-quick-v6.json`).
pub const BUILTIN_ENDPTS_QUICK_V6_NAME: &str = "h0-endpts-quick-v6";
static BUILTIN_QUICK_V6: OnceLock<Arc<EndptsTable>> = OnceLock::new();

/// The 49 number names, in the order of [`endpts_reference.NUMBERS`].
pub const NUMBER_NAMES: [&str; 49] = [
    "life",
    "opp life",
    "hand",
    "EP",
    "SEP",
    "crests",
    "opp crests",
    "shadows",
    "earth",
    "faith",
    "rally",
    "own followers",
    "opp followers",
    "own amulets",
    "opp amulets",
    "own attack",
    "opp attack",
    "own defense",
    "opp defense",
    "own wards",
    "opp wards",
    "pp left",
    "orbs",
    "deck",
    "opp hand",
    "opp top attack",
    "cheap cards",
    "hand cost",
    "own evolved",
    "opp evolved",
    "own attack no ward",
    "hand followers",
    "hand spells",
    "spellboost",
    "hand discount",
    "hand attack bonus",
    "deck attack bonus",
    "own amulet soon",
    "opp amulet soon",
    "own guarded",
    "opp guarded",
    "own bane",
    "opp bane",
    "next pp use",
    "own top attack",
    "own small",
    "crest timer",
    "hand fused",
    "dead cards",
];

const N_PHASES: usize = 5;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Num {
    Life,
    OppLife,
    Hand,
    Ep,
    Sep,
    Crests,
    OppCrests,
    Shadows,
    Earth,
    Faith,
    Rally,
    OwnFollowers,
    OppFollowers,
    OwnAmulets,
    OppAmulets,
    OwnAttack,
    OppAttack,
    OwnDefense,
    OppDefense,
    OwnWards,
    OppWards,
    PpLeft,
    Orbs,
    Deck,
    OppHand,
    OppTopAttack,
    CheapCards,
    HandCost,
    OwnEvolved,
    OppEvolved,
    OwnAttackNoWard,
    HandFollowers,
    HandSpells,
    Spellboost,
    HandDiscount,
    HandAttackBonus,
    DeckAttackBonus,
    OwnAmuletSoon,
    OppAmuletSoon,
    OwnGuarded,
    OppGuarded,
    OwnBane,
    OppBane,
    NextPpUse,
    OwnTopAttack,
    OwnSmall,
    CrestTimer,
    HandFused,
    DeadCards,
}

const NUMS: [Num; 49] = [
    Num::Life,
    Num::OppLife,
    Num::Hand,
    Num::Ep,
    Num::Sep,
    Num::Crests,
    Num::OppCrests,
    Num::Shadows,
    Num::Earth,
    Num::Faith,
    Num::Rally,
    Num::OwnFollowers,
    Num::OppFollowers,
    Num::OwnAmulets,
    Num::OppAmulets,
    Num::OwnAttack,
    Num::OppAttack,
    Num::OwnDefense,
    Num::OppDefense,
    Num::OwnWards,
    Num::OppWards,
    Num::PpLeft,
    Num::Orbs,
    Num::Deck,
    Num::OppHand,
    Num::OppTopAttack,
    Num::CheapCards,
    Num::HandCost,
    Num::OwnEvolved,
    Num::OppEvolved,
    Num::OwnAttackNoWard,
    Num::HandFollowers,
    Num::HandSpells,
    Num::Spellboost,
    Num::HandDiscount,
    Num::HandAttackBonus,
    Num::DeckAttackBonus,
    Num::OwnAmuletSoon,
    Num::OppAmuletSoon,
    Num::OwnGuarded,
    Num::OppGuarded,
    Num::OwnBane,
    Num::OppBane,
    Num::NextPpUse,
    Num::OwnTopAttack,
    Num::OwnSmall,
    Num::CrestTimer,
    Num::HandFused,
    Num::DeadCards,
];

impl Num {
    fn parse(s: &str) -> Option<Self> {
        NUMBER_NAMES.iter().position(|&n| n == s).map(|i| NUMS[i])
    }
}

#[derive(Debug, Clone, Copy)]
struct Term {
    a: Num,
    b: Option<Num>,
    below: Option<f64>,
}

/// Per-card phase weights, sorted by [`CardId`] (binary search in the search).
#[derive(Debug, Clone, Default)]
struct CardWeights {
    hand: Vec<(CardId, [f64; N_PHASES])>,
    own: Vec<(CardId, [f64; N_PHASES])>,
    opp: Vec<(CardId, [f64; N_PHASES])>,
}

#[derive(Debug, Clone)]
struct EndptsDeck {
    name: String,
    /// Flat `5 * n_terms` own-list weights.
    points: Vec<f64>,
    /// Flat `5 * n_terms` against-weights, if the file has them.
    against: Option<Vec<f64>>,
}

/// Optional mix of searched value and a static leaf at the reply state.
#[derive(Clone)]
struct EndptsMix {
    value: [f64; N_PHASES],
    static_w: [f64; N_PHASES],
    /// Per-phase cut; `None` = no cut in that phase.
    cut: [Option<f64>; N_PHASES],
    net: Option<Arc<ValueNet>>,
    /// Per-phase weight on the bot-side `own_net` leaf. Missing `own` is zeros.
    own: [f64; N_PHASES],
    own_net: Option<Arc<ValueNet>>,
}

impl std::fmt::Debug for EndptsMix {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("EndptsMix")
            .field("value", &self.value)
            .field("static", &self.static_w)
            .field("cut", &self.cut)
            .field("net", &self.net.is_some())
            .field("own", &self.own)
            .field("own_net", &self.own_net.is_some())
            .finish()
    }
}

/// Version-1 endpts table (JSON). `version` must be 1 and `kind` `"endpts"`.
#[derive(Debug, Clone)]
pub struct EndptsTable {
    pub path: String,
    terms: Vec<Term>,
    /// Flat `5 * n_terms` fallback own-list weights.
    other: Vec<f64>,
    decks: BTreeMap<String, EndptsDeck>,
    cards: CardWeights,
    mix: Option<EndptsMix>,
}

impl EndptsTable {
    /// Load a table from disk. Errors name `path` and the field, like [`super::mulligan::MulliganTable::load`].
    pub fn load(path: impl AsRef<Path>) -> Result<Arc<EndptsTable>, String> {
        let path = path.as_ref();
        let name = path.display().to_string();
        let text = std::fs::read_to_string(path).map_err(|e| format!("{name}: {e}"))?;
        Self::from_json_named(&name, &text).map(Arc::new)
    }

    pub fn from_json_named(name: &str, text: &str) -> Result<EndptsTable, String> {
        let root: serde_json::Value =
            serde_json::from_str(text).map_err(|e| format!("{name}: {e}"))?;
        let version = root
            .get("version")
            .and_then(|v| v.as_u64())
            .ok_or_else(|| format!("{name}: missing version"))?;
        if version != 1 {
            return Err(format!("{name}: unsupported version {version}"));
        }
        let kind = root
            .get("kind")
            .and_then(|v| v.as_str())
            .ok_or_else(|| format!("{name}: missing kind"))?;
        if kind != "endpts" {
            return Err(format!("{name}: unsupported kind {kind}"));
        }
        let terms_v = root
            .get("terms")
            .and_then(|v| v.as_array())
            .ok_or_else(|| format!("{name}: missing terms"))?;
        let mut terms = Vec::with_capacity(terms_v.len());
        for (i, t) in terms_v.iter().enumerate() {
            terms.push(parse_term(name, i, t)?);
        }
        let n_terms = terms.len();
        let other = parse_phase_matrix(name, "other", root.get("other"), n_terms)?;
        let decks_obj = root
            .get("decks")
            .and_then(|v| v.as_object())
            .ok_or_else(|| format!("{name}: missing decks"))?;
        let mut decks = BTreeMap::new();
        for (fp, entry) in decks_obj {
            decks.insert(fp.clone(), parse_deck(name, fp, entry, n_terms)?);
        }
        let cards = match root.get("cards") {
            None | Some(serde_json::Value::Null) => CardWeights::default(),
            Some(v) => parse_cards(name, v)?,
        };
        let mix = parse_mix(name, root.get("mix"))?;
        Ok(EndptsTable {
            path: name.to_string(),
            terms,
            other,
            decks,
            cards,
            mix,
        })
    }

    pub fn n_terms(&self) -> usize {
        self.terms.len()
    }

    /// Own-list name as stored in the file, or `"other"` when the fingerprint is missing.
    pub fn list_name(&self, own_fp: &str) -> &str {
        self.decks
            .get(own_fp)
            .map(|d| d.name.as_str())
            .unwrap_or("other")
    }

    pub fn points(&self, db: &CardDb, state: &State, me: PlayerId) -> f64 {
        self.points_opts(db, state, me, EndptsOpts::ALL)
    }

    pub fn points_opts(&self, db: &CardDb, state: &State, me: PlayerId, opts: EndptsOpts) -> f64 {
        let lists = self.bind_lists(state, me, opts);
        self.points_with_lists(db, state, me, opts, &lists)
    }

    /// Own-list and opposing-list weight rows. Fingerprints of `starting_deck`
    /// do not change during a decision, so search binds these once next to `base`.
    pub fn bind_lists(&self, state: &State, me: PlayerId, opts: EndptsOpts) -> EndptsLists {
        let own_fp = fingerprint_starting(state.player(me));
        let opp_fp = fingerprint_starting(state.player(me.opponent()));
        let own = self
            .decks
            .get(&own_fp)
            .map(|d| d.points.clone())
            .unwrap_or_else(|| self.other.clone());
        let against = if opts.against {
            self.decks.get(&opp_fp).and_then(|d| d.against.clone())
        } else {
            None
        };
        EndptsLists { own, against }
    }

    pub fn points_with_lists(
        &self,
        db: &CardDb,
        state: &State,
        me: PlayerId,
        opts: EndptsOpts,
        lists: &EndptsLists,
    ) -> f64 {
        let nums = numbers_opts(db, state, me, opts);
        let phase = if opts.phase_from_turn {
            phase_from_turn(state.turn)
        } else {
            endpts_phase(state, me)
        } as usize;
        let n = self.terms.len();
        let mut total = 0.0;
        for (i, term) in self.terms.iter().enumerate() {
            let mut x = nums[term.a as usize];
            if opts.below {
                if let Some(b) = term.below {
                    x = (b - x).max(0.0);
                }
            }
            if let Some(b) = term.b {
                x *= nums[b as usize];
            }
            let mut w = lists.own[phase * n + i];
            if let Some(aw) = lists.against.as_deref() {
                w += aw[phase * n + i];
            }
            total += w * x;
        }
        total += card_points(
            &self.cards.hand,
            state.player(me).hand.iter().map(|c| c.card),
            phase,
        );
        total += card_points(
            &self.cards.own,
            state.player(me).field.iter().flatten().map(|c| c.card),
            phase,
        );
        total += card_points(
            &self.cards.opp,
            state
                .player(me.opponent())
                .field
                .iter()
                .flatten()
                .map(|c| c.card),
            phase,
        );
        total
    }

    /// Whether the table asked for a mix of searched value and a static leaf.
    pub fn has_mix(&self) -> bool {
        self.mix.is_some()
    }

    /// Every `mix.value[p]` is 0. Missing mix is not.
    pub fn mix_value_all_zero(&self) -> bool {
        match &self.mix {
            Some(m) => m.value.iter().all(|&v| v == 0.0),
            None => false,
        }
    }

    /// Override leaf for the static mix term, if `mix.net` was set.
    pub(crate) fn mix_net(&self) -> Option<&ValueNet> {
        self.mix.as_ref().and_then(|m| m.net.as_deref())
    }

    /// Bot-side leaf for the `own` mix term, if `mix.own_net` was set.
    pub(crate) fn mix_own_net(&self) -> Option<&ValueNet> {
        self.mix.as_ref().and_then(|m| m.own_net.as_deref())
    }

    /// `(value[p], static[p])`. Without `mix`: `(1, 0)`.
    pub(crate) fn mix_weights(&self, phase: usize) -> (f64, f64) {
        match &self.mix {
            None => (1.0, 0.0),
            Some(m) => (m.value[phase], m.static_w[phase]),
        }
    }

    /// `own[p]`. Without `mix` or without `own`: `0`.
    pub(crate) fn mix_own(&self, phase: usize) -> f64 {
        self.mix.as_ref().map(|m| m.own[phase]).unwrap_or(0.0)
    }

    /// Cut in phase `p`. `None` if `mix` is missing, `cut` is missing, or that
    /// entry is `null`.
    pub(crate) fn mix_cut(&self, phase: usize) -> Option<f64> {
        self.mix.as_ref().and_then(|m| m.cut[phase])
    }

    /// Whether this phase needs the static leaf `s` (`static[p] != 0` or a cut).
    pub(crate) fn mix_needs_static(&self, phase: usize) -> bool {
        let sw = self.mix_weights(phase).1;
        sw != 0.0 || self.mix_cut(phase).is_some()
    }

    /// Mix one line: `value[p]*v + static[p]*s + own[p]*u` plus the cut term
    /// when that phase has a cut, then `+ delta` (`points - base`).
    pub(crate) fn mix_line(&self, phase: usize, v: f64, s: f64, u: f64, delta: f64) -> f64 {
        mix_combine(
            self.mix_weights(phase),
            self.mix_cut(phase),
            v,
            s,
            delta,
            self.mix_own(phase),
            u,
        )
    }
}

/// The built-in `h0-endpts-v1` table, parsed once. A parse failure is a
/// build defect.
pub fn builtin_endpts() -> Arc<EndptsTable> {
    BUILTIN
        .get_or_init(|| {
            Arc::new(
                EndptsTable::from_json_named(BUILTIN_ENDPTS_NAME, BUILTIN_JSON)
                    .expect("built-in endpts table parses"),
            )
        })
        .clone()
}

/// The built-in `h0-endpts-v2` table, parsed once. A parse failure is a
/// build defect.
pub fn builtin_endpts_v2() -> Arc<EndptsTable> {
    BUILTIN_V2
        .get_or_init(|| {
            Arc::new(
                EndptsTable::from_json_named(BUILTIN_ENDPTS_V2_NAME, BUILTIN_V2_JSON)
                    .expect("built-in endpts v2 table parses"),
            )
        })
        .clone()
}

/// The built-in `h0-endpts-quick-v1` table, parsed once. A parse failure is a
/// build defect.
pub fn builtin_endpts_quick() -> Arc<EndptsTable> {
    BUILTIN_QUICK
        .get_or_init(|| {
            Arc::new(
                EndptsTable::from_json_named(BUILTIN_ENDPTS_QUICK_NAME, BUILTIN_QUICK_JSON)
                    .expect("built-in quick endpts table parses"),
            )
        })
        .clone()
}

/// The built-in `h0-endpts-v3` table, parsed once. A parse failure is a
/// build defect.
#[cfg(not(target_arch = "wasm32"))]
pub fn builtin_endpts_v3() -> Arc<EndptsTable> {
    BUILTIN_V3
        .get_or_init(|| {
            Arc::new(
                EndptsTable::from_json_named(BUILTIN_ENDPTS_V3_NAME, BUILTIN_V3_JSON)
                    .expect("built-in endpts v3 table parses"),
            )
        })
        .clone()
}

/// The built-in `h0-endpts-quick-v2` table, parsed once. A parse failure is a
/// build defect.
#[cfg(not(target_arch = "wasm32"))]
pub fn builtin_endpts_quick_v2() -> Arc<EndptsTable> {
    BUILTIN_QUICK_V2
        .get_or_init(|| {
            Arc::new(
                EndptsTable::from_json_named(BUILTIN_ENDPTS_QUICK_V2_NAME, BUILTIN_QUICK_V2_JSON)
                    .expect("built-in quick endpts v2 table parses"),
            )
        })
        .clone()
}

/// The built-in `h0-endpts-v4` table, parsed once. A parse failure is a
/// build defect.
#[cfg(not(target_arch = "wasm32"))]
pub fn builtin_endpts_v4() -> Arc<EndptsTable> {
    BUILTIN_V4
        .get_or_init(|| {
            Arc::new(
                EndptsTable::from_json_named(BUILTIN_ENDPTS_V4_NAME, BUILTIN_V4_JSON)
                    .expect("built-in endpts v4 table parses"),
            )
        })
        .clone()
}

/// The built-in `h0-endpts-quick-v3` table, parsed once. A parse failure is a
/// build defect.
#[cfg(not(target_arch = "wasm32"))]
pub fn builtin_endpts_quick_v3() -> Arc<EndptsTable> {
    BUILTIN_QUICK_V3
        .get_or_init(|| {
            Arc::new(
                EndptsTable::from_json_named(BUILTIN_ENDPTS_QUICK_V3_NAME, BUILTIN_QUICK_V3_JSON)
                    .expect("built-in quick endpts v3 table parses"),
            )
        })
        .clone()
}

/// The built-in `h0-endpts-v5` table, parsed once. A parse failure is a
/// build defect.
#[cfg(not(target_arch = "wasm32"))]
pub fn builtin_endpts_v5() -> Arc<EndptsTable> {
    BUILTIN_V5
        .get_or_init(|| {
            Arc::new(
                EndptsTable::from_json_named(BUILTIN_ENDPTS_V5_NAME, BUILTIN_V5_JSON)
                    .expect("built-in endpts v5 table parses"),
            )
        })
        .clone()
}

/// The built-in `h0-endpts-quick-v4` table, parsed once. A parse failure is a
/// build defect.
#[cfg(not(target_arch = "wasm32"))]
pub fn builtin_endpts_quick_v4() -> Arc<EndptsTable> {
    BUILTIN_QUICK_V4
        .get_or_init(|| {
            Arc::new(
                EndptsTable::from_json_named(BUILTIN_ENDPTS_QUICK_V4_NAME, BUILTIN_QUICK_V4_JSON)
                    .expect("built-in quick endpts v4 table parses"),
            )
        })
        .clone()
}

/// The built-in `h0-endpts-v6` table, parsed once. A parse failure is a
/// build defect.
#[cfg(not(target_arch = "wasm32"))]
pub fn builtin_endpts_v6() -> Arc<EndptsTable> {
    BUILTIN_V6
        .get_or_init(|| {
            Arc::new(
                EndptsTable::from_json_named(BUILTIN_ENDPTS_V6_NAME, BUILTIN_V6_JSON)
                    .expect("built-in endpts v6 table parses"),
            )
        })
        .clone()
}

/// The built-in `h0-endpts-quick-v5` table, parsed once. A parse failure is a
/// build defect.
#[cfg(not(target_arch = "wasm32"))]
pub fn builtin_endpts_quick_v5() -> Arc<EndptsTable> {
    BUILTIN_QUICK_V5
        .get_or_init(|| {
            Arc::new(
                EndptsTable::from_json_named(BUILTIN_ENDPTS_QUICK_V5_NAME, BUILTIN_QUICK_V5_JSON)
                    .expect("built-in quick endpts v5 table parses"),
            )
        })
        .clone()
}

/// The built-in `h0-endpts-v7` table, parsed once. A parse failure is a
/// build defect.
pub fn builtin_endpts_v7() -> Arc<EndptsTable> {
    BUILTIN_V7
        .get_or_init(|| {
            Arc::new(
                EndptsTable::from_json_named(BUILTIN_ENDPTS_V7_NAME, BUILTIN_V7_JSON)
                    .expect("built-in endpts v7 table parses"),
            )
        })
        .clone()
}

/// The built-in `h0-endpts-quick-v6` table, parsed once. A parse failure is a
/// build defect.
pub fn builtin_endpts_quick_v6() -> Arc<EndptsTable> {
    BUILTIN_QUICK_V6
        .get_or_init(|| {
            Arc::new(
                EndptsTable::from_json_named(BUILTIN_ENDPTS_QUICK_V6_NAME, BUILTIN_QUICK_V6_JSON)
                    .expect("built-in quick endpts v6 table parses"),
            )
        })
        .clone()
}

/// Resolve `endpts=` : a built-in name is matched before a path.
pub fn load_endpts(name_or_path: &str) -> Result<Arc<EndptsTable>, String> {
    match name_or_path {
        BUILTIN_ENDPTS_NAME => Ok(builtin_endpts()),
        BUILTIN_ENDPTS_V2_NAME => Ok(builtin_endpts_v2()),
        #[cfg(not(target_arch = "wasm32"))]
        BUILTIN_ENDPTS_V3_NAME => Ok(builtin_endpts_v3()),
        #[cfg(not(target_arch = "wasm32"))]
        BUILTIN_ENDPTS_V4_NAME => Ok(builtin_endpts_v4()),
        #[cfg(not(target_arch = "wasm32"))]
        BUILTIN_ENDPTS_V5_NAME => Ok(builtin_endpts_v5()),
        #[cfg(not(target_arch = "wasm32"))]
        BUILTIN_ENDPTS_V6_NAME => Ok(builtin_endpts_v6()),
        BUILTIN_ENDPTS_V7_NAME => Ok(builtin_endpts_v7()),
        BUILTIN_ENDPTS_QUICK_NAME => Ok(builtin_endpts_quick()),
        #[cfg(not(target_arch = "wasm32"))]
        BUILTIN_ENDPTS_QUICK_V2_NAME => Ok(builtin_endpts_quick_v2()),
        #[cfg(not(target_arch = "wasm32"))]
        BUILTIN_ENDPTS_QUICK_V3_NAME => Ok(builtin_endpts_quick_v3()),
        #[cfg(not(target_arch = "wasm32"))]
        BUILTIN_ENDPTS_QUICK_V4_NAME => Ok(builtin_endpts_quick_v4()),
        #[cfg(not(target_arch = "wasm32"))]
        BUILTIN_ENDPTS_QUICK_V5_NAME => Ok(builtin_endpts_quick_v5()),
        BUILTIN_ENDPTS_QUICK_V6_NAME => Ok(builtin_endpts_quick_v6()),
        _ => EndptsTable::load(name_or_path),
    }
}

/// Opening-decklist fingerprint (`deck_fingerprint_counts` on `starting_deck`).
pub fn fingerprint_starting(p: &PlayerState) -> String {
    let mut counts: BTreeMap<CardId, u32> = BTreeMap::new();
    for id in p.starting_deck.iter() {
        *counts.entry(*id).or_insert(0) += 1;
    }
    deck_fingerprint_counts(&counts)
}

/// `T`: the bot's own turn that is running or has just ended.
///
/// `state.turn` is the active player's `turns_taken` (set in `begin_turn`).
/// While the bot is active that is `T`. After the bot ends a turn the opponent
/// is active: the first player then has `state.turn == T`, the second player
/// has `state.turn == T + 1`. So `T = state.turn` when the bot is active or
/// goes first, and `state.turn - 1` when the opponent is active and the bot
/// goes second. That matches [`PlayerState::turns_taken`] of the bot.
pub fn own_turn(state: &State, me: PlayerId) -> u32 {
    if state.active == me || state.first == me {
        state.turn
    } else {
        state.turn.saturating_sub(1)
    }
}

/// Phase 0..4 from `T` and the evolve unlock (5 first, 4 second).
pub fn endpts_phase(state: &State, me: PlayerId) -> u8 {
    phase_from_t(own_turn(state, me), state.first == me)
}

pub fn phase_from_t(own_turn: u32, goes_first: bool) -> u8 {
    let unlock = if goes_first { 5 } else { 4 };
    if own_turn <= 2 {
        0
    } else if own_turn < unlock {
        1
    } else if own_turn < unlock + 2 {
        2
    } else if own_turn <= 8 {
        3
    } else {
        4
    }
}

fn phase_from_turn(turn: u32) -> u8 {
    // Sabotage: treat `state.turn` as `T` with first-player unlock.
    phase_from_t(turn, true)
}

/// Bound own-list and opposing-list weight rows for one decision.
#[derive(Debug, Clone)]
pub struct EndptsLists {
    own: Vec<f64>,
    against: Option<Vec<f64>>,
}

/// Which additive pieces to include. Production uses [`EndptsOpts::ALL`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EndptsOpts {
    pub below: bool,
    pub against: bool,
    pub swap_followers: bool,
    pub phase_from_turn: bool,
    /// Sabotage: static leaf from the bot's side instead of the opponent's.
    pub mix_own_side: bool,
    /// Sabotage: do not negate the opponent-side leaf.
    pub mix_no_sign: bool,
    /// Sabotage: mix weights always use phase 0.
    pub mix_ignore_phase: bool,
    /// Sabotage: `own` leaf from the opponent's side instead of the bot's.
    pub mix_own_opp_side: bool,
    /// Sabotage: negate the bot-side `own` leaf.
    pub mix_own_negate: bool,
}

impl EndptsOpts {
    pub const ALL: Self = Self {
        below: true,
        against: true,
        swap_followers: false,
        phase_from_turn: false,
        mix_own_side: false,
        mix_no_sign: false,
        mix_ignore_phase: false,
        mix_own_opp_side: false,
        mix_own_negate: false,
    };
}

impl Default for EndptsOpts {
    fn default() -> Self {
        Self::ALL
    }
}

/// The 49 numbers as `f64`, in [`NUMBER_NAMES`] order.
pub fn numbers(db: &CardDb, state: &State, me: PlayerId) -> [f64; 49] {
    numbers_opts(db, state, me, EndptsOpts::ALL)
}

pub fn numbers_opts(db: &CardDb, state: &State, me: PlayerId, opts: EndptsOpts) -> [f64; 49] {
    let opp = me.opponent();
    let mine = state.player(me);
    let his = state.player(opp);
    let own_b = board_stats(&mine.field);
    let opp_b = board_stats(&his.field);
    let (own_b, opp_b) = if opts.swap_followers {
        (opp_b, own_b)
    } else {
        (own_b, opp_b)
    };
    let (
        own_fol,
        own_amu,
        own_atk,
        own_def,
        own_ward,
        own_evo,
        own_guard,
        own_bane,
        own_top,
        own_small,
        own_no_ward,
    ) = own_b;
    let (opp_fol, opp_amu, opp_atk, opp_def, opp_ward, opp_evo, opp_guard, opp_bane, opp_top, _, _) =
        opp_b;

    let top = f64::from(mine.pp_max + 1);
    let mut hand_n = 0.0;
    let mut hand_cost = 0.0;
    let mut cheap = 0.0;
    let mut dead = 0.0;
    let mut hand_fol = 0.0;
    let mut hand_sp = 0.0;
    let mut spellboost = 0.0;
    let mut discount = 0.0;
    let mut hand_atk_bonus = 0.0;
    let mut fused = 0.0;
    let mut costs: [i32; 9] = [0; 9];
    let mut n_costs = 0usize;
    for c in mine.hand.iter() {
        hand_n += 1.0;
        let cost = c.cost;
        hand_cost += f64::from(cost);
        if f64::from(cost) <= top {
            cheap += 1.0;
        }
        if f64::from(cost) > top + 1.0 {
            dead += 1.0;
        }
        spellboost += f64::from(c.spellboost_count);
        fused += f64::from(c.flags.was_fused);
        let printed_kind = match db.card(c.card) {
            Ok(card) => card.kind(),
            Err(_) => c.kind,
        };
        match printed_kind {
            CardKind::Follower => hand_fol += 1.0,
            CardKind::Spell => hand_sp += 1.0,
            CardKind::Amulet => {}
        }
        let printed_cost = match db.card(c.card) {
            Ok(card) => card.cost(),
            Err(_) => c.cost,
        };
        discount += f64::from((printed_cost - c.cost).max(0));
        if c.kind == CardKind::Follower {
            let printed_atk = match db.card(c.card) {
                Ok(card) => card.attack(),
                Err(_) => c.attack,
            };
            hand_atk_bonus += f64::from(c.attack - printed_atk);
        }
        if n_costs < 9 {
            costs[n_costs] = cost.max(0);
            n_costs += 1;
        }
    }
    let mut deck_atk_bonus = 0.0;
    for c in mine.deck.iter() {
        if c.kind != CardKind::Follower {
            continue;
        }
        let printed_atk = match db.card(c.card) {
            Ok(card) => card.attack(),
            Err(_) => c.attack,
        };
        deck_atk_bonus += f64::from(c.attack - printed_atk);
    }
    let cap = 10i32.min(mine.pp_max + 1).max(0);
    let next_pp = f64::from(spendable(&costs[..n_costs], cap));
    let orbs = f64::from(mine.can_use_bonus_early(state.active == me))
        + f64::from(mine.can_use_bonus_late());
    let mut crest_timer = 0.0;
    for c in mine.crests.iter() {
        crest_timer += f64::from(c.countdown.unwrap_or(0));
    }

    let mut out = [0.0f64; 49];
    out[Num::Life as usize] = f64::from(mine.leader_defense);
    out[Num::OppLife as usize] = f64::from(his.leader_defense);
    out[Num::Hand as usize] = hand_n;
    out[Num::Ep as usize] = f64::from(mine.ep);
    out[Num::Sep as usize] = f64::from(mine.sep);
    out[Num::Crests as usize] = mine.crests.len() as f64;
    out[Num::OppCrests as usize] = his.crests.len() as f64;
    out[Num::Shadows as usize] = f64::from(mine.shadows);
    out[Num::Earth as usize] = f64::from(mine.earth);
    out[Num::Faith as usize] = f64::from(mine.faith);
    out[Num::Rally as usize] = f64::from(mine.rally);
    out[Num::OwnFollowers as usize] = own_fol;
    out[Num::OppFollowers as usize] = opp_fol;
    out[Num::OwnAmulets as usize] = own_amu;
    out[Num::OppAmulets as usize] = opp_amu;
    out[Num::OwnAttack as usize] = own_atk;
    out[Num::OppAttack as usize] = opp_atk;
    out[Num::OwnDefense as usize] = own_def;
    out[Num::OppDefense as usize] = opp_def;
    out[Num::OwnWards as usize] = own_ward;
    out[Num::OppWards as usize] = opp_ward;
    out[Num::PpLeft as usize] = f64::from(mine.pp);
    out[Num::Orbs as usize] = orbs;
    out[Num::Deck as usize] = mine.deck.len() as f64;
    out[Num::OppHand as usize] = his.hand.len() as f64;
    out[Num::OppTopAttack as usize] = opp_top;
    out[Num::CheapCards as usize] = cheap;
    out[Num::HandCost as usize] = hand_cost;
    out[Num::OwnEvolved as usize] = own_evo;
    out[Num::OppEvolved as usize] = opp_evo;
    out[Num::OwnAttackNoWard as usize] = own_no_ward;
    out[Num::HandFollowers as usize] = hand_fol;
    out[Num::HandSpells as usize] = hand_sp;
    out[Num::Spellboost as usize] = spellboost;
    out[Num::HandDiscount as usize] = discount;
    out[Num::HandAttackBonus as usize] = hand_atk_bonus;
    out[Num::DeckAttackBonus as usize] = deck_atk_bonus;
    out[Num::OwnAmuletSoon as usize] = amulet_soon(&mine.field);
    out[Num::OppAmuletSoon as usize] = amulet_soon(&his.field);
    out[Num::OwnGuarded as usize] = own_guard;
    out[Num::OppGuarded as usize] = opp_guard;
    out[Num::OwnBane as usize] = own_bane;
    out[Num::OppBane as usize] = opp_bane;
    out[Num::NextPpUse as usize] = next_pp;
    out[Num::OwnTopAttack as usize] = own_top;
    out[Num::OwnSmall as usize] = own_small;
    out[Num::CrestTimer as usize] = crest_timer;
    out[Num::HandFused as usize] = fused;
    out[Num::DeadCards as usize] = dead;
    out
}

/// Explain / Python payload for the current state.
#[derive(Debug, Clone)]
pub struct EndptsReport {
    pub phase: u8,
    pub list: String,
    pub numbers: BTreeMap<String, f64>,
    pub points: f64,
}

pub fn report(
    table: Option<&EndptsTable>,
    db: &CardDb,
    state: &State,
    me: PlayerId,
) -> EndptsReport {
    let nums = numbers(db, state, me);
    let mut map = BTreeMap::new();
    for (i, name) in NUMBER_NAMES.iter().enumerate() {
        map.insert((*name).to_string(), nums[i]);
    }
    let phase = endpts_phase(state, me);
    let (list, points) = match table {
        Some(t) => (
            t.list_name(&fingerprint_starting(state.player(me)))
                .to_string(),
            t.points(db, state, me),
        ),
        None => ("other".to_string(), 0.0),
    };
    EndptsReport {
        phase,
        list,
        numbers: map,
        points,
    }
}

type BoardStats = (f64, f64, f64, f64, f64, f64, f64, f64, f64, f64, f64);

fn board_stats(field: &[Option<CardInstance>; FIELD_SIZE]) -> BoardStats {
    let mut fol = 0.0;
    let mut units = 0.0;
    let mut atk = 0.0;
    let mut def = 0.0;
    let mut ward = 0.0;
    let mut evo = 0.0;
    let mut guard = 0.0;
    let mut bane = 0.0;
    let mut top = 0.0;
    let mut small = 0.0;
    let mut atk_no_ward = 0.0;
    for slot in field {
        let Some(c) = slot else { continue };
        units += 1.0;
        if c.kind != CardKind::Follower {
            continue;
        }
        fol += 1.0;
        let a = f64::from(c.attack);
        atk += a;
        def += f64::from(c.defense);
        if a > top {
            top = a;
        }
        if c.is_ward() {
            ward += 1.0;
        } else {
            atk_no_ward += a;
        }
        if c.evolved {
            evo += 1.0;
        }
        if c.is_barrier() || c.ambush_blocks() || c.is_aura() || c.is_intimidate() {
            guard += 1.0;
        }
        if c.is_bane() {
            bane += 1.0;
        }
        if c.defense <= 2 {
            small += 1.0;
        }
    }
    (
        fol,
        units - fol,
        atk,
        def,
        ward,
        evo,
        guard,
        bane,
        top,
        small,
        atk_no_ward,
    )
}

fn amulet_soon(field: &[Option<CardInstance>; FIELD_SIZE]) -> f64 {
    let mut s = 0.0;
    for slot in field {
        let Some(c) = slot else { continue };
        if c.kind != CardKind::Amulet {
            continue;
        }
        if let Some(n) = c.countdown {
            s += 1.0 / f64::from(n.max(1));
        }
    }
    s
}

fn spendable(costs: &[i32], cap: i32) -> i32 {
    if cap <= 0 {
        return 0;
    }
    let mut bits: u32 = 1;
    let mask = if cap >= 31 {
        u32::MAX
    } else {
        (1u32 << (cap + 1)) - 1
    };
    for &c in costs {
        if c <= 0 || c > cap {
            if c == 0 {
                continue;
            }
            continue;
        }
        bits |= bits << c;
        bits &= mask;
    }
    (32 - bits.leading_zeros() as i32) - 1
}

fn card_points(
    table: &[(CardId, [f64; N_PHASES])],
    ids: impl Iterator<Item = CardId>,
    phase: usize,
) -> f64 {
    if table.is_empty() {
        return 0.0;
    }
    let mut s = 0.0;
    for id in ids {
        if let Ok(i) = table.binary_search_by_key(&id, |e| e.0) {
            s += table[i].1[phase];
        }
    }
    s
}

fn parse_term(path: &str, i: usize, v: &serde_json::Value) -> Result<Term, String> {
    let obj = v
        .as_object()
        .ok_or_else(|| format!("{path}: terms.{i} must be object"))?;
    let a_s = obj
        .get("a")
        .and_then(|x| x.as_str())
        .ok_or_else(|| format!("{path}: terms.{i}.a missing"))?;
    let a = Num::parse(a_s).ok_or_else(|| format!("{path}: terms.{i}.a unknown number '{a_s}'"))?;
    let b = match obj.get("b") {
        None => None,
        Some(x) => {
            let s = x
                .as_str()
                .ok_or_else(|| format!("{path}: terms.{i}.b must be string"))?;
            Some(Num::parse(s).ok_or_else(|| format!("{path}: terms.{i}.b unknown number '{s}'"))?)
        }
    };
    let below = match obj.get("below") {
        None => None,
        Some(x) => Some(
            x.as_f64()
                .ok_or_else(|| format!("{path}: terms.{i}.below must be number"))?,
        ),
    };
    Ok(Term { a, b, below })
}

fn parse_phase_matrix(
    path: &str,
    field: &str,
    v: Option<&serde_json::Value>,
    n_terms: usize,
) -> Result<Vec<f64>, String> {
    let arr = v
        .and_then(|x| x.as_array())
        .ok_or_else(|| format!("{path}: missing {field}"))?;
    if arr.len() != N_PHASES {
        return Err(format!(
            "{path}: {field} length {} (want {N_PHASES})",
            arr.len()
        ));
    }
    let mut out = Vec::with_capacity(N_PHASES * n_terms);
    for (p, row) in arr.iter().enumerate() {
        let r = row
            .as_array()
            .ok_or_else(|| format!("{path}: {field}.{p} must be array"))?;
        if r.len() != n_terms {
            return Err(format!(
                "{path}: {field}.{p} length {} (want {n_terms})",
                r.len()
            ));
        }
        for (i, x) in r.iter().enumerate() {
            let w = x
                .as_f64()
                .ok_or_else(|| format!("{path}: {field}.{p}.{i} must be number"))?;
            out.push(w);
        }
    }
    Ok(out)
}

fn parse_deck(
    path: &str,
    fp: &str,
    entry: &serde_json::Value,
    n_terms: usize,
) -> Result<EndptsDeck, String> {
    let name = entry
        .get("name")
        .and_then(|v| v.as_str())
        .ok_or_else(|| format!("{path}: decks.{fp}.name missing"))?
        .to_string();
    let points = parse_phase_matrix(
        path,
        &format!("decks.{fp}.points"),
        entry.get("points"),
        n_terms,
    )?;
    let against = match entry.get("against") {
        None | Some(serde_json::Value::Null) => None,
        Some(v) => Some(parse_phase_matrix(
            path,
            &format!("decks.{fp}.against"),
            Some(v),
            n_terms,
        )?),
    };
    Ok(EndptsDeck {
        name,
        points,
        against,
    })
}

fn parse_cards(path: &str, v: &serde_json::Value) -> Result<CardWeights, String> {
    let obj = v
        .as_object()
        .ok_or_else(|| format!("{path}: cards must be object"))?;
    Ok(CardWeights {
        hand: parse_card_map(path, "cards.hand", obj.get("hand"))?,
        own: parse_card_map(path, "cards.own", obj.get("own"))?,
        opp: parse_card_map(path, "cards.opp", obj.get("opp"))?,
    })
}

fn parse_card_map(
    path: &str,
    field: &str,
    v: Option<&serde_json::Value>,
) -> Result<Vec<(CardId, [f64; N_PHASES])>, String> {
    let Some(v) = v else {
        return Ok(Vec::new());
    };
    if v.is_null() {
        return Ok(Vec::new());
    }
    let obj = v
        .as_object()
        .ok_or_else(|| format!("{path}: {field} must be object"))?;
    let mut out = Vec::with_capacity(obj.len());
    for (id_s, row) in obj {
        let id = CardId::parse(id_s).ok_or_else(|| format!("{path}: {field}.{id_s} invalid id"))?;
        let arr = row
            .as_array()
            .ok_or_else(|| format!("{path}: {field}.{id_s} must be array"))?;
        if arr.len() != N_PHASES {
            return Err(format!(
                "{path}: {field}.{id_s} length {} (want {N_PHASES})",
                arr.len()
            ));
        }
        let mut w = [0.0f64; N_PHASES];
        for (i, x) in arr.iter().enumerate() {
            w[i] = x
                .as_f64()
                .ok_or_else(|| format!("{path}: {field}.{id_s}.{i} must be number"))?;
        }
        out.push((id, w));
    }
    out.sort_unstable_by_key(|e| e.0);
    Ok(out)
}

fn parse_mix(path: &str, v: Option<&serde_json::Value>) -> Result<Option<EndptsMix>, String> {
    let Some(v) = v else {
        return Ok(None);
    };
    if v.is_null() {
        return Ok(None);
    }
    let obj = v
        .as_object()
        .ok_or_else(|| format!("{path}: mix must be object"))?;
    let value = parse_mix_weights(path, "mix.value", obj.get("value"))?;
    let static_w = parse_mix_weights(path, "mix.static", obj.get("static"))?;
    let net = match obj.get("net") {
        None | Some(serde_json::Value::Null) => None,
        Some(x) => {
            let name = x
                .as_str()
                .ok_or_else(|| format!("{path}: mix.net must be string"))?;
            if name.is_empty() {
                return Err(format!("{path}: mix.net must not be empty"));
            }
            Some(super::load_value_net_member(name).map_err(|e| format!("{path}: mix.net: {e}"))?)
        }
    };
    let cut = parse_mix_cut(path, obj.get("cut"))?;
    let has_own = match obj.get("own") {
        None | Some(serde_json::Value::Null) => false,
        Some(_) => true,
    };
    let own = parse_mix_own(path, obj.get("own"))?;
    let own_net = match obj.get("own_net") {
        None | Some(serde_json::Value::Null) => None,
        Some(x) => {
            let name = x
                .as_str()
                .ok_or_else(|| format!("{path}: mix.own_net must be string"))?;
            if name.is_empty() {
                return Err(format!("{path}: mix.own_net must not be empty"));
            }
            Some(
                super::load_value_net_member(name)
                    .map_err(|e| format!("{path}: mix.own_net: {e}"))?,
            )
        }
    };
    if own_net.is_some() && !has_own {
        return Err(format!("{path}: mix.own_net without mix.own"));
    }
    if own.iter().any(|&x| x != 0.0) && own_net.is_none() {
        return Err(format!(
            "{path}: mix.own is non-zero but mix.own_net is missing"
        ));
    }
    Ok(Some(EndptsMix {
        value,
        static_w,
        cut,
        net,
        own,
        own_net,
    }))
}

/// Mix a searched value with static `s`, bot-side `u`, and `delta = points − base`.
pub fn mix_combine(
    (vw, sw): (f64, f64),
    cut: Option<f64>,
    v: f64,
    s: f64,
    delta: f64,
    own: f64,
    u: f64,
) -> f64 {
    let extra = match cut {
        Some(c) => (1.0 - vw) * (v - s + c).min(0.0),
        None => 0.0,
    };
    vw * v + sw * s + own * u + extra + delta
}

fn parse_mix_own(path: &str, v: Option<&serde_json::Value>) -> Result<[f64; N_PHASES], String> {
    let Some(v) = v else {
        return Ok([0.0; N_PHASES]);
    };
    if v.is_null() {
        return Ok([0.0; N_PHASES]);
    }
    let arr = v
        .as_array()
        .ok_or_else(|| format!("{path}: mix.own must be array"))?;
    if arr.len() != N_PHASES {
        return Err(format!(
            "{path}: mix.own length {} (want {N_PHASES})",
            arr.len()
        ));
    }
    let mut out = [0.0f64; N_PHASES];
    for (i, x) in arr.iter().enumerate() {
        let n = x
            .as_f64()
            .ok_or_else(|| format!("{path}: mix.own.{i} must be number"))?;
        if !n.is_finite() {
            return Err(format!("{path}: mix.own.{i} must be finite"));
        }
        out[i] = n;
    }
    Ok(out)
}

fn parse_mix_cut(
    path: &str,
    v: Option<&serde_json::Value>,
) -> Result<[Option<f64>; N_PHASES], String> {
    let Some(v) = v else {
        return Ok([None; N_PHASES]);
    };
    if v.is_null() {
        return Ok([None; N_PHASES]);
    }
    let arr = v
        .as_array()
        .ok_or_else(|| format!("{path}: mix.cut must be array"))?;
    if arr.len() != N_PHASES {
        return Err(format!(
            "{path}: mix.cut length {} (want {N_PHASES})",
            arr.len()
        ));
    }
    let mut out = [None; N_PHASES];
    for (i, x) in arr.iter().enumerate() {
        if x.is_null() {
            continue;
        }
        let n = x
            .as_f64()
            .ok_or_else(|| format!("{path}: mix.cut.{i} must be number or null"))?;
        if n < 0.0 {
            return Err(format!("{path}: mix.cut.{i} must be >= 0"));
        }
        out[i] = Some(n);
    }
    Ok(out)
}

fn parse_mix_weights(
    path: &str,
    field: &str,
    v: Option<&serde_json::Value>,
) -> Result<[f64; N_PHASES], String> {
    let arr = v
        .and_then(|x| x.as_array())
        .ok_or_else(|| format!("{path}: missing {field}"))?;
    if arr.len() != N_PHASES {
        return Err(format!(
            "{path}: {field} length {} (want {N_PHASES})",
            arr.len()
        ));
    }
    let mut out = [0.0f64; N_PHASES];
    for (i, x) in arr.iter().enumerate() {
        out[i] = x
            .as_f64()
            .ok_or_else(|| format!("{path}: {field}.{i} must be number"))?;
    }
    Ok(out)
}

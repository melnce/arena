//! Per-decision explain record for [`H0::choose`]. When no sink is attached
//! (`explain` is `None`), recording is a no-op and search is unchanged.

use serde::{Deserialize, Serialize};

use crate::action::Action;
use crate::apply::apply;
use crate::db::CardDb;
use crate::ids::PlayerId;
use crate::state::{Phase, State};
use crate::trace::{player_str, NeutralAction};

/// Which branch of [`H0::choose`] decided.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ChoosePath {
    SingleLegal,
    Mulligan,
    OnePly,
    ConsensusLethal,
    /// Root deterministic kill from [`forced_lethal_det`] (`tkill>0`).
    TakeKill,
    /// Root roll-confirmed kill from [`forced_lethal`] (`tkill>0`, `tkroll>0`).
    TakeKillRoll,
    /// Kill attack played after the held-back check overrode `EndTurn`
    /// (`hbcheck>0`).
    HoldbackTrade,
    /// Kill attack played after the holdback resample check overrode `EndTurn`
    /// (`hbk>0`).
    HoldbackResample,
    Search,
    /// Search entered but no `(root, candidate)` pair scored (e.g. the
    /// consensus-lethal check spent the entire node cap).
    Unscored,
}

impl ChoosePath {
    /// Stable code for replay archives: declaration order `0` … `9`.
    pub fn code(self) -> u8 {
        match self {
            Self::SingleLegal => 0,
            Self::Mulligan => 1,
            Self::OnePly => 2,
            Self::ConsensusLethal => 3,
            Self::TakeKill => 4,
            Self::TakeKillRoll => 5,
            Self::HoldbackTrade => 6,
            Self::HoldbackResample => 7,
            Self::Search => 8,
            Self::Unscored => 9,
        }
    }
}

/// [`ChoosePath::code`] for [`Policy::last_path`] when it returns `None`.
pub const CHOOSE_PATH_NONE: u8 = 255;

pub fn choose_path_code(path: Option<ChoosePath>) -> u8 {
    path.map(ChoosePath::code).unwrap_or(CHOOSE_PATH_NONE)
}

/// How a principal-variation line ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PvEnd {
    Depth,
    Cap,
    /// Leaf cut at depth 0, then finished through the opponent reply (`horizon≥2`).
    DepthReply,
    /// Leaf cut by the cap or a finished turn at a spent pair budget, then
    /// answered through the opponent reply (`horizon≥1`).
    CapReply,
    Terminal,
    OppReply,
    /// Opponent reply scored through opening search (`oopen>0`, `odepth=0`).
    OppOpen,
    /// Greedy reply leaf capped after bot turn + opponent next-turn lethal (`onext>0`).
    OppNext,
    /// The bot's greedy next turn won (`onextwin` / `onextleaf`, with `onext>0`).
    OwnNext,
    /// Scored after the bot's greedy next turn (`onextleaf`, with `onext>0`).
    NextLeaf,
    OppLethal,
    /// Opponent reply scored through bounded [`forced_lethal`] (`olsolve>0`).
    OppSolver,
    OppSearch,
    Tt,
}

/// Leaf snapshot at the end of a principal-variation line.
#[derive(Debug, Clone, Serialize)]
pub struct PvLeaf {
    pub value: f32,
    pub phase: String,
    pub turn: u32,
    pub active: String,
}

/// Principal variation returned from a search subtree.
#[derive(Debug, Clone)]
pub(crate) struct Line {
    pub actions: Vec<Action>,
    pub len: usize,
    pub end: PvEnd,
    pub value: f32,
    pub phase: String,
    pub turn: u32,
    pub active: String,
    /// Full own-action PV when `PvTracker::record_full` (not used by explain JSON).
    pub own_pv_actions: Option<Vec<Action>>,
}

/// One world determinization's search result for a root candidate.
#[derive(Debug, Clone, Serialize)]
pub struct WorldRecord {
    pub r: u32,
    pub raw: f32,
    pub clamped: f32,
    pub node_cap: u32,
    pub nodes: u32,
    /// Reserve nodes spent finishing the turn and reply (`horizon≥1`).
    pub horizon_nodes: u32,
    pub hit_cap: bool,
    pub skipped: bool,
    pub pv: Vec<NeutralAction>,
    pub pv_len: u32,
    pub end: Option<PvEnd>,
    pub leaf: Option<PvLeaf>,
}

/// One world's symmetric held-back branch (`plain`, `removal`, `v = min`).
#[derive(Debug, Clone, Serialize)]
pub struct HoldbackBranchWorldRecord {
    pub r: u32,
    pub plain: f32,
    pub removal: f32,
    pub value: f32,
    pub removable: bool,
    pub line_len: u32,
}

/// One kill attack's re-scored aggregate and per-world branches.
#[derive(Debug, Clone, Serialize)]
pub struct HoldbackAttackRecord {
    pub legal_index: usize,
    pub aggregate: f32,
    pub worlds: Vec<HoldbackBranchWorldRecord>,
}

/// Held-back check summary when `hbcheck>0` ran on an `EndTurn` choice.
#[derive(Debug, Clone, Serialize)]
pub struct HoldbackRecord {
    pub end_prime: f32,
    pub end_worlds: Vec<HoldbackBranchWorldRecord>,
    pub attacks: Vec<HoldbackAttackRecord>,
}

/// One candidate's root-only and combined aggregates from `hbk>0`.
#[derive(Debug, Clone, Serialize)]
pub struct HoldbackResampleCandidate {
    pub legal_index: usize,
    pub root_only: f32,
    pub combined: f32,
}

/// Holdback resample summary when `hbk>0` ran on an `EndTurn` choice.
#[derive(Debug, Clone, Serialize)]
pub struct HoldbackResampleRecord {
    pub fresh_k: u32,
    pub candidates: Vec<HoldbackResampleCandidate>,
    pub flipped: bool,
}

/// One root candidate's aggregated scores.
#[derive(Debug, Clone, Serialize)]
pub struct CandidateRecord {
    pub legal_index: usize,
    pub action: NeutralAction,
    pub worlds: Vec<WorldRecord>,
    pub root_agg: f32,
    pub worst: f32,
    pub n: u32,
}

/// Lost-turn re-rank summary when `lostrank>0` fired.
#[derive(Debug, Clone, Serialize)]
pub struct LostRerankRecord {
    /// Re-scored aggregate per root candidate (subset order).
    pub aggregates: Vec<f32>,
    pub nodes: u32,
    pub chosen_index: usize,
}

/// Mulligan explain fields when `mull=leaf` (`mull` spec key).
#[derive(Debug, Clone, Serialize)]
pub struct MullExplainRecord {
    pub mode: String,
    pub samples: u32,
    pub kept: u32,
    pub margin: f32,
    pub values: Vec<f32>,
    pub table_index: usize,
}

/// Full explain record for one `choose` call.
#[derive(Debug, Clone, Serialize)]
pub struct ExplainRecord {
    pub path: ChoosePath,
    pub k: u32,
    pub node_cap: u32,
    pub alloc: String,
    pub nodes: u32,
    pub nodes_lethal: u32,
    /// Reserve nodes not charged to the pair budget (`horizon≥1`).
    pub horizon_nodes: u32,
    pub candidates: Vec<CandidateRecord>,
    pub chosen_index: usize,
    pub tie_set: Vec<usize>,
    pub holdback: Option<HoldbackRecord>,
    pub holdback_resample: Option<HoldbackResampleRecord>,
    /// Turn-stable world base when `wseed=turn` or `wbase` is set.
    pub wbase: Option<u64>,
    /// `true` when `wbase` came from the per-turn cache.
    pub wbase_reused: bool,
    /// Present when `lostrank>0` re-ranked a lost turn.
    pub lost_rerank: Option<LostRerankRecord>,
    /// Root fuse candidates dropped when `fuseguard=1` (0 when off).
    pub fuse_dropped: u32,
    /// `indep` or `block` (`deal=` spec key).
    pub deal: String,
    /// Shared shuffle seed when `deal=block`; absent otherwise.
    pub deal_seed: Option<u64>,
    /// Hand-reading deal weights when `hread` is on; absent otherwise.
    pub hread: Option<HreadExplain>,
    /// Leaf mulligan scoring when `mull=leaf`; absent for other modes.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mull: Option<MullExplainRecord>,
    /// Worlds merged into search when fewer than [`ExplainRecord::k`] ran (`kstop>0`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub worlds_scored: Option<u32>,
    /// Post-merge opponent kill verification (`vsolve>0`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub vsolve: Option<VsolveExplain>,
}

/// Explain counters for root `vsolve` verification.
#[derive(Debug, Clone, Serialize)]
pub struct VsolveExplain {
    pub calls: u64,
    pub found: u64,
    pub unknown: u64,
    pub nodes: u64,
    pub leader_switches: u64,
}

/// Hand-reading explain fields (`hread` spec key).
#[derive(Debug, Clone, Serialize)]
pub struct HreadExplain {
    pub eps_fa: f32,
    pub eps_s: f32,
    pub delta: f32,
    pub m: u32,
}

impl ExplainRecord {
    pub(crate) fn new(path: ChoosePath, k: u32, node_cap: u32, alloc: &str) -> Self {
        Self {
            path,
            k,
            node_cap,
            alloc: alloc.to_string(),
            nodes: 0,
            nodes_lethal: 0,
            horizon_nodes: 0,
            candidates: Vec::new(),
            chosen_index: 0,
            tie_set: Vec::new(),
            holdback: None,
            holdback_resample: None,
            wbase: None,
            wbase_reused: false,
            lost_rerank: None,
            fuse_dropped: 0,
            deal: "indep".to_string(),
            deal_seed: None,
            hread: None,
            mull: None,
            worlds_scored: None,
            vsolve: None,
        }
    }
}

fn phase_str(p: &Phase) -> String {
    match p {
        Phase::Mulligan { .. } => "mulligan".into(),
        Phase::Main | Phase::Combat => "main".into(),
        Phase::Choice { .. } => "choice".into(),
        Phase::End => "end".into(),
        Phase::Terminal => "terminal".into(),
    }
}

/// Tracks the principal variation for one `(root, candidate)` pair.
pub(crate) struct PvTracker {
    path: Vec<Action>,
    path_len: usize,
    last: Option<Line>,
    cap: u32,
    hit_cap: bool,
    horizon_nodes: u32,
    /// Record an own-action-only PV for root `vsolve` replay (`explain` still uses `path`).
    record_full: bool,
    pv_me: Option<PlayerId>,
    /// Own-bot actions only (perspective set via [`Self::set_pv_me`]).
    own_path: Vec<Action>,
    /// `own_path.len()` after each `push` (indexed by `path_len - 1`).
    own_prefix_lens: Vec<usize>,
}

impl PvTracker {
    pub(crate) fn new(cap: u32) -> Self {
        Self {
            path: Vec::new(),
            path_len: 0,
            last: None,
            cap,
            hit_cap: false,
            horizon_nodes: 0,
            record_full: false,
            pv_me: None,
            own_path: Vec::new(),
            own_prefix_lens: Vec::new(),
        }
    }

    pub(crate) fn new_with_full_path(cap: u32) -> Self {
        let mut t = Self::new(cap);
        t.record_full = true;
        t
    }

    pub(crate) fn set_pv_me(&mut self, me: PlayerId) {
        if self.record_full {
            self.pv_me = Some(me);
        }
    }

    pub(crate) fn take_own_pv_snapshot(&mut self) -> Option<(Vec<Action>, PvEnd)> {
        let line = self.last.as_ref()?;
        let actions = line
            .own_pv_actions
            .clone()
            .unwrap_or_else(|| line.actions.clone());
        Some((actions, line.end))
    }

    pub(crate) fn add_horizon_nodes(&mut self, n: u32) {
        self.horizon_nodes += n;
    }

    pub(crate) fn push(&mut self, at: &State, a: Action) {
        use crate::action::acting_player;

        self.path_len += 1;
        if self.path.len() < 12 {
            self.path.push(a.clone());
        }
        if self.record_full {
            if self.pv_me == Some(acting_player(at)) {
                self.own_path.push(a);
            }
            self.own_prefix_lens.push(self.own_path.len());
        }
    }

    pub(crate) fn pop_to(&mut self, len: usize) {
        self.path_len = len;
        if self.path.len() > len {
            self.path.truncate(len);
        }
        if self.record_full {
            let own_len = if len == 0 {
                0
            } else {
                *self
                    .own_prefix_lens
                    .get(len - 1)
                    .unwrap_or(&self.own_path.len())
            };
            self.own_path.truncate(own_len);
            self.own_prefix_lens.truncate(len);
        }
    }

    pub(crate) fn path_len(&self) -> usize {
        self.path_len
    }

    pub(crate) fn note_nodes(&mut self, nodes: u32) {
        if nodes >= self.cap {
            self.hit_cap = true;
        }
    }

    pub(crate) fn set_leaf(&mut self, v: f32, end: PvEnd, state: &State) {
        self.last = Some(self.make_line(v, end, state));
    }

    pub(crate) fn set_tt(&mut self, v: f32, state: &State) {
        self.last = Some(self.make_line(v, PvEnd::Tt, state));
    }

    pub(crate) fn take_last(&mut self) -> Option<Line> {
        self.last.take()
    }

    pub(crate) fn restore_last(&mut self, line: Option<Line>) {
        self.last = line;
    }

    fn make_line(&self, v: f32, end: PvEnd, state: &State) -> Line {
        Line {
            actions: self.path.clone(),
            len: self.path_len,
            end,
            value: v,
            phase: phase_str(&state.phase),
            turn: state.turn,
            active: player_str(state.active),
            own_pv_actions: if self.record_full {
                Some(self.own_path.clone())
            } else {
                None
            },
        }
    }

    pub(crate) fn skipped_world(r: u32, cap: u32) -> WorldRecord {
        WorldRecord {
            r,
            raw: 0.0,
            clamped: 0.0,
            node_cap: cap,
            nodes: 0,
            horizon_nodes: 0,
            hit_cap: false,
            skipped: true,
            pv: Vec::new(),
            pv_len: 0,
            end: None,
            leaf: None,
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn into_world(
        self,
        r: u32,
        raw: f32,
        clamped: f32,
        skipped: bool,
        nodes_spent: u32,
        db: &CardDb,
        root: &State,
    ) -> WorldRecord {
        if skipped {
            return Self::skipped_world(r, self.cap);
        }
        let line = self.last;
        let (pv, pv_len, end, leaf) = if let Some(line) = line {
            let pv = actions_to_neutral(db, root, &line.actions);
            let leaf = PvLeaf {
                value: line.value,
                phase: line.phase,
                turn: line.turn,
                active: line.active,
            };
            (pv, line.len as u32, Some(line.end), Some(leaf))
        } else {
            (Vec::new(), 0, None, None)
        };
        WorldRecord {
            r,
            raw,
            clamped,
            node_cap: self.cap,
            nodes: nodes_spent,
            horizon_nodes: self.horizon_nodes,
            hit_cap: self.hit_cap,
            skipped: false,
            pv,
            pv_len,
            end,
            leaf,
        }
    }
}

pub(crate) fn neutralize_actions(
    db: &CardDb,
    root: &State,
    actions: &[Action],
) -> Vec<NeutralAction> {
    actions_to_neutral(db, root, actions)
}

fn actions_to_neutral(db: &CardDb, root: &State, actions: &[Action]) -> Vec<NeutralAction> {
    let mut s = root.clone();
    let mut out = Vec::with_capacity(actions.len());
    for a in actions {
        out.push(crate::action::to_neutral(&s, a));
        if apply(db, &mut s, a.clone()).is_err() {
            break;
        }
    }
    out
}

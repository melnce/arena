//! Named expert root-action filters (`xrules=`).
//!
//! The spec value is a `+`-separated list of rule names. Default empty (off).
//! Unknown names are a parse error. Further owner rules add a name here.
//!
//! Canonical order: `thestae1+pp4+keep1+combo3+cevo+shymmevo+corder+depths+depthsgo+calge1+corder2+shymmsuper`.

use crate::action::Action;
use crate::card::{CardId, CardKind};
use crate::ids::{AttackTarget, PlayerId};
use crate::state::{Phase, State, FIELD_SIZE};

/// Thestae, Anathema of Distortion. Printed cost 4 (`cards/10007/10714110.json`).
pub const THESTAE: CardId = CardId(10_714_110);

/// Crest granted on Thestae's evolve: `crest:10714110`, Countdown (3).
pub const THESTAE_CREST: &str = "crest:10714110";

/// Calge-Danthla, Eld Crystals. Printed cost 10 (`cards/10006/10634120.json`).
pub const CALGE: CardId = CardId(10_634_120);

/// Shymm, Love Bewitched. Printed cost 3 (`cards/10006/10634110.json`).
pub const SHYMM: CardId = CardId(10_634_110);

/// Depths of the Eld Crystals. Token cost 6 (`cards/tokens/90034330.json`).
pub const DEPTHS: CardId = CardId(90_034_330);

/// Advent of the Eld Crystals (`cards/10006/10631310.json`).
pub const ADVENT: CardId = CardId(10_631_310);

/// Bewitching Eld Crystals (`cards/10006/10633310.json`).
pub const BEWITCHING: CardId = CardId(10_633_310);

/// Crystalspawn (`cards/10006/10631110.json`).
pub const CRYSTALSPAWN: CardId = CardId(10_631_110);

/// Crest granted on Shymm's super-evolve: `crest:10634110`.
pub const SHYMM_CREST: &str = "crest:10634110";

/// C1: these values hold 26 of 413 recorded Depths plays.
const DEPTHS_FAITH: i32 = 16;
const DEPTHS_TURNS: u32 = 10;
const DEPTHS_DECK: usize = 8;

/// Calge fanfare summons this many Storm Crystalspawns (extras are lost).
const CALGE_TOKENS: usize = 2;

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
    /// Keep evolve points for Calge (EP) and Shymm (SEP).
    pub cevo: bool,
    /// Super-evolve Shymm; do not normal-evolve him.
    pub shymmevo: bool,
    /// Play makers before Calge while his cost is still above 0.
    pub corder: bool,
    /// Hold a lone Depths for value.
    pub depths: bool,
    /// Do not End Turn in danger while Depths is legal.
    pub depthsgo: bool,
    /// Hold the last evolve point for a Calge in reach, if affordable.
    pub calge1: bool,
    /// Play a PP-free Crystalspawn/Advent maker before Calge in the same turn.
    pub corder2: bool,
    /// Super-evolve Shymm when that Super-Evolve is legal; do not normal-evolve him.
    pub shymmsuper: bool,
}

/// How many root candidates each named rule dropped at one `filter_cand_xrules` call.
/// Zero when the filter fell back to the original list.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct XRulesDrops {
    pub thestae1: u64,
    pub pp4: u64,
    pub keep1: u64,
    pub combo3: u64,
    pub cevo: u64,
    pub shymmevo: u64,
    pub corder: u64,
    pub depths: u64,
    pub depthsgo: u64,
    pub calge1: u64,
    pub corder2: u64,
    pub shymmsuper: u64,
}

impl XRulesDrops {
    pub fn is_zero(self) -> bool {
        self.thestae1 == 0
            && self.pp4 == 0
            && self.keep1 == 0
            && self.combo3 == 0
            && self.cevo == 0
            && self.shymmevo == 0
            && self.corder == 0
            && self.depths == 0
            && self.depthsgo == 0
            && self.calge1 == 0
            && self.corder2 == 0
            && self.shymmsuper == 0
    }
}

impl XRules {
    pub fn is_empty(self) -> bool {
        !self.thestae1
            && !self.pp4
            && !self.keep1
            && !self.combo3
            && !self.cevo
            && !self.shymmevo
            && !self.corder
            && !self.depths
            && !self.depthsgo
            && !self.calge1
            && !self.corder2
            && !self.shymmsuper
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
                "cevo" => out.cevo = true,
                "shymmevo" => out.shymmevo = true,
                "corder" => out.corder = true,
                "depths" => out.depths = true,
                "depthsgo" => out.depthsgo = true,
                "calge1" => out.calge1 = true,
                "corder2" => out.corder2 = true,
                "shymmsuper" => out.shymmsuper = true,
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
        if self.cevo {
            names.push("cevo");
        }
        if self.shymmevo {
            names.push("shymmevo");
        }
        if self.corder {
            names.push("corder");
        }
        if self.depths {
            names.push("depths");
        }
        if self.depthsgo {
            names.push("depthsgo");
        }
        if self.calge1 {
            names.push("calge1");
        }
        if self.corder2 {
            names.push("corder2");
        }
        if self.shymmsuper {
            names.push("shymmsuper");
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

fn skip_phase(state: &State) -> bool {
    matches!(state.phase, Phase::Mulligan { .. } | Phase::Terminal)
}

/// Sum of attack of the opponent's followers on the field.
pub fn opp_board_attack(state: &State, me: PlayerId) -> i32 {
    state
        .player(me.opponent())
        .field
        .iter()
        .flatten()
        .filter(|c| c.kind == CardKind::Follower)
        .map(|c| c.attack)
        .sum()
}

/// `opp_board_attack + 3 >=` our leader's defense.
pub fn danger(state: &State, me: PlayerId) -> bool {
    opp_board_attack(state, me) + 3 >= state.player(me).leader_defense
}

/// `opp_board_attack >=` our leader's defense.
pub fn board_kills(state: &State, me: PlayerId) -> bool {
    opp_board_attack(state, me) >= state.player(me).leader_defense
}

/// Sum of attack of our followers that have a legal attack on the enemy leader.
pub fn own_face_attack(state: &State, me: PlayerId, legal: &[Action]) -> i32 {
    let p = state.player(me);
    let mut seen = [false; FIELD_SIZE];
    let mut sum = 0i32;
    for a in legal {
        if let Action::Attack {
            attacker,
            target: AttackTarget::Leader,
        } = a
        {
            let i = attacker.0 as usize;
            if i < FIELD_SIZE && !seen[i] {
                if let Some(c) = &p.field[i] {
                    seen[i] = true;
                    sum += c.attack;
                }
            }
        }
    }
    sum
}

/// Our faith value, or 0 when we have none.
pub fn faith(state: &State, me: PlayerId) -> i32 {
    state.player(me).faith
}

fn has_shymm_crest(state: &State, me: PlayerId) -> bool {
    state.player(me).crests.iter().any(|c| c.id == SHYMM_CREST)
}

fn shymm_crest_flag(state: &State, me: PlayerId) -> i32 {
    i32::from(has_shymm_crest(state, me))
}

fn is_maker(id: CardId) -> bool {
    id == ADVENT || id == BEWITCHING || id == SHYMM || id == CRYSTALSPAWN
}

fn hand_count(state: &State, me: PlayerId, card: CardId) -> usize {
    state
        .player(me)
        .hand
        .iter()
        .filter(|c| c.card == card)
        .count()
}

fn unevolved_field_count(state: &State, me: PlayerId, card: CardId) -> usize {
    state
        .player(me)
        .field
        .iter()
        .flatten()
        .filter(|c| c.card == card && !c.evolved)
        .count()
}

fn calge_reserve(state: &State, me: PlayerId) -> i32 {
    (hand_count(state, me, CALGE) + unevolved_field_count(state, me, CALGE)) as i32
}

fn shymm_reserve(state: &State, me: PlayerId) -> i32 {
    (hand_count(state, me, SHYMM) + unevolved_field_count(state, me, SHYMM)) as i32
}

fn field_card(state: &State, me: PlayerId, slot: u8) -> Option<CardId> {
    state
        .player(me)
        .field
        .get(slot as usize)
        .and_then(|s| s.as_ref())
        .map(|c| c.card)
}

fn enemy_has_ward(state: &State, me: PlayerId) -> bool {
    state
        .player(me.opponent())
        .field
        .iter()
        .flatten()
        .any(|c| c.kind == CardKind::Follower && c.defense > 0 && c.is_ward())
}

fn calge_tokens_fit(state: &State, me: PlayerId) -> usize {
    let free = state.player(me).field_free();
    CALGE_TOKENS.min(free.saturating_sub(1))
}

fn calge_storm_lethal(state: &State, me: PlayerId, legal: &[Action]) -> bool {
    if enemy_has_ward(state, me) {
        return false;
    }
    let tokens = calge_tokens_fit(state, me) as i32;
    let dmg = own_face_attack(state, me, legal) + tokens * (1 + shymm_crest_flag(state, me));
    dmg >= state.player(me.opponent()).leader_defense
}

fn depths_spare(state: &State, me: PlayerId) -> bool {
    if hand_count(state, me, DEPTHS) >= 2 {
        return true;
    }
    let p = state.player(me);
    let can_make = calge_reserve(state, me) > 0;
    can_make && p.ep + p.sep > 0
}

fn depths_value_ready(state: &State, me: PlayerId) -> bool {
    let p = state.player(me);
    faith(state, me) >= DEPTHS_FAITH || p.turns_taken >= DEPTHS_TURNS || p.deck.len() <= DEPTHS_DECK
}

fn depths_win_now(state: &State, me: PlayerId, legal: &[Action]) -> bool {
    let face = own_face_attack(state, me, legal);
    let opp = state.player(me.opponent()).leader_defense;
    face < opp && opp <= faith(state, me) + face
}

fn depths_last_chance(state: &State, me: PlayerId) -> bool {
    state.player(me).deck.is_empty() || board_kills(state, me)
}

fn depths_exception(state: &State, me: PlayerId, legal: &[Action]) -> bool {
    danger(state, me)
        || depths_spare(state, me)
        || depths_value_ready(state, me)
        || depths_last_chance(state, me)
        || depths_win_now(state, me, legal)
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

/// True when `action` is a play of [`CALGE`] from `me`'s hand.
pub fn action_plays_calge(state: &State, me: PlayerId, action: &Action) -> bool {
    match action {
        Action::Play { hand } => state
            .player(me)
            .hand
            .get(*hand as usize)
            .is_some_and(|c| c.card == CALGE),
        _ => false,
    }
}

fn action_plays_calge_cost_pos(state: &State, me: PlayerId, action: &Action) -> bool {
    match action {
        Action::Play { hand } => state
            .player(me)
            .hand
            .get(*hand as usize)
            .is_some_and(|c| c.card == CALGE && c.cost > 0),
        _ => false,
    }
}

/// True when `action` is a play of [`DEPTHS`] from `me`'s hand.
pub fn action_plays_depths(state: &State, me: PlayerId, action: &Action) -> bool {
    match action {
        Action::Play { hand } => state
            .player(me)
            .hand
            .get(*hand as usize)
            .is_some_and(|c| c.card == DEPTHS),
        _ => false,
    }
}

/// True when `action` is a play of a Crystal maker (Advent, Bewitching, Shymm, Crystalspawn).
pub fn action_plays_maker(state: &State, me: PlayerId, action: &Action) -> bool {
    match action {
        Action::Play { hand } => state
            .player(me)
            .hand
            .get(*hand as usize)
            .is_some_and(|c| is_maker(c.card)),
        _ => false,
    }
}

fn action_evolves(
    state: &State,
    me: PlayerId,
    action: &Action,
    super_evolve: bool,
) -> Option<CardId> {
    match action {
        Action::Evolve {
            slot,
            super_evolve: se,
        } if *se == super_evolve => field_card(state, me, slot.0),
        _ => None,
    }
}

/// Probe `_hold_thestae_applies` evolve conditions, plus exactly one Thestae in hand.
///
/// Matches `player_evolve` / `evolve_legal_now` in the Forest Combo probe:
/// evolve is locked this turn (`!unlocked` and no evolve action legal), and
/// unlocks next turn (`turns_taken + 1 >= evolve_at` with `ep > 0`).
pub fn thestae1_applies(state: &State, me: PlayerId, legal: &[Action]) -> bool {
    if skip_phase(state) {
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
    if skip_phase(state) {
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
    if skip_phase(state) {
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
    if skip_phase(state) {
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

/// Keep EP for Calge and SEP for Shymm, except in `danger`.
pub fn cevo_applies(state: &State, me: PlayerId) -> bool {
    if skip_phase(state) {
        return false;
    }
    if danger(state, me) {
        return false;
    }
    let p = state.player(me);
    let c = calge_reserve(state, me);
    let s = shymm_reserve(state, me);
    (c > 0 && p.ep <= c) || (s > 0 && p.sep <= s)
}

fn cevo_drops_action(state: &State, me: PlayerId, action: &Action) -> bool {
    let p = state.player(me);
    let c = calge_reserve(state, me);
    let s = shymm_reserve(state, me);
    if c > 0 && p.ep <= c {
        if let Some(card) = action_evolves(state, me, action, false) {
            if card != CALGE {
                return true;
            }
        }
    }
    if s > 0 && p.sep <= s {
        if let Some(card) = action_evolves(state, me, action, true) {
            if card != SHYMM && card != CALGE {
                return true;
            }
        }
    }
    false
}

/// Drop a normal evolve of Shymm unless `danger` or `sep == 0`.
pub fn shymmevo_applies(state: &State, me: PlayerId) -> bool {
    if skip_phase(state) {
        return false;
    }
    if danger(state, me) {
        return false;
    }
    state.player(me).sep > 0
}

fn shymmevo_drops_action(state: &State, me: PlayerId, action: &Action) -> bool {
    action_evolves(state, me, action, false) == Some(SHYMM)
}

/// Crystalspawns that enter when this card is played, if that count is a
/// single known number (no Choose / Enhance).
///
/// Crystalspawn (`10631110`) is itself one spawn (`cards/10006/10631110.json`).
/// Advent (`10631310`) fanfare is `"op": "summon", "card": {"named": "10631110"},
/// "count": 2` (`cards/10006/10631310.json`). Shymm fanfare also summons 2 but
/// costs 3; Bewitching is a Choose (1 or 2) / Enhance (6). The engine's
/// `filter_cand_xrules` has no `CardDb`, so these two are listed here rather
/// than walked from abilities.
fn free_maker_spawns(id: CardId) -> Option<usize> {
    match id {
        CRYSTALSPAWN => Some(1),
        ADVENT => Some(2),
        _ => None,
    }
}

/// Calge stays affordable this turn: maker current cost ≤ spawn count, and
/// the field still has room for those spawns plus Calge plus his two tokens
/// (`FIELD_SIZE` 5; extras do not enter and do not discount Calge).
fn action_plays_free_maker(state: &State, me: PlayerId, action: &Action, free: usize) -> bool {
    match action {
        Action::Play { hand } => state.player(me).hand.get(*hand as usize).is_some_and(|c| {
            let Some(spawns) = free_maker_spawns(c.card) else {
                return false;
            };
            c.cost <= spawns as i32 && free >= spawns + 1 + CALGE_TOKENS
        }),
        _ => false,
    }
}

fn action_evolves_slot(action: &Action, super_evolve: bool) -> Option<u8> {
    match action {
        Action::Evolve {
            slot,
            super_evolve: se,
        } if *se == super_evolve => Some(slot.0),
        _ => None,
    }
}

/// Hold one evolve for Calge only if a Calge is in reach and we can afford it.
/// Saves exactly one point (`ep + sep == 1`) no matter how many Calges.
pub fn calge1_applies(state: &State, me: PlayerId) -> bool {
    if skip_phase(state) {
        return false;
    }
    if !calge1_affordable(state, me) {
        return false;
    }
    let p = state.player(me);
    p.ep + p.sep == 1 && calge_in_reach(state, me)
}

/// Unevolved Calge on my field, or a hand Calge playable by next turn
/// (`current cost <= min(10, pp_max + 1)`). A far-too-expensive Calge does
/// not count.
fn calge_in_reach(state: &State, me: PlayerId) -> bool {
    if unevolved_field_count(state, me, CALGE) > 0 {
        return true;
    }
    let p = state.player(me);
    let cap = 10.min(p.pp_max + 1);
    p.hand.iter().any(|c| c.card == CALGE && c.cost <= cap)
}

/// Not `danger`, and the opponent's board is not pressing
/// (`2 * opp_board_attack >= my leader's defense`).
/// "IF you can AFFORD it".
pub fn calge1_affordable(state: &State, me: PlayerId) -> bool {
    if danger(state, me) {
        return false;
    }
    2 * opp_board_attack(state, me) < state.player(me).leader_defense
}

fn calge1_drops_action(state: &State, me: PlayerId, action: &Action) -> bool {
    match action {
        Action::Evolve { slot, .. } => field_card(state, me, slot.0) != Some(CALGE),
        _ => false,
    }
}

/// PP-free makers (Crystalspawn card / Advent) before Calge while his current
/// cost is still above 0, unless storm lethal. Same-turn order only: after the
/// maker, Calge's cost drops by the spawn count so he stays affordable.
pub fn corder2_applies(state: &State, me: PlayerId, legal: &[Action]) -> bool {
    if skip_phase(state) {
        return false;
    }
    if !legal
        .iter()
        .any(|a| action_plays_calge_cost_pos(state, me, a))
    {
        return false;
    }
    let free = state.player(me).field_free();
    if !legal
        .iter()
        .any(|a| action_plays_free_maker(state, me, a, free))
    {
        return false;
    }
    !calge_storm_lethal(state, me, legal)
}

/// Drop a normal evolve of Shymm when a super-evolve of the same Shymm is
/// legal right now. Off in `danger`.
pub fn shymmsuper_applies(state: &State, me: PlayerId, legal: &[Action]) -> bool {
    if skip_phase(state) {
        return false;
    }
    if danger(state, me) {
        return false;
    }
    legal
        .iter()
        .any(|a| shymmsuper_drops_action(state, me, a, legal))
}

fn shymmsuper_drops_action(state: &State, me: PlayerId, action: &Action, legal: &[Action]) -> bool {
    let Some(slot) = action_evolves_slot(action, false) else {
        return false;
    };
    if field_card(state, me, slot) != Some(SHYMM) {
        return false;
    }
    legal
        .iter()
        .any(|a| action_evolves_slot(a, true) == Some(slot))
}

/// Makers before Calge while his current cost is still above 0, unless storm lethal.
pub fn corder_applies(state: &State, me: PlayerId, legal: &[Action]) -> bool {
    if skip_phase(state) {
        return false;
    }
    if state.player(me).field_free() == 0 {
        return false;
    }
    if !legal
        .iter()
        .any(|a| action_plays_calge_cost_pos(state, me, a))
    {
        return false;
    }
    if !legal.iter().any(|a| action_plays_maker(state, me, a)) {
        return false;
    }
    !calge_storm_lethal(state, me, legal)
}

/// Hold a lone Depths unless an exception (a)–(e) holds.
pub fn depths_applies(state: &State, me: PlayerId, legal: &[Action]) -> bool {
    if skip_phase(state) {
        return false;
    }
    !depths_exception(state, me, legal)
}

/// In `danger`, do not End Turn while a Depths play is legal.
pub fn depthsgo_applies(state: &State, me: PlayerId, legal: &[Action]) -> bool {
    if skip_phase(state) {
        return false;
    }
    if !danger(state, me) {
        return false;
    }
    legal.iter().any(|a| action_plays_depths(state, me, a))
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
    let drop_thestae = xrules.thestae1 && thestae1_applies(state, me, legal);
    let drop_pp = xrules.pp4 && pp4_applies(state, me);
    let drop_keep1 = xrules.keep1 && keep1_applies(state, me);
    let drop_end = xrules.combo3 && combo3_applies(state, me, legal);
    let drop_cevo = xrules.cevo && cevo_applies(state, me);
    let drop_shymm = xrules.shymmevo && shymmevo_applies(state, me);
    let drop_corder = xrules.corder && corder_applies(state, me, legal);
    let drop_depths = xrules.depths && depths_applies(state, me, legal);
    let drop_depthsgo = xrules.depthsgo && depthsgo_applies(state, me, legal);
    let drop_calge1 = xrules.calge1 && calge1_applies(state, me);
    let drop_corder2 = xrules.corder2 && corder2_applies(state, me, legal);
    let drop_shymmsuper = xrules.shymmsuper && shymmsuper_applies(state, me, legal);
    if !drop_thestae
        && !drop_pp
        && !drop_keep1
        && !drop_end
        && !drop_cevo
        && !drop_shymm
        && !drop_corder
        && !drop_depths
        && !drop_depthsgo
        && !drop_calge1
        && !drop_corder2
        && !drop_shymmsuper
    {
        return (cand, XRulesDrops::default());
    }
    let mut drops = XRulesDrops::default();
    let kept: Vec<usize> = cand
        .iter()
        .copied()
        .filter(|&i| {
            let a = &legal[i];
            let mut drop = false;
            if drop_thestae && action_plays_thestae(state, me, a) {
                drops.thestae1 += 1;
                drop = true;
            }
            if drop_pp && matches!(a, Action::BonusPp) {
                drops.pp4 += 1;
                drop = true;
            }
            if drop_keep1 && action_plays_printed_one(state, me, a) {
                drops.keep1 += 1;
                drop = true;
            }
            if drop_end && matches!(a, Action::EndTurn) {
                drops.combo3 += 1;
                drop = true;
            }
            if drop_cevo && cevo_drops_action(state, me, a) {
                drops.cevo += 1;
                drop = true;
            }
            if drop_shymm && shymmevo_drops_action(state, me, a) {
                drops.shymmevo += 1;
                drop = true;
            }
            if drop_corder && action_plays_calge_cost_pos(state, me, a) {
                drops.corder += 1;
                drop = true;
            }
            if drop_depths && action_plays_depths(state, me, a) {
                drops.depths += 1;
                drop = true;
            }
            if drop_depthsgo && matches!(a, Action::EndTurn) {
                drops.depthsgo += 1;
                drop = true;
            }
            if drop_calge1 && calge1_drops_action(state, me, a) {
                drops.calge1 += 1;
                drop = true;
            }
            if drop_corder2 && action_plays_calge_cost_pos(state, me, a) {
                drops.corder2 += 1;
                drop = true;
            }
            if drop_shymmsuper && shymmsuper_drops_action(state, me, a, legal) {
                drops.shymmsuper += 1;
                drop = true;
            }
            !drop
        })
        .collect();
    if kept.is_empty() {
        (cand, XRulesDrops::default())
    } else {
        (kept, drops)
    }
}

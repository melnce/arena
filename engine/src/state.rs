//! Flat cloneable match state — `docs/engine-api.md`.

use std::collections::{BTreeMap, BTreeSet};

use crate::card::{
    Ability, Card, CardId, CardKind, Class, Effect, Traits, Tribe, TriggerTag, VarKey,
};
use crate::ids::{First, PlayerId};
use crate::rng::GameRng;
use crate::shared::{Memo, Shared};

pub const HAND_LIMIT: usize = 9;
/// Evolution points and super-evolution points each player starts with; also the most they can
/// recover to (official glossary EP / SEP: "You start the match with 2 points.").
pub const EVOLUTION_POINTS: i32 = 2;
pub const FIELD_SIZE: usize = 5;
pub const DECK_SIZE: usize = 40;
pub const LEADER_MAX: i32 = 20;
pub const PP_CAP: i32 = 10;
pub const CREST_CAP: usize = 5;
pub const STEP_CEILING: u64 = 10_000;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InstanceFlags {
    pub was_fused: bool,
    /// α remembers β / γ kinds across turns (card ids).
    pub fused_kinds: Vec<CardId>,
    pub ambush_active: bool,
    pub summoning_sick: bool,
    pub attacked_this_turn: bool,
    pub attacks_left: i32,
    pub engaged_this_turn: bool,
    pub fused_this_turn: bool,
    pub eot_attack: i32,
    pub eot_defense: i32,
    pub eot_cost: Option<i32>,
    /// True when this copy was played with an Enhance tier active.
    pub enhanced: bool,
    /// Temporary trait grants: (until, traits, caster).
    pub temp_traits: Vec<(crate::card::Until, Traits, PlayerId)>,
}

impl Default for InstanceFlags {
    fn default() -> Self {
        Self {
            was_fused: false,
            fused_kinds: Vec::new(),
            ambush_active: false,
            summoning_sick: true,
            attacked_this_turn: false,
            attacks_left: 1,
            engaged_this_turn: false,
            fused_this_turn: false,
            eot_attack: 0,
            eot_defense: 0,
            eot_cost: None,
            enhanced: false,
            temp_traits: Vec::new(),
        }
    }
}

#[derive(Debug, Clone)]
pub struct CardInstance {
    pub id: u32,
    pub card: CardId,
    pub cost: i32,
    pub base_cost: i32,
    pub attack: i32,
    pub defense: i32,
    pub max_defense: i32,
    pub evolved: bool,
    pub super_evolved: bool,
    pub traits: Traits,
    pub granted: Vec<Ability>,
    /// Count of `Ability::When` entries in `granted`. Grants are dynamic and
    /// rare; a non-zero count forces the instance into the `when` scan.
    pub granted_whens: u8,
    /// Name, printed trigger tags and tribes: set from the card, rarely changed, shared between copies.
    pub statics: Shared<InstStatic>,
    pub flags: InstanceFlags,
    pub vars: BTreeMap<VarKey, i32>,
    pub skybound: i32,
    pub countdown: Option<i32>,
    pub spellboost_count: i32,
    /// Printed type; Accelerate play rewrites the corpse to Spell.
    pub kind: CardKind,
    pub class: Class,
    pub once_used: Vec<TriggerTag>,
    /// Next `op:sequence` step (wraps after the last). Per-instance; survives
    /// the trigger queue so Omerio / City of Babelon keep their cursor.
    pub sequence_index: u32,
    /// Trait grants with an `until` expiry (Measured Attunement / Shaili / Friendly Blue Ogre).
    pub temp_traits: Vec<TempTraitGrant>,
    /// Option indices already fired by `choose by: randomUnused` (Slaus).
    /// Not replenished; a later resolution with an empty remainder is a no-op.
    pub choose_used: BTreeSet<u8>,
    /// Owner's `turn_ends.len()` when this card entered the hand. Irrelevant
    /// outside the hand. Snapshot-neutral — not in `CanonicalState`, `hash`,
    /// or `search_key`.
    pub hand_since: u32,
    /// Clue count on a Clue-tribe amulet on the field (≥1 while present).
    /// Default 0; omitted from search_key / snapshot while zero.
    pub clue_count: i32,
}

/// The parts of a [`CardInstance`] that come from its card and almost never change.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InstStatic {
    pub name: String,
    /// Printed trigger tags at construction; `granted` snapshot is instance − this.
    pub printed_tags: BTreeSet<String>,
    pub tribes: Vec<Tribe>,
    /// Card prints `Fuse:` — for `filter.hasFuse` (Socialite `11072110`).
    pub has_fuse: bool,
    /// Printed cost / attack / defence from the card db; zone bonuses read these instead of `CardDb::card`.
    pub printed_cost: i32,
    pub printed_attack: i32,
    pub printed_defense: i32,
}

/// A `grantTraits` that expires at a turn boundary.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TempTraitGrant {
    pub traits: Traits,
    pub until: crate::card::Until,
    pub caster: PlayerId,
}

impl CardInstance {
    pub fn from_card(card: &Card, id: u32) -> Self {
        let traits = card.traits().cloned().unwrap_or_default();
        let ambush = traits.ambush == Some(true);
        let attacks = traits.attacks_per_turn.unwrap_or(1);
        let mut vars = BTreeMap::new();
        if let Some(v) = card.vars() {
            vars.insert(VarKey::X, v.x);
        }
        Self {
            id,
            card: card.id(),
            cost: card.cost(),
            base_cost: card.cost(),
            attack: card.attack(),
            defense: card.defense(),
            max_defense: card.defense(),
            evolved: false,
            super_evolved: false,
            traits,
            granted: Vec::new(),
            granted_whens: 0,
            statics: Shared::new(InstStatic {
                name: card.name().to_string(),
                printed_tags: card.printed_trigger_tags(),
                tribes: card.tribes().to_vec(),
                has_fuse: card.fuse().is_some(),
                printed_cost: card.cost(),
                printed_attack: card.attack(),
                printed_defense: card.defense(),
            }),
            flags: InstanceFlags {
                ambush_active: ambush,
                attacks_left: attacks,
                summoning_sick: true,
                ..InstanceFlags::default()
            },
            vars,
            skybound: 0,
            countdown: card.countdown(),
            spellboost_count: 0,
            kind: card.kind(),
            class: card.class(),
            once_used: Vec::new(),
            sequence_index: 0,
            temp_traits: Vec::new(),
            choose_used: BTreeSet::new(),
            hand_since: 0,
            clue_count: 0,
        }
    }

    pub fn has_trait(&self, ward: fn(&Traits) -> Option<bool>) -> bool {
        ward(&self.traits) == Some(true)
    }

    pub fn is_ward(&self) -> bool {
        self.traits.ward == Some(true)
    }
    pub fn is_storm(&self) -> bool {
        self.traits.storm == Some(true)
    }
    pub fn is_rush(&self) -> bool {
        self.traits.rush == Some(true)
    }
    pub fn is_bane(&self) -> bool {
        self.traits.bane == Some(true)
    }
    pub fn is_drain(&self) -> bool {
        self.traits.drain == Some(true)
    }
    pub fn is_barrier(&self) -> bool {
        self.traits.barrier == Some(true)
    }
    pub fn is_aura(&self) -> bool {
        self.traits.aura == Some(true)
    }
    pub fn is_intimidate(&self) -> bool {
        self.traits.intimidate == Some(true)
    }
    pub fn ambush_blocks(&self) -> bool {
        self.flags.ambush_active && self.traits.ambush == Some(true)
    }
    pub fn ignores_ward(&self) -> bool {
        self.traits.ignores_ward == Some(true)
    }
    pub fn cant_be_played(&self) -> bool {
        self.traits.cant_be_played == Some(true)
    }
    pub fn is_only_selectable(&self) -> bool {
        self.traits.only_selectable == Some(true)
    }
    pub fn is_earth_sigil(&self) -> bool {
        self.statics.tribes.contains(&Tribe::EarthSigil)
    }
    pub fn is_clue(&self) -> bool {
        self.statics.tribes.contains(&Tribe::Clue)
    }
    pub fn damaged(&self) -> bool {
        self.defense < self.max_defense
    }

    pub fn grant_ability(&mut self, ability: Ability) {
        if matches!(ability, Ability::When { .. }) {
            self.granted_whens = self.granted_whens.saturating_add(1);
        }
        self.granted.push(ability);
    }

    pub fn remove_granted_abilities(&mut self, on: Option<&[TriggerTag]>, keywords: bool) {
        match on {
            Some(tags) => {
                self.granted.retain(|a| !tags.contains(&a.tag()));
                for t in tags {
                    self.statics.printed_tags.remove(t.snapshot());
                }
            }
            None => {
                // "Remove all abilities" takes the keywords as well (rulebook "Ability
                // buffs/debuffs"): Ward, Bane, Storm, damage caps, "can't be destroyed".
                // Stat changes and the evolved state stay.
                self.granted.clear();
                self.statics.printed_tags.clear();
                if keywords {
                    self.traits = Traits::default();
                    self.temp_traits.clear();
                    self.flags.ambush_active = false;
                    self.flags.attacks_left = self.flags.attacks_left.min(1);
                }
            }
        }
        self.granted_whens = self
            .granted
            .iter()
            .filter(|a| matches!(a, Ability::When { .. }))
            .count() as u8;
    }
}

#[derive(Debug, Clone, Default)]
pub struct CrestInstance {
    pub id: String,
    pub countdown: Option<i32>,
    pub faith: bool,
    pub once_used: Vec<TriggerTag>,
    pub granted_order: u32,
    /// Runtime grants (Sathanid / Yidmetra onto the Faith crest).
    pub granted: Vec<Ability>,
    /// Option indices already fired by `choose by: randomUnused` on this crest.
    pub choose_used: BTreeSet<u8>,
    /// Next `op:sequence` step (Almaelys / Noeinhowell Interrogation crests).
    /// Default 0; omitted from search_key / hash while zero.
    pub sequence_index: u32,
}

#[derive(Debug, Clone)]
pub struct LeaderMod {
    pub max_defense: Option<i32>,
    pub damage_cap: Option<i32>,
    pub damage_taken_bonus: i32,
    pub until: Option<crate::card::Until>,
}

#[derive(Debug, Clone)]
pub struct DestroyedRecord {
    pub card: CardId,
    pub base_cost: i32,
    pub kind: CardKind,
    pub owner: PlayerId,
    pub from_field: bool,
}

#[derive(Debug, Clone, Default)]
pub struct BonusPp {
    pub early_charge: bool,
    pub late_charge: bool,
    /// Extra orb is currently on (usable PP may be max+1).
    pub active: bool,
    /// The bonus orb was spent this turn (regular first, orb last).
    /// Cancel is a no-op; the toggle is not offered again; EOT consumes the
    /// charge only when this is set. Old engine `bonusPp.ts` /
    /// `canToggleSecondPlayerBonusPp`.
    pub locked: bool,
}

/// One completed turn boundary for hand-reading (`hread`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TurnEnd {
    pub unspent: i32,
    pub pp_max: i32,
    pub board_full: bool,
}

#[derive(Debug, Clone)]
pub struct PlayerState {
    pub leader_defense: i32,
    pub leader_max: i32,
    pub pp: i32,
    pub pp_max: i32,
    pub bonus_pp: BonusPp,
    pub ep: i32,
    pub sep: i32,
    pub evolves_used: i32,
    /// Manual EP/SEP evolve this turn locks both kinds until the next turn.
    /// Effect-granted evolves do not set this. Old engine `canEvolve` / `usedThisTurn`.
    pub evolved_this_turn: bool,
    pub shadows: i32,
    pub combo: i32,
    pub earth: i32,
    pub earth_slot: Option<u8>,
    pub faith: i32,
    pub rally: i32,
    pub leader_mods: Memo<Vec<LeaderMod>>,
    pub crests: Memo<Vec<CrestInstance>>,
    pub hand: Memo<Vec<CardInstance>>,
    pub field: Memo<[Option<CardInstance>; FIELD_SIZE]>,
    pub deck: Memo<Vec<CardInstance>>,
    pub cemetery: Memo<Vec<CardInstance>>,
    pub banished: Memo<Vec<CardInstance>>,
    pub destroyed_history: Memo<Vec<DestroyedRecord>>,
    pub played_this_turn: Memo<Vec<CardId>>,
    pub played_base_costs_this_match: Memo<Vec<i32>>,
    pub attacked_leader_this_turn: bool,
    pub attacked_leader_last_turn: bool,
    pub turns_taken: u32,
    pub is_second: bool,
    pub enter_counts: Memo<BTreeMap<CardId, i32>>,
    /// Opening decklist (card ids, with copies). Snapshot-neutral.
    pub starting_deck: Memo<Vec<CardId>>,
    /// Cards currently in a public zone that left the hidden pool.
    /// Snapshot-neutral — not in `CanonicalState`.
    pub public_removals: Memo<Vec<CardId>>,
    /// Instance ids of cards that left hand or deck without the opponent
    /// learning which card it was. Snapshot-neutral — not in
    /// `CanonicalState`, `hash`, or `search_key`.
    pub hidden_removals: Memo<Vec<u32>>,
    /// Card id for each `hidden_removals` entry (parallel vec, same index).
    /// Lets `strict_remaining_pool` add back without looking up cemetery /
    /// banished — required after `Info::Open` determinization moves instances.
    pub hidden_removal_cards: Memo<Vec<CardId>>,
    /// Instance ids restored to cemetery slots during `Info::Open`
    /// determinization. Snapshot-neutral — not in `CanonicalState`, `hash`, or
    /// `search_key`. Cleared on each determinization. Encoding v3 uses this to
    /// exclude non-public opponent cemetery cards in search worlds.
    pub hidden_cemetery_restores: Memo<Vec<u32>>,
    /// Tokens / returned cards currently in hand or deck that are not
    /// accounted for by `starting_deck − public_removals`. Snapshot-neutral.
    pub public_hand_additions: Memo<Vec<CardId>>,
    /// Turn-end snapshots for hand-reading (`hread`). Snapshot-neutral —
    /// not in `CanonicalState`, `hash`, or `search_key`.
    pub turn_ends: Memo<Vec<TurnEnd>>,
    /// True once an allied amulet was Engaged this turn (survives that
    /// amulet leaving). Cleared for **both** players at every turn start.
    /// Enters `search_key` / `CanonicalState` / snapshot JSON only when
    /// [`State::track_engage_history`] is true.
    pub engaged_amulet_this_turn: bool,
    /// True once an allied Clue amulet was Engaged this turn. Same
    /// snapshot / search_key rules as `engaged_amulet_this_turn`.
    pub engaged_clue_amulet_this_turn: bool,
    /// True once this player's leader took damage this turn (including 0).
    /// Enters hash / search_key / snapshot JSON only when
    /// [`State::track_leader_damage_this_turn`] is true.
    pub leader_taken_damage_this_turn: bool,
}

impl PlayerState {
    pub fn new() -> Self {
        Self {
            leader_defense: LEADER_MAX,
            leader_max: LEADER_MAX,
            pp: 0,
            pp_max: 0,
            bonus_pp: BonusPp::default(),
            ep: EVOLUTION_POINTS,
            sep: EVOLUTION_POINTS,
            evolves_used: 0,
            evolved_this_turn: false,
            shadows: 0,
            combo: 0,
            earth: 0,
            earth_slot: None,
            faith: 0,
            rally: 0,
            leader_mods: Memo::default(),
            crests: Memo::default(),
            hand: Memo::default(),
            field: Default::default(),
            deck: Memo::default(),
            cemetery: Memo::default(),
            banished: Memo::default(),
            destroyed_history: Memo::default(),
            played_this_turn: Memo::default(),
            played_base_costs_this_match: Memo::default(),
            attacked_leader_this_turn: false,
            attacked_leader_last_turn: false,
            turns_taken: 0,
            is_second: false,
            enter_counts: Memo::default(),
            starting_deck: Memo::default(),
            public_removals: Memo::default(),
            hidden_removals: Memo::default(),
            hidden_removal_cards: Memo::default(),
            hidden_cemetery_restores: Memo::default(),
            public_hand_additions: Memo::default(),
            turn_ends: Memo::default(),
            engaged_amulet_this_turn: false,
            engaged_clue_amulet_this_turn: false,
            leader_taken_damage_this_turn: false,
        }
    }

    /// Snapshot of the incremental logs (additions then removals).
    pub fn derive_public_knowledge(&self) -> (Vec<CardId>, Vec<CardId>) {
        (
            self.public_removals.to_vec(),
            self.public_hand_additions.to_vec(),
        )
    }

    /// Known remaining pool = decklist + visible hand additions − public removals.
    /// Additions are applied first so a token that is later played nets to zero.
    pub fn known_remaining_pool(&self) -> BTreeMap<CardId, u32> {
        let mut pool: BTreeMap<CardId, u32> = BTreeMap::new();
        for id in &self.starting_deck {
            *pool.entry(*id).or_insert(0) += 1;
        }
        for id in &self.public_hand_additions {
            *pool.entry(*id).or_insert(0) += 1;
        }
        for id in &self.public_removals {
            if let Some(n) = pool.get_mut(id) {
                if *n > 0 {
                    *n -= 1;
                }
            }
        }
        pool.retain(|_, n| *n > 0);
        pool
    }

    /// [`PlayerState::known_remaining_pool`] as a list sorted by card id (the map's order), built without a map.
    pub fn known_remaining_pool_sorted(&self) -> Vec<(CardId, u32)> {
        let mut ids: Vec<CardId> =
            Vec::with_capacity(self.starting_deck.len() + self.public_hand_additions.len());
        ids.extend(self.starting_deck.iter().copied());
        ids.extend(self.public_hand_additions.iter().copied());
        ids.sort_unstable();
        let mut pool: Vec<(CardId, u32)> = Vec::with_capacity(ids.len());
        for id in ids {
            match pool.last_mut() {
                Some((last, n)) if *last == id => *n += 1,
                _ => pool.push((id, 1)),
            }
        }
        for id in self.public_removals.iter() {
            if let Ok(i) = pool.binary_search_by_key(id, |e| e.0) {
                if pool[i].1 > 0 {
                    pool[i].1 -= 1;
                }
            }
        }
        pool.retain(|e| e.1 > 0);
        pool
    }

    /// [`PlayerState::strict_remaining_pool`] as a list sorted by card id (the map's order), built without a map.
    pub fn strict_remaining_pool_sorted(&self) -> Vec<(CardId, u32)> {
        let mut pool = self.known_remaining_pool_sorted();
        let mut seen: Vec<u32> = Vec::with_capacity(self.hidden_removals.len());
        for (idx, &inst_id) in self.hidden_removals.iter().enumerate() {
            if seen.contains(&inst_id) {
                continue;
            }
            seen.push(inst_id);
            if let Some(&card_id) = self.hidden_removal_cards.get(idx) {
                match pool.binary_search_by_key(&card_id, |e| e.0) {
                    Ok(i) => pool[i].1 += 1,
                    Err(i) => pool.insert(i, (card_id, 1)),
                }
            }
        }
        pool.retain(|e| e.1 > 0);
        pool
    }

    /// Open-information pool: hidden removals still count as possibly remaining.
    /// Matches the card multiset [`Info::Open`] resamples from.
    pub fn strict_remaining_pool(&self) -> BTreeMap<CardId, u32> {
        let mut pool = self.known_remaining_pool();
        let mut seen = BTreeSet::new();
        for (idx, &inst_id) in self.hidden_removals.iter().enumerate() {
            if !seen.insert(inst_id) {
                continue;
            }
            if let Some(&card_id) = self.hidden_removal_cards.get(idx) {
                *pool.entry(card_id).or_insert(0) += 1;
            }
        }
        pool.retain(|_, n| *n > 0);
        pool
    }

    pub fn usable_pp(&self) -> i32 {
        self.pp + i32::from(self.bonus_pp.active)
    }

    /// Whether the early Bonus PP charge can still be activated.
    /// `is_own_turn`: during the player's own turn `turns_taken ≤ 5`; otherwise
    /// `≤ 4` (the window closes after their turn 5 ends).
    pub fn can_use_bonus_early(&self, is_own_turn: bool) -> bool {
        if !self.is_second || !self.bonus_pp.early_charge {
            return false;
        }
        if self.bonus_pp.locked && self.turns_taken < 6 {
            return false;
        }
        let limit = if is_own_turn { 5 } else { 4 };
        self.turns_taken <= limit
    }

    /// Whether the late Bonus PP charge can still be activated.
    pub fn can_use_bonus_late(&self) -> bool {
        if !self.is_second || !self.bonus_pp.late_charge {
            return false;
        }
        !(self.bonus_pp.locked && self.turns_taken >= 6)
    }

    /// Count of Bonus PP charges this player can still use.
    pub fn usable_bonus_charges(&self, is_own_turn: bool) -> i32 {
        let mut n = 0;
        if self.can_use_bonus_early(is_own_turn) {
            n += 1;
        }
        if self.can_use_bonus_late() {
            n += 1;
        }
        n
    }

    pub fn field_count(&self) -> usize {
        self.field.iter().filter(|s| s.is_some()).count()
    }

    pub fn field_free(&self) -> usize {
        FIELD_SIZE - self.field_count()
    }

    pub fn compact_field(&mut self) {
        let mut kept: Vec<CardInstance> = self.field.iter_mut().filter_map(|s| s.take()).collect();
        self.field = Default::default();
        for (i, inst) in kept.drain(..).enumerate() {
            if i < FIELD_SIZE {
                self.field[i] = Some(inst);
            }
        }
        self.earth_slot = self.field.iter().enumerate().find_map(|(i, s)| {
            s.as_ref()
                .and_then(|c| c.is_earth_sigil().then_some(i as u8))
        });
    }

    pub fn first_empty_slot(&self) -> Option<u8> {
        self.field.iter().position(|s| s.is_none()).map(|i| i as u8)
    }

    pub fn spend_pp(&mut self, cost: i32) {
        let mut left = cost;
        let from_reg = left.min(self.pp);
        self.pp -= from_reg;
        left -= from_reg;
        // Regular orbs first; the bonus orb is spent last.
        if left > 0 && self.bonus_pp.active {
            self.bonus_pp.active = false;
            self.bonus_pp.locked = true;
        }
    }

    pub fn recover_pp(&mut self, amount: i32) {
        self.pp = (self.pp + amount).min(self.pp_max);
    }

    pub fn damage_cap(&self) -> Option<i32> {
        self.leader_mods.iter().filter_map(|m| m.damage_cap).min()
    }

    pub fn damage_taken_bonus(&self) -> i32 {
        self.leader_mods.iter().map(|m| m.damage_taken_bonus).sum()
    }
}

impl Default for PlayerState {
    fn default() -> Self {
        Self::new()
    }
}

#[derive(Debug, Clone)]
pub enum Phase {
    Mulligan { player: PlayerId },
    Main,
    Combat,
    Choice { player: PlayerId, node: ChoiceNode },
    End,
    Terminal,
}

#[derive(Debug, Clone)]
pub enum ChoiceNode {
    Targets {
        options: Vec<TargetOpt>,
        pending: PendingChoice,
    },
    Modes {
        options: Vec<u8>,
        pending: PendingChoice,
        /// Mode indices already chosen this `choose pick N` (listed-order resolve).
        picked: Vec<u8>,
    },
    Cards {
        options: Vec<CardId>,
        pending: PendingChoice,
    },
    FusePartners {
        host: u8,
        options: Vec<u8>,
        picked: Vec<u8>,
    },
    MultiPick {
        options: Vec<TargetOpt>,
        picked: Vec<u8>,
        pending: PendingChoice,
    },
}

#[derive(Debug, Clone, PartialEq)]
pub enum TargetOpt {
    Slot { player: PlayerId, slot: u8 },
    Leader { player: PlayerId },
    Hand { player: PlayerId, pos: u8 },
    Deck { player: PlayerId, id: u32 },
    Card(CardId),
    Mode(u8),
}

/// What to resume after a `Choose`.
#[derive(Debug, Clone)]
pub struct PendingChoice {
    pub kind: PendingKind,
    /// Remaining sequential `pick: choose` selections including the current one.
    /// Fuse Confirm is unrelated. `1` = single pick (default).
    pub remaining: u8,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PendingKind {
    PlaySelect,
    EffectSelect,
    ModeSelect,
    DiscardSelect,
    EvolveSelect,
}

/// One play-time target or mode choice, resolved before play reactions.
#[derive(Debug, Clone)]
pub enum PlayPickStep {
    Target(Effect),
    Mode(Effect),
}

/// Targets / modes locked in during the play, applied when the body resolves.
#[derive(Debug, Clone)]
pub struct PlayPickState {
    pub captures: Vec<PlayCapture>,
    pub cursor: usize,
    pub partial_targets: Vec<PlayCapturedTarget>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum PlayCapture {
    /// Field / hand target locked by instance id at play time.
    Target(PlayCapturedTarget),
    /// Multiple targets locked during one play-time step (count > 1).
    Targets(Vec<PlayCapturedTarget>),
    Modes(Vec<u8>),
}

#[derive(Debug, Clone, PartialEq)]
pub enum PlayCapturedTarget {
    Field { player: PlayerId, id: u32 },
    Hand { player: PlayerId, id: u32 },
    Leader { player: PlayerId },
    Deck { player: PlayerId, id: u32 },
    Card(CardId),
    Mode(u8),
}

/// Play-time picks still being offered; reactions wait in `deferred_rx`.
#[derive(Debug, Clone)]
pub struct PendingPlayChoices {
    pub deferred_rx: Vec<QueuedTrigger>,
    pub steps: Vec<PlayPickStep>,
    pub step_idx: usize,
    pub controller: PlayerId,
    pub source: SourceRef,
    pub played_id: u32,
    /// `pending_work.len()` before the played card's body was pushed (`apply_play`).
    pub body_insert_idx: usize,
}

#[derive(Debug, Clone)]
pub struct GameConfig {
    pub seed: u64,
    pub deck_a: Vec<CardId>,
    pub deck_b: Vec<CardId>,
    pub first: First,
    /// When set, `new_game` deals these ids from the deck multisets in
    /// draw order and does not roll opening-hand draws (`docs/trace-format.md`).
    pub opening_hands: Option<OpeningHands>,
}

/// Pre-mulligan opening hands in draw order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OpeningHands {
    pub a: Vec<CardId>,
    pub b: Vec<CardId>,
}

/// A bound `as` target, stored by instance id so later `ref`s survive compaction.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BoundRef {
    Field {
        player: PlayerId,
        id: u32,
        card: CardId,
        kind: crate::card::CardKind,
    },
    Leader {
        player: PlayerId,
    },
    Hand {
        player: PlayerId,
        id: u32,
    },
    Deck {
        player: PlayerId,
        id: u32,
    },
    Card(CardId),
}

#[derive(Debug, Clone)]
pub struct State {
    pub players: [PlayerState; 2],
    pub turn: u32,
    pub active: PlayerId,
    pub first: PlayerId,
    pub phase: Phase,
    pub winner: Option<PlayerId>,
    pub rng: GameRng,
    pub step_counter: u64,
    pub next_instance: u32,
    pub crest_order: u32,
    /// Crests lost to Countdown during this turn-start step 2 while their
    /// start-of-turn triggers are still queued. Lookups by `granted_order`
    /// fall back here; emptied once that turn start's queue has resolved.
    /// Empty ⇒ absent from search keys / snapshot / encodings (identity).
    pub crest_step2_lost: Vec<(PlayerId, CrestInstance)>,
    /// Picks recorded while applying the current action.
    pub picks: Vec<crate::trace::Pick>,
    pub pending_work: Vec<WorkFrame>,
    pub queue: Vec<QueuedTrigger>,
    pub suppress_last_words: bool,
    /// Per-resolution `as` / `bound` map. Shared by evolve + superEvolve
    /// of one card when both fire. Cleared at each new resolution.
    pub bindings: BTreeMap<String, Vec<BoundRef>>,
    /// Played follower: Rally increments when the play sequence (Fanfare)
    /// completes, not at entry. Summons increment at entry.
    pub pending_play_rally: Option<PlayerId>,
    /// `whenever you play` reactions deferred until play-time picks finish.
    pub deferred_play_rx: Option<Vec<QueuedTrigger>>,
    /// Targets / modes captured while playing a card, consumed during Fanfare /
    /// spell resolution (instance ids, like `capture_targets`).
    pub play_picks: Option<PlayPickState>,
    /// In-flight play-time pick chain before reactions flush.
    pub pending_play_choices: Option<PendingPlayChoices>,
    /// Subject of the current `When` event (`pick: entering`, etc.).
    pub event_subject: Option<TargetOpt>,
    /// Card ids invoked during the current turn-boundary wave. Only one copy
    /// of each card can be invoked at once (official glossary).
    pub invoked_ids: BTreeSet<CardId>,
    /// Base cost / instance id of the current when-event subject. Set from the
    /// live `CardInstance` so `sameCostGroup` works while the played card is
    /// still between zones (`AllyCardPlayed` fires before enter).
    pub event_base_cost: Option<i32>,
    pub event_inst_id: Option<u32>,
    /// True while an attack targeting a leader is resolving (Lu Woh crest).
    pub attack_target_is_leader: bool,
    /// Next `maybe_bind` appends to an existing name (Beelzebub 2-pick).
    pub bind_append: bool,
    /// Set while `AllyFollowerAttacks` is enqueued: the attack targets a follower.
    pub attacking_follower: bool,
    /// Attack target while Strike / Follower Strike / Clash resolve.
    /// `Condition.attackingFollower` is true when this is a field slot.
    pub combat_opposing: Option<TargetOpt>,
    /// Attacking follower while Strike / Follower Strike / Clash resolve.
    /// `pick: opposing` is the other combatant relative to the trigger source.
    pub combat_attacker: Option<TargetOpt>,
    /// Instance id of the defending follower (None vs a leader). Matched
    /// against the trigger `source` so `pick: opposing` survives `compact_field`.
    pub combat_defender_id: Option<u32>,
    /// Per-game constant: true iff some card in either starting deck (or its
    /// [`support::named_reachable`] closure) reads Engage history. Set in
    /// `new_game`; clones / determinize keep it. Gates whether engage-history
    /// flags enter hash / search_key / snapshot JSON. The closure is complete
    /// because card creation never leaves it (`RandomFrom` draws from the deck;
    /// `Named` / `RandomNamed` ids are in `named_reachable`).
    pub track_engage_history: bool,
    /// Per-game constant: true iff some card in either starting deck (or its
    /// named_reachable closure) reads `leaderTakenDamageThisTurn`. Gates whether
    /// `leader_taken_damage_this_turn` enters hash / search_key / snapshot JSON.
    pub track_leader_damage_this_turn: bool,
}

#[derive(Debug, Clone)]
pub enum WorkFrame {
    Effects {
        controller: PlayerId,
        source: SourceRef,
        effects: crate::card::Effects,
        index: usize,
        subject: Option<TargetOpt>,
        /// Instance id of `subject` when it was a field slot, so `pick: entering`
        /// survives `compact_field` after a mid-resolution banish/destroy.
        subject_id: Option<u32>,
        /// E40: skip this list at `index == 0` if `source` has left its zone.
        e40: bool,
    },
    Aftermath(Aftermath),
}

#[derive(Debug, Clone)]
pub enum Aftermath {
    AfterPlay {
        player: PlayerId,
        form: PlayForm,
        card: CardId,
    },
    AfterCombat {
        attacker_player: PlayerId,
        attacker_id: u32,
        target: crate::ids::AttackTarget,
        defender_id: Option<u32>,
        knockback: bool,
    },
    /// Between the Strike / Clash wave and combat damage: the knockback for a target that wave
    /// destroyed. Always directly above its `AfterCombat` frame.
    AfterStrikes,
    AfterEvolve {
        player: PlayerId,
        slot: u8,
        supered: bool,
        granted: bool,
    },
    DrainQueue,
    RestoreBindings(BTreeMap<String, Vec<BoundRef>>),
    /// After play reactions resolve, Last Words they caused (e.g. World of
    /// Games dying on play) run before the played card's Fanfare / spell body.
    /// Enter reactions stay on the queue (E34).
    FlushPlayLastWords,
    /// E45: play reactions deferred until after the played follower/amulet body.
    /// `items` are hashed via `w.debug` in `search_key` (not part of snapshots).
    ReleasePlayReactions {
        player: PlayerId,
        played_id: u32,
        items: Vec<QueuedTrigger>,
    },
    /// Turn start: the Countdowns of the active player's crests or amulets advance.
    Countdown {
        crests: bool,
    },
    ContinueTurnStart {
        step: u8,
    },
    ContinueTurnEnd {
        step: u8,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlayForm {
    Normal,
    Enhance { paid: i32 },
    Accelerate { paid: i32 },
    Crystallize { paid: i32 },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SourceRef {
    Field {
        player: PlayerId,
        id: u32,
    },
    Hand {
        player: PlayerId,
        id: u32,
    },
    /// Crest keyed by `granted_order` (not board index) so a Countdown
    /// expiry cannot retarget a neighbour. Lookups fall back to
    /// `State.crest_step2_lost` for the rulebook step-2 E40 exception.
    Crest {
        player: PlayerId,
        granted_order: u32,
    },
    Spell {
        player: PlayerId,
        card: CardId,
    },
    Leader {
        player: PlayerId,
    },
}

#[derive(Debug, Clone)]
pub struct QueuedTrigger {
    pub category: u8,
    pub entry: u32,
    pub printed_order: u8,
    pub controller: PlayerId,
    pub source: SourceRef,
    pub tag: TriggerTag,
    pub effects: crate::card::Effects,
    /// Entering/attacking subject captured at enqueue so sequential enters
    /// (Adahime fanfare summons, Macmillan's 3 Zombies) each keep `pick: entering`.
    pub subject: Option<TargetOpt>,
    /// Field instance id for `subject` (slot indexes move on compact).
    pub subject_id: Option<u32>,
}

impl State {
    pub fn player(&self, p: PlayerId) -> &PlayerState {
        &self.players[p.idx()]
    }

    pub fn player_mut(&mut self, p: PlayerId) -> &mut PlayerState {
        &mut self.players[p.idx()]
    }

    pub fn alloc_id(&mut self) -> u32 {
        let id = self.next_instance;
        self.next_instance += 1;
        id
    }

    pub fn find_field(&self, player: PlayerId, id: u32) -> Option<u8> {
        self.player(player)
            .field
            .iter()
            .position(|s| s.as_ref().map(|c| c.id) == Some(id))
            .map(|i| i as u8)
    }

    pub fn field_inst(&self, player: PlayerId, slot: u8) -> Option<&CardInstance> {
        self.player(player).field.get(slot as usize)?.as_ref()
    }

    pub fn field_inst_mut(&mut self, player: PlayerId, slot: u8) -> Option<&mut CardInstance> {
        self.player_mut(player)
            .field
            .get_mut(slot as usize)?
            .as_mut()
    }

    pub fn bump_step(&mut self) -> Result<(), crate::error::Illegal> {
        self.step_counter += 1;
        if self.step_counter > STEP_CEILING {
            Err(crate::error::Illegal::StepCeiling)
        } else {
            Ok(())
        }
    }

    pub fn note_public_removal(&mut self, who: PlayerId, card: crate::card::CardId) {
        self.player_mut(who).public_removals.push(card);
    }

    pub fn note_hidden_removal(&mut self, who: PlayerId, instance_id: u32, card: CardId) {
        let p = self.player_mut(who);
        p.hidden_removals.push(instance_id);
        p.hidden_removal_cards.push(card);
    }

    pub fn note_public_addition(&mut self, who: PlayerId, card: crate::card::CardId) {
        self.player_mut(who).public_hand_additions.push(card);
    }

    /// Replace the live RNG with a fresh xoshiro from `seed`. Canonical
    /// `hash` / `snapshot` are unchanged (RNG is outside that snapshot).
    pub fn reseed(&mut self, seed: u64) {
        self.rng.reseed(seed);
    }
}

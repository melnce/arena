//! Closed event list from `docs/engine-api.md`.

use crate::card::{CardId, TriggerTag};
use crate::ids::{PlayerId, Slot};
use crate::state::{ChoiceNode, PlayForm};
use crate::trace::PickWhat;

#[derive(Debug, Clone)]
pub enum Event {
    Draw {
        player: PlayerId,
        card: CardId,
    },
    /// A card on its way to a hand that is full. It goes to the cemetery instead: drawn (then its `Draw`
    /// comes right before), added or returned. Only that player sees which card it was.
    Burn {
        player: PlayerId,
        card: CardId,
    },
    Mulligan {
        player: PlayerId,
        swapped: Vec<CardId>,
    },
    Play {
        player: PlayerId,
        card: CardId,
        form: PlayForm,
    },
    Summon {
        player: PlayerId,
        card: CardId,
        slot: Slot,
    },
    Enter {
        slot: Slot,
    },
    /// An attack lands now: the combat damage follows. Not raised for an attack that a Strike or a
    /// Clash has ended.
    Combat {
        attacker: Fighter,
        /// `None`: the attack is on the leader.
        defender: Option<Fighter>,
    },
    Damage {
        target: EventTarget,
        amount: i32,
        lethal: bool,
    },
    Restore {
        target: EventTarget,
        amount: i32,
    },
    Destroy {
        slot: Slot,
        card: CardId,
    },
    Banish {
        card: CardId,
        from: ZoneLabel,
    },
    Transform {
        slot: Slot,
        into: CardId,
    },
    Evolve {
        slot: Slot,
        super_evolve: bool,
        granted: bool,
    },
    TriggerFired {
        on: TriggerTag,
    },
    ChoiceOffered {
        player: PlayerId,
        node: ChoiceNode,
    },
    RandomPick {
        what: PickWhat,
    },
    Counter {
        key: String,
        value: i32,
    },
    CrestGain {
        player: PlayerId,
        id: String,
    },
    CrestRemove {
        player: PlayerId,
        id: String,
    },
    /// A crest with a start-of-turn ability reached Countdown 0 during turn-start
    /// step 2 (queued SoT still resolves — rulebook / Slaus). Identity uses this
    /// to mark games whose digests may differ under the crest turn-start fix.
    CrestTurnStartCountdownLost {
        player: PlayerId,
        id: String,
    },
    Fuse {
        host: CardId,
        partners: Vec<CardId>,
    },
    TurnStart {
        player: PlayerId,
        turn: u32,
    },
    TurnEnd {
        player: PlayerId,
    },
    Win {
        player: PlayerId,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EventTarget {
    Leader(PlayerId),
    Slot(PlayerId, Slot),
}

/// A follower with the numbers it fights with: after every "whenever ... attacks", Strike and Clash, before the
/// damage. The positions before and after the attack need not show them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Fighter {
    pub player: PlayerId,
    pub slot: Slot,
    pub attack: i32,
    pub defense: i32,
}

#[derive(Debug, Clone, Copy)]
pub enum ZoneLabel {
    Field,
    Hand,
    Deck,
    Cemetery,
    Crests,
}

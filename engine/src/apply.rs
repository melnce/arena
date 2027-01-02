//! `apply` / `legal_actions` / `new_game`. Every rule cites its source.

use std::cell::RefCell;

use crate::action::{from_neutral, to_neutral, Action};
use crate::card::{
    Ability, AbilityZone, Amount, Card, CardId, CardKind, CardSource, ChooseBy, ChooseOption,
    ChoosePick, Condition, CounterHow, CounterKey, CrestPlayer, DeckPosition, Effect, Effects,
    EpAction, EventName, FieldHasKind, Filter, FilterKind, FuseResult, MaxDefenseChange, Mode,
    NamedCounter, OptionsFrom, OrderBy, PayResource, PoolPick, PoolSelector, PpAction, RefPick,
    ReplicateKey, Selector, SelectorKind, StatWhich, Traits, TriggerTag, TurnOwner, Until, VarKey,
    Whose, Zone,
};
use crate::db::CardDb;
use crate::error::{Illegal, LoadError, Unsupported};
use crate::event::{Event, EventTarget, Fighter, ZoneLabel};
use crate::ids::{AttackTarget, First, PlayerId, Slot};
use crate::rng::{is_ordered_seed, GameRng};
use crate::search_key::same_content;
use crate::side_resolve;
use crate::state::{
    Aftermath, BoundRef, CardInstance, ChoiceNode, CrestInstance, DestroyedRecord, GameConfig,
    InstanceFlags, LeaderMod, PendingChoice, PendingKind, PendingPlayChoices, Phase, PlayCapture,
    PlayCapturedTarget, PlayForm, PlayPickState, PlayPickStep, PlayerState, QueuedTrigger,
    SourceRef, State, TargetOpt, TempTraitGrant, TurnEnd, WorkFrame, CREST_CAP, DECK_SIZE,
    EVOLUTION_POINTS, FIELD_SIZE, HAND_LIMIT, PP_CAP,
};
use crate::support;
use crate::trace::{ChooseOptionJson, NeutralAction, Pick, PickChose, PickWhat};

// Hand overflow: owner-rulings.md — Hand overflow destroys without Last Words — 2026-08-10

/// Owner ruling 2026-11-01: "Whenever you Fuse an amulet" (Socialite 11072110 /
/// Dandy 11073110) — "the effects only trigger once per fuse no matter how many
/// amulets you fuse at once". JA 「自分がアミュレットを【融合】したとき」 has no
/// "for each". `true` = once per Fuse action that includes ≥1 amulet.
/// `false` = once per amulet partner fused in the action (pre-ruling alternate).
pub const FUSE_AMULET_TRIGGERS_ONCE_PER_ACTION: bool = true;

thread_local! {
    static LEGAL_SCRATCH: RefCell<Vec<Action>> = const { RefCell::new(Vec::new()) };
    static EVENT_SCRATCH: RefCell<Vec<Event>> = const { RefCell::new(Vec::new()) };
}

// =========================================================================
// Construction
// =========================================================================

/// 20 defense, 40-card decks, coin, 4-card opening hand.
/// Rulebook: Match Flow.
pub fn new_game(db: &CardDb, cfg: GameConfig) -> Result<State, LoadError> {
    if cfg.deck_a.len() != DECK_SIZE || cfg.deck_b.len() != DECK_SIZE {
        // Still construct; soak / tests may use other sizes. Missing cards error.
    }
    for id in cfg.deck_a.iter().chain(cfg.deck_b.iter()) {
        db.require_supported(*id)?;
        for created in support::named_reachable(db, *id) {
            db.require_supported(created)?;
        }
    }
    // Track Engage history only when a deck (or its named_reachable closure)
    // can read it — otherwise Set-10-free games keep main-identical hash /
    // search_key / snapshot JSON. Closure is complete: RandomFrom draws from
    // the deck; Named / RandomNamed ids are in named_reachable.
    let reachable: Vec<crate::card::CardId> = cfg
        .deck_a
        .iter()
        .chain(cfg.deck_b.iter())
        .flat_map(|id| std::iter::once(*id).chain(support::named_reachable(db, *id)))
        .collect();
    let track_engage_history = reachable.iter().any(|id| db.card_reads_engage_history(*id));
    let track_leader_damage_this_turn = reachable
        .iter()
        .any(|id| db.card_reads_leader_damage_this_turn(*id));
    let mut state = State {
        players: [PlayerState::new(), PlayerState::new()],
        turn: 0,
        active: PlayerId::A,
        first: PlayerId::A,
        phase: Phase::Mulligan {
            player: PlayerId::A,
        },
        winner: None,
        rng: GameRng::live(cfg.seed),
        step_counter: 0,
        next_instance: 1,
        crest_order: 1,
        crest_step2_lost: Vec::new(),
        picks: Vec::new(),
        pending_work: Vec::new(),
        queue: Vec::new(),
        suppress_last_words: false,
        bindings: std::collections::BTreeMap::new(),
        pending_play_rally: None,
        deferred_play_rx: None,
        play_picks: None,
        pending_play_choices: None,
        event_subject: None,
        invoked_ids: std::collections::BTreeSet::new(),
        event_base_cost: None,
        event_inst_id: None,
        attack_target_is_leader: false,
        bind_append: false,
        attacking_follower: false,
        combat_opposing: None,
        combat_attacker: None,
        combat_defender_id: None,
        track_engage_history,
        track_leader_damage_this_turn,
    };
    fill_deck(db, &mut state, PlayerId::A, &cfg.deck_a)?;
    fill_deck(db, &mut state, PlayerId::B, &cfg.deck_b)?;
    state.players[0].starting_deck = cfg.deck_a.clone().into();
    state.players[1].starting_deck = cfg.deck_b.clone().into();
    let mut picks = Vec::new();
    let first = match cfg.first {
        First::A => PlayerId::A,
        First::B => PlayerId::B,
        First::Coin => state.rng.pick_player_coin(&mut picks).map_err(|o| {
            LoadError::Unsupported(Unsupported {
                card: "coin".into(),
                construct: o.to_string(),
            })
        })?,
    };
    state.picks = picks;
    state.first = first;
    state.active = first;
    let second = first.opponent();
    state.player_mut(second).is_second = true;
    state.player_mut(second).bonus_pp.early_charge = true;
    state.player_mut(second).bonus_pp.late_charge = true;
    if let Some(hands) = &cfg.opening_hands {
        deal_opening_hand(&mut state, PlayerId::A, &hands.a)?;
        deal_opening_hand(&mut state, PlayerId::B, &hands.b)?;
    } else {
        for p in PlayerId::ALL {
            for _ in 0..4 {
                let _ = draw_one(db, &mut state, p, None, &[], None).map_err(|e| {
                    LoadError::Unsupported(Unsupported {
                        card: "draw".into(),
                        construct: e.to_string(),
                    })
                })?;
            }
        }
    }
    if is_ordered_seed(cfg.seed) {
        shuffle_decks(&mut state);
        state.rng = GameRng::ordered(cfg.seed);
    }
    grant_starting_faiths(db, &mut state);
    state.phase = Phase::Mulligan { player: first };
    Ok(state)
}

/// What is left of both decks gets the order in which it will be drawn.
fn shuffle_decks(state: &mut State) {
    for who in PlayerId::ALL {
        for last in (1..state.player(who).deck.len()).rev() {
            let other = state.rng.gen_range(last as u32 + 1) as usize;
            state.player_mut(who).deck.swap(last, other);
        }
    }
}

/// Sham-Nacha / engine-api: a Faith crest is granted at match start to every
/// player whose starting deck or opening hand contains a card that carries it.
fn grant_starting_faiths(db: &CardDb, state: &mut State) {
    let faiths: Vec<(String, Vec<CardId>)> = db
        .crests
        .iter()
        .filter(|(_, c)| c.faith)
        .map(|(id, c)| (id.clone(), c.granted_by.clone()))
        .collect();
    if faiths.is_empty() {
        return;
    }
    for who in PlayerId::ALL {
        let mut ids = std::collections::BTreeSet::new();
        for c in state
            .player(who)
            .deck
            .iter()
            .chain(state.player(who).hand.iter())
        {
            ids.insert(c.card);
        }
        for (fid, granted_by) in &faiths {
            if granted_by.iter().any(|g| ids.contains(g)) {
                gain_crest(db, state, who, fid, &mut Vec::new());
            }
        }
    }
}

/// Build the pre-mulligan hand by removing listed ids from the deck multiset
/// in draw order — `docs/trace-format.md` `opening_hands`.
fn deal_opening_hand(state: &mut State, who: PlayerId, ids: &[CardId]) -> Result<(), LoadError> {
    for id in ids {
        let pos = state
            .player(who)
            .deck
            .iter()
            .position(|c| c.card == *id)
            .ok_or(LoadError::OpeningHandNotInDeck {
                player: who.as_str().into(),
                card: id.as_str(),
            })?;
        let inst = state.player_mut(who).deck.remove(pos);
        add_to_hand(state, who, inst, false);
    }
    Ok(())
}

fn fill_deck(
    db: &CardDb,
    state: &mut State,
    who: PlayerId,
    ids: &[CardId],
) -> Result<(), LoadError> {
    for id in ids {
        let card = db.require_supported(*id)?;
        let inst = CardInstance::from_card(card, state.alloc_id());
        state.player_mut(who).deck.push(inst);
    }
    Ok(())
}

// =========================================================================
// Draw / overflow  (rulebook Zones; ruling 2026-08-10)
// =========================================================================

fn commit_play_rally(state: &mut State) {
    if let Some(who) = state.pending_play_rally.take() {
        state.player_mut(who).rally += 1;
    }
}

struct DrawOutcome {
    card: CardId,
    entered_hand: bool,
    hand_pos: Option<u8>,
}

fn note_draw(db: &CardDb, state: &mut State, who: PlayerId, card: CardId) {
    // Draw appends; "when you draw this card" is the newest copy, not the
    // first same-id already in hand (Swift Staffmaster).
    let subject = state
        .player(who)
        .hand
        .iter()
        .rev()
        .find(|c| c.card == card)
        .cloned();
    raise_when(db, state, who, EventName::AllyDraw, subject.as_ref(), who);
}

/// Equal in everything that matters for a card in the deck (E55).
/// `summoning_sick`, `spellboost_count`, and `skybound` (unless the card prints a
/// Skybound Art) do not count; nor do `id` and `hand_since`.
/// Every field is named so a later addition has to be placed here by hand.
fn same_in_deck(a: &CardInstance, b: &CardInstance, compare_skybound: bool) -> bool {
    let CardInstance {
        id: _,
        card,
        cost,
        base_cost,
        attack,
        defense,
        max_defense,
        evolved,
        super_evolved,
        traits,
        granted,
        granted_whens,
        statics,
        flags,
        vars,
        skybound,
        countdown,
        spellboost_count: _,
        kind,
        class,
        once_used,
        sequence_index,
        temp_traits,
        choose_used,
        hand_since: _,
        clue_count,
    } = a;
    let CardInstance {
        id: _,
        card: card_b,
        cost: cost_b,
        base_cost: base_cost_b,
        attack: attack_b,
        defense: defense_b,
        max_defense: max_defense_b,
        evolved: evolved_b,
        super_evolved: super_evolved_b,
        traits: traits_b,
        granted: granted_b,
        granted_whens: granted_whens_b,
        statics: statics_b,
        flags: flags_b,
        vars: vars_b,
        skybound: skybound_b,
        countdown: countdown_b,
        spellboost_count: _,
        kind: kind_b,
        class: class_b,
        once_used: once_used_b,
        sequence_index: sequence_index_b,
        temp_traits: temp_traits_b,
        choose_used: choose_used_b,
        hand_since: _,
        clue_count: clue_count_b,
    } = b;
    card == card_b
        && cost == cost_b
        && base_cost == base_cost_b
        && attack == attack_b
        && defense == defense_b
        && max_defense == max_defense_b
        && evolved == evolved_b
        && super_evolved == super_evolved_b
        && traits == traits_b
        && granted == granted_b
        && granted_whens == granted_whens_b
        && statics == statics_b
        && flags_same_in_deck(flags, flags_b)
        && vars == vars_b
        && (!compare_skybound || skybound == skybound_b)
        && countdown == countdown_b
        && kind == kind_b
        && class == class_b
        && once_used == once_used_b
        && sequence_index == sequence_index_b
        && temp_traits == temp_traits_b
        && choose_used == choose_used_b
        && clue_count == clue_count_b
}

fn flags_same_in_deck(a: &InstanceFlags, b: &InstanceFlags) -> bool {
    let InstanceFlags {
        was_fused,
        fused_kinds,
        ambush_active,
        summoning_sick: _,
        attacked_this_turn,
        attacks_left,
        engaged_this_turn,
        fused_this_turn,
        eot_attack,
        eot_defense,
        eot_cost,
        enhanced,
        temp_traits,
    } = a;
    let InstanceFlags {
        was_fused: was_fused_b,
        fused_kinds: fused_kinds_b,
        ambush_active: ambush_active_b,
        summoning_sick: _,
        attacked_this_turn: attacked_this_turn_b,
        attacks_left: attacks_left_b,
        engaged_this_turn: engaged_this_turn_b,
        fused_this_turn: fused_this_turn_b,
        eot_attack: eot_attack_b,
        eot_defense: eot_defense_b,
        eot_cost: eot_cost_b,
        enhanced: enhanced_b,
        temp_traits: temp_traits_b,
    } = b;
    was_fused == was_fused_b
        && fused_kinds == fused_kinds_b
        && ambush_active == ambush_active_b
        && attacked_this_turn == attacked_this_turn_b
        && attacks_left == attacks_left_b
        && engaged_this_turn == engaged_this_turn_b
        && fused_this_turn == fused_this_turn_b
        && eot_attack == eot_attack_b
        && eot_defense == eot_defense_b
        && eot_cost == eot_cost_b
        && enhanced == enhanced_b
        && temp_traits == temp_traits_b
}

/// The deck index a random pick of `picked` takes out: the first copy that is the same
/// card. The recorded pick gets `copy` when copies of its id that differ stand before
/// it (E55).
fn copy_taken(
    db: &CardDb,
    state: &State,
    who: PlayerId,
    idxs: &[usize],
    picked: usize,
    emit: &mut [Pick],
) -> usize {
    let deck = &state.player(who).deck;
    let card = deck[picked].card;
    if db.as_recorded.oldest_copy_drawn {
        return idxs
            .iter()
            .copied()
            .find(|&i| deck[i].card == card)
            .unwrap_or(picked);
    }
    let compare_sky = card_tracks_skybound(db, card);
    let mut n = 0u8;
    for &i in idxs.iter().filter(|&&i| deck[i].card == card) {
        if i == picked || same_in_deck(&deck[i], &deck[picked], compare_sky) {
            if n > 0 {
                if let Some(p) = emit.last_mut() {
                    p.copy = Some(n);
                }
            }
            return i;
        }
        n = n.saturating_add(1);
    }
    picked
}

fn deck_inst<'a>(state: &'a State, t: &TargetOpt) -> Option<&'a CardInstance> {
    match t {
        TargetOpt::Deck { player, id } => state.player(*player).deck.iter().find(|c| c.id == *id),
        _ => None,
    }
}

/// A random search takes the rolled copy itself, as it always did. The recorded pick gets its
/// place among the copies of its id when one that differs stands before it (E55).
fn name_copy(db: &CardDb, state: &State, left: &[TargetOpt], picked: usize, emit: &mut [Pick]) {
    let Some(taken) = deck_inst(state, &left[picked]) else {
        return;
    };
    if db.as_recorded.oldest_copy_drawn {
        return;
    }
    let compare_sky = card_tracks_skybound(db, taken.card);
    let (mut n, mut differs) = (0u8, false);
    for c in left[..picked].iter().filter_map(|t| deck_inst(state, t)) {
        if c.card == taken.card {
            n = n.saturating_add(1);
            differs |= !same_in_deck(c, taken, compare_sky);
        }
    }
    if differs {
        if let Some(p) = emit.last_mut() {
            p.copy = Some(n);
        }
    }
}

fn draw_one(
    db: &CardDb,
    state: &mut State,
    who: PlayerId,
    filter: Option<&Filter>,
    exclude_names: &[CardId],
    order_by: Option<OrderBy>,
) -> Result<Option<DrawOutcome>, Illegal> {
    if state.winner.is_some() {
        return Ok(None);
    }
    let mut idxs: Vec<usize> = {
        let p = state.player(who);
        p.deck
            .iter()
            .enumerate()
            .filter(|(_, c)| {
                !exclude_names.contains(&c.card)
                    && filter
                        .map(|f| inst_matches_filter(state, who, c, f))
                        .unwrap_or(true)
            })
            .map(|(i, _)| i)
            .collect()
    };
    if let Some(order) = order_by {
        let key = |c: &CardInstance| match order {
            OrderBy::Attack => c.attack,
            OrderBy::Defense => c.defense,
            OrderBy::Cost => c.cost,
            OrderBy::BaseCost => c.base_cost,
        };
        if let Some(best) = idxs.iter().map(|&i| key(&state.player(who).deck[i])).max() {
            idxs.retain(|&i| key(&state.player(who).deck[i]) == best);
        }
    }
    if idxs.is_empty() {
        if filter.is_none() {
            // deck-out only on an unfiltered turn/effect draw from empty deck
            if state.player(who).deck.is_empty() {
                let opp = who.opponent();
                state.winner = Some(opp);
                state.phase = Phase::Terminal;
            }
        }
        return Ok(None);
    }
    let keys: Vec<CardId> = idxs
        .iter()
        .map(|&i| state.player(who).deck[i].card)
        .collect();
    let mut emit = Vec::new();
    let among = if filter.is_some() { Some("deck") } else { None };
    let in_order = match state.rng {
        GameRng::Ordered { .. } => state.rng.ordered_draw(),
        GameRng::Synced { .. } => {
            let ids: Vec<u32> = idxs.iter().map(|&i| state.player(who).deck[i].id).collect();
            state.rng.synced_draw(&ids)
        }
        GameRng::Live(_) | GameRng::Scripted { .. } => None,
    };
    let pick = match in_order {
        Some(i) => {
            emit.push(Pick {
                what: PickWhat::Draw,
                among: among.map(str::to_string),
                chose: PickChose::Id(keys[i].as_str()),
                copy: None,
            });
            i
        }
        None => state
            .rng
            .pick_index_among_ids(PickWhat::Draw, among, &keys, &mut emit)
            .map_err(Illegal::OraclePickNotLegal)?,
    };
    let rolled = idxs[pick.min(idxs.len() - 1)];
    // Where the deck has an order the very copy is removed that was drawn: the others keep their places.
    let deck_i = if in_order.is_some() {
        rolled
    } else {
        copy_taken(db, state, who, &idxs, rolled, &mut emit)
    };
    state.picks.extend(emit);
    let mut inst = state.player_mut(who).deck.remove(deck_i);
    inst.flags.summoning_sick = false;
    let id = inst.card;
    let inst_id = inst.id;
    let entered_hand = add_to_hand(state, who, inst, true);
    let hand_pos = entered_hand
        .then(|| {
            state
                .player(who)
                .hand
                .iter()
                .position(|c| c.id == inst_id)
                .map(|p| p as u8)
        })
        .flatten();
    Ok(Some(DrawOutcome {
        card: id,
        entered_hand,
        hand_pos,
    }))
}

/// Hand limit 9; overflow destroys without Last Words.
/// `HAND_OVERFLOW_RULING`
///
/// `hide_deck_draw_overflow`: when true, a card drawn from the deck onto a
/// full hand is logged in `hidden_removals`; public-effect overflows are not.
///
/// False: there was no room for it.
fn add_to_hand(
    state: &mut State,
    who: PlayerId,
    mut inst: CardInstance,
    hide_deck_draw_overflow: bool,
) -> bool {
    inst.hand_since = state.player(who).turn_ends.len() as u32;
    let room = state.player(who).hand.len() < HAND_LIMIT;
    if room {
        state.player_mut(who).hand.push(inst);
    } else {
        overflow_destroy(state, who, inst, hide_deck_draw_overflow);
    }
    room
}

/// A card that an effect adds or returns to a hand. False: it was burned.
fn put_in_hand(
    state: &mut State,
    who: PlayerId,
    inst: CardInstance,
    events: &mut Vec<Event>,
) -> bool {
    let card = inst.card;
    let room = add_to_hand(state, who, inst, false);
    if !room {
        events.push(Event::Burn { player: who, card });
    }
    room
}

fn overflow_destroy(state: &mut State, who: PlayerId, inst: CardInstance, hide: bool) {
    // no Last Words — ruling 2026-08-10
    state.note_public_removal(who, inst.card);
    if hide {
        state.note_hidden_removal(who, inst.id, inst.card);
    }
    state.player_mut(who).shadows += 1;
    state.player_mut(who).cemetery.push(inst);
}

/// Owner ruling 2026-09-25: a discard is hidden unless the card has an
/// on-discard ability (it reveals itself).
fn discard_is_hidden(db: &CardDb, card: CardId) -> bool {
    !db.card(card)
        .map(|c| {
            c.abilities()
                .iter()
                .any(|a| matches!(a, Ability::Discarded { .. }))
        })
        .unwrap_or(false)
}

// =========================================================================
// Legal actions
// =========================================================================

/// Deterministic, stable order, never mutates, empty iff terminal.
pub fn legal_actions(db: &CardDb, state: &State) -> Vec<Action> {
    LEGAL_SCRATCH.with(|slot| {
        let mut buf = slot.borrow_mut();
        buf.clear();
        fill_legal(db, state, &mut buf);
        buf.clone()
    })
}

fn fill_legal(db: &CardDb, state: &State, out: &mut Vec<Action>) {
    if state.winner.is_some() || matches!(state.phase, Phase::Terminal) {
        return;
    }
    match &state.phase {
        Phase::Mulligan { .. } => {
            for mask in 0..16u8 {
                let mut swap = [false; 4];
                for (i, bit) in swap.iter_mut().enumerate() {
                    *bit = (mask & (1 << i)) != 0;
                }
                out.push(Action::MulliganConfirm { swap });
            }
        }
        Phase::Choice { .. } => fill_legal_choice(db, state, out),
        Phase::Main | Phase::Combat => fill_legal_main(db, state, out),
        Phase::End | Phase::Terminal => {}
    }
}

fn fill_legal_choice(db: &CardDb, state: &State, out: &mut Vec<Action>) {
    let Phase::Choice { node, .. } = &state.phase else {
        return;
    };
    let raw: Vec<Action> = match node {
        ChoiceNode::Targets { options, .. } | ChoiceNode::MultiPick { options, .. } => {
            let mut v: Vec<Action> = (0..options.len() as u8).map(Action::Choose).collect();
            if matches!(node, ChoiceNode::MultiPick { .. }) {
                v.push(Action::Confirm);
            }
            v
        }
        ChoiceNode::Modes { options, .. } => (0..options.len() as u8).map(Action::Choose).collect(),
        ChoiceNode::Cards { options, .. } => (0..options.len() as u8).map(Action::Choose).collect(),
        ChoiceNode::FusePartners {
            options, picked, ..
        } => {
            // Unpicked partners only — `{card}` cannot mean both "select another
            // copy" and "deselect". Confirm commits; a second Choose of the
            // same id takes the next unpicked copy (E30, lowest-position).
            let mut v: Vec<Action> = options
                .iter()
                .enumerate()
                .filter(|(_, pos)| !picked.contains(pos))
                .map(|(i, _)| Action::Choose(i as u8))
                .collect();
            if !picked.is_empty() {
                v.push(Action::Confirm);
            }
            v
        }
    };
    // Trace convention: `legal` is a set; equal copies of one card collapse to
    // the lowest position (docs/trace-format.md). Without this, a policy can
    // pick a later copy, emit `{card: id}`, and replay takes the first copy —
    // self-consistency then diverges on hand order. Copies that differ are
    // offered one by one (E54); before, only the lowest could be chosen.
    let mut seen = Vec::new();
    for a in raw {
        let mut n = to_neutral(state, &a);
        if let NeutralAction::Choose { option, .. } = &mut n {
            if let (true, ChooseOptionJson::HandCard { card, .. }) = (old_rules(db), &*option) {
                *option = ChooseOptionJson::Card { card: card.clone() };
            }
        }
        if !seen.contains(&n) {
            seen.push(n);
            out.push(a);
        }
    }
}

fn fill_legal_main(db: &CardDb, state: &State, out: &mut Vec<Action>) {
    let me = state.active;
    let p = state.player(me);
    let static_in_play = board_has_static_suppressor(db, state);
    for (i, inst) in p.hand.iter().enumerate() {
        if playable(db, state, me, i, inst, static_in_play) {
            out.push(Action::Play { hand: i as u8 });
        }
    }
    for (i, inst) in p.hand.iter().enumerate() {
        if can_fuse(db, state, me, i, inst) {
            out.push(Action::Fuse { host: i as u8 });
        }
    }
    if can_toggle_bonus_pp(p) {
        out.push(Action::BonusPp);
    }
    for (slot, maybe) in p.field.iter().enumerate() {
        let Some(inst) = maybe else { continue };
        if inst.kind == CardKind::Follower {
            for t in attack_targets(state, me, slot as u8, inst) {
                out.push(Action::Attack {
                    attacker: Slot(slot as u8),
                    target: t,
                });
            }
            if can_evolve(state, me, inst, false) {
                out.push(Action::Evolve {
                    slot: Slot(slot as u8),
                    super_evolve: false,
                });
            }
            if can_evolve(state, me, inst, true) {
                out.push(Action::Evolve {
                    slot: Slot(slot as u8),
                    super_evolve: true,
                });
            }
        }
        if can_engage(db, state, me, slot as u8, inst) {
            out.push(Action::Engage {
                slot: Slot(slot as u8),
            });
        }
    }
    out.push(Action::EndTurn);
}

/// Second-player Bonus PP is a **toggle** (old engine `canToggleSecondPlayerBonusPp`).
/// Activate the current-tier charge; cancel while the bonus orb is unspent
/// (`pp_bonus > 0`), regardless of regular PP. Regular orbs are spent first;
/// the bonus orb last. Once the orb is spent, the toggle is not offered again
/// that turn. Rulebook "Bonus PP" — two charges (turns ≤ 5 / from turn 6); EOT
/// consumes only a spent orb.
fn can_toggle_bonus_pp(p: &PlayerState) -> bool {
    if !p.is_second || p.turns_taken == 0 {
        return false;
    }
    if p.bonus_pp.locked {
        return false;
    }
    if p.bonus_pp.active {
        return true;
    }
    has_bonus_charge(p)
}

fn has_bonus_charge(p: &PlayerState) -> bool {
    if p.turns_taken < 6 {
        p.bonus_pp.early_charge
    } else {
        p.bonus_pp.late_charge
    }
}

/// Evolve from player turn 5/4, super 7/6. Rulebook Evolution Point Rules.
/// One manual evolution per player per turn (EP or SEP locks both).
fn can_evolve(state: &State, me: PlayerId, inst: &CardInstance, supered: bool) -> bool {
    if inst.kind != CardKind::Follower || inst.evolved {
        return false;
    }
    let p = state.player(me);
    if p.evolved_this_turn {
        return false;
    }
    let t = p.turns_taken;
    if supered {
        let unlock = if p.is_second { 6 } else { 7 };
        t >= unlock && p.sep > 0
    } else {
        let unlock = if p.is_second { 4 } else { 5 };
        t >= unlock && p.ep > 0
    }
}

fn can_engage(db: &CardDb, _state: &State, _me: PlayerId, _slot: u8, inst: &CardInstance) -> bool {
    if inst.flags.engaged_this_turn {
        return false;
    }
    let Ok(card) = db.card(inst.card) else {
        return false;
    };
    engage_cost(db, card, inst).is_some_and(|c| _state.player(_me).usable_pp() >= c)
}

/// Recording switch: every rule as it was before the review of 2026-12-24 (E48 to E54).
fn old_rules(db: &CardDb) -> bool {
    db.as_recorded.rules_before_2026_12_24
}

/// The rules before E56: evolving was no "given + attack or defense", and a spell counted its own
/// shadow for its own Necromancy.
fn before_e56(db: &CardDb) -> bool {
    old_rules(db) || db.as_recorded.rules_before_2026_12_27
}

/// The abilities the card carries in its current form: a crystallized follower has the
/// abilities of its Crystallize mode, not the printed follower text (Miraculous Al-mi'raj
/// `10962120`: "Engage (1): Advance this amulet's count by 1").
fn form_abilities<'a>(db: &CardDb, card: &'a Card, inst: &CardInstance) -> &'a [Ability] {
    if !old_rules(db) && inst.kind == CardKind::Amulet && card.kind() == CardKind::Follower {
        return card
            .modes()
            .iter()
            .find_map(|m| match m {
                Mode::Crystallize { abilities, .. } => Some(abilities.as_deref().unwrap_or(&[])),
                _ => None,
            })
            .unwrap_or(&[]);
    }
    card.abilities()
}

fn engage_cost(db: &CardDb, card: &Card, inst: &CardInstance) -> Option<i32> {
    form_abilities(db, card, inst).iter().find_map(|a| match a {
        Ability::Engage { cost, .. } => Some(*cost),
        _ => None,
    })
}

fn can_fuse(db: &CardDb, state: &State, me: PlayerId, host: usize, inst: &CardInstance) -> bool {
    if inst.flags.fused_this_turn {
        return false;
    }
    let Ok(card) = db.card(inst.card) else {
        return false;
    };
    let Some(fuse) = card.fuse() else {
        return false;
    };
    // β/γ/Ω cannot initiate — no recipes that transform *from* them as host
    // except α. Hosts without fuse data already returned.
    let partners = fuse_partner_indices(db, state, me, host, fuse);
    !partners.is_empty()
}

fn fuse_partner_indices(
    _db: &CardDb,
    state: &State,
    me: PlayerId,
    host: usize,
    fuse: &crate::card::Fuse,
) -> Vec<u8> {
    let hand = &state.player(me).hand;
    let host_inst = &hand[host];
    // Kind-memory is the Artifact α rule (β/γ `requires` on recipes).
    // Sephie / Scholar print "Fuse: Cards" — any card, including a second
    // copy of a kind already fused this match (owner 2026-08-29).
    let remember_kinds = fuse.recipes.as_ref().is_some_and(|rs| {
        rs.iter()
            .any(|r| r.requires.as_ref().is_some_and(|req| !req.is_empty()))
    });
    hand.iter()
        .enumerate()
        .filter(|(i, c)| {
            *i != host
                && filter_matches_card(state, me, c, &fuse.partners)
                && !(remember_kinds && already_fused_kind(host_inst, c))
        })
        .map(|(i, _)| i as u8)
        .collect()
}

fn already_fused_kind(host: &CardInstance, partner: &CardInstance) -> bool {
    host.flags.fused_kinds.contains(&partner.card)
}

fn attack_targets(
    state: &State,
    me: PlayerId,
    _slot: u8,
    inst: &CardInstance,
) -> Vec<AttackTarget> {
    if inst.kind != CardKind::Follower || inst.flags.attacks_left <= 0 || inst.defense <= 0 {
        return Vec::new();
    }
    let sick = inst.flags.summoning_sick && !inst.is_storm() && !inst.is_rush() && !inst.evolved;
    if sick {
        return Vec::new();
    }
    let can_leader = !inst.flags.summoning_sick || inst.is_storm();
    // evolved this turn: follower attacks only (like Rush), not leader unless Storm
    let can_leader = can_leader && (inst.is_storm() || !inst.flags.summoning_sick);
    let _ = can_leader;
    let can_leader = inst.is_storm() || !inst.flags.summoning_sick;
    let overflow = state.player(me).pp_max >= 7;
    let (no_fol, no_lead) = attack_banned(inst, overflow);
    if no_fol && no_lead {
        return Vec::new();
    }
    let opp = me.opponent();
    let enemy = state.player(opp);
    let mut wards = Vec::new();
    let mut others = Vec::new();
    for (i, s) in enemy.field.iter().enumerate() {
        let Some(f) = s else { continue };
        if f.kind != CardKind::Follower || f.defense <= 0 {
            continue;
        }
        if f.ambush_blocks() || f.is_intimidate() {
            continue;
        }
        if no_fol {
            continue;
        }
        if f.is_ward() && !inst.ignores_ward() {
            wards.push(AttackTarget::Slot(Slot(i as u8)));
        } else {
            others.push(AttackTarget::Slot(Slot(i as u8)));
        }
    }
    let ward_gate = !wards.is_empty() && !inst.ignores_ward();
    let mut out = if ward_gate { wards } else { others };
    if can_leader && !no_lead && !ward_gate {
        out.push(AttackTarget::Leader);
    }
    out
}

/// Printed `cantAttack*` plus Let Sleeping Dragons Lie's Overflow gate.
fn attack_banned(inst: &CardInstance, overflow: bool) -> (bool, bool) {
    let locked = inst.traits.cant_attack_unless_overflow == Some(true) && !overflow;
    (
        inst.traits.cant_attack_followers == Some(true) || locked,
        inst.traits.cant_attack_leader == Some(true) || locked,
    )
}

fn playable(
    db: &CardDb,
    state: &State,
    me: PlayerId,
    hand_i: usize,
    inst: &CardInstance,
    static_in_play: bool,
) -> bool {
    if inst.cant_be_played() {
        return false;
    }
    let Ok(card) = db.card(inst.card) else {
        return false;
    };
    if db.card_is_unsupported(inst.card) {
        return false;
    }
    let pp = state.player(me).usable_pp();
    let form = play_form(db, state, me, card, inst, pp, static_in_play);
    let Some((paid, kind, effects)) = form else {
        return false;
    };
    let _ = paid;
    if kind == CardKind::Follower || kind == CardKind::Amulet {
        // Earth Sigil amulet is an amulet play like any other (2026-09-10).
        // Merge only ever runs on a non-full field.
        if state.player(me).field_free() == 0 {
            return false;
        }
        return true;
    }
    // spell / accelerate: mandatory Select must have targets
    // owner-rulings 2026-08-16 / official Q&A 2026-09-06
    spell_playable(db, state, me, hand_i, card, &effects)
}

fn play_form(
    db: &CardDb,
    state: &State,
    me: PlayerId,
    card: &Card,
    inst: &CardInstance,
    pp: i32,
    static_in_play: bool,
) -> Option<(i32, CardKind, Effects)> {
    let effective = inst.cost;
    let (suppress_enhance, suppress_fanfare) = if static_in_play {
        (
            static_suppresses_tag(db, state, inst, me, TriggerTag::Enhance),
            static_suppresses_tag(db, state, inst, me, TriggerTag::Fanfare),
        )
    } else {
        (false, false)
    };
    // `printed_tags` loses "enhance" after `removeAbilities`; static suppress
    // also strips the mode at play (Milteo & Luzen).
    let enhance: Vec<&Mode> = if suppress_enhance || !inst.statics.printed_tags.contains("enhance")
    {
        Vec::new()
    } else {
        card.modes()
            .iter()
            .filter(|m| matches!(m, Mode::Enhance { cost, .. } if pp >= *cost))
            .collect()
    };
    let accel = card.modes().iter().find_map(|m| match m {
        Mode::Accelerate { cost, effects, .. } if pp < effective && pp >= *cost => {
            Some((*cost, effects.clone()))
        }
        _ => None,
    });
    if !enhance.is_empty() && pp >= effective {
        let paid = enhance
            .iter()
            .map(|m| m.cost())
            .max()
            .unwrap_or(effective)
            .max(effective);
        if pp < paid {
            return None;
        }
        let mut fx = if suppress_fanfare {
            Effects::empty()
        } else {
            fanfare_effects_shared(card)
        };
        for m in enhance {
            if let Mode::Enhance {
                effects,
                replaces_base,
                ..
            } = m
            {
                if *replaces_base == Some(true) {
                    fx = effects.clone();
                } else {
                    fx = fx.append(effects);
                }
            }
        }
        return Some((paid, card.kind(), fx));
    }
    if let Some((cost, fx)) = accel {
        return Some((cost, CardKind::Spell, fx));
    }
    let crystal = card.modes().iter().find_map(|m| match m {
        Mode::Crystallize { cost, .. } if pp < effective && pp >= *cost => Some(*cost),
        _ => None,
    });
    if let Some(cost) = crystal {
        return Some((cost, CardKind::Amulet, Effects::empty()));
    }
    if pp >= effective {
        let fx = if suppress_fanfare {
            Effects::empty()
        } else {
            fanfare_effects_shared(card)
        };
        Some((effective, card.kind(), fx))
    } else {
        None
    }
}

/// Reference `play_form` from `e8e602e` (always builds a `Vec` of effects). Equivalence tests only.
#[doc(hidden)]
pub fn play_form_effects_reference(
    db: &CardDb,
    state: &State,
    me: PlayerId,
    card: &Card,
    inst: &CardInstance,
    pp: i32,
    static_in_play: bool,
) -> Option<(i32, CardKind, Effects)> {
    let effective = inst.cost;
    let (suppress_enhance, suppress_fanfare) = if static_in_play {
        (
            static_suppresses_tag(db, state, inst, me, TriggerTag::Enhance),
            static_suppresses_tag(db, state, inst, me, TriggerTag::Fanfare),
        )
    } else {
        (false, false)
    };
    let enhance: Vec<&Mode> = if suppress_enhance || !inst.statics.printed_tags.contains("enhance")
    {
        Vec::new()
    } else {
        card.modes()
            .iter()
            .filter(|m| matches!(m, Mode::Enhance { cost, .. } if pp >= *cost))
            .collect()
    };
    let accel = card.modes().iter().find_map(|m| match m {
        Mode::Accelerate { cost, effects, .. } if pp < effective && pp >= *cost => {
            Some((*cost, effects.clone()))
        }
        _ => None,
    });
    if !enhance.is_empty() && pp >= effective {
        let paid = enhance
            .iter()
            .map(|m| m.cost())
            .max()
            .unwrap_or(effective)
            .max(effective);
        if pp < paid {
            return None;
        }
        let mut fx = if suppress_fanfare {
            Vec::new()
        } else {
            fanfare_effects(card).to_vec()
        };
        for m in enhance {
            if let Mode::Enhance {
                effects,
                replaces_base,
                ..
            } = m
            {
                if *replaces_base == Some(true) {
                    fx = effects.to_vec();
                } else {
                    fx.extend(effects.iter().cloned());
                }
            }
        }
        return Some((paid, card.kind(), Effects::from(fx)));
    }
    if let Some((cost, fx)) = accel {
        return Some((cost, CardKind::Spell, fx));
    }
    let crystal = card.modes().iter().find_map(|m| match m {
        Mode::Crystallize { cost, .. } if pp < effective && pp >= *cost => Some(*cost),
        _ => None,
    });
    if let Some(cost) = crystal {
        return Some((cost, CardKind::Amulet, Effects::empty()));
    }
    if pp >= effective {
        let fx = if suppress_fanfare {
            Effects::empty()
        } else {
            fanfare_effects(card)
        };
        Some((effective, card.kind(), fx))
    } else {
        None
    }
}

/// [`play_form`] with effects materialized. Equivalence tests only.
#[doc(hidden)]
pub fn play_form_for_equiv(
    db: &CardDb,
    state: &State,
    me: PlayerId,
    card: &Card,
    inst: &CardInstance,
    pp: i32,
    static_in_play: bool,
) -> Option<(i32, CardKind, Effects)> {
    let (paid, kind, fx) = play_form(db, state, me, card, inst, pp, static_in_play)?;
    Some((paid, kind, fx))
}

/// [`fanfare_effects`] without copying when the card has at most one Fanfare ability (the same effects, in order).
fn fanfare_effects_shared(card: &Card) -> Effects {
    let mut fanfares = card
        .abilities()
        .iter()
        .filter(|a| matches!(a, Ability::Fanfare { .. }));
    match (fanfares.next(), fanfares.next()) {
        (None, _) => Effects::empty(),
        (Some(a), None) => a.effects_shared(),
        _ => fanfare_effects(card),
    }
}

fn apply_crystallize_form(card: &Card, inst: &mut CardInstance, paid: i32) {
    inst.kind = CardKind::Amulet;
    inst.base_cost = paid;
    inst.cost = paid;
    inst.attack = 0;
    inst.defense = 0;
    inst.max_defense = 0;
    inst.traits = Traits::default();
    if let Some(Mode::Crystallize {
        countdown,
        abilities,
        ..
    }) = card
        .modes()
        .iter()
        .find(|m| matches!(m, Mode::Crystallize { .. }))
    {
        inst.countdown = *countdown;
        inst.statics.printed_tags = abilities
            .as_ref()
            .map(|abs| abs.iter().map(|a| a.snapshot_tag().to_string()).collect())
            .unwrap_or_default();
    }
}

/// The amulet form of a follower with Crystallize ("treated as an amulet card with only its
/// Crystallize ability", official FAQ). Other cards stay as they are.
fn crystallize(db: &CardDb, inst: &mut CardInstance) {
    let Ok(card) = db.card(inst.card) else { return };
    if card.kind() != CardKind::Follower || old_rules(db) {
        return;
    }
    let cost = card.modes().iter().find_map(|m| match m {
        Mode::Crystallize { cost, .. } => Some(*cost),
        _ => None,
    });
    if let Some(cost) = cost {
        apply_crystallize_form(card, inst, cost);
    }
}

fn fanfare_effects(card: &Card) -> Effects {
    card.abilities()
        .iter()
        .filter(|a| matches!(a, Ability::Fanfare { .. }))
        .flat_map(|a| a.effects().iter().cloned())
        .collect()
}

fn spell_playable(
    db: &CardDb,
    state: &State,
    me: PlayerId,
    hand_i: usize,
    card: &Card,
    effects: &[Effect],
) -> bool {
    reachable_chooses_ok(db, state, me, hand_i, card, effects)
}

fn reachable_chooses_ok(
    db: &CardDb,
    state: &State,
    me: PlayerId,
    hand_i: usize,
    card: &Card,
    effects: &[Effect],
) -> bool {
    for e in effects {
        if !choose_ok_one(db, state, me, hand_i, card, e) {
            return false;
        }
    }
    true
}

fn choose_ok_one(
    db: &CardDb,
    state: &State,
    me: PlayerId,
    hand_i: usize,
    card: &Card,
    e: &Effect,
) -> bool {
    if let Some(cond) = e.when_cond() {
        if !eval_cond(db, state, me, None, cond) {
            return true;
        }
    }
    match e {
        Effect::If {
            cond,
            then,
            else_effects,
            ..
        } => {
            if eval_cond(db, state, me, None, cond) {
                reachable_chooses_ok(db, state, me, hand_i, card, then)
            } else if let Some(els) = else_effects {
                reachable_chooses_ok(db, state, me, hand_i, card, els)
            } else {
                true
            }
        }
        Effect::Seq { effects, .. }
        | Effect::Repeat { effects, .. }
        | Effect::Pay { effects, .. } => reachable_chooses_ok(db, state, me, hand_i, card, effects),
        Effect::Choose {
            by: ChooseBy::Player,
            ..
        } => true,
        Effect::Damage { select, .. }
        | Effect::Restore { select, .. }
        | Effect::Buff { select, .. }
        | Effect::SetStats { select, .. }
        | Effect::SwapStats { select, .. }
        | Effect::Select { select, .. }
        | Effect::Destroy { select, .. }
        | Effect::Banish { select, .. }
        | Effect::ReturnToHand { select, .. }
        | Effect::ReturnToDeck { select, .. }
        | Effect::Discard { select, .. }
        | Effect::Evolve { select, .. }
        | Effect::GrantTraits { select, .. }
        | Effect::GrantTribes { select, .. }
        | Effect::RemoveTraits { select, .. }
        | Effect::Countdown { select, .. }
        | Effect::Transform { select, .. } => choose_select_ok(db, state, me, hand_i, select),
        // Recording switch: these did not ask for a target.
        Effect::GrantAbility { select, .. }
        | Effect::RemoveAbilities { select, .. }
        | Effect::Cost { select, .. }
        | Effect::SpellboostHand {
            select: Some(select),
            ..
        } => old_rules(db) || choose_select_ok(db, state, me, hand_i, select),
        Effect::AddToHand { card, .. } => {
            if let Some(p) = card_source_choose_pool(card) {
                choose_select_ok(db, state, me, hand_i, &Selector::Pool(p.clone()))
            } else {
                true
            }
        }
        _ => true,
    }
}

fn choose_select_ok(
    db: &CardDb,
    state: &State,
    me: PlayerId,
    hand_i: usize,
    select: &Selector,
) -> bool {
    match select {
        Selector::Pool(p) if p.pick == PoolPick::Choose => {
            let n = p
                .count
                .as_ref()
                .map(|a| eval_amount(db, state, me, None, a))
                .unwrap_or(1);
            let cands = pool_candidates(db, state, me, None, p, Some(hand_i));
            cands.len() as i32 >= n.max(1)
        }
        _ => true,
    }
}

// =========================================================================
// apply
// =========================================================================

pub fn apply(db: &CardDb, state: &mut State, action: Action) -> Result<Vec<Event>, Illegal> {
    if state.winner.is_some() {
        return Err(Illegal::Terminal);
    }
    let legal = legal_actions(db, state);
    if !legal.contains(&action) {
        // Completed fuse with partners is applied as Fuse then auto-confirm in replay.
        if !matches!(action, Action::Fuse { .. }) {
            return Err(Illegal::NotLegal);
        }
    }
    with_event_scratch(|events| {
        apply_after_check(db, state, action, events)?;
        let cap = events.capacity().max(16);
        Ok(std::mem::replace(events, Vec::with_capacity(cap)))
    })
}

/// [`apply`] for an action the caller took from `legal_actions(db, state)` of this very state: the same result,
/// without generating the legal list a second time.
pub fn apply_known_legal(
    db: &CardDb,
    state: &mut State,
    action: Action,
) -> Result<Vec<Event>, Illegal> {
    if state.winner.is_some() {
        return Err(Illegal::Terminal);
    }
    debug_assert!(
        legal_actions(db, state).contains(&action),
        "apply_known_legal: {action:?} is not legal here"
    );
    with_event_scratch(|events| {
        apply_after_check(db, state, action, events)?;
        // Search discards events; keep the buffer in TLS.
        Ok(Vec::new())
    })
}

fn with_event_scratch<R>(f: impl FnOnce(&mut Vec<Event>) -> R) -> R {
    EVENT_SCRATCH.with(|slot| {
        let mut events = slot.borrow_mut();
        events.clear();
        f(&mut events)
    })
}

fn apply_after_check(
    db: &CardDb,
    state: &mut State,
    action: Action,
    events: &mut Vec<Event>,
) -> Result<(), Illegal> {
    state.picks.clear();
    state.bindings.clear();
    let waiting = state.queue.len();
    match action {
        Action::MulliganConfirm { swap } => apply_mulligan(db, state, swap, events)?,
        Action::Play { hand } => apply_play(db, state, hand, events)?,
        Action::Attack { attacker, target } => apply_attack(db, state, attacker, target, events)?,
        Action::Evolve { slot, super_evolve } => {
            let who = state.active;
            apply_evolve_action(db, state, who, slot, super_evolve, false, events)?;
        }
        Action::Engage { slot } => apply_engage(db, state, slot, events)?,
        Action::Fuse { host } => apply_fuse_start(db, state, host, events)?,
        Action::BonusPp => apply_bonus(state, events)?,
        Action::Choose(i) => apply_choose(db, state, i, events)?,
        Action::Confirm => apply_confirm(db, state, events)?,
        Action::EndTurn => apply_end_turn(db, state, events)?,
    }
    join_queue(db, state, waiting);
    drain_until_quiet(db, state, events)?;
    // Bindings are per-resolution. Choice is the only pause mid-list;
    // Mulligan / Main / Combat / End / Terminal have finished the action.
    if !matches!(state.phase, Phase::Choice { .. }) {
        state.bindings.clear();
    }
    Ok(())
}

/// Apply a recorded `NeutralAction`, including an old-engine completed fuse
/// (`partner_pos` are pre-action hand positions, mapped onto `options`).
pub fn apply_neutral(
    db: &CardDb,
    state: &mut State,
    action: &NeutralAction,
) -> Result<Vec<Event>, Illegal> {
    if let NeutralAction::Fuse {
        host_pos,
        partner_pos,
        ..
    } = action
    {
        if !partner_pos.is_empty() {
            let mut events = apply(db, state, Action::Fuse { host: *host_pos })?;
            let options = match &state.phase {
                Phase::Choice {
                    node: ChoiceNode::FusePartners { options, .. },
                    ..
                } => options.clone(),
                _ => return Err(Illegal::NotLegal),
            };
            for p in partner_pos {
                let idx = options
                    .iter()
                    .position(|&x| x == *p)
                    .ok_or(Illegal::NotLegal)?;
                events.extend(apply(db, state, Action::Choose(idx as u8))?);
            }
            events.extend(apply(db, state, Action::Confirm)?);
            return Ok(events);
        }
    }
    let act = from_neutral(state, action).ok_or(Illegal::NotLegal)?;
    apply(db, state, act)
}

fn apply_mulligan(
    db: &CardDb,
    state: &mut State,
    swap: [bool; 4],
    events: &mut Vec<Event>,
) -> Result<(), Illegal> {
    let Phase::Mulligan { player } = state.phase else {
        return Err(Illegal::NotLegal);
    };
    let n = state.player(player).hand.len().min(4);
    let mut swapped = Vec::new();
    let mut returning = Vec::new();
    for (i, inst) in state.player(player).hand.iter().take(n).enumerate() {
        if swap[i] {
            swapped.push(inst.card);
        }
    }
    // replacements drawn BEFORE swapped cards return — Practice-Tool PR #253
    let mut keep = Vec::new();
    let hand = std::mem::take(&mut state.player_mut(player).hand);
    for (i, inst) in hand.into_iter().enumerate() {
        if i < 4 && swap[i] {
            returning.push(inst);
        } else {
            keep.push(inst);
        }
    }
    state.player_mut(player).hand = keep.into();
    for _ in 0..returning.len() {
        let _ = draw_one(db, state, player, None, &[], None)?;
    }
    for inst in returning {
        insert_deck_random(state, player, inst);
    }
    events.push(Event::Mulligan { player, swapped });
    let next = if player == state.first {
        player.opponent()
    } else {
        // both done — start first turn
        start_turn_full(db, state, state.first, events)?;
        return Ok(());
    };
    state.phase = Phase::Mulligan { player: next };
    Ok(())
}

fn apply_bonus(state: &mut State, _events: &mut [Event]) -> Result<(), Illegal> {
    let me = state.active;
    if !can_toggle_bonus_pp(state.player(me)) {
        return Err(Illegal::NotLegal);
    }
    let p = state.player_mut(me);
    if p.bonus_pp.active {
        // cancel while unspent — charge stays available
        p.bonus_pp.active = false;
    } else {
        p.bonus_pp.active = true;
    }
    Ok(())
}

/// End of turn: consume the current-tier charge only if the bonus orb was
/// spent (`locked`). An activated, unspent orb is switched off and the charge
/// stays (within its tier window). Owner ruling 2026-09-27.
fn commit_bonus_pp(p: &mut PlayerState) {
    if p.bonus_pp.locked {
        if p.turns_taken < 6 {
            p.bonus_pp.early_charge = false;
        } else {
            p.bonus_pp.late_charge = false;
        }
    }
    p.bonus_pp.active = false;
    p.bonus_pp.locked = false;
}

fn apply_play(
    db: &CardDb,
    state: &mut State,
    hand: u8,
    events: &mut Vec<Event>,
) -> Result<(), Illegal> {
    debug_assert!(
        state.pending_work.is_empty(),
        "plays only at quiescence with empty pending_work"
    );
    let me = state.active;
    let inst = state
        .player(me)
        .hand
        .get(hand as usize)
        .cloned()
        .ok_or(Illegal::NotLegal)?;
    let card = db.card(inst.card).map_err(|_| Illegal::NotLegal)?;
    let pp = state.player(me).usable_pp();
    let (paid, kind, effects) = play_form(
        db,
        state,
        me,
        card,
        &inst,
        pp,
        board_has_static_suppressor(db, state),
    )
    .ok_or(Illegal::NotLegal)?;
    state.player_mut(me).spend_pp(paid);
    let mut inst = state.player_mut(me).hand.remove(hand as usize);
    state.note_public_removal(me, inst.card);
    let form = if kind == CardKind::Amulet && card.kind() != CardKind::Amulet {
        PlayForm::Crystallize { paid }
    } else if kind == CardKind::Spell && card.kind() != CardKind::Spell {
        PlayForm::Accelerate { paid }
    } else if paid > inst.cost
        || card
            .modes()
            .iter()
            .any(|m| matches!(m, Mode::Enhance { cost, .. } if paid >= *cost && pp >= *cost))
    {
        PlayForm::Enhance { paid }
    } else {
        PlayForm::Normal
    };
    if matches!(form, PlayForm::Enhance { .. }) {
        inst.flags.enhanced = true;
    }
    if matches!(form, PlayForm::Crystallize { .. }) {
        apply_crystallize_form(card, &mut inst, paid);
    }
    // Combo counts the played card — official Q&A May
    state.player_mut(me).combo += 1;
    state.player_mut(me).played_this_turn.push(inst.card);
    let base_for_ladder = if matches!(
        form,
        PlayForm::Accelerate { .. } | PlayForm::Crystallize { .. }
    ) {
        paid
    } else {
        inst.base_cost
    };
    state
        .player_mut(me)
        .played_base_costs_this_match
        .push(base_for_ladder);
    events.push(Event::Play {
        player: me,
        card: inst.card,
        form,
    });
    // Play reactions (`ally_card_played` / `ally_spell_played` / "whenever you
    // play …") enqueue at the play (E45; recording switch E39). Enter
    // reactions stay on the queue until the play sequence ends (E34).
    raise_when(db, state, me, EventName::AllyCardPlayed, Some(&inst), me);
    if kind == CardKind::Spell {
        raise_when(db, state, me, EventName::AllySpellPlayed, Some(&inst), me);
    }
    let play_rx = std::mem::take(&mut state.queue);
    let played_id = inst.id;
    let body_insert_idx = state.pending_work.len();
    let (body_src, body_effects) =
        play_body_effects(db, state, me, kind, inst.card, card, &inst, &effects);
    if kind == CardKind::Spell {
        let src = SourceRef::Spell {
            player: me,
            card: inst.card,
        };
        // Spellboost the hand (Accelerate counts as a spell) — ruling 2026-09-02
        spellboost_hand(db, state, me, events)?;
        // Corpse before spell text so `{var: X}` / costEq see the boosted instance
        // (Stormy Blast, Amethyst's Naptime, Beheading Eld Blades).
        let mut corpse = inst;
        corpse.kind = CardKind::Spell;
        corpse.base_cost = base_for_ladder;
        corpse.cost = paid;
        state.player_mut(me).shadows += 1;
        state.player_mut(me).cemetery.push(corpse);
        push_effects(state, me, src, effects);
    } else {
        enter_from_play(db, state, me, inst, effects, events)?;
        // AllyCardPlayed is raised before enter, so `subject_target` is None
        // and `raise_when` restores `event_subject`. Play reactions (Yuel
        // `pick: entering`) resolve after the body is on the field.
        if let Some(slot) = state.find_field(me, played_id) {
            state.event_subject = Some(TargetOpt::Slot { player: me, slot });
            state.event_inst_id = Some(played_id);
        }
    }
    let play_steps = collect_play_time_steps(db, state, me, body_src, &body_effects);
    if play_steps.is_empty() {
        finish_play_reactions(db, state, me, played_id, play_rx, body_insert_idx);
    } else {
        begin_play_time_choices(
            db,
            state,
            me,
            body_src,
            played_id,
            play_rx,
            body_insert_idx,
            play_steps,
            events,
        )?;
    }
    Ok(())
}

fn enter_from_play(
    db: &CardDb,
    state: &mut State,
    me: PlayerId,
    mut inst: CardInstance,
    fanfare: Effects,
    events: &mut Vec<Event>,
) -> Result<(), Illegal> {
    inst.flags.summoning_sick = true;
    inst.flags.attacks_left = inst.traits.attacks_per_turn.unwrap_or(1);
    // Play already requires a free slot; merge Clue allies before place.
    if inst.is_clue() {
        merge_clue(db, state, me, &mut inst, events)?;
    } else if inst.is_earth_sigil() && merge_earth(db, state, me, &inst, events)? {
        let src = SourceRef::Field {
            player: me,
            id: inst.id,
        };
        push_effects(state, me, src, fanfare);
        return Ok(());
    }
    let Some(slot) = state.player(me).first_empty_slot() else {
        // excess summons fail, do not count as entries — Rally ruling 2026-08-12
        return Ok(());
    };
    let id = inst.id;
    let card_id = inst.card;
    let kind_entered = inst.kind;
    if inst.kind == CardKind::Follower {
        // Rally for a *played* follower increments when the play sequence
        // completes (after Fanfare). Rulebook Rally.
        state.pending_play_rally = Some(me);
        *state
            .player_mut(me)
            .enter_counts
            .entry(card_id)
            .or_insert(0) += 1;
    }
    state.player_mut(me).field[slot as usize] = Some(inst);
    if state.player(me).field[slot as usize]
        .as_ref()
        .is_some_and(|c| c.is_earth_sigil())
    {
        state.player_mut(me).earth_slot = Some(slot);
        state.player_mut(me).earth += 1;
    }
    events.push(Event::Summon {
        player: me,
        card: card_id,
        slot: Slot(slot),
    });
    events.push(Event::Enter { slot: Slot(slot) });
    let src = SourceRef::Field { player: me, id };
    if kind_entered == CardKind::Follower {
        if let Some(entered) = state.field_inst(me, slot).cloned() {
            raise_follower_enter(db, state, me, &entered);
        }
    }
    // The whole body first (E34, E45), then the entrant's own `on:enter` (E38),
    // the play reactions (`apply_play`) and the enter reactions queued here.
    let gated = gated_fanfare(db, state, me, src, card_id, fanfare);
    push_effects(state, me, src, gated);
    queue_enter_reactions(db, state, me, card_id, id, true);
    Ok(())
}

/// Honour Fanfare `when` (e.g. Rally) at the moment of entry; keep Enhance extras.
fn gated_fanfare(
    db: &CardDb,
    state: &State,
    me: PlayerId,
    src: SourceRef,
    card_id: CardId,
    fanfare: Effects,
) -> Effects {
    let Ok(card) = db.card(card_id) else {
        return fanfare;
    };
    let printed = fanfare_effects(card);
    if fanfare == printed {
        card.abilities()
            .iter()
            .filter(|a| matches!(a, Ability::Fanfare { .. }))
            .filter(|a| {
                a.when_cond()
                    .map(|c| eval_cond(db, state, me, Some(src), c))
                    .unwrap_or(true)
            })
            .flat_map(|a| a.effects().iter().cloned())
            .collect()
    } else {
        fanfare
    }
}

/// Official glossary / owner 2026-09-10: when an Earth Sigil amulet enters,
/// every other allied Earth Sigil is **banished** (no shadow, no Last Words)
/// and the new amulet takes their counts. The caller still places `incoming`.
/// Returns `false` so the place path runs. "Gain X earth sigils" does not
/// go through here — that increments the holder or summons one Sediment.
fn merge_earth(
    _db: &CardDb,
    state: &mut State,
    me: PlayerId,
    _incoming: &CardInstance,
    events: &mut Vec<Event>,
) -> Result<bool, Illegal> {
    let holders: Vec<u32> = state
        .player(me)
        .field
        .iter()
        .flatten()
        .filter(|c| c.is_earth_sigil())
        .map(|c| c.id)
        .collect();
    if holders.is_empty() {
        return Ok(false);
    }
    let stack = state.player(me).earth;
    for id in holders {
        let Some(slot) = state.find_field(me, id) else {
            continue;
        };
        if let Some(inst) = state.player_mut(me).field[slot as usize].take() {
            events.push(Event::Banish {
                card: inst.card,
                from: ZoneLabel::Field,
            });
            state.player_mut(me).banished.push(inst);
            state.player_mut(me).compact_field();
        }
    }
    state.player_mut(me).earth = stack;
    state.player_mut(me).earth_slot = None;
    Ok(false)
}

/// Glossary Clue: when a Clue amulet enters, every *other* allied Clue is
/// banished (no shadow, no Last Words) and their clue counts add to the new
/// amulet. Caller must ensure a free slot first (full field → no merge).
/// Sets `incoming.clue_count = 1 + sum` before place.
fn merge_clue(
    db: &CardDb,
    state: &mut State,
    me: PlayerId,
    incoming: &mut CardInstance,
    events: &mut Vec<Event>,
) -> Result<(), Illegal> {
    let holders: Vec<u32> = state
        .player(me)
        .field
        .iter()
        .flatten()
        .filter(|c| c.is_clue())
        .map(|c| c.id)
        .collect();
    let mut sum = 0i32;
    for id in holders {
        let Some(slot) = state.find_field(me, id) else {
            continue;
        };
        let count = state
            .field_inst(me, slot)
            .map(|c| c.clue_count.max(1))
            .unwrap_or(1);
        banish_from_field(db, state, me, slot, events)?;
        sum += count;
    }
    incoming.clue_count = 1 + sum;
    Ok(())
}

/// Banish a field card: fire `self_banished` on the leaving card, then
/// `ally_card_banished` / `enemy_follower_banished` observers. No shadow, no
/// Last Words. Reuses `Event::Banish`.
fn banish_from_field(
    db: &CardDb,
    state: &mut State,
    who: PlayerId,
    slot: u8,
    events: &mut Vec<Event>,
) -> Result<(), Illegal> {
    let Some(inst) = state.field_inst(who, slot).cloned() else {
        return Ok(());
    };
    // Self-banished While still on the field (SelfBuffedUp-style).
    raise_banished_from_field(db, state, who, &inst);
    if let Some(taken) = state.player_mut(who).field[slot as usize].take() {
        events.push(Event::Banish {
            card: taken.card,
            from: ZoneLabel::Field,
        });
        forget_sigils_of(db, state, who, &taken);
        state.player_mut(who).banished.push(taken);
        state.player_mut(who).compact_field();
    }
    Ok(())
}

/// Official glossary (Earth Sigil): the sigils are on the amulet. When it leaves the field without
/// merging into a new one (`merge_earth`), they are gone (Alabaster Bahamut "Banish all amulets",
/// Bug Alert).
fn forget_sigils_of(db: &CardDb, state: &mut State, who: PlayerId, left: &CardInstance) {
    if left.is_earth_sigil() && !old_rules(db) {
        state.player_mut(who).earth = 0;
        state.player_mut(who).earth_slot = None;
    }
}

fn spellboost_hand(
    db: &CardDb,
    state: &mut State,
    me: PlayerId,
    events: &mut [Event],
) -> Result<(), Illegal> {
    let ids: Vec<u32> = state.player(me).hand.iter().map(|c| c.id).collect();
    for hid in ids {
        spellboost_instance(db, state, me, hid, events)?;
    }
    Ok(())
}

fn spellboost_instance(
    db: &CardDb,
    state: &mut State,
    me: PlayerId,
    hid: u32,
    _events: &mut [Event],
) -> Result<(), Illegal> {
    let Some(pos) = state.player(me).hand.iter().position(|c| c.id == hid) else {
        return Ok(());
    };
    let card_id = state.player(me).hand[pos].card;
    let Ok(card) = db.card(card_id) else {
        return Ok(());
    };
    if let Some(h) = state.player_mut(me).hand.get_mut(pos) {
        h.spellboost_count += 1;
    }
    let suppressed = state
        .player(me)
        .hand
        .iter()
        .find(|c| c.id == hid)
        .is_some_and(|h| static_suppresses_tag(db, state, h, me, TriggerTag::Spellboost));
    let fx: Effects = if suppressed {
        Effects::empty()
    } else {
        card.abilities()
            .iter()
            .filter(|a| matches!(a, Ability::Spellboost { .. }))
            .flat_map(|a| a.effects().iter().cloned())
            .collect()
    };
    if fx.is_empty() {
        return Ok(());
    }
    let src = SourceRef::Hand {
        player: me,
        id: hid,
    };
    push_effects(state, me, src, fx);
    Ok(())
}

fn apply_attack(
    db: &CardDb,
    state: &mut State,
    attacker: Slot,
    target: AttackTarget,
    events: &mut [Event],
) -> Result<(), Illegal> {
    let me = state.active;
    let Some(att) = state.field_inst(me, attacker.0).cloned() else {
        return Err(Illegal::NotLegal);
    };
    if let Some(f) = state.field_inst_mut(me, attacker.0) {
        f.flags.attacks_left -= 1;
        f.flags.attacked_this_turn = true;
        f.flags.ambush_active = false;
        if f.traits.ambush == Some(true) {
            f.traits.ambush = None;
        }
    }
    if matches!(target, AttackTarget::Leader) {
        state.player_mut(me).attacked_leader_this_turn = true;
    }
    state.attack_target_is_leader = matches!(target, AttackTarget::Leader);
    state.attacking_follower = matches!(target, AttackTarget::Slot(_));
    // Strike `if {attackingFollower}` (Giada / Verdilia) and
    // Follower Strike `pick: opposing` (Okita) read this while those
    // triggers resolve, before combat damage.
    state.combat_attacker = Some(TargetOpt::Slot {
        player: me,
        slot: attacker.0,
    });
    state.combat_opposing = Some(match target {
        AttackTarget::Slot(ds) => TargetOpt::Slot {
            player: me.opponent(),
            slot: ds.0,
        },
        AttackTarget::Leader => TargetOpt::Leader {
            player: me.opponent(),
        },
    });
    state.combat_defender_id = match target {
        AttackTarget::Slot(ds) => state.field_inst(me.opponent(), ds.0).map(|c| c.id),
        AttackTarget::Leader => None,
    };
    raise_when(
        db,
        state,
        me,
        EventName::AllyFollowerAttacks,
        Some(&att),
        me,
    );
    raise_when(
        db,
        state,
        me.opponent(),
        EventName::EnemyFollowerAttacks,
        Some(&att),
        me,
    );
    // Keep attack-target flags through Strike (Giada `op: if`, Lu Woh
    // `attackingLeader`) until AfterCombat. Verdilia already evaluated
    // `attackingFollower` on AllyFollowerAttacks.
    // Strike / Clash before damage — rulebook Combat Timing
    queue_combat_triggers(db, state, me, attacker.0, target);
    let defender_id = match target {
        AttackTarget::Slot(ds) => state.field_inst(me.opponent(), ds.0).map(|c| c.id),
        AttackTarget::Leader => None,
    };
    state
        .pending_work
        .push(WorkFrame::Aftermath(Aftermath::AfterCombat {
            attacker_player: me,
            attacker_id: att.id,
            target,
            defender_id,
            knockback: att.super_evolved,
        }));
    if !old_rules(db) && !state.queue.is_empty() {
        // Rulebook "Combat Timing Specifics": the whole Strike / Clash wave, then the knockback
        // for a target it killed, then the Last Words it raised, then combat damage.
        state
            .pending_work
            .push(WorkFrame::Aftermath(Aftermath::AfterStrikes));
        join_queue(db, state, 0);
        drain_queue(db, state, events)?;
    }
    Ok(())
}

fn queue_combat_triggers(
    db: &CardDb,
    state: &mut State,
    me: PlayerId,
    slot: u8,
    target: AttackTarget,
) {
    let Some(att) = state.field_inst(me, slot).cloned() else {
        return;
    };
    let vs_follower = matches!(target, AttackTarget::Slot(_));
    enqueue_card_triggers(db, state, me, att.id, TriggerTag::Strike, 4);
    if vs_follower {
        enqueue_card_triggers(db, state, me, att.id, TriggerTag::FollowerStrike, 4);
        enqueue_card_triggers(db, state, me, att.id, TriggerTag::Clash, 4);
        if let AttackTarget::Slot(ds) = target {
            if let Some(def) = state.field_inst(me.opponent(), ds.0).cloned() {
                enqueue_card_triggers(db, state, me.opponent(), def.id, TriggerTag::Clash, 6);
            }
        }
    }
}

fn apply_evolve_action(
    db: &CardDb,
    state: &mut State,
    who: PlayerId,
    slot: Slot,
    supered: bool,
    granted: bool,
    events: &mut Vec<Event>,
) -> Result<(), Illegal> {
    let Some(inst) = state.field_inst_mut(who, slot.0) else {
        // Effect-evolve of a missing slot (compact after banish, or the
        // entering follower already left) is a skip, like an already-evolved
        // target. A player EP/SEP click of an empty slot is illegal.
        if granted {
            return Ok(());
        }
        return Err(Illegal::NotLegal);
    };
    // Glossary Evolution / owner 2026-09-10: an evolved follower can't be
    // evolved again (including EP then SEP, and an effect-evolve).
    // Effect-evolve of an already-evolved follower is skipped (Camiscilla /
    // Substandard). A player EP/SEP evolve of one is illegal.
    if inst.evolved {
        if granted {
            return Ok(());
        }
        return Err(Illegal::NotLegal);
    }
    if !granted {
        if supered {
            state.player_mut(who).sep -= 1;
        } else {
            state.player_mut(who).ep -= 1;
        }
        state.player_mut(who).evolved_this_turn = true;
    }
    // EP, SEP or effect — `docs/trace-format.md` evolves_used.
    state.player_mut(who).evolves_used += 1;
    let Some(inst) = state.field_inst_mut(who, slot.0) else {
        return Err(Illegal::NotLegal);
    };
    inst.evolved = true;
    inst.super_evolved = inst.super_evolved || supered;
    let (da, dd) = if supered { (3, 3) } else { (2, 2) };
    inst.attack += da;
    inst.defense += dd;
    inst.max_defense += dd;
    // evolving lifts summoning sickness for follower attacks
    inst.flags.summoning_sick = inst.flags.summoning_sick && !inst.is_storm();
    events.push(Event::Evolve {
        slot,
        super_evolve: supered,
        granted,
    });
    let id = inst.id;
    let card_id = inst.card;
    let Ok(card) = db.card(card_id) else {
        return Ok(());
    };
    let src = SourceRef::Field { player: who, id };
    let fx = {
        let live = state.field_inst(who, slot.0);
        // Official FAQ: "Super-Evolve:" needs super-evolution points, as "Evolve:" needs either
        // kind of points, and a follower that has lost all abilities has none of them.
        // Recording switch: an ability that super-evolved the follower set off "Super-Evolve:",
        // and lost abilities still worked here.
        let old = old_rules(db);
        let by_points = !granted || old;
        let when_ok = |a: &Ability| {
            if let Some(inst) = live {
                if !old && !inst.statics.printed_tags.contains(a.snapshot_tag()) {
                    return false;
                }
                if static_suppresses_tag(db, state, inst, who, a.tag()) {
                    return false;
                }
            }
            a.when_cond()
                .map(|c| eval_cond(db, state, who, Some(src), c))
                .unwrap_or(true)
        };
        let replace = card.abilities().iter().any(|a| a.replaces_evolve());
        let mut fx = Vec::new();
        if supered && replace && by_points {
            for a in card.abilities() {
                if matches!(a, Ability::SuperEvolve { .. }) && when_ok(a) {
                    fx.extend(a.effects().iter().cloned());
                }
            }
        } else {
            if !granted {
                for a in card.abilities() {
                    if matches!(a, Ability::Evolve { .. }) && when_ok(a) {
                        fx.extend(a.effects().iter().cloned());
                    }
                }
            }
            for a in card.abilities() {
                if matches!(a, Ability::AnyEvolve { .. }) && when_ok(a) {
                    fx.extend(a.effects().iter().cloned());
                }
            }
            if supered {
                for a in card.abilities() {
                    let printed = match a {
                        Ability::SuperEvolve { .. } => by_points,
                        Ability::AnySuperEvolve { .. } => true,
                        _ => false,
                    };
                    if printed && when_ok(a) {
                        fx.extend(a.effects().iter().cloned());
                    }
                }
            }
        }
        Effects::from(fx)
    };
    // Skybound Art gauge = current turn number + evolves/boosts stored on the
    // instance (rulebook). Evolves while a copy is in hand increment that
    // copy's stored bonus; turn number is added at evaluation so M1 snapshots
    // (no Skybound cards) stay at the omitted-zero the old traces emit.
    for h in &mut state.player_mut(who).hand {
        if card_tracks_skybound(db, h.card) {
            h.skybound += 1;
        }
    }
    // E37: push the evolving follower's Evolve/Super-Evolve list first so it
    // sits under the reaction wave (pending_work is LIFO). Then raise
    // when-triggers and flush them on top — Faith/crests and other cards'
    // `when ally_evolve` drain before the Evolve: list starts. Reactions
    // raised *during* that list still wait (A2 / play-sequence E34).
    let inside_an_ability = granted && !old_rules(db);
    if inside_an_ability {
        // Evolved by an ability: "when this follower evolves" waits for that ability to finish,
        // like every other reaction to it.
        if !fx.is_empty() {
            state.queue.push(QueuedTrigger {
                category: if who == state.active { 4 } else { 6 },
                entry: slot.0 as u32,
                printed_order: 0,
                controller: who,
                source: src,
                tag: TriggerTag::AnyEvolve,
                effects: fx,
                subject: None,
                subject_id: None,
            });
        }
    } else {
        push_effects(state, who, src, fx);
    }
    if let Some(evolved) = state.field_inst(who, slot.0).cloned() {
        // E56: the +2/+2 or +3/+3 of evolving is "given + attack or defense" like any other.
        if !before_e56(db) {
            raise_when(db, state, who, EventName::SelfBuffedUp, Some(&evolved), who);
        }
        raise_when(db, state, who, EventName::AllyEvolve, Some(&evolved), who);
        if supered {
            raise_when(
                db,
                state,
                who,
                EventName::AllySuperEvolve,
                Some(&evolved),
                who,
            );
        }
    }
    if inside_an_ability {
        return Ok(());
    }
    join_queue(db, state, 0);
    drain_queue(db, state, events)?;
    Ok(())
}

fn apply_engage(
    db: &CardDb,
    state: &mut State,
    slot: Slot,
    events: &mut Vec<Event>,
) -> Result<(), Illegal> {
    let me = state.active;
    let Some(inst) = state.field_inst(me, slot.0).cloned() else {
        return Err(Illegal::NotLegal);
    };
    let card = db.card(inst.card).map_err(|_| Illegal::NotLegal)?;
    let (cost, sacrifice, fx) = form_abilities(db, card, &inst)
        .iter()
        .find_map(|a| match a {
            Ability::Engage {
                cost,
                sacrifice,
                effects,
                ..
            } => Some((*cost, *sacrifice, effects.clone())),
            _ => None,
        })
        .ok_or(Illegal::NotLegal)?;
    state.player_mut(me).spend_pp(cost);
    if let Some(f) = state.field_inst_mut(me, slot.0) {
        f.flags.engaged_this_turn = true;
    }
    // Per-player Engage history (Clue / "Engaged an amulet this turn").
    // Order: raise ally_engage reactions, then Engage body — leave as-is
    // (reactions before body; play reactions were fixed separately).
    if inst.kind == CardKind::Amulet {
        state.player_mut(me).engaged_amulet_this_turn = true;
        if inst.is_clue() {
            state.player_mut(me).engaged_clue_amulet_this_turn = true;
        }
    }
    raise_when(db, state, me, EventName::AllyEngage, Some(&inst), me);
    let src = SourceRef::Field {
        player: me,
        id: inst.id,
    };
    if !static_suppresses_tag(db, state, &inst, me, TriggerTag::Engage) {
        push_effects(state, me, src, fx);
    }
    if sacrifice {
        // Engage self-sacrifice is destruction — 2026-09-09
        destroy_slot(db, state, me, slot.0, false, events)?;
    }
    Ok(())
}

fn apply_fuse_start(
    db: &CardDb,
    state: &mut State,
    host: u8,
    events: &mut Vec<Event>,
) -> Result<(), Illegal> {
    let me = state.active;
    let inst = state
        .player(me)
        .hand
        .get(host as usize)
        .cloned()
        .ok_or(Illegal::NotLegal)?;
    let card = db.card(inst.card).map_err(|_| Illegal::NotLegal)?;
    let fuse = card.fuse().ok_or(Illegal::NotLegal)?;
    let options = fuse_partner_indices(db, state, me, host as usize, fuse);
    state.phase = Phase::Choice {
        player: me,
        node: ChoiceNode::FusePartners {
            host,
            options,
            picked: Vec::new(),
        },
    };
    events.push(Event::ChoiceOffered {
        player: me,
        node: state.phase_node(),
    });
    Ok(())
}

impl State {
    fn phase_node(&self) -> ChoiceNode {
        match &self.phase {
            Phase::Choice { node, .. } => node.clone(),
            _ => ChoiceNode::Modes {
                options: vec![],
                pending: PendingChoice {
                    kind: PendingKind::ModeSelect,
                    remaining: 1,
                },
                picked: vec![],
            },
        }
    }
}

fn apply_choose(
    db: &CardDb,
    state: &mut State,
    i: u8,
    events: &mut Vec<Event>,
) -> Result<(), Illegal> {
    let Phase::Choice { player, node } = state.phase.clone() else {
        return Err(Illegal::NotLegal);
    };
    match node {
        ChoiceNode::FusePartners {
            host,
            options,
            mut picked,
        } => {
            let idx = lowest_unpicked_fuse_index(db, state, player, &options, &picked, i as usize);
            let Some(&pos) = options.get(idx) else {
                return Err(Illegal::NotLegal);
            };
            if picked.contains(&pos) {
                return Err(Illegal::NotLegal);
            }
            picked.push(pos);
            state.phase = Phase::Choice {
                player,
                node: ChoiceNode::FusePartners {
                    host,
                    options,
                    picked,
                },
            };
        }
        ChoiceNode::Modes {
            options,
            pending,
            mut picked,
        } => {
            let idx = options.get(i as usize).copied().ok_or(Illegal::NotLegal)?;
            if picked.contains(&idx) {
                return Err(Illegal::NotLegal);
            }
            picked.push(idx);
            let left = pending.remaining.saturating_sub(1);
            if left > 0 {
                let remain: Vec<u8> = options
                    .iter()
                    .copied()
                    .filter(|o| !picked.contains(o))
                    .collect();
                state.phase = Phase::Choice {
                    player,
                    node: ChoiceNode::Modes {
                        options: remain,
                        pending: PendingChoice {
                            kind: pending.kind,
                            remaining: left,
                        },
                        picked,
                    },
                };
            } else {
                if pending.kind == PendingKind::PlaySelect {
                    picked.sort_unstable();
                    complete_play_pick(db, state, player, PlayCapture::Modes(picked), events)?;
                } else {
                    state.phase = Phase::Main;
                    picked.sort_unstable();
                    resume_modes(db, state, player, &picked, pending, events)?;
                }
            }
        }
        ChoiceNode::Targets { options, pending } => {
            // `choose {card}`: by content, lowest-position copy (E30). A
            // later equal copy is the same card; snap to the first so
            // arena-trace → arena-replay keeps hand order.
            let idx = lowest_hand_copy_index(db, state, &options, i as usize);
            let opt = options.get(idx).cloned().ok_or(Illegal::NotLegal)?;
            if pending.kind == PendingKind::PlaySelect {
                let cap = capture_play_target(state, opt.clone());
                let left = pending.remaining.saturating_sub(1);
                if left > 0 {
                    reopen_play_target_pick(db, state, player, cap, pending, events)?;
                } else {
                    let cap = finalize_play_step_capture(state, cap)?;
                    complete_play_pick(db, state, player, cap, events)?;
                }
            } else {
                state.phase = Phase::Main;
                resume_target(db, state, player, opt, pending, events)?;
            }
        }
        ChoiceNode::Cards { options, pending } => {
            let card = options.get(i as usize).copied().ok_or(Illegal::NotLegal)?;
            if pending.kind == PendingKind::PlaySelect {
                let cap = capture_play_target(state, TargetOpt::Card(card));
                let left = pending.remaining.saturating_sub(1);
                if left > 0 {
                    reopen_play_target_pick(db, state, player, cap, pending, events)?;
                } else {
                    let cap = finalize_play_step_capture(state, cap)?;
                    complete_play_pick(db, state, player, cap, events)?;
                }
            } else {
                state.phase = Phase::Main;
                resume_target(db, state, player, TargetOpt::Card(card), pending, events)?;
            }
        }
        ChoiceNode::MultiPick {
            options,
            mut picked,
            pending,
        } => {
            if (i as usize) >= options.len() && !picked.contains(&i) {
                return Err(Illegal::NotLegal);
            }
            if let Some(p) = picked.iter().position(|&x| x == i) {
                picked.remove(p);
            } else {
                picked.push(i);
            }
            state.phase = Phase::Choice {
                player,
                node: ChoiceNode::MultiPick {
                    options,
                    picked,
                    pending,
                },
            };
        }
    }
    Ok(())
}

/// Is the card at `pos` a copy that `choose` treats as the same one? Equal in everything but the
/// id (E54); under the recording switch every card with the same card id.
fn same_copy(db: &CardDb, state: &State, player: PlayerId, pos: u8, wanted: u8) -> bool {
    let hand = &state.player(player).hand;
    let (Some(a), Some(b)) = (hand.get(pos as usize), hand.get(wanted as usize)) else {
        return false;
    };
    a.card == b.card && (old_rules(db) || same_content(a, b))
}

/// Equal copies share one name (`{card}`, or `{card, hand_pos}`), and that name means the first of
/// them. A live Choose(n) that points at a later one is snapped to it, so `arena-replay` of the
/// recorded choice agrees with apply (E30, E54).
fn lowest_hand_copy_index(db: &CardDb, state: &State, options: &[TargetOpt], i: usize) -> usize {
    let Some(TargetOpt::Hand { player, pos }) = options.get(i) else {
        return i;
    };
    options
        .iter()
        .position(|o| {
            matches!(o, TargetOpt::Hand { player: p, pos: at }
                if p == player && same_copy(db, state, *player, *at, *pos))
        })
        .unwrap_or(i)
}

/// Fuse partners: a second choice of the same card takes the next unpicked
/// copy so two Missiles (or two Ticos) can be fused together.
fn lowest_unpicked_fuse_index(
    db: &CardDb,
    state: &State,
    player: PlayerId,
    options: &[u8],
    picked: &[u8],
    i: usize,
) -> usize {
    let Some(&pos) = options.get(i) else {
        return i;
    };
    options
        .iter()
        .position(|p| !picked.contains(p) && same_copy(db, state, player, *p, pos))
        .unwrap_or(i)
}

fn apply_confirm(db: &CardDb, state: &mut State, events: &mut Vec<Event>) -> Result<(), Illegal> {
    let Phase::Choice { player, node } = state.phase.clone() else {
        return Err(Illegal::NotLegal);
    };
    match node {
        ChoiceNode::FusePartners { host, picked, .. } => {
            state.phase = Phase::Main;
            commit_fuse(db, state, player, host, &picked, events)?;
        }
        ChoiceNode::MultiPick {
            options,
            picked,
            pending,
        } => {
            state.phase = Phase::Main;
            for i in picked {
                if let Some(opt) = options.get(i as usize).cloned() {
                    resume_target(db, state, player, opt, pending.clone(), events)?;
                }
            }
        }
        _ => return Err(Illegal::NotLegal),
    }
    Ok(())
}

fn commit_fuse(
    db: &CardDb,
    state: &mut State,
    me: PlayerId,
    host: u8,
    picked: &[u8],
    events: &mut Vec<Event>,
) -> Result<(), Illegal> {
    if picked.is_empty() {
        return Err(Illegal::NotLegal);
    }
    let mut partners = Vec::new();
    let mut partner_ids = Vec::new();
    let mut partner_was_amulet = Vec::new();
    let mut total_cost = 0;
    let mut sorted: Vec<u8> = picked.to_vec();
    sorted.sort_by(|a, b| b.cmp(a));
    for pos in sorted {
        if (pos as usize) < state.player(me).hand.len() && pos != host {
            let inst = state.player_mut(me).hand.remove(pos as usize);
            total_cost += inst.cost;
            partner_ids.push(inst.card);
            partner_was_amulet.push(inst.kind == CardKind::Amulet);
            partners.push(inst);
        }
    }
    let host_pos = if host as usize >= state.player(me).hand.len() {
        // host index may have shifted; find by... we stored host before removals.
        // Recalc: we removed from the right, so host shifts down for each removed > host?
        // We removed descending, so indices < host stay, indices > host shift -1 each greater.
        let shift = picked.iter().filter(|&&p| p < host).count();
        host as usize - shift
    } else {
        let shift = picked.iter().filter(|&&p| p < host).count();
        host as usize - shift
    };
    if host_pos >= state.player(me).hand.len() {
        return Err(Illegal::NotLegal);
    }
    let host_card = state.player(me).hand[host_pos].card;
    let card = db.card(host_card).map_err(|_| Illegal::NotLegal)?;
    events.push(Event::Fuse {
        host: host_card,
        partners: partner_ids.clone(),
    });
    // partners banished — ruling 2026-09-02
    for inst in partners {
        state.note_public_removal(me, inst.card);
        state.note_hidden_removal(me, inst.id, inst.card);
        state.player_mut(me).banished.push(inst);
    }
    if let Some(h) = state.player_mut(me).hand.get_mut(host_pos) {
        h.flags.was_fused = true;
        h.flags.fused_this_turn = true;
        for pid in &partner_ids {
            if !h.flags.fused_kinds.contains(pid) {
                h.flags.fused_kinds.push(*pid);
            }
        }
    }
    if let Some(fuse) = card.fuse() {
        if let Some(recipes) = &fuse.recipes {
            let kinds = state.player(me).hand[host_pos].flags.fused_kinds.clone();
            for rec in recipes {
                let cost_ok = rec.cost_total.map(|n| total_cost == n).unwrap_or(true)
                    && rec.cost_total_gte.map(|n| total_cost >= n).unwrap_or(true);
                let req_ok = rec
                    .requires
                    .as_ref()
                    .map(|req| req.iter().all(|r| kinds.contains(r)))
                    .unwrap_or(true);
                if cost_ok && req_ok {
                    if let FuseResult::Transform { transform_into } = rec.result {
                        if let Ok(newc) = db.require_supported(transform_into) {
                            let mut neu =
                                CardInstance::from_card(newc, state.player(me).hand[host_pos].id);
                            // Transform is a new card: fresh fuse budget and empty
                            // β/γ memory (α itself starts empty). Keep was_fused.
                            // Ruling 2026-09-06 / 2026-08-29.
                            neu.flags.was_fused = true;
                            state.player_mut(me).hand[host_pos] = neu;
                            events.push(Event::Transform {
                                slot: Slot(0),
                                into: transform_into,
                            });
                        }
                    }
                    break;
                }
            }
        }
    }
    // "Whenever you Fuse to this card" fires on the host that was fused to
    // (Sephie 10934110: spend 2 PP, summon Obsessed Test Subject). The
    // abilities are those printed on the pre-transform host; the instance
    // id is kept across a recipe transform.
    let host_id = state.player(me).hand[host_pos].id;
    let src = SourceRef::Hand {
        player: me,
        id: host_id,
    };
    if let Ok(card) = db.card(host_card) {
        let mut fx = Vec::new();
        for a in card.abilities() {
            if !matches!(a, Ability::Fused { .. }) {
                continue;
            }
            if let Some(h) = state.player(me).hand.iter().find(|c| c.id == host_id) {
                if static_suppresses_tag(db, state, h, me, TriggerTag::Fused) {
                    continue;
                }
            }
            if let Some(cond) = a.when_cond() {
                if !eval_cond(db, state, me, Some(src), cond) {
                    continue;
                }
            }
            fx.extend(a.effects().iter().cloned());
        }
        push_effects(state, me, src, Effects::from(fx));
    }
    // Fuse reactions fire after the host's own `on: fused` abilities.
    let host_inst = state
        .player(me)
        .hand
        .iter()
        .find(|c| c.id == host_id)
        .cloned();
    if let Some(ref host_ci) = host_inst {
        raise_when(db, state, me, EventName::AllyFuse, Some(host_ci), me);
        let amulet_count = partner_was_amulet.iter().filter(|&&b| b).count();
        if amulet_count > 0 {
            if FUSE_AMULET_TRIGGERS_ONCE_PER_ACTION {
                raise_when(db, state, me, EventName::AllyFuseAmulet, Some(host_ci), me);
            } else {
                for _ in 0..amulet_count {
                    raise_when(db, state, me, EventName::AllyFuseAmulet, Some(host_ci), me);
                }
            }
        }
    }
    Ok(())
}

fn resume_modes(
    db: &CardDb,
    state: &mut State,
    _player: PlayerId,
    idxs: &[u8],
    _pending: PendingChoice,
    _events: &mut [Event],
) -> Result<(), Illegal> {
    if let Some(WorkFrame::Effects {
        controller,
        source,
        effects,
        index,
        subject,
        subject_id,
        e40,
    }) = state.pending_work.pop()
    {
        restore_event_subject(state, subject.clone(), subject_id);
        if matches!(effects.get(index), Some(Effect::Choose { .. })) {
            if let Some(opts) = resolve_choose_options(db, state, source, &effects[index]) {
                let rest = effects.without(index);
                push_work(state, controller, source, rest, index, subject.clone(), e40);
                // LIFO: push later-listed last so they resolve in listed order.
                for &idx in idxs.iter().rev() {
                    if let Some(opt) = opts.get(idx as usize) {
                        push_effects(state, controller, source, opt.effects.clone());
                    }
                }
            }
        } else {
            push_work(
                state,
                controller,
                source,
                effects,
                index,
                subject.clone(),
                e40,
            );
        }
    }
    let _ = db;
    Ok(())
}

fn resume_target(
    db: &CardDb,
    state: &mut State,
    player: PlayerId,
    opt: TargetOpt,
    pending: PendingChoice,
    events: &mut Vec<Event>,
) -> Result<(), Illegal> {
    if let Some(WorkFrame::Effects {
        controller,
        source,
        effects,
        index,
        subject,
        subject_id,
        e40,
    }) = state.pending_work.pop()
    {
        restore_event_subject(state, subject.clone(), subject_id);
        if index < effects.len() {
            let e = &effects[index];
            apply_effect_with_targets(db, state, controller, source, e, &[opt], events)?;
            let left = pending.remaining.saturating_sub(1);
            if left > 0 {
                state.bind_append = true;
                if let Some(ChoiceNode::Targets { mut options, .. }) =
                    effect_choice_node_ex(db, state, controller, source, e, false)
                {
                    if let Some(name) = e.as_bind() {
                        if let Some(refs) = state.bindings.get(name) {
                            options.retain(|t| {
                                opt_to_bound(state, t).is_none_or(|r| !refs.contains(&r))
                            });
                        }
                    }
                    gate_only_selectable(state, controller, &mut options);
                    if !options.is_empty() {
                        push_work(
                            state,
                            controller,
                            source,
                            effects.clone(),
                            index,
                            subject.clone(),
                            e40,
                        );
                        state.phase = Phase::Choice {
                            player,
                            node: ChoiceNode::Targets {
                                options: options.clone(),
                                pending: PendingChoice {
                                    kind: pending.kind,
                                    remaining: left,
                                },
                            },
                        };
                        events.push(Event::ChoiceOffered {
                            player,
                            node: state.phase_node(),
                        });
                        return Ok(());
                    }
                }
            }
            state.bind_append = false;
            if index + 1 < effects.len() {
                push_work(
                    state,
                    controller,
                    source,
                    effects,
                    index + 1,
                    state.event_subject.clone(),
                    e40,
                );
            }
        }
    }
    let _ = player;
    Ok(())
}

fn apply_end_turn(db: &CardDb, state: &mut State, events: &mut Vec<Event>) -> Result<(), Illegal> {
    let me = state.active;
    {
        let unspent = state.player(me).usable_pp();
        let pp_max = state.player(me).pp_max;
        let board_full = state.player(me).field_count() >= FIELD_SIZE;
        state.player_mut(me).turn_ends.push(TurnEnd {
            unspent,
            pp_max,
            board_full,
        });
    }
    events.push(Event::TurnEnd { player: me });
    // two-phase end sequence — rulebook Start-of-Turn and End-of-Turn Sequences
    queue_turn_boundary(db, state, me, false);
    state
        .pending_work
        .push(WorkFrame::Aftermath(Aftermath::ContinueTurnEnd { step: 7 }));
    Ok(())
}

fn begin_turn(state: &mut State, who: PlayerId, events: &mut Vec<Event>) -> Result<(), Illegal> {
    state.active = who;
    state.phase = Phase::Main;
    // "This turn" = the current turn: clear Engage history for both players.
    for p in &mut state.players {
        p.engaged_amulet_this_turn = false;
        p.engaged_clue_amulet_this_turn = false;
        p.leader_taken_damage_this_turn = false;
    }
    let turn = {
        let p = state.player_mut(who);
        p.turns_taken += 1;
        if p.turns_taken == 6 {
            p.bonus_pp.early_charge = false;
        }
        if p.pp_max < PP_CAP {
            p.pp_max += 1;
        }
        p.pp = p.pp_max;
        p.bonus_pp.active = false;
        p.bonus_pp.locked = false;
        p.combo = 0;
        p.evolved_this_turn = false;
        p.played_this_turn.clear();
        p.attacked_leader_last_turn = p.attacked_leader_this_turn;
        p.attacked_leader_this_turn = false;
        for slot in p.field.iter_mut().flatten() {
            slot.flags.engaged_this_turn = false;
            slot.flags.attacked_this_turn = false;
            slot.flags.attacks_left = slot.traits.attacks_per_turn.unwrap_or(1);
            slot.flags.summoning_sick = false;
            slot.once_used.clear();
        }
        for c in &mut p.crests {
            c.once_used.clear();
        }
        for h in &mut p.hand {
            h.flags.fused_this_turn = false;
            h.once_used.clear();
        }
        p.turns_taken
    };
    state.turn = turn;
    state.rng.next_turn(turn, who == PlayerId::B);
    events.push(Event::TurnStart { player: who, turn });
    Ok(())
}

fn start_turn_full(
    db: &CardDb,
    state: &mut State,
    who: PlayerId,
    events: &mut Vec<Event>,
) -> Result<(), Illegal> {
    begin_turn(state, who, events)?;
    let draw = WorkFrame::Aftermath(Aftermath::ContinueTurnStart { step: 8 });
    if old_rules(db) {
        queue_turn_start_as_recorded(db, state, who, events);
        state.pending_work.push(draw);
        return Ok(());
    }
    state.pending_work.push(draw);
    // One wave: crests, their Countdowns, field cards, the Countdowns of amulets, the opponent's
    // cards, Invokes. Last Words of crests and amulets whose Countdown ends wait for it, then
    // resolve together with everything else the wave raised, before the draw (official FAQ:
    // Sandalphon + Serene Sanctuary and Slaus + Serene Sanctuary; Japanese spec, turn start).
    queue_turn_boundary(db, state, who, true);
    join_queue(db, state, 0);
    let mut wave = std::mem::take(&mut state.queue);
    let own_field = wave.partition_point(|t| t.category <= 3);
    let mut field = wave.split_off(own_field);
    let rest = field.split_off(field.partition_point(|t| t.category <= 4));
    let saved = std::mem::take(&mut state.bindings);
    let work = &mut state.pending_work;
    work.push(WorkFrame::Aftermath(Aftermath::RestoreBindings(saved)));
    push_triggers(db, state, rest);
    let work = &mut state.pending_work;
    work.push(WorkFrame::Aftermath(Aftermath::Countdown { crests: false }));
    push_triggers(db, state, field);
    let work = &mut state.pending_work;
    work.push(WorkFrame::Aftermath(Aftermath::Countdown { crests: true }));
    push_triggers(db, state, wave);
    Ok(())
}

fn queue_turn_boundary(db: &CardDb, state: &mut State, whose_turn: PlayerId, start: bool) {
    // One Invoke copy per card id per boundary window (official glossary).
    if start {
        state.invoked_ids.clear();
        state.crest_step2_lost.clear();
    }
    // crests before board; owner-scoped — ruling 2026-08-31
    let own = whose_turn;
    let opp = whose_turn.opponent();
    enqueue_boundary(db, state, own, true, Whose::Own, 3, start);
    enqueue_boundary(db, state, own, false, Whose::Own, 4, start);
    enqueue_boundary(db, state, opp, true, Whose::Opponent, 5, start);
    enqueue_boundary(db, state, opp, false, Whose::Opponent, 6, start);
}

/// Recording switch: Countdowns advanced while the abilities were being queued, amulet Last Words
/// resolved among them by board slot and crest Last Words only after the turn's draw. With
/// `crest_countdown_before_start_triggers`, crest Countdowns even advanced before crest
/// start-of-turn triggers were queued (Slaus fired twice).
fn queue_turn_start_as_recorded(
    db: &CardDb,
    state: &mut State,
    own: PlayerId,
    events: &mut Vec<Event>,
) {
    state.invoked_ids.clear();
    state.crest_step2_lost.clear();
    let opp = own.opponent();
    if db.as_recorded.crest_countdown_before_start_triggers {
        tick_crests(db, state, own, false, events);
        enqueue_boundary(db, state, own, true, Whose::Own, 3, true);
    } else {
        enqueue_boundary(db, state, own, true, Whose::Own, 3, true);
        tick_crests(db, state, own, true, events);
    }
    tick_amulets(db, state, own);
    enqueue_boundary(db, state, own, false, Whose::Own, 4, true);
    enqueue_boundary(db, state, opp, true, Whose::Opponent, 5, true);
    enqueue_boundary(db, state, opp, false, Whose::Opponent, 6, true);
}

/// Advance crest Countdowns. When `retain_for_step2`, crests that hit 0 **and**
/// have a start-of-turn trigger queued this step are moved to
/// `crest_step2_lost` so that trigger still resolves (rulebook step 2 / Slaus).
/// Last-Words-only countdown crests (and the recording-switch path) expire via
/// `expire_crest` with discarded events — same as `main`.
fn tick_crests(
    db: &CardDb,
    state: &mut State,
    who: PlayerId,
    retain_for_step2: bool,
    events: &mut Vec<Event>,
) {
    let mut doomed = Vec::new();
    for c in state.player_mut(who).crests.iter_mut() {
        if let Some(cd) = c.countdown.as_mut() {
            *cd -= 1;
            if *cd <= 0 {
                doomed.push((c.granted_order, c.id.clone()));
            }
        }
    }
    for (order, id) in doomed {
        if retain_for_step2 && crest_has_start_of_turn(db, &id) {
            let _ = expire_crest_step2(db, state, who, order, events);
        } else {
            // Discard CrestRemove at turn start — main discarded via `&mut Vec::new()`.
            let _ = expire_crest(db, state, who, order, &mut Vec::new());
        }
    }
}

fn crest_has_start_of_turn(db: &CardDb, id: &str) -> bool {
    let Ok(def) = db.crest(id) else {
        return false;
    };
    def.abilities()
        .iter()
        .any(|a| matches!(a, Ability::StartOfTurn { .. }))
}

/// Turn-start step 2 Countdown expiry for a crest that had a start-of-turn
/// trigger queued this step: leave the board, keep the instance in
/// `crest_step2_lost` for already-queued SoT / choose_used, queue Last Words.
fn expire_crest_step2(
    db: &CardDb,
    state: &mut State,
    who: PlayerId,
    order: u32,
    events: &mut Vec<Event>,
) -> Result<(), Illegal> {
    let crests = &mut state.player_mut(who).crests;
    let Some(i) = crests.iter().position(|c| c.granted_order == order) else {
        return Ok(());
    };
    let c = crests.remove(i);
    events.push(Event::CrestRemove {
        player: who,
        id: c.id.clone(),
    });
    events.push(Event::CrestTurnStartCountdownLost {
        player: who,
        id: c.id.clone(),
    });
    crest_ran_out(db, state, who, &c);
    state.crest_step2_lost.push((who, c));
    Ok(())
}

/// Last Words of a crest whose Countdown reached 0 wait in the queue like every other Last Words.
fn crest_ran_out(db: &CardDb, state: &mut State, who: PlayerId, c: &CrestInstance) {
    if !old_rules(db) {
        queue_crest_last_words(db, state, who, c);
        return;
    }
    let src = SourceRef::Crest {
        player: who,
        granted_order: c.granted_order,
    };
    if let Ok(def) = db.crest(&c.id) {
        for a in def.abilities() {
            if matches!(a, Ability::LastWords { .. }) {
                push_effects(state, who, src, a.effects_shared());
            }
        }
    }
}

fn expire_crest(
    db: &CardDb,
    state: &mut State,
    who: PlayerId,
    order: u32,
    events: &mut Vec<Event>,
) -> Result<(), Illegal> {
    let crests = &mut state.player_mut(who).crests;
    let Some(i) = crests.iter().position(|c| c.granted_order == order) else {
        return Ok(());
    };
    let c = crests.remove(i);
    events.push(Event::CrestRemove {
        player: who,
        id: c.id.clone(),
    });
    crest_ran_out(db, state, who, &c);
    Ok(())
}

fn crest_by_order(state: &State, who: PlayerId, granted_order: u32) -> Option<&CrestInstance> {
    state
        .player(who)
        .crests
        .iter()
        .find(|c| c.granted_order == granted_order)
        .or_else(|| {
            state
                .crest_step2_lost
                .iter()
                .find(|(p, c)| *p == who && c.granted_order == granted_order)
                .map(|(_, c)| c)
        })
}

fn crest_by_order_mut(
    state: &mut State,
    who: PlayerId,
    granted_order: u32,
) -> Option<&mut CrestInstance> {
    if let Some(i) = state
        .player(who)
        .crests
        .iter()
        .position(|c| c.granted_order == granted_order)
    {
        return state.player_mut(who).crests.get_mut(i);
    }
    state
        .crest_step2_lost
        .iter_mut()
        .find(|(p, c)| *p == who && c.granted_order == granted_order)
        .map(|(_, c)| c)
}

fn tick_amulets(db: &CardDb, state: &mut State, who: PlayerId) {
    // Countdown advances once at the owner's start of turn — rulebook Countdown.
    // Capture by instance id: destroy_slot compacts, so a later slot index
    // would hit whoever moved in (E29 / same root as E14).
    let mut doomed = Vec::new();
    for c in state.player_mut(who).field.iter_mut().flatten() {
        if let Some(cd) = c.countdown.as_mut() {
            *cd -= 1;
            if *cd <= 0 {
                doomed.push(c.id);
            }
        }
    }
    for id in doomed {
        if let Some(slot) = state.find_field(who, id) {
            let _ = destroy_slot(db, state, who, slot, false, &mut Vec::new());
        }
    }
}

fn enqueue_boundary(
    db: &CardDb,
    state: &mut State,
    who: PlayerId,
    crests: bool,
    whose: Whose,
    cat: u8,
    start: bool,
) {
    // Every ability that triggers at this boundary is collected before any of them resolves.
    // Recording switch: always the printed abilities, never a granted one.
    let old = old_rules(db);
    let mut found: Vec<QueuedTrigger> = Vec::new();
    if crests {
        for c in &state.player(who).crests {
            let Ok(def) = db.crest(&c.id) else { continue };
            let source = SourceRef::Crest {
                player: who,
                granted_order: c.granted_order,
            };
            let granted = if old { &[][..] } else { &c.granted[..] };
            for (ord, a) in def.abilities().iter().chain(granted).enumerate() {
                if ability_boundary(a, whose, start, AbilityZone::Field) {
                    let at = (cat, c.granted_order, ord as u8);
                    found.extend(boundary_trigger(db, state, who, source, a, at));
                }
            }
        }
        state.queue.extend(found);
        return;
    }

    for (si, s) in state.player(who).field.iter().enumerate() {
        let Some(inst) = s else { continue };
        let Ok(card) = db.card(inst.card) else {
            continue;
        };
        let source = SourceRef::Field {
            player: who,
            id: inst.id,
        };
        let printed = form_abilities(db, card, inst);
        let granted = if old { &[][..] } else { &inst.granted[..] };
        for (ord, a) in printed.iter().chain(granted).enumerate() {
            if ability_boundary(a, whose, start, AbilityZone::Field)
                && (old || is_live(printed, inst, ord, a))
            {
                let at = (cat, si as u32, ord as u8);
                found.extend(boundary_trigger(db, state, who, source, a, at));
            }
        }
    }
    let p = state.player(who);
    // Rulebook "Trigger resolution order by source": cards in hand first (1, 2), Invokes last (7, 8;
    // official Q&As Sandalphon + Crest: Titania and Azvaldt + Zerael).
    let (in_hand, in_deck) = match (old, whose) {
        (true, _) => (cat, cat),
        (false, Whose::Own) => (1, 7),
        (false, Whose::Opponent) => (2, 8),
    };
    for (zone, cards, cat) in [
        (AbilityZone::Hand, &p.hand, in_hand),
        (AbilityZone::Deck, &p.deck, in_deck),
    ] {
        if !db.zone_has_boundary(zone, start) {
            continue;
        }
        for (i, inst) in cards.iter().enumerate() {
            let Ok(card) = db.card(inst.card) else {
                continue;
            };
            let source = SourceRef::Hand {
                player: who,
                id: inst.id,
            };
            let printed = card.abilities();
            let granted = if old { &[][..] } else { &inst.granted[..] };
            for (ord, a) in printed.iter().chain(granted).enumerate() {
                if ability_boundary(a, whose, start, zone)
                    && (old || is_live(printed, inst, ord, a))
                {
                    let at = (cat, i as u32, ord as u8);
                    found.extend(boundary_trigger(db, state, who, source, a, at));
                }
            }
        }
    }
    state.queue.extend(found);
}

/// `ord` counts the printed abilities first, then the granted ones. A printed ability is gone after
/// "remove all abilities".
fn is_live(printed: &[Ability], inst: &CardInstance, ord: usize, a: &Ability) -> bool {
    ord >= printed.len() || inst.statics.printed_tags.contains(a.snapshot_tag())
}

/// One turn-boundary ability as a queue item, or `None` if its condition does not hold now.
fn boundary_trigger(
    db: &CardDb,
    state: &State,
    who: PlayerId,
    source: SourceRef,
    a: &Ability,
    (category, entry, printed_order): (u8, u32, u8),
) -> Option<QueuedTrigger> {
    if a.when_cond()
        .is_some_and(|cond| !eval_cond(db, state, who, Some(source), cond))
        || source_tag_suppressed(db, state, source, a.tag())
    {
        return None;
    }
    Some(QueuedTrigger {
        category,
        entry,
        printed_order,
        controller: who,
        source,
        tag: a.tag(),
        effects: checked_now(db, state, who, source, a.effects_shared())?,
        subject: state.event_subject.clone(),
        subject_id: state.event_inst_id,
    })
}

/// "At the end of your turn, if ..." is checked once, when the turn ends (rulebook "State-based
/// condition checking", official FAQ). An `if` that opens the list is that check, so its branch
/// is chosen here. An `if` after another op ("draw a card. Then, if ...") is read when its turn
/// comes.
fn checked_now(
    db: &CardDb,
    state: &State,
    who: PlayerId,
    source: SourceRef,
    effects: Effects,
) -> Option<Effects> {
    if old_rules(db) || !matches!(effects.first(), Some(Effect::If { .. })) {
        return Some(effects);
    }
    let mut out = Vec::new();
    let mut rest = effects.as_slice();
    while let [Effect::If {
        cond,
        then,
        else_effects,
        when,
        ..
    }, tail @ ..] = rest
    {
        rest = tail;
        if when
            .as_ref()
            .is_some_and(|w| !eval_cond(db, state, who, Some(source), w))
        {
            continue;
        }
        let branch = if eval_cond(db, state, who, Some(source), cond) {
            Some(then.clone())
        } else {
            else_effects.clone()
        };
        if let Some(branch) = branch.and_then(|b| checked_now(db, state, who, source, b)) {
            out.extend(branch.to_vec());
        }
    }
    out.extend(rest.iter().cloned());
    (!out.is_empty()).then(|| Effects::from_vec(out))
}

fn ability_boundary(a: &Ability, whose: Whose, start: bool, zone: AbilityZone) -> bool {
    if a.zone() != zone {
        return false;
    }
    match a {
        Ability::StartOfTurn { whose: w, .. } => start && *w == whose,
        Ability::EndOfTurn { whose: w, .. } => !start && *w == whose,
        _ => false,
    }
}

fn enqueue(
    state: &mut State,
    cat: u8,
    entry: u32,
    printed: u8,
    controller: PlayerId,
    source: SourceRef,
    a: &Ability,
) {
    if a.once_per_turn() {
        // checked at fire
    }
    state.queue.push(QueuedTrigger {
        category: cat,
        entry,
        printed_order: printed,
        controller,
        source,
        tag: a.tag(),
        effects: a.effects_shared(),
        subject: state.event_subject.clone(),
        subject_id: state.event_inst_id,
    });
}

fn enqueue_card_triggers(
    db: &CardDb,
    state: &mut State,
    who: PlayerId,
    inst_id: u32,
    tag: TriggerTag,
    cat: u8,
) {
    let Some(slot) = state.find_field(who, inst_id) else {
        return;
    };
    let Some(inst) = state.field_inst(who, slot).cloned() else {
        return;
    };
    let Ok(card) = db.card(inst.card) else { return };
    let n_printed = card.abilities().len();
    for (ord, a) in card
        .abilities()
        .iter()
        .chain(inst.granted.iter())
        .enumerate()
    {
        if a.tag() == tag {
            if static_suppresses_tag(db, state, &inst, who, tag) {
                continue;
            }
            if ord < n_printed && !inst.statics.printed_tags.contains(a.snapshot_tag()) {
                continue;
            }
            if let Some(cond) = a.when_cond() {
                if !eval_cond(
                    db,
                    state,
                    who,
                    Some(SourceRef::Field {
                        player: who,
                        id: inst.id,
                    }),
                    cond,
                ) {
                    continue;
                }
            }
            enqueue(
                state,
                cat,
                slot as u32,
                ord as u8,
                who,
                SourceRef::Field {
                    player: who,
                    id: inst.id,
                },
                a,
            );
        }
    }
}

fn queue_enter_reactions(
    db: &CardDb,
    state: &mut State,
    me: PlayerId,
    _card: CardId,
    inst_id: u32,
    _from_play: bool,
) {
    // The entering card's own ability comes before every reaction to it (official FAQ Yuel &
    // Societte; Japanese spec, step 1). Recording switch: E38, sorted by board age.
    let cat = if old_rules(db) { 4 } else { 0 };
    enqueue_card_triggers(db, state, me, inst_id, TriggerTag::Enter, cat);
}

fn raise_follower_enter(db: &CardDb, state: &mut State, owner: PlayerId, entered: &CardInstance) {
    raise_when(
        db,
        state,
        owner,
        EventName::AllyFollowerEnter,
        Some(entered),
        owner,
    );
    raise_when(
        db,
        state,
        owner.opponent(),
        EventName::EnemyFollowerEnter,
        Some(entered),
        owner,
    );
}

fn subject_target(state: &State, owner: PlayerId, inst: &CardInstance) -> Option<TargetOpt> {
    if let Some(slot) = state.find_field(owner, inst.id) {
        return Some(TargetOpt::Slot {
            player: owner,
            slot,
        });
    }
    state
        .player(owner)
        .hand
        .iter()
        .position(|c| c.id == inst.id)
        .map(|pos| TargetOpt::Hand {
            player: owner,
            pos: pos as u8,
        })
}

/// Re-resolve a stored field `subject` after `compact_field`. Slot indexes
/// move; instance ids do not (Camiscilla `pick: entering` after Bahamut
/// banishes the rest of the board).
fn live_field_subject(
    state: &State,
    subject: Option<TargetOpt>,
    subject_id: Option<u32>,
) -> Option<TargetOpt> {
    if let Some(id) = subject_id {
        let hinted = match &subject {
            Some(TargetOpt::Slot { player, .. }) => Some(*player),
            _ => None,
        };
        let order = match hinted {
            Some(p) => [p, p.opponent()],
            None => PlayerId::ALL,
        };
        for p in order {
            if let Some(slot) = state.find_field(p, id) {
                return Some(TargetOpt::Slot { player: p, slot });
            }
        }
        return None;
    }
    subject
}

fn restore_event_subject(state: &mut State, subject: Option<TargetOpt>, subject_id: Option<u32>) {
    if subject.is_none() && subject_id.is_none() {
        return;
    }
    if subject_id.is_some() {
        state.event_inst_id = subject_id;
    }
    state.event_subject = live_field_subject(state, subject, subject_id);
}

/// Enqueue matching `When` abilities of `observer_side`'s field cards and crests
/// (and hand/deck when `zone` says so). Active side category 4, opponent 6.
fn raise_when(
    db: &CardDb,
    state: &mut State,
    observer_side: PlayerId,
    event: EventName,
    subject: Option<&CardInstance>,
    subject_owner: PlayerId,
) {
    // Nested events (Earth Rite during an enter-triggered `pay`) must not
    // clobber the in-flight list's `pick: entering` (Emperor of Elements).
    let prev_subject = state.event_subject.clone();
    let prev_base = state.event_base_cost;
    let prev_inst = state.event_inst_id;
    if event == EventName::SelfBuffedUp || event == EventName::SelfBanished {
        if let Some(inst) = subject {
            enqueue_when_on(
                db,
                state,
                observer_side,
                event,
                subject,
                Some(inst.id),
                true,
            );
        }
        state.event_subject = prev_subject;
        state.event_base_cost = prev_base;
        state.event_inst_id = prev_inst;
        return;
    }
    if let Some(inst) = subject {
        state.event_base_cost = Some(inst.base_cost);
        state.event_inst_id = Some(inst.id);
        state.event_subject = subject_target(state, subject_owner, inst);
    } else {
        state.event_base_cost = None;
        state.event_inst_id = None;
        state.event_subject = Some(TargetOpt::Leader {
            player: subject_owner,
        });
    }
    enqueue_when_on(db, state, observer_side, event, subject, None, false);
    state.event_subject = prev_subject;
    state.event_base_cost = prev_base;
    state.event_inst_id = prev_inst;
}

struct PendingWhen {
    entry: u32,
    printed: u8,
    source: SourceRef,
    ability: Ability,
    mark_id: Option<u32>,
    /// Crest `granted_order` (not board index).
    mark_crest: Option<u32>,
}

struct WhenScan<'a> {
    db: &'a CardDb,
    observer: PlayerId,
    event: EventName,
    subject: Option<&'a CardInstance>,
}

#[derive(Clone, Copy)]
struct WhenLoc {
    zone: AbilityZone,
    entry: u32,
    source: SourceRef,
    mark_id: Option<u32>,
    /// Crest `granted_order` (not board index).
    mark_crest: Option<u32>,
}

struct WhenCand {
    entry: u32,
    id: u32,
    card: CardId,
}

fn enqueue_when_on(
    db: &CardDb,
    state: &mut State,
    observer_side: PlayerId,
    event: EventName,
    subject: Option<&CardInstance>,
    only_inst: Option<u32>,
    self_buff: bool,
) {
    let mut pending: Vec<PendingWhen> = Vec::new();
    let scan = WhenScan {
        db,
        observer: observer_side,
        event,
        subject,
    };

    let field_cands: Vec<WhenCand> = state
        .player(observer_side)
        .field
        .iter()
        .enumerate()
        .filter_map(|(si, s)| {
            let inst = s.as_ref()?;
            if let Some(id) = only_inst {
                if inst.id != id {
                    return None;
                }
            }
            if inst.granted_whens == 0 && !db.card_has_when(inst.card, event, AbilityZone::Field) {
                return None;
            }
            Some(WhenCand {
                entry: si as u32,
                id: inst.id,
                card: inst.card,
            })
        })
        .collect();

    for cand in &field_cands {
        if self_buff {
            state.event_subject = Some(TargetOpt::Slot {
                player: observer_side,
                slot: cand.entry as u8,
            });
        }
        let (granted, once_when, tags) = {
            let Some(inst) = state
                .player(observer_side)
                .field
                .get(cand.entry as usize)
                .and_then(|s| s.as_ref())
                .filter(|c| c.id == cand.id)
            else {
                continue;
            };
            let granted = if inst.granted_whens > 0 {
                inst.granted.clone()
            } else {
                Vec::new()
            };
            (
                granted,
                inst.once_used.contains(&TriggerTag::When),
                inst.statics.clone(),
            )
        };
        // Self-banished leaves the field before the queue drains — use a
        // Spell source like Last Words so e40 does not drop the trigger.
        let source = if scan.event == EventName::SelfBanished {
            SourceRef::Spell {
                player: observer_side,
                card: cand.card,
            }
        } else {
            SourceRef::Field {
                player: observer_side,
                id: cand.id,
            }
        };
        collect_when_from_abilities(
            &scan,
            state,
            WhenLoc {
                zone: AbilityZone::Field,
                entry: cand.entry,
                source,
                mark_id: Some(cand.id),
                mark_crest: None,
            },
            cand.card,
            &granted,
            once_when,
            Some(&tags.printed_tags),
            &mut pending,
        );
    }

    if only_inst.is_none() {
        let crest_cands: Vec<(usize, String, bool)> = state
            .player(observer_side)
            .crests
            .iter()
            .enumerate()
            .filter(|(_, c)| {
                db.crest_has_when(&c.id, event, AbilityZone::Field) || !c.granted.is_empty()
            })
            .map(|(i, c)| (i, c.id.clone(), !c.granted.is_empty()))
            .collect();
        for (i, id, has_granted) in crest_cands {
            let granted_order = match state.player(observer_side).crests.get(i) {
                Some(c) if c.id == id => c.granted_order,
                _ => continue,
            };
            let once_when = match state.player(observer_side).crests.get(i) {
                Some(c) if c.id == id => c.once_used.contains(&TriggerTag::When),
                _ => continue,
            };
            let Ok(def) = db.crest(&id) else { continue };
            // `entry` stays the board index at enqueue (identity with pre-fix
            // search keys). `SourceRef` / `mark_crest` key by granted_order so
            // a Countdown loss cannot retarget a neighbour.
            collect_when_from_list(
                &scan,
                state,
                def.abilities(),
                0,
                WhenLoc {
                    zone: AbilityZone::Field,
                    entry: i as u32,
                    source: SourceRef::Crest {
                        player: observer_side,
                        granted_order,
                    },
                    mark_id: None,
                    mark_crest: Some(granted_order),
                },
                once_when,
                None,
                &mut pending,
            );
            if has_granted {
                let granted = state
                    .player(observer_side)
                    .crests
                    .get(i)
                    .map(|c| c.granted.clone())
                    .unwrap_or_default();
                collect_when_from_list(
                    &scan,
                    state,
                    &granted,
                    def.abilities().len(),
                    WhenLoc {
                        zone: AbilityZone::Field,
                        entry: i as u32,
                        source: SourceRef::Crest {
                            player: observer_side,
                            granted_order,
                        },
                        mark_id: None,
                        mark_crest: Some(granted_order),
                    },
                    once_when,
                    None,
                    &mut pending,
                );
            }
        }

        if db.zone_has_when(event, AbilityZone::Hand) {
            let hand_cands: Vec<WhenCand> = state
                .player(observer_side)
                .hand
                .iter()
                .enumerate()
                .filter(|(_, h)| {
                    if event == EventName::AllyDraw {
                        if let Some(subj) = subject {
                            if h.id != subj.id {
                                return false;
                            }
                        }
                    }
                    h.granted_whens > 0 || db.card_has_when(h.card, event, AbilityZone::Hand)
                })
                .map(|(hi, h)| WhenCand {
                    entry: hi as u32,
                    id: h.id,
                    card: h.card,
                })
                .collect();
            for cand in hand_cands {
                let (granted, once_when, tags) = {
                    let Some(h) = state
                        .player(observer_side)
                        .hand
                        .iter()
                        .find(|c| c.id == cand.id)
                    else {
                        continue;
                    };
                    let granted = if h.granted_whens > 0 {
                        h.granted.clone()
                    } else {
                        Vec::new()
                    };
                    (
                        granted,
                        h.once_used.contains(&TriggerTag::When),
                        h.statics.clone(),
                    )
                };
                collect_when_from_abilities(
                    &scan,
                    state,
                    WhenLoc {
                        zone: AbilityZone::Hand,
                        entry: cand.entry,
                        source: SourceRef::Hand {
                            player: observer_side,
                            id: cand.id,
                        },
                        mark_id: Some(cand.id),
                        mark_crest: None,
                    },
                    cand.card,
                    &granted,
                    once_when,
                    Some(&tags.printed_tags),
                    &mut pending,
                );
            }
        }

        if db.zone_has_when(event, AbilityZone::Deck) {
            let deck_cands: Vec<WhenCand> = state
                .player(observer_side)
                .deck
                .iter()
                .enumerate()
                .filter(|(_, d)| {
                    d.granted_whens > 0 || db.card_has_when(d.card, event, AbilityZone::Deck)
                })
                .map(|(di, d)| WhenCand {
                    entry: di as u32,
                    id: d.id,
                    card: d.card,
                })
                .collect();
            for cand in deck_cands {
                let (granted, once_when, tags) = {
                    let Some(d) = state
                        .player(observer_side)
                        .deck
                        .iter()
                        .find(|c| c.id == cand.id)
                    else {
                        continue;
                    };
                    let granted = if d.granted_whens > 0 {
                        d.granted.clone()
                    } else {
                        Vec::new()
                    };
                    (
                        granted,
                        d.once_used.contains(&TriggerTag::When),
                        d.statics.clone(),
                    )
                };
                collect_when_from_abilities(
                    &scan,
                    state,
                    WhenLoc {
                        zone: AbilityZone::Deck,
                        entry: cand.entry,
                        source: SourceRef::Hand {
                            player: observer_side,
                            id: cand.id,
                        },
                        mark_id: Some(cand.id),
                        mark_crest: None,
                    },
                    cand.card,
                    &granted,
                    once_when,
                    Some(&tags.printed_tags),
                    &mut pending,
                );
            }
        }
    }

    for PendingWhen {
        entry,
        printed,
        source,
        ability: a,
        mark_id,
        mark_crest,
    } in pending
    {
        if a.once_per_turn() {
            if let Some(id) = mark_id {
                if let Some(slot) = state.find_field(observer_side, id) {
                    if let Some(inst) = state.field_inst_mut(observer_side, slot) {
                        inst.once_used.push(TriggerTag::When);
                    }
                } else if let Some(h) = state
                    .player_mut(observer_side)
                    .hand
                    .iter_mut()
                    .find(|c| c.id == id)
                {
                    h.once_used.push(TriggerTag::When);
                }
            }
            if let Some(order) = mark_crest {
                if let Some(c) = crest_by_order_mut(state, observer_side, order) {
                    c.once_used.push(TriggerTag::When);
                }
            }
        }
        // Crests before board at the same timing (rulebook turn boundaries
        // step 2 vs 3; E37 evolve). Active then opponent.
        let cat = match source {
            SourceRef::Crest { .. } => {
                if observer_side == state.active {
                    3
                } else {
                    5
                }
            }
            _ => {
                if observer_side == state.active {
                    4
                } else {
                    6
                }
            }
        };
        enqueue(state, cat, entry, printed, observer_side, source, &a);
    }
}

#[allow(clippy::too_many_arguments)]
fn collect_when_from_abilities(
    scan: &WhenScan<'_>,
    state: &State,
    loc: WhenLoc,
    card_id: CardId,
    granted: &[Ability],
    once_when: bool,
    printed_tags: Option<&std::collections::BTreeSet<String>>,
    pending: &mut Vec<PendingWhen>,
) {
    let printed = scan.db.card(card_id).map(Card::abilities).unwrap_or(&[]);
    collect_when_from_list(
        scan,
        state,
        printed,
        0,
        loc,
        once_when,
        printed_tags,
        pending,
    );
    if !granted.is_empty() {
        collect_when_from_list(
            scan,
            state,
            granted,
            printed.len(),
            loc,
            once_when,
            None,
            pending,
        );
    }
}

#[allow(clippy::too_many_arguments)]
fn collect_when_from_list(
    scan: &WhenScan<'_>,
    state: &State,
    abilities: &[Ability],
    order_base: usize,
    loc: WhenLoc,
    once_when: bool,
    printed_tags: Option<&std::collections::BTreeSet<String>>,
    pending: &mut Vec<PendingWhen>,
) {
    for (ord, a) in abilities.iter().enumerate() {
        let Ability::When {
            event: ev,
            filter,
            other,
            ..
        } = a
        else {
            continue;
        };
        if let Some(tags) = printed_tags {
            if !tags.contains(a.snapshot_tag()) {
                continue;
            }
        }
        if *ev != scan.event {
            continue;
        }
        // "Whenever another allied follower enters" (Adahime, Gildaria) leaves the bearer out. The
        // same text without "another" includes it: a reanimated Beastmaster Bones is Departed and
        // gives itself Storm. Recording switch: the bearer was always left out.
        if scan.event == EventName::AllyFollowerEnter
            && (*other == Some(true) || old_rules(scan.db))
        {
            if let (Some(subj), SourceRef::Field { id, .. }) = (scan.subject, loc.source) {
                if subj.id == id {
                    continue;
                }
            }
        }
        // Crests default to Field in the schema; treat them as in-play.
        if a.zone() != loc.zone {
            continue;
        }
        if let Some(f) = filter {
            let Some(subj) = scan.subject else { continue };
            if !inst_matches_filter(state, scan.observer, subj, f) {
                continue;
            }
        }
        if let Some(cond) = a.when_cond() {
            if !eval_cond(scan.db, state, scan.observer, Some(loc.source), cond) {
                continue;
            }
        }
        if a.once_per_turn() && once_when {
            continue;
        }
        if source_tag_suppressed(scan.db, state, loc.source, TriggerTag::When) {
            continue;
        }
        pending.push(PendingWhen {
            entry: loc.entry,
            printed: (order_base + ord) as u8,
            source: loc.source,
            ability: a.clone(),
            mark_id: loc.mark_id,
            mark_crest: loc.mark_crest,
        });
    }
}

// =========================================================================
// Quiescence
// =========================================================================

fn drain_until_quiet(
    db: &CardDb,
    state: &mut State,
    events: &mut Vec<Event>,
) -> Result<(), Illegal> {
    let old_order = old_rules(db);
    loop {
        if state.winner.is_some() {
            state.phase = Phase::Terminal;
            return Ok(());
        }
        if matches!(state.phase, Phase::Choice { .. } | Phase::Mulligan { .. }) {
            return Ok(());
        }
        state.bump_step()?;
        // A follower at 0 defense leaves right after the op that killed it. Its Last Words and the
        // reactions to its death join the back of the queue.
        // Recording switches: deaths settled only when nothing else was pending, or (boundary
        // deaths) at the two turn-boundary steps as well.
        if !old_order
            || (!db.as_recorded.turn_passes_before_boundary_deaths
                && matches!(
                    state.pending_work.last(),
                    Some(WorkFrame::Aftermath(
                        Aftermath::ContinueTurnEnd { .. } | Aftermath::ContinueTurnStart { .. }
                    ))
                ))
        {
            let waiting = state.queue.len();
            settle_deaths(db, state, events)?;
            join_queue(db, state, waiting);
        }
        // An ability runs to its end before anything it triggered resolves (rulebook "No stack, but
        // an event queue" and "Effects resolve"; Japanese spec: Soul Predation on Lilim destroys,
        // draws 2, and only then come the Last Words). Triggers of one wave also finish first
        // (E32 / Grimnir).
        // Recording switch E28: the queue drained between two ops of a list.
        if !state.queue.is_empty()
            && !(old_order && next_frame_is_choice_continuation(db, state))
            && next_frame_allows_queue_drain(state, old_order)
        {
            drain_queue(db, state, events)?;
            continue;
        }
        if let Some(frame) = state.pending_work.pop() {
            let waiting = state.queue.len();
            match frame {
                WorkFrame::Effects {
                    controller,
                    source,
                    effects,
                    index,
                    subject,
                    subject_id,
                    e40,
                } => {
                    if e40 && index == 0 && !trigger_source_still_present(state, source) {
                        continue;
                    }
                    restore_event_subject(state, subject, subject_id);
                    resolve_effect_list(
                        db, state, controller, source, effects, index, e40, events,
                    )?;
                }
                WorkFrame::Aftermath(a) => {
                    run_aftermath(db, state, a, events)?;
                }
            }
            join_queue(db, state, waiting);
            continue;
        }
        if old_order {
            settle_deaths(db, state, events)?;
        }
        if state.pending_work.is_empty() && state.queue.is_empty() {
            commit_play_rally(state);
            clear_play_pick_state(state);
            if matches!(state.phase, Phase::Main | Phase::Combat | Phase::End) {
                state.phase = if state.winner.is_some() {
                    Phase::Terminal
                } else {
                    Phase::Main
                };
            }
            return Ok(());
        }
    }
}

/// New triggers join the back of the queue in the order their events happen. Those of one event
/// (one op, one action, one round of deaths) are sorted by the 8 categories, then by board age and
/// printed order.
fn join_queue(db: &CardDb, state: &mut State, waiting: usize) {
    if old_rules(db) {
        return;
    }
    if let Some(new) = state.queue.get_mut(waiting..) {
        new.sort_by_key(|t| (t.category, t.entry, t.printed_order));
    }
}

fn run_aftermath(
    db: &CardDb,
    state: &mut State,
    a: Aftermath,
    events: &mut Vec<Event>,
) -> Result<(), Illegal> {
    match a {
        Aftermath::AfterStrikes => after_strikes(db, state, events),
        Aftermath::AfterCombat {
            attacker_player,
            attacker_id,
            target,
            defender_id,
            knockback: _,
        } => {
            combat_damage(
                db,
                state,
                attacker_player,
                attacker_id,
                target,
                defender_id,
                events,
            )?;
            state.attacking_follower = false;
            state.attack_target_is_leader = false;
            state.combat_opposing = None;
            state.combat_attacker = None;
            state.combat_defender_id = None;
        }
        Aftermath::ContinueTurnEnd { step: 7 } => {
            // until EOT wears off — rulebook end step 7
            expire_eot(db, state, state.active);
            expire_eot(db, state, state.active.opponent());
            expire_until(state, Until::EndOfTurn, state.active);
            commit_bonus_pp(state.player_mut(state.active));
            let next = state.active.opponent();
            start_turn_full(db, state, next, events)?;
        }
        Aftermath::ContinueTurnStart { step: 8 } => {
            // Turn-start queue has resolved; step-2-lost crests are no longer
            // readable (nothing else may see them as present).
            state.crest_step2_lost.clear();
            let who = state.active;
            if let Some(out) = draw_one(db, state, who, None, &[], None)? {
                events.push(Event::Draw {
                    player: who,
                    card: out.card,
                });
                if out.entered_hand {
                    note_draw(db, state, who, out.card);
                } else {
                    events.push(Event::Burn {
                        player: who,
                        card: out.card,
                    });
                }
            }
        }
        Aftermath::Countdown { crests: true } => {
            tick_crests(db, state, state.active, true, events);
        }
        Aftermath::Countdown { crests: false } => tick_amulets(db, state, state.active),
        Aftermath::DrainQueue => drain_queue(db, state, events)?,
        Aftermath::FlushPlayLastWords => flush_play_last_words(db, state, events)?,
        Aftermath::ReleasePlayReactions {
            player,
            played_id,
            items,
        } => {
            let subject = state
                .find_field(player, played_id)
                .map(|slot| TargetOpt::Slot { player, slot });
            let subject_id = Some(played_id);
            // They were triggered by the play, so they come before anything the body raised, but
            // after the played card's own "when this card enters the field".
            let mut raised_by_body = Vec::new();
            if !old_rules(db) {
                raised_by_body = std::mem::take(&mut state.queue);
                let own = SourceRef::Field {
                    player,
                    id: played_id,
                };
                state.queue = raised_by_body
                    .extract_if(.., |t| t.tag == TriggerTag::Enter && t.source == own)
                    .collect();
            }
            let waiting = state.queue.len();
            for t in items {
                state.queue.push(QueuedTrigger {
                    category: t.category,
                    entry: t.entry,
                    printed_order: t.printed_order,
                    controller: t.controller,
                    source: t.source,
                    tag: t.tag,
                    effects: t.effects,
                    subject: subject.clone(),
                    subject_id,
                });
            }
            join_queue(db, state, waiting);
            state.queue.extend(raised_by_body);
            drain_queue(db, state, events)?;
        }
        Aftermath::RestoreBindings(map) => {
            state.bindings = map;
        }
        _ => {}
    }
    Ok(())
}

fn expire_eot(db: &CardDb, state: &mut State, who: PlayerId) {
    for slot in state.player_mut(who).field.iter_mut().flatten() {
        slot.attack -= slot.flags.eot_attack;
        slot.max_defense -= slot.flags.eot_defense;
        slot.defense = slot.defense.min(slot.max_defense);
        slot.flags.eot_attack = 0;
        slot.flags.eot_defense = 0;
        if let Some(c) = slot.flags.eot_cost.take() {
            slot.cost = c;
        }
    }
    let p = state.player_mut(who);
    // A card that went back into the deck this turn loses its temporary cost there as well.
    let in_deck = if old_rules(db) { 0 } else { p.deck.len() };
    for c in p.hand.iter_mut().chain(p.deck.iter_mut().take(in_deck)) {
        if let Some(cost) = c.flags.eot_cost.take() {
            c.cost = cost;
        }
    }
}

fn expire_until(state: &mut State, until: Until, whose_turn_ended: PlayerId) {
    for p in PlayerId::ALL {
        state.player_mut(p).leader_mods.retain(|m| match m.until {
            Some(Until::EndOfTurn) => until != Until::EndOfTurn,
            Some(Until::EndOfOpponentTurn) => {
                !(until == Until::EndOfTurn && p == whose_turn_ended.opponent())
            }
            None => true,
        });
        for slot in state.player_mut(p).field.iter_mut().flatten() {
            expire_temp_traits(slot, until, whose_turn_ended);
        }
        for h in &mut state.player_mut(p).hand {
            expire_temp_traits(h, until, whose_turn_ended);
        }
    }
}

fn expire_temp_traits(inst: &mut CardInstance, until: Until, whose_turn_ended: PlayerId) {
    let mut i = 0;
    while i < inst.temp_traits.len() {
        let g = &inst.temp_traits[i];
        let drop = match g.until {
            Until::EndOfTurn => until == Until::EndOfTurn && whose_turn_ended == g.caster,
            Until::EndOfOpponentTurn => {
                until == Until::EndOfTurn && whose_turn_ended == g.caster.opponent()
            }
        };
        if drop {
            let g = inst.temp_traits.remove(i);
            let mut ended = g.traits;
            for other in &inst.temp_traits {
                ended = ended.without_keywords_of(&other.traits);
            }
            inst.traits.merge_remove(&ended);
            if ended.ambush == Some(true) {
                inst.flags.ambush_active = inst.traits.ambush == Some(true);
            }
            if ended.attacks_per_turn.is_some() {
                inst.flags.attacks_left = inst.flags.attacks_left.min(1);
            }
        } else {
            i += 1;
        }
    }
}

/// True when the next pending frame is a later op of an in-flight list that
/// will immediately offer a player choice. The reactive queue then waits
/// (owner 2026-09-10 / E19).
fn next_frame_is_choice_continuation(db: &CardDb, state: &State) -> bool {
    let Some(WorkFrame::Effects {
        controller,
        source,
        effects,
        index,
        ..
    }) = state.pending_work.last()
    else {
        return false;
    };
    if *index == 0 || *index >= effects.len() {
        return false;
    }
    effect_choice_node(db, state, *controller, *source, &effects[*index]).is_some()
}

fn next_frame_allows_queue_drain(state: &State, old_order: bool) -> bool {
    // A flushed trigger wave sits above RestoreBindings. Newly raised items
    // (Last Words of a follower destroyed by queued item (1)) wait until
    // (2) and (3) — already on pending_work — finish (E32 / Grimnir).
    if trigger_wave_in_flight(state) {
        return false;
    }
    match state.pending_work.last() {
        None => true,
        Some(WorkFrame::Effects { index, .. }) => *index > 0 && old_order,
        Some(WorkFrame::Aftermath(Aftermath::RestoreBindings(_))) => false,
        Some(WorkFrame::Aftermath(Aftermath::FlushPlayLastWords)) => false,
        Some(WorkFrame::Aftermath(Aftermath::ReleasePlayReactions { .. })) => false,
        // The knockback comes before the Last Words a Strike or Clash raised.
        Some(WorkFrame::Aftermath(Aftermath::AfterStrikes)) => false,
        Some(WorkFrame::Aftermath(Aftermath::AfterCombat { .. })) => true,
        Some(WorkFrame::Aftermath(_)) => true,
    }
}

fn trigger_wave_in_flight(state: &State) -> bool {
    state
        .pending_work
        .iter()
        .any(|f| matches!(f, WorkFrame::Aftermath(Aftermath::RestoreBindings(_))))
}

// =========================================================================
// Play-time selections (owner 2026-09-27)
// =========================================================================

fn is_play_time_target_effect(
    db: &CardDb,
    state: &State,
    controller: PlayerId,
    source: SourceRef,
    e: &Effect,
) -> bool {
    effect_choice_node(db, state, controller, source, e).is_some()
}

fn play_time_branch_enters(
    db: &CardDb,
    state: &State,
    controller: PlayerId,
    source: SourceRef,
    branch: &[Effect],
) -> bool {
    let mut i = 0;
    while i < branch.len() {
        let e = &branch[i];
        if let Some(cond) = e.when_cond() {
            if !eval_cond(db, state, controller, Some(source), cond) {
                i += 1;
                continue;
            }
        }
        return match e {
            Effect::If { .. } => true,
            Effect::Choose {
                by: ChooseBy::Player,
                pick,
                ..
            } => !matches!(pick.as_pick(), ChoosePick::All),
            e if is_play_time_target_effect(db, state, controller, source, e) => true,
            _ => false,
        };
    }
    true
}

fn collect_play_time_steps(
    db: &CardDb,
    state: &State,
    controller: PlayerId,
    source: SourceRef,
    effects: &[Effect],
) -> Vec<PlayPickStep> {
    let mut out = Vec::new();
    let mut walk_active = true;
    collect_play_time_steps_rec(
        db,
        state,
        controller,
        source,
        effects,
        &mut walk_active,
        &mut out,
    );
    out
}

fn collect_play_time_steps_rec(
    db: &CardDb,
    state: &State,
    controller: PlayerId,
    source: SourceRef,
    effects: &[Effect],
    walk_active: &mut bool,
    out: &mut Vec<PlayPickStep>,
) {
    if !*walk_active {
        return;
    }
    for e in effects {
        if !*walk_active {
            return;
        }
        if let Some(cond) = e.when_cond() {
            if !eval_cond(db, state, controller, Some(source), cond) {
                continue;
            }
        }
        match e {
            Effect::If {
                cond,
                then,
                else_effects,
                ..
            } => {
                let taken = eval_cond(db, state, controller, Some(source), cond);
                let branch = if taken {
                    then.as_slice()
                } else {
                    else_effects.as_deref().unwrap_or(&[])
                };
                if branch.is_empty() {
                    continue;
                }
                if play_time_branch_enters(db, state, controller, source, branch) {
                    collect_play_time_steps_rec(
                        db,
                        state,
                        controller,
                        source,
                        branch,
                        walk_active,
                        out,
                    );
                } else {
                    *walk_active = false;
                }
                return;
            }
            Effect::Seq { effects: inner, .. } => {
                collect_play_time_steps_rec(db, state, controller, source, inner, walk_active, out);
                return;
            }
            Effect::Pay {
                resource,
                amount,
                effects: inner,
                ..
            } => {
                let n = eval_amount(db, state, controller, Some(source), amount);
                if resource_payable(state, controller, *resource, n) {
                    collect_play_time_steps_rec(
                        db,
                        state,
                        controller,
                        source,
                        inner,
                        walk_active,
                        out,
                    );
                } else {
                    *walk_active = false;
                }
                return;
            }
            Effect::Choose {
                by: ChooseBy::Player,
                pick,
                ..
            } if !matches!(pick.as_pick(), ChoosePick::All) => {
                out.push(PlayPickStep::Mode(e.clone()));
                return;
            }
            e if is_play_time_target_effect(db, state, controller, source, e) => {
                out.push(PlayPickStep::Target(e.clone()));
            }
            _ => {
                *walk_active = false;
                return;
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn play_body_effects(
    db: &CardDb,
    state: &State,
    me: PlayerId,
    kind: CardKind,
    card_id: CardId,
    _card: &Card,
    inst: &CardInstance,
    effects: &Effects,
) -> (SourceRef, Effects) {
    if kind == CardKind::Spell {
        (
            SourceRef::Spell {
                player: me,
                card: inst.card,
            },
            effects.clone(),
        )
    } else {
        let src = SourceRef::Field {
            player: me,
            id: inst.id,
        };
        (
            src,
            gated_fanfare(db, state, me, src, card_id, effects.clone()),
        )
    }
}

#[allow(clippy::too_many_arguments)]
fn begin_play_time_choices(
    db: &CardDb,
    state: &mut State,
    controller: PlayerId,
    source: SourceRef,
    played_id: u32,
    play_rx: Vec<QueuedTrigger>,
    body_insert_idx: usize,
    steps: Vec<PlayPickStep>,
    events: &mut Vec<Event>,
) -> Result<(), Illegal> {
    if steps.is_empty() {
        finish_play_reactions(db, state, controller, played_id, play_rx, body_insert_idx);
        return Ok(());
    }
    state.pending_play_choices = Some(PendingPlayChoices {
        deferred_rx: play_rx,
        steps,
        step_idx: 0,
        controller,
        source,
        played_id,
        body_insert_idx,
    });
    state.play_picks = Some(PlayPickState {
        captures: Vec::new(),
        cursor: 0,
        partial_targets: Vec::new(),
    });
    offer_next_play_pick(db, state, events)?;
    Ok(())
}

fn offer_next_play_pick(
    db: &CardDb,
    state: &mut State,
    events: &mut Vec<Event>,
) -> Result<(), Illegal> {
    let pending = state
        .pending_play_choices
        .as_ref()
        .ok_or(Illegal::NotLegal)?;
    let step = pending
        .steps
        .get(pending.step_idx)
        .ok_or(Illegal::NotLegal)?;
    let controller = pending.controller;
    let source = pending.source;
    let node = match step {
        PlayPickStep::Target(e) => effect_choice_node(db, state, controller, source, e),
        PlayPickStep::Mode(e) => effect_choice_node(db, state, controller, source, e),
    };
    let node = node.ok_or(Illegal::NotLegal)?;
    let node = match node {
        ChoiceNode::Targets { options, pending } => ChoiceNode::Targets {
            options,
            pending: PendingChoice {
                kind: PendingKind::PlaySelect,
                remaining: pending.remaining,
            },
        },
        ChoiceNode::Modes {
            options,
            picked,
            pending,
        } => ChoiceNode::Modes {
            options,
            pending: PendingChoice {
                kind: PendingKind::PlaySelect,
                remaining: pending.remaining,
            },
            picked,
        },
        ChoiceNode::Cards { options, pending } => ChoiceNode::Cards {
            options,
            pending: PendingChoice {
                kind: PendingKind::PlaySelect,
                remaining: pending.remaining,
            },
        },
        other => other,
    };
    state.phase = Phase::Choice {
        player: controller,
        node,
    };
    events.push(Event::ChoiceOffered {
        player: controller,
        node: state.phase_node(),
    });
    Ok(())
}

fn record_play_pick_capture(state: &mut State, capture: PlayCapture) {
    if let Some(picks) = &mut state.play_picks {
        picks.captures.push(capture);
    }
}

fn capture_play_target(state: &State, opt: TargetOpt) -> PlayCapture {
    let fallback = play_captured_from_opt(&opt);
    match capture_targets(state, &[opt]).into_iter().next() {
        Some(CapturedTarget::Field { player, id }) => {
            PlayCapture::Target(PlayCapturedTarget::Field { player, id })
        }
        Some(CapturedTarget::Hand { player, id }) => {
            PlayCapture::Target(PlayCapturedTarget::Hand { player, id })
        }
        Some(CapturedTarget::Keep(t)) => PlayCapture::Target(play_captured_from_opt(&t)),
        None => PlayCapture::Target(fallback),
    }
}

fn play_captured_from_opt(t: &TargetOpt) -> PlayCapturedTarget {
    match t {
        TargetOpt::Slot { player, slot: _ } => PlayCapturedTarget::Field {
            player: *player,
            id: 0, // resolved via slot at apply if id missing
        },
        TargetOpt::Hand { player, pos: _ } => PlayCapturedTarget::Hand {
            player: *player,
            id: 0,
        },
        TargetOpt::Leader { player } => PlayCapturedTarget::Leader { player: *player },
        TargetOpt::Deck { player, id } => PlayCapturedTarget::Deck {
            player: *player,
            id: *id,
        },
        TargetOpt::Card(c) => PlayCapturedTarget::Card(*c),
        TargetOpt::Mode(m) => PlayCapturedTarget::Mode(*m),
    }
}

fn live_play_captured(state: &State, cap: &PlayCapturedTarget) -> Option<TargetOpt> {
    match cap {
        PlayCapturedTarget::Field { player, id } if *id != 0 => {
            state.find_field(*player, *id).map(|slot| TargetOpt::Slot {
                player: *player,
                slot,
            })
        }
        PlayCapturedTarget::Hand { player, id } if *id != 0 => state
            .player(*player)
            .hand
            .iter()
            .position(|c| c.id == *id)
            .map(|pos| TargetOpt::Hand {
                player: *player,
                pos: pos as u8,
            }),
        PlayCapturedTarget::Leader { player } => Some(TargetOpt::Leader { player: *player }),
        PlayCapturedTarget::Deck { player, id } => Some(TargetOpt::Deck {
            player: *player,
            id: *id,
        }),
        PlayCapturedTarget::Card(c) => Some(TargetOpt::Card(*c)),
        PlayCapturedTarget::Mode(m) => Some(TargetOpt::Mode(*m)),
        _ => None,
    }
}

fn play_captured_matches_opt(state: &State, cap: &PlayCapturedTarget, opt: &TargetOpt) -> bool {
    match capture_play_target(state, opt.clone()) {
        PlayCapture::Target(t) => t == *cap,
        _ => false,
    }
}

fn effect_accepts_play_capture(e: &Effect) -> bool {
    match e {
        Effect::Choose {
            by: ChooseBy::Player,
            pick,
            ..
        } => !matches!(pick.as_pick(), ChoosePick::All),
        Effect::Damage { select, .. }
        | Effect::Restore { select, .. }
        | Effect::Buff { select, .. }
        | Effect::SetStats { select, .. }
        | Effect::SwapStats { select, .. }
        | Effect::Select { select, .. }
        | Effect::Destroy { select, .. }
        | Effect::Banish { select, .. }
        | Effect::ReturnToHand { select, .. }
        | Effect::ReturnToDeck { select, .. }
        | Effect::Discard { select, .. }
        | Effect::Evolve { select, .. }
        | Effect::GrantTraits { select, .. }
        | Effect::GrantTribes { select, .. }
        | Effect::RemoveTraits { select, .. }
        | Effect::GrantAbility { select, .. }
        | Effect::RemoveAbilities { select, .. }
        | Effect::Cost { select, .. }
        | Effect::Countdown { select, .. }
        | Effect::Transform { select, .. }
        | Effect::SpellboostHand {
            select: Some(select),
            ..
        } => matches!(&**select, Selector::Pool(p) if p.pick == PoolPick::Choose),
        Effect::AddToHand { card, .. } | Effect::Summon { card, .. } => {
            card_source_choose_pool(card).is_some()
        }
        _ => false,
    }
}

fn reopen_play_target_pick(
    db: &CardDb,
    state: &mut State,
    player: PlayerId,
    cap: PlayCapture,
    pending: PendingChoice,
    events: &mut Vec<Event>,
) -> Result<(), Illegal> {
    let PlayCapture::Target(t) = cap else {
        return Err(Illegal::NotLegal);
    };
    let picks = state.play_picks.as_mut().ok_or(Illegal::NotLegal)?;
    picks.partial_targets.push(t);
    let partial = picks.partial_targets.clone();

    let pending_play = state
        .pending_play_choices
        .as_ref()
        .ok_or(Illegal::NotLegal)?;
    let step = pending_play
        .steps
        .get(pending_play.step_idx)
        .ok_or(Illegal::NotLegal)?;
    let controller = pending_play.controller;
    let source = pending_play.source;
    let e = match step {
        PlayPickStep::Target(e) => e,
        _ => return Err(Illegal::NotLegal),
    };

    let node =
        effect_choice_node_ex(db, state, controller, source, e, false).ok_or(Illegal::NotLegal)?;
    let left = pending.remaining.saturating_sub(1);
    let pending_choice = PendingChoice {
        kind: PendingKind::PlaySelect,
        remaining: left,
    };
    let node = match node {
        ChoiceNode::Targets { mut options, .. } => {
            options.retain(|opt| {
                !partial
                    .iter()
                    .any(|cap| play_captured_matches_opt(state, cap, opt))
            });
            gate_only_selectable(state, controller, &mut options);
            ChoiceNode::Targets {
                options,
                pending: pending_choice,
            }
        }
        ChoiceNode::Cards { mut options, .. } => {
            options.retain(|c| {
                !partial
                    .iter()
                    .any(|cap| play_captured_matches_opt(state, cap, &TargetOpt::Card(*c)))
            });
            ChoiceNode::Cards {
                options,
                pending: pending_choice,
            }
        }
        other => other,
    };
    state.phase = Phase::Choice { player, node };
    events.push(Event::ChoiceOffered {
        player,
        node: state.phase_node(),
    });
    Ok(())
}

fn finalize_play_step_capture(
    state: &mut State,
    final_cap: PlayCapture,
) -> Result<PlayCapture, Illegal> {
    let picks = state.play_picks.as_mut().ok_or(Illegal::NotLegal)?;
    let PlayCapture::Target(t) = final_cap else {
        return Err(Illegal::NotLegal);
    };
    if picks.partial_targets.is_empty() {
        return Ok(PlayCapture::Target(t));
    }
    picks.partial_targets.push(t);
    let caps = picks.partial_targets.clone();
    picks.partial_targets.clear();
    Ok(PlayCapture::Targets(caps))
}

fn append_mode_followup_steps(
    db: &CardDb,
    state: &State,
    source: SourceRef,
    effect: &Effect,
    mode_idxs: &[u8],
    pending: &mut PendingPlayChoices,
) {
    if let Effect::Choose { .. } = effect {
        if let Some(opts) = resolve_choose_options(db, state, source, effect) {
            let mut walk_active = true;
            let mut extra = Vec::new();
            for &idx in mode_idxs {
                if let Some(opt) = opts.get(idx as usize) {
                    collect_play_time_steps_rec(
                        db,
                        state,
                        pending.controller,
                        source,
                        &opt.effects,
                        &mut walk_active,
                        &mut extra,
                    );
                }
            }
            pending
                .steps
                .splice(pending.step_idx + 1..pending.step_idx + 1, extra);
        }
    }
}

fn complete_play_pick(
    db: &CardDb,
    state: &mut State,
    player: PlayerId,
    capture: PlayCapture,
    events: &mut Vec<Event>,
) -> Result<(), Illegal> {
    let mut pending = state.pending_play_choices.take().ok_or(Illegal::NotLegal)?;
    if player != pending.controller {
        return Err(Illegal::NotLegal);
    }
    if let Some(PlayPickStep::Mode(e)) = pending.steps.get(pending.step_idx).cloned() {
        if let PlayCapture::Modes(idxs) = &capture {
            append_mode_followup_steps(db, state, pending.source, &e, idxs, &mut pending);
        }
    }
    record_play_pick_capture(state, capture);
    pending.step_idx += 1;
    if pending.step_idx >= pending.steps.len() {
        let play_rx = pending.deferred_rx;
        let controller = pending.controller;
        let played_id = pending.played_id;
        let body_insert_idx = pending.body_insert_idx;
        state.phase = Phase::Main;
        finish_play_reactions(db, state, controller, played_id, play_rx, body_insert_idx);
    } else {
        state.pending_play_choices = Some(pending);
        offer_next_play_pick(db, state, events)?;
    }
    Ok(())
}

fn take_play_capture(state: &mut State) -> Option<PlayCapture> {
    let picks = state.play_picks.as_mut()?;
    if picks.cursor >= picks.captures.len() {
        return None;
    }
    let cap = picks.captures[picks.cursor].clone();
    picks.cursor += 1;
    Some(cap)
}

#[allow(clippy::too_many_arguments)]
fn apply_play_capture(
    db: &CardDb,
    state: &mut State,
    controller: PlayerId,
    source: SourceRef,
    e: &Effect,
    cap: PlayCapture,
    effects: Effects,
    index: usize,
    e40: bool,
    events: &mut Vec<Event>,
) -> Result<(), Illegal> {
    match cap {
        PlayCapture::Target(cap) => {
            if let Some(opt) = live_play_captured(state, &cap) {
                apply_effect_with_targets(db, state, controller, source, e, &[opt], events)?;
            }
        }
        PlayCapture::Targets(caps) => {
            let opts: Vec<TargetOpt> = caps
                .iter()
                .filter_map(|c| live_play_captured(state, c))
                .collect();
            if !opts.is_empty() {
                apply_effect_with_targets(db, state, controller, source, e, &opts, events)?;
            }
        }
        PlayCapture::Modes(idxs) => {
            if let Effect::Choose { .. } = e {
                if let Some(opts) = resolve_choose_options(db, state, source, e) {
                    let rest = effects.without(index);
                    push_work(
                        state,
                        controller,
                        source,
                        rest,
                        index,
                        state.event_subject.clone(),
                        e40,
                    );
                    for &idx in idxs.iter().rev() {
                        if let Some(opt) = opts.get(idx as usize) {
                            push_effects(state, controller, source, opt.effects.clone());
                        }
                    }
                    return Ok(());
                }
            }
        }
    }
    if index + 1 < effects.len() {
        push_work(
            state,
            controller,
            source,
            effects,
            index + 1,
            state.event_subject.clone(),
            e40,
        );
    }
    let _ = db;
    Ok(())
}

fn clear_play_pick_state(state: &mut State) {
    state.play_picks = None;
    state.pending_play_choices = None;
    state.deferred_play_rx = None;
}

/// E39 (recording switch): flush `whenever you play` reactions onto
/// `pending_work` above the Fanfare / spell body (crest-then-board). Last
/// Words those reactions cause then run via `FlushPlayLastWords` still before
/// the body; enter reactions stay queued (E34).
/// E45: every play releases play reactions after the whole body via
/// `Aftermath::ReleasePlayReactions` inserted below the body's `pending_work`.
fn finish_play_reactions(
    db: &CardDb,
    state: &mut State,
    me: PlayerId,
    played_id: u32,
    play_rx: Vec<QueuedTrigger>,
    body_insert_idx: usize,
) {
    let flush_ahead = db.as_recorded.play_reactions_before_body;
    if flush_ahead {
        flush_play_reactions_ahead(db, state, play_rx);
        return;
    }
    if play_rx.is_empty() {
        return;
    }
    let frame = WorkFrame::Aftermath(Aftermath::ReleasePlayReactions {
        player: me,
        played_id,
        items: play_rx,
    });
    let at = body_insert_idx.min(state.pending_work.len());
    state.pending_work.insert(at, frame);
}

fn flush_play_reactions_ahead(db: &CardDb, state: &mut State, mut play_rx: Vec<QueuedTrigger>) {
    if play_rx.is_empty() {
        return;
    }
    state
        .pending_work
        .push(WorkFrame::Aftermath(Aftermath::FlushPlayLastWords));
    play_rx.sort_by_key(|t| (t.category, t.entry, t.printed_order));
    let saved = std::mem::take(&mut state.bindings);
    state
        .pending_work
        .push(WorkFrame::Aftermath(Aftermath::RestoreBindings(saved)));
    for t in play_rx.into_iter().rev() {
        restore_event_subject(state, t.subject.clone(), t.subject_id);
        push_work(
            state,
            t.controller,
            t.source,
            t.effects,
            0,
            t.subject,
            e40_applies(db, t.tag),
        );
    }
}

fn flush_play_last_words(
    db: &CardDb,
    state: &mut State,
    _events: &mut [Event],
) -> Result<(), Illegal> {
    let mut last_words = Vec::new();
    let mut rest = Vec::new();
    for t in std::mem::take(&mut state.queue) {
        if t.tag == TriggerTag::LastWords {
            last_words.push(t);
        } else {
            rest.push(t);
        }
    }
    state.queue = rest;
    if last_words.is_empty() {
        return Ok(());
    }
    last_words.sort_by_key(|t| (t.category, t.entry, t.printed_order));
    let saved = std::mem::take(&mut state.bindings);
    state
        .pending_work
        .push(WorkFrame::Aftermath(Aftermath::RestoreBindings(saved)));
    for t in last_words.into_iter().rev() {
        restore_event_subject(state, t.subject.clone(), t.subject_id);
        push_work(
            state,
            t.controller,
            t.source,
            t.effects,
            0,
            t.subject,
            e40_applies(db, t.tag),
        );
    }
    Ok(())
}

fn drain_queue(db: &CardDb, state: &mut State, _events: &mut [Event]) -> Result<(), Illegal> {
    if state.queue.is_empty() {
        return Ok(());
    }
    // Flush the whole current wave. One-at-a-time onto a LIFO stack reversed
    // the wave (B's Last Words ran before A's). Rulebook: active side first,
    // entry order within a side (E27).
    // Recording switch: the whole wave was sorted, whenever its triggers were raised.
    if old_rules(db) {
        state
            .queue
            .sort_by_key(|t| (t.category, t.entry, t.printed_order));
    }
    let batch = std::mem::take(&mut state.queue);
    // Isolate trigger binds without dropping the enclosing list's `as`
    // names: restore after this wave (Lieutenant Last Words summon-then-buff).
    let saved = std::mem::take(&mut state.bindings);
    state
        .pending_work
        .push(WorkFrame::Aftermath(Aftermath::RestoreBindings(saved)));
    push_triggers(db, state, batch);
    Ok(())
}

/// The first of `items` ends up on top of `pending_work` and resolves first.
fn push_triggers(db: &CardDb, state: &mut State, items: Vec<QueuedTrigger>) {
    for t in items.into_iter().rev() {
        restore_event_subject(state, t.subject.clone(), t.subject_id);
        push_work(
            state,
            t.controller,
            t.source,
            t.effects,
            0,
            t.subject,
            e40_applies(db, t.tag),
        );
    }
}

/// Clash follows E40 as well: a defender the attacker's Strike or Clash has already killed does
/// not use its own Clash (Japanese spec, attack steps 2 and 3).
fn e40_applies(db: &CardDb, tag: TriggerTag) -> bool {
    match tag {
        TriggerTag::LastWords
        | TriggerTag::Leave
        | TriggerTag::Strike
        | TriggerTag::FollowerStrike => false,
        TriggerTag::Clash => !old_rules(db),
        _ => true,
    }
}

fn trigger_source_still_present(state: &State, source: SourceRef) -> bool {
    match source {
        SourceRef::Field { player, id } => state.find_field(player, id).is_some(),
        SourceRef::Hand { player, id } => {
            // Deck-zone boundary abilities are stored as `SourceRef::Hand`
            // (Sandalphon Invoke). Treat the instance as present if it is
            // still in hand or still in deck.
            let p = state.player(player);
            p.hand.iter().any(|c| c.id == id) || p.deck.iter().any(|c| c.id == id)
        }
        // Live board crest, or step-2 Countdown-lost crest still held for its
        // already-queued start-of-turn trigger (rulebook exception to E40).
        // Removed any other way → absent → E40 drops the item.
        SourceRef::Crest {
            player,
            granted_order,
        } => crest_by_order(state, player, granted_order).is_some(),
        SourceRef::Spell { .. } | SourceRef::Leader { .. } => true,
    }
}

fn push_work(
    state: &mut State,
    controller: PlayerId,
    source: SourceRef,
    effects: Effects,
    index: usize,
    subject: Option<TargetOpt>,
    e40: bool,
) {
    state.pending_work.push(WorkFrame::Effects {
        controller,
        source,
        effects,
        index,
        subject,
        subject_id: state.event_inst_id,
        e40,
    });
}

fn push_effects(state: &mut State, controller: PlayerId, source: SourceRef, effects: Effects) {
    if effects.is_empty() {
        return;
    }
    push_work(state, controller, source, effects, 0, None, false);
}

#[allow(clippy::too_many_arguments)]
fn resolve_effect_list(
    db: &CardDb,
    state: &mut State,
    controller: PlayerId,
    source: SourceRef,
    effects: Effects,
    index: usize,
    e40: bool,
    events: &mut Vec<Event>,
) -> Result<(), Illegal> {
    if index >= effects.len() {
        return Ok(());
    }
    let e = &effects[index];
    if let Some(cond) = e.when_cond() {
        if !eval_cond(db, state, controller, Some(source), cond) {
            if index + 1 < effects.len() {
                push_work(
                    state,
                    controller,
                    source,
                    effects.clone(),
                    index + 1,
                    state.event_subject.clone(),
                    e40,
                );
            }
            return Ok(());
        }
    }
    // Play-time picks are replayed from `play_picks` before opening a new
    // resolution-time prompt (owner 2026-09-27).
    if state
        .play_picks
        .as_ref()
        .is_some_and(|p| p.cursor < p.captures.len())
    {
        let uses_capture = effect_accepts_play_capture(e);
        if uses_capture {
            if let Some(cap) = take_play_capture(state) {
                apply_play_capture(
                    db,
                    state,
                    controller,
                    source,
                    e,
                    cap,
                    effects.clone(),
                    index,
                    e40,
                    events,
                )?;
                return Ok(());
            }
        }
    }
    // pause if this effect needs a player choose — do not drain the
    // reactive queue first (owner 2026-09-10); it waits until the list
    // completes (`docs/engine-internals.md`).
    if let Some(node) = effect_choice_node(db, state, controller, source, e) {
        push_work(
            state,
            controller,
            source,
            effects.clone(),
            index,
            state.event_subject.clone(),
            e40,
        );
        state.phase = Phase::Choice {
            player: controller,
            node,
        };
        events.push(Event::ChoiceOffered {
            player: controller,
            node: state.phase_node(),
        });
        return Ok(());
    }
    // Push the rest of this list first so a nested body (`repeat` / `if` /
    // `seq` / `choose` options) pushed by `apply_effect` sits on top and
    // resolves completely before the next enclosing op (E25).
    if index + 1 < effects.len() {
        push_work(
            state,
            controller,
            source,
            effects.clone(),
            index + 1,
            state.event_subject.clone(),
            e40,
        );
    }
    apply_effect(db, state, controller, source, e, events)?;
    Ok(())
}

fn source_instance_cost(state: &State, source: Option<SourceRef>) -> Option<i32> {
    match source {
        Some(SourceRef::Field { player, id }) => state
            .find_field(player, id)
            .and_then(|s| state.field_inst(player, s).map(|c| c.cost)),
        Some(SourceRef::Hand { player, id }) => state
            .player(player)
            .hand
            .iter()
            .find(|c| c.id == id)
            .map(|c| c.cost),
        Some(SourceRef::Spell { player, card }) => state
            .player(player)
            .cemetery
            .iter()
            .rev()
            .find(|c| c.card == card)
            .map(|c| c.cost),
        _ => None,
    }
}

fn effect_choice_node(
    db: &CardDb,
    state: &State,
    controller: PlayerId,
    source: SourceRef,
    e: &Effect,
) -> Option<ChoiceNode> {
    effect_choice_node_ex(db, state, controller, source, e, true)
}

fn effect_choice_node_ex(
    db: &CardDb,
    state: &State,
    controller: PlayerId,
    source: SourceRef,
    e: &Effect,
    gate: bool,
) -> Option<ChoiceNode> {
    match e {
        Effect::Choose {
            by: ChooseBy::Player,
            pick,
            ..
        } => {
            if matches!(pick.as_pick(), ChoosePick::All) {
                None
            } else {
                resolve_choose_options(db, state, source, e).map(|opts| {
                    let n = match pick.as_pick() {
                        crate::card::ChoosePick::N(k) => (k.max(1) as u8).max(1),
                        crate::card::ChoosePick::All => 1,
                    };
                    ChoiceNode::Modes {
                        options: (0..opts.len() as u8).collect(),
                        pending: PendingChoice {
                            kind: PendingKind::ModeSelect,
                            remaining: n,
                        },
                        picked: vec![],
                    }
                })
            }
        }
        Effect::Damage { select, .. }
        | Effect::Restore { select, .. }
        | Effect::Buff { select, .. }
        | Effect::SetStats { select, .. }
        | Effect::SwapStats { select, .. }
        | Effect::Select { select, .. }
        | Effect::Destroy { select, .. }
        | Effect::Banish { select, .. }
        | Effect::ReturnToHand { select, .. }
        | Effect::ReturnToDeck { select, .. }
        | Effect::Discard { select, .. }
        | Effect::Evolve { select, .. }
        | Effect::GrantTraits { select, .. }
        | Effect::GrantTribes { select, .. }
        | Effect::RemoveTraits { select, .. }
        | Effect::GrantAbility { select, .. }
        | Effect::RemoveAbilities { select, .. }
        | Effect::Cost { select, .. }
        | Effect::Countdown { select, .. }
        | Effect::Transform { select, .. }
        | Effect::SpellboostHand {
            select: Some(select),
            ..
        } => {
            if let Selector::Pool(p) = &**select {
                if p.pick == PoolPick::Choose {
                    let mut opts = pool_target_opts(db, state, controller, source, p);
                    if opts.is_empty() {
                        return None; // fizzle
                    }
                    let n = p
                        .count
                        .as_ref()
                        .map(|a| eval_amount(db, state, controller, Some(source), a).max(1) as u8)
                        .unwrap_or(1);
                    let remaining = n.max(1).min(opts.len() as u8);
                    if gate {
                        gate_only_selectable(state, controller, &mut opts);
                    }
                    return Some(ChoiceNode::Targets {
                        options: opts,
                        pending: PendingChoice {
                            kind: PendingKind::EffectSelect,
                            remaining,
                        },
                    });
                }
            }
            None
        }
        Effect::AddToHand { card, .. } | Effect::Summon { card, .. } => {
            if let Some(p) = card_source_choose_pool(card) {
                let mut opts = pool_target_opts(db, state, controller, source, p);
                if opts.is_empty() {
                    return None;
                }
                let n = p
                    .count
                    .as_ref()
                    .map(|a| eval_amount(db, state, controller, Some(source), a).max(1) as u8)
                    .unwrap_or(1);
                let remaining = n.max(1).min(opts.len() as u8);
                if gate {
                    gate_only_selectable(state, controller, &mut opts);
                }
                return Some(ChoiceNode::Targets {
                    options: opts,
                    pending: PendingChoice {
                        kind: PendingKind::EffectSelect,
                        remaining,
                    },
                });
            }
            None
        }
        _ => None,
    }
}

fn apply_effect_with_targets(
    db: &CardDb,
    state: &mut State,
    controller: PlayerId,
    source: SourceRef,
    e: &Effect,
    targets: &[TargetOpt],
    events: &mut Vec<Event>,
) -> Result<(), Illegal> {
    match e {
        Effect::Damage { amount, .. } => {
            let n = eval_amount(db, state, controller, Some(source), amount);
            apply_each_captured(state, targets, |st, t| {
                deal_to_opt(db, st, controller, t, n, events)
            })?;
            if n > 0 && !targets.is_empty() {
                end_ambush_of(db, state, source);
            }
        }
        Effect::Restore { amount, .. } => {
            let n = eval_amount(db, state, controller, Some(source), amount);
            apply_each_captured(state, targets, |st, t| {
                restore_opt(db, st, t, n, events);
                Ok(())
            })?;
        }
        Effect::Destroy { .. } => {
            maybe_bind(state, e, targets);
            apply_each_captured(state, targets, |st, t| {
                if let TargetOpt::Slot { player, slot } = t {
                    destroy_by_ability(db, st, *player, *slot, events)?;
                }
                Ok(())
            })?;
            return Ok(());
        }
        Effect::Banish { .. } => {
            // Bind while the instance is still on the field (Allure exact copy
            // reads BoundRef::Field from the banished pile). Deck/hand binds
            // are rewritten to Card after so `{count: bound}` survives.
            maybe_bind(state, e, targets);
            let bound: Vec<TargetOpt> = targets
                .iter()
                .filter_map(|t| target_as_card(state, t))
                .collect();
            apply_each_captured(state, targets, |st, t| {
                banish_opt(db, st, t, events);
                Ok(())
            })?;
            if targets.iter().any(|t| !matches!(t, TargetOpt::Slot { .. })) {
                maybe_bind(state, e, &bound);
            }
            return Ok(());
        }
        Effect::Buff {
            attack,
            defense,
            until_end_of_turn,
            ..
        } => {
            let da = attack
                .as_ref()
                .map(|a| eval_amount(db, state, controller, Some(source), a))
                .unwrap_or(0);
            let dd = defense
                .as_ref()
                .map(|a| eval_amount(db, state, controller, Some(source), a))
                .unwrap_or(0);
            apply_each_captured(state, targets, |st, t| {
                buff_opt(db, st, t, da, dd, until_end_of_turn.unwrap_or(false));
                Ok(())
            })?;
        }
        Effect::SetStats {
            attack, defense, ..
        } => {
            let atk = eval_amount(db, state, controller, Some(source), attack);
            let def = eval_amount(db, state, controller, Some(source), defense);
            apply_each_captured(state, targets, |st, t| {
                set_stats_opt(st, t, atk, def);
                Ok(())
            })?;
        }
        Effect::SwapStats { .. } => {
            apply_each_captured(state, targets, |st, t| {
                swap_stats_opt(st, t);
                Ok(())
            })?;
        }
        Effect::ReturnToHand { .. } => {
            for t in targets {
                bounce_opt(db, state, controller, t, events)?;
            }
        }
        Effect::ReturnToDeck { .. } => {
            let bound: Vec<TargetOpt> = targets
                .iter()
                .filter_map(|t| target_as_card(state, t))
                .collect();
            apply_each_captured(state, targets, |st, t| {
                return_deck_opt(db, st, t);
                Ok(())
            })?;
            maybe_bind(state, e, &bound);
            return Ok(());
        }
        Effect::Discard { .. } => {
            bind_discard_as_cards(state, e, targets);
            let mut hand: Vec<(PlayerId, u8)> = targets
                .iter()
                .filter_map(|t| match t {
                    TargetOpt::Hand { player, pos } => Some((*player, *pos)),
                    _ => None,
                })
                .collect();
            hand.sort_by_key(|a| std::cmp::Reverse(a.1));
            for (player, pos) in hand {
                discard_opt(db, state, &TargetOpt::Hand { player, pos }, events)?;
            }
            for t in targets {
                if !matches!(t, TargetOpt::Hand { .. }) {
                    discard_opt(db, state, t, events)?;
                }
            }
            return Ok(());
        }
        Effect::Evolve { super_evolve, .. } => {
            for t in targets {
                if let TargetOpt::Slot { player, slot } = t {
                    if *player == controller {
                        apply_evolve_action(
                            db,
                            state,
                            *player,
                            Slot(*slot),
                            *super_evolve,
                            true,
                            events,
                        )?;
                    }
                }
            }
        }
        Effect::Transform { into, .. } => {
            apply_each_captured(state, targets, |st, t| {
                transform_opt(db, st, t, into, events)
            })?;
        }
        Effect::Summon {
            card,
            controller: ctrl,
            ..
        } => {
            let exact = match card {
                CardSource::Copy { exact, .. } => *exact,
                _ => false,
            };
            let move_instance = matches!(card, CardSource::From { .. });
            let who = side_resolve::player_for_controller(*ctrl, controller);
            let mut summoned = Vec::new();
            for t in targets {
                if let Some(s) = summon_from_opt(db, state, who, t, exact, move_instance, events)? {
                    summoned.push(s);
                }
            }
            maybe_bind(state, e, &summoned);
            return Ok(());
        }
        Effect::AddToHand { card, .. } => {
            let mut added = Vec::new();
            let exact = match card {
                CardSource::Copy { exact, .. } => *exact,
                _ => false,
            };
            for t in targets {
                if let Some(h) = copy_target_to_hand(db, state, controller, t, exact, events)? {
                    added.push(h);
                }
            }
            maybe_bind(state, e, &added);
            return Ok(());
        }
        Effect::GrantTraits { traits, until, .. } => {
            for t in targets {
                grant_traits_opt(db, state, controller, t, traits, until.as_ref());
            }
        }
        Effect::SpellboostHand { times, .. } => {
            let n = eval_amount(db, state, controller, Some(source), times).max(0);
            let ids: Vec<(PlayerId, u32)> = targets
                .iter()
                .filter_map(|t| match t {
                    TargetOpt::Hand { player, pos } => state
                        .player(*player)
                        .hand
                        .get(*pos as usize)
                        .map(|c| (*player, c.id)),
                    _ => None,
                })
                .collect();
            for (who, hid) in ids {
                for _ in 0..n {
                    spellboost_instance(db, state, who, hid, events)?;
                }
            }
            return Ok(());
        }
        Effect::RemoveTraits { traits, .. } => {
            for t in targets {
                remove_traits_opt(state, t, traits);
            }
        }
        Effect::Countdown { delta, .. } => {
            let d = eval_amount(db, state, controller, Some(source), delta);
            apply_each_captured(state, targets, |st, t| countdown_opt(db, st, t, d, events))?;
        }
        Effect::GrantAbility { ability, .. } => {
            for t in targets {
                if let TargetOpt::Slot { player, slot } = t {
                    if let Some(f) = state.field_inst_mut(*player, *slot) {
                        f.granted.push((**ability).clone());
                    }
                }
            }
        }
        Effect::RemoveAbilities { on, .. } => {
            for t in targets {
                remove_abilities_opt(db, state, t, on.as_deref());
            }
        }
        Effect::Cost {
            delta,
            set,
            until_end_of_turn,
            ..
        } => {
            for t in targets {
                cost_opt(
                    state,
                    t,
                    delta.as_ref(),
                    set.as_ref(),
                    until_end_of_turn.unwrap_or(false),
                    db,
                    controller,
                    source,
                );
            }
        }
        Effect::Select { .. } => {}
        _ => {
            apply_effect(db, state, controller, source, e, events)?;
            return Ok(());
        }
    }
    maybe_bind(state, e, targets);
    Ok(())
}

fn apply_effect(
    db: &CardDb,
    state: &mut State,
    controller: PlayerId,
    source: SourceRef,
    e: &Effect,
    events: &mut Vec<Event>,
) -> Result<(), Illegal> {
    match e {
        Effect::Seq { effects, .. } => {
            push_effects(state, controller, source, effects.clone());
        }
        Effect::If {
            cond,
            then,
            else_effects,
            ..
        } => {
            if eval_cond(db, state, controller, Some(source), cond) {
                push_effects(state, controller, source, then.clone());
            } else if let Some(els) = else_effects {
                push_effects(state, controller, source, els.clone());
            }
        }
        Effect::Repeat { times, effects, .. } => {
            let n = eval_amount(db, state, controller, Some(source), times).max(0);
            for _ in 0..n {
                push_effects(state, controller, source, effects.clone());
            }
        }
        Effect::Pay {
            resource,
            amount,
            effects,
            ..
        } => {
            let n = eval_amount(db, state, controller, Some(source), amount);
            // E56: a played spell does not count itself for its own Necromancy. Its shadow is on
            // the counter from the moment it is played, but the price is there only if it was
            // there without it.
            if *resource == PayResource::Shadows
                && !before_e56(db)
                && is_played_spell(state, source)
                && state.player(controller).shadows <= n
            {
                return Ok(());
            }
            if pay_resource(db, state, controller, *resource, n, events)? {
                if *resource == PayResource::Earth {
                    raise_when(
                        db,
                        state,
                        controller,
                        EventName::AllyEarthRite,
                        None,
                        controller,
                    );
                }
                push_effects(state, controller, source, effects.clone());
            }
        }
        Effect::Choose {
            by, pick, options, ..
        } => match by {
            ChooseBy::Player => {
                if matches!(pick.as_pick(), ChoosePick::All) {
                    if let Some(opts) = resolve_choose_options(db, state, source, e) {
                        for opt in opts.iter().rev() {
                            push_effects(state, controller, source, opt.effects.clone());
                        }
                    }
                }
            }
            ChooseBy::Random | ChooseBy::RandomUnused => {
                let persist = matches!(by, ChooseBy::RandomUnused);
                let resolved = if options.is_some() {
                    options.clone()
                } else {
                    resolve_choose_options(db, state, source, e)
                };
                if let Some(opts) = resolved {
                    let n = match pick.as_pick() {
                        crate::card::ChoosePick::All => opts.len(),
                        crate::card::ChoosePick::N(k) => k as usize,
                    };
                    let already = if persist {
                        choose_used_of(state, source)
                    } else {
                        std::collections::BTreeSet::new()
                    };
                    let mut unused: Vec<usize> = (0..opts.len())
                        .filter(|i| !already.contains(&(*i as u8)))
                        .collect();
                    for _ in 0..n {
                        if unused.is_empty() {
                            break;
                        }
                        let keys: Vec<String> = unused.iter().map(|i| i.to_string()).collect();
                        let mut emit = Vec::new();
                        let j = state
                            .rng
                            .pick_index(PickWhat::RandomUnused, &keys, &mut emit)
                            .map_err(Illegal::OraclePickNotLegal)?;
                        state.picks.extend(emit);
                        let oi = unused.remove(j.min(unused.len() - 1));
                        if persist {
                            mark_choose_used(state, source, oi as u8);
                        }
                        push_effects(state, controller, source, opts[oi].effects.clone());
                    }
                }
            }
        },
        Effect::Damage {
            select,
            amount,
            split,
            ..
        } => {
            // Targets for this op only, selected now (E24) — not when the
            // enclosing list started.
            let n = eval_amount(db, state, controller, Some(source), amount);
            let ts = resolve_select_rolling(db, state, controller, source, select)?;
            if *split == Some(true) {
                split_damage(db, state, controller, &ts, n, events)?;
            } else {
                apply_each_captured(state, &ts, |st, t| {
                    deal_to_opt(db, st, controller, t, n, events)
                })?;
            }
            if n > 0 && !ts.is_empty() {
                end_ambush_of(db, state, source);
            }
            maybe_bind(state, e, &ts);
        }
        Effect::Restore { select, amount, .. } => {
            let n = eval_amount(db, state, controller, Some(source), amount);
            let ts = resolve_select_rolling(db, state, controller, source, select)?;
            apply_each_captured(state, &ts, |st, t| {
                restore_opt(db, st, t, n, events);
                Ok(())
            })?;
        }
        Effect::Buff {
            select,
            attack,
            defense,
            until_end_of_turn,
            ..
        } => {
            let da = attack
                .as_ref()
                .map(|a| eval_amount(db, state, controller, Some(source), a))
                .unwrap_or(0);
            let dd = defense
                .as_ref()
                .map(|a| eval_amount(db, state, controller, Some(source), a))
                .unwrap_or(0);
            let ts = resolve_select_rolling(db, state, controller, source, select)?;
            apply_each_captured(state, &ts, |st, t| {
                buff_opt(db, st, t, da, dd, until_end_of_turn.unwrap_or(false));
                Ok(())
            })?;
            maybe_bind(state, e, &ts);
        }
        Effect::SetStats {
            select,
            attack,
            defense,
            ..
        } => {
            let atk = eval_amount(db, state, controller, Some(source), attack);
            let def = eval_amount(db, state, controller, Some(source), defense);
            let ts = resolve_select_rolling(db, state, controller, source, select)?;
            apply_each_captured(state, &ts, |st, t| {
                set_stats_opt(st, t, atk, def);
                Ok(())
            })?;
            maybe_bind(state, e, &ts);
        }
        Effect::SwapStats { select, .. } => {
            let ts = resolve_select_rolling(db, state, controller, source, select)?;
            apply_each_captured(state, &ts, |st, t| {
                swap_stats_opt(st, t);
                Ok(())
            })?;
            maybe_bind(state, e, &ts);
        }
        Effect::Select { select, .. } => {
            let ts = resolve_select_rolling(db, state, controller, source, select)?;
            maybe_bind(state, e, &ts);
        }
        Effect::Destroy { select, .. } => {
            let ts = resolve_select_rolling(db, state, controller, source, select)?;
            maybe_bind(state, e, &ts);
            apply_each_captured(state, &ts, |st, t| {
                if let TargetOpt::Slot { player, slot } = t {
                    destroy_by_ability(db, st, *player, *slot, events)?;
                }
                Ok(())
            })?;
            maybe_bind(state, e, &ts);
        }
        Effect::Banish { select, .. } => {
            let ts = resolve_select_rolling(db, state, controller, source, select)?;
            maybe_bind(state, e, &ts);
            let bound: Vec<TargetOpt> =
                ts.iter().filter_map(|t| target_as_card(state, t)).collect();
            apply_each_captured(state, &ts, |st, t| {
                banish_opt(db, st, t, events);
                Ok(())
            })?;
            if ts.iter().any(|t| !matches!(t, TargetOpt::Slot { .. })) {
                maybe_bind(state, e, &bound);
            }
        }
        Effect::ReturnToHand { select, .. } => {
            let ts = resolve_select_rolling(db, state, controller, source, select)?;
            apply_each_captured(state, &ts, |st, t| {
                bounce_opt(db, st, controller, t, events)
            })?;
        }
        Effect::ReturnToDeck { select, .. } => {
            let ts = resolve_select_rolling(db, state, controller, source, select)?;
            let bound: Vec<TargetOpt> =
                ts.iter().filter_map(|t| target_as_card(state, t)).collect();
            apply_each_captured(state, &ts, |st, t| {
                return_deck_opt(db, st, t);
                Ok(())
            })?;
            maybe_bind(state, e, &bound);
        }
        Effect::Summon {
            card,
            count,
            controller: ctrl,
            crystallize,
            ..
        } => {
            let n = eval_amount(db, state, controller, Some(source), count).max(0);
            let who = side_resolve::player_for_controller(*ctrl, controller);
            let as_crystallize = *crystallize == Some(true);
            let mut summoned = Vec::new();
            let mut used_names = Vec::new();
            for _ in 0..n {
                // sequential one-at-a-time — ruling 2026-09-05
                if let Some(t) = summon_source(
                    db,
                    state,
                    who,
                    card,
                    source,
                    false,
                    &used_names,
                    as_crystallize,
                    events,
                )? {
                    if let TargetOpt::Slot { player, slot } = t {
                        if let Some(c) = state.field_inst(player, slot) {
                            used_names.push(c.card);
                        }
                    }
                    summoned.push(t);
                }
            }
            maybe_bind(state, e, &summoned);
        }
        Effect::AddToHand {
            card,
            count,
            player,
            ..
        } => {
            let who = side_resolve::player_for_crest_player(*player, controller);
            let mut added = Vec::new();
            match card {
                CardSource::Copy { copy_of, exact } => {
                    // One resolve: copy each target (Wolfraud's 6 deck
                    // instances). Do not loop `count` times on `ts.first()`.
                    let ts = resolve_select_rolling(db, state, who, source, copy_of)?;
                    for t in &ts {
                        if let Some(h) = copy_target_to_hand(db, state, who, t, *exact, events)? {
                            added.push(h);
                        }
                    }
                    if ts.is_empty() && !old_rules(db) {
                        // Primal Beast Absorption `10443310`: the bound card was banished first.
                        if let Some(c) = bound_copy_from_banished(state, copy_of) {
                            if let Some(h) =
                                copy_instance_to_hand(db, state, who, c, *exact, events)?
                            {
                                added.push(h);
                            }
                        }
                    }
                }
                _ => {
                    let n = eval_amount(db, state, controller, Some(source), count).max(0);
                    for _ in 0..n {
                        if let Some(t) = add_source_to_hand(db, state, who, source, card, events)? {
                            added.push(t);
                        }
                    }
                }
            }
            maybe_bind(state, e, &added);
        }
        Effect::Draw {
            count,
            filter,
            distinct_names,
            player,
            order_by,
            ..
        } => {
            let who = side_resolve::player_for_crest_player(*player, controller);
            let n = eval_amount(db, state, controller, Some(source), count).max(0);
            let mut exclude: Vec<CardId> = Vec::new();
            let mut drawn = Vec::new();
            for _ in 0..n {
                if let Some(out) = draw_one(db, state, who, filter.as_ref(), &exclude, *order_by)? {
                    if distinct_names == &Some(true) {
                        exclude.push(out.card);
                    }
                    events.push(Event::Draw {
                        player: who,
                        card: out.card,
                    });
                    if out.entered_hand {
                        note_draw(db, state, who, out.card);
                        if let Some(pos) = out.hand_pos {
                            drawn.push(TargetOpt::Hand { player: who, pos });
                        }
                    } else {
                        events.push(Event::Burn {
                            player: who,
                            card: out.card,
                        });
                    }
                }
            }
            maybe_bind(state, e, &drawn);
        }
        Effect::Discard { select, .. } => {
            let ts = resolve_select_rolling(db, state, controller, source, select)?;
            bind_discard_as_cards(state, e, &ts);
            apply_each_captured(state, &ts, |st, t| discard_opt(db, st, t, events))?;
        }
        Effect::Evolve {
            select,
            super_evolve,
            ..
        } => {
            let ts = resolve_select_rolling(db, state, controller, source, select)?;
            maybe_bind(state, e, &ts);
            apply_each_captured(state, &ts, |st, t| {
                if let TargetOpt::Slot { player, slot } = t {
                    if *player == controller {
                        apply_evolve_action(
                            db,
                            st,
                            *player,
                            Slot(*slot),
                            *super_evolve,
                            true,
                            events,
                        )?;
                    }
                }
                Ok(())
            })?;
        }
        Effect::GrantTraits {
            select,
            traits,
            until,
            ..
        } => {
            let ts = resolve_select(db, state, controller, source, select);
            for t in &ts {
                grant_traits_opt(db, state, controller, t, traits, until.as_ref());
            }
            maybe_bind(state, e, &ts);
        }
        Effect::GrantTribes { select, tribes, .. } => {
            let ts = resolve_select(db, state, controller, source, select);
            for t in &ts {
                grant_tribes_opt(state, t, tribes);
            }
            maybe_bind(state, e, &ts);
        }
        Effect::RemoveTraits { select, traits, .. } => {
            let ts = resolve_select(db, state, controller, source, select);
            for t in &ts {
                remove_traits_opt(state, t, traits);
            }
            maybe_bind(state, e, &ts);
        }
        Effect::Pp { action, amount, .. } => {
            let n = eval_amount(db, state, controller, Some(source), amount);
            let p = state.player_mut(controller);
            match action {
                PpAction::GainMax => {
                    p.pp_max = (p.pp_max + n).min(PP_CAP);
                }
                PpAction::Recover => p.recover_pp(n),
                PpAction::Spend => p.spend_pp(n),
            }
        }
        Effect::Crest { gain, player, .. } => {
            let who = match player {
                CrestPlayer::Self_ => controller,
                CrestPlayer::Opponent => controller.opponent(),
            };
            gain_crest(db, state, who, &gain.0, events);
        }
        Effect::RemoveCrests { select, banish, .. } => {
            remove_matching_crests(db, state, controller, select, *banish, events);
        }
        Effect::Countdown { select, delta, .. } => {
            let d = eval_amount(db, state, controller, Some(source), delta);
            if matches!(&**select, Selector::Pool(p) if p.zone == Zone::Crests) {
                apply_crest_countdown(db, state, controller, source, select, d, events)?;
            } else {
                let ts = resolve_select(db, state, controller, source, select);
                apply_each_captured(state, &ts, |st, t| countdown_opt(db, st, t, d, events))?;
            }
        }
        Effect::Counter {
            key, how, amount, ..
        } => {
            let n = eval_amount(db, state, controller, Some(source), amount);
            apply_counter(db, state, controller, source, key, *how, n, events)?;
        }
        Effect::Reanimate { max_cost, .. } => {
            let x = eval_amount(db, state, controller, Some(source), max_cost);
            let summoned = reanimate(db, state, controller, x, events)?;
            if let Some(t) = summoned {
                maybe_bind(state, e, &[t]);
            } else {
                maybe_bind(state, e, &[]);
            }
        }
        Effect::Replicate {
            ability, activate, ..
        } => {
            let activate = *activate == Some(true);
            replicate(db, state, controller, source, *ability, activate)?;
        }
        Effect::Ep {
            action,
            super_ep,
            amount,
            ..
        } => {
            let n = eval_amount(db, state, controller, Some(source), amount);
            // "Recover" never goes past the 2 points a match starts with (recording switch: it did).
            let most = if old_rules(db) {
                i32::MAX
            } else {
                EVOLUTION_POINTS
            };
            let p = state.player_mut(controller);
            match (*action, *super_ep) {
                (EpAction::Gain, false) => p.ep = (p.ep + n).min(most.max(p.ep)),
                (EpAction::Gain, true) => p.sep = (p.sep + n).min(most.max(p.sep)),
                (EpAction::Spend, false) => p.ep = (p.ep - n).max(0),
                (EpAction::Spend, true) => p.sep = (p.sep - n).max(0),
            }
        }
        Effect::SpellboostHand { times, select, .. } => {
            let n = eval_amount(db, state, controller, Some(source), times).max(0);
            if let Some(sel) = select {
                let ts = resolve_select_rolling(db, state, controller, source, sel)?;
                let ids: Vec<(PlayerId, u32)> = ts
                    .iter()
                    .filter_map(|t| match t {
                        TargetOpt::Hand { player, pos } => state
                            .player(*player)
                            .hand
                            .get(*pos as usize)
                            .map(|c| (*player, c.id)),
                        _ => None,
                    })
                    .collect();
                for (who, hid) in ids {
                    for _ in 0..n {
                        spellboost_instance(db, state, who, hid, events)?;
                    }
                }
            } else {
                for _ in 0..n {
                    spellboost_hand(db, state, controller, events)?;
                }
            }
        }
        Effect::LeaderModifier {
            select,
            max_defense,
            damage_cap,
            damage_taken_bonus,
            until,
            ..
        } => {
            let md_change = max_defense.as_ref().map(|md| match md {
                MaxDefenseChange::Set { set } => {
                    MdChange::Set(eval_amount(db, state, controller, Some(source), set))
                }
                MaxDefenseChange::Delta { delta } => {
                    MdChange::Delta(eval_amount(db, state, controller, Some(source), delta))
                }
                // Engine choice (not a ruling): ceil half — Lineage `11074110`.
                MaxDefenseChange::Halve { .. } => MdChange::Halve,
            });
            let cap_v = damage_cap
                .as_ref()
                .map(|a| eval_amount(db, state, controller, Some(source), a));
            let bonus_v = damage_taken_bonus
                .as_ref()
                .map(|a| eval_amount(db, state, controller, Some(source), a))
                .unwrap_or(0);
            let ts = resolve_select(db, state, controller, source, select);
            let players: Vec<PlayerId> = {
                let mut v: Vec<PlayerId> = ts
                    .iter()
                    .filter_map(|t| match t {
                        TargetOpt::Leader { player } => Some(*player),
                        _ => None,
                    })
                    .collect();
                if v.is_empty() {
                    v.push(controller);
                }
                v
            };
            for player in players {
                let p = state.player_mut(player);
                if let Some(change) = md_change {
                    match change {
                        MdChange::Set(v) => {
                            p.leader_max = v.max(0);
                        }
                        MdChange::Delta(v) => {
                            // Delta floors at 0; max 0 clamps defense to 0 and is lethal.
                            p.leader_max = (p.leader_max + v).max(0);
                        }
                        MdChange::Halve => {
                            p.leader_max = (p.leader_max + 1) / 2;
                        }
                    }
                    p.leader_defense = p.leader_defense.min(p.leader_max);
                }
                p.leader_mods.push(LeaderMod {
                    max_defense: None,
                    damage_cap: cap_v,
                    damage_taken_bonus: bonus_v,
                    until: *until,
                });
            }
            check_leader_lethal(state);
        }
        Effect::Cost {
            select,
            delta,
            set,
            until_end_of_turn,
            ..
        } => {
            for t in resolve_select(db, state, controller, source, select) {
                cost_opt(
                    state,
                    &t,
                    delta.as_ref(),
                    set.as_ref(),
                    until_end_of_turn.unwrap_or(false),
                    db,
                    controller,
                    source,
                );
            }
        }
        Effect::GrantAbility {
            select, ability, ..
        } => {
            if let Selector::Pool(p) = &**select {
                if p.zone == Zone::Crests {
                    for who in side_resolve::players_for_side(p.side, controller) {
                        for c in &mut state.player_mut(who).crests {
                            if p.kind == SelectorKind::Faith && !c.faith {
                                continue;
                            }
                            c.granted.push((**ability).clone());
                        }
                    }
                    return Ok(());
                }
            }
            for t in resolve_select(db, state, controller, source, select) {
                if let TargetOpt::Slot { player, slot } = t {
                    if let Some(f) = state.field_inst_mut(player, slot) {
                        f.grant_ability((**ability).clone());
                    }
                }
            }
        }
        Effect::RemoveAbilities { select, on, .. } => {
            let ts = resolve_select(db, state, controller, source, select);
            for t in &ts {
                remove_abilities_opt(db, state, t, on.as_deref());
            }
            maybe_bind(state, e, &ts);
        }
        Effect::Invoke { .. } => {
            apply_invoke(db, state, controller, source, events)?;
        }
        Effect::Transform { select, into, .. } => {
            let ts = resolve_select_rolling(db, state, controller, source, select)?;
            apply_each_captured(state, &ts, |st, t| transform_opt(db, st, t, into, events))?;
            maybe_bind(state, e, &ts);
        }
        Effect::Sequence { steps, wrap, .. } => {
            if steps.is_empty() {
                return Ok(());
            }
            let wrapping = wrap != &Some(false);
            let idx = sequence_index_of(state, source);
            if wrapping {
                let i = (idx as usize) % steps.len();
                set_sequence_index(state, source, ((i + 1) % steps.len()) as u32);
                push_effects(state, controller, source, steps[i].effects.clone());
            } else {
                let i = idx as usize;
                if i >= steps.len() {
                    return Ok(());
                }
                set_sequence_index(state, source, (i + 1) as u32);
                push_effects(state, controller, source, steps[i].effects.clone());
            }
        }
        Effect::AddToDeck {
            card,
            count,
            position,
            ..
        } => {
            let n = eval_amount(db, state, controller, Some(source), count).max(0);
            let mut added = Vec::new();
            for _ in 0..n {
                if let Some(t) = add_source_to_deck(db, state, controller, source, card, *position)?
                {
                    added.push(t);
                }
            }
            maybe_bind(state, e, &added);
        }
        Effect::RandomSplit {
            keys,
            times,
            effects,
            ..
        } => {
            let n = eval_amount(db, state, controller, Some(source), times);
            let counts = random_split_counts(state, keys, n)?;
            set_source_vars(state, source, keys, &counts);
            push_effects(state, controller, source, effects.clone());
        }
    }
    Ok(())
}

fn allied_clue_count(state: &State, who: PlayerId) -> i32 {
    state
        .player(who)
        .field
        .iter()
        .flatten()
        .filter(|c| c.is_clue())
        .map(|c| c.clue_count)
        .sum()
}

fn resource_payable(state: &State, who: PlayerId, res: PayResource, n: i32) -> bool {
    let p = state.player(who);
    match res {
        PayResource::Shadows => p.shadows >= n,
        PayResource::Earth => p.earth >= n,
        PayResource::Pp => p.usable_pp() >= n,
        PayResource::Faith => p.faith >= n,
        PayResource::Clues => allied_clue_count(state, who) >= n,
    }
}

/// The source is a spell that was played. Last Words and discarded cards use the same kind of
/// source; the card in the cemetery tells them apart (a follower that died is no spell).
fn is_played_spell(state: &State, source: SourceRef) -> bool {
    let SourceRef::Spell { player, card } = source else {
        return false;
    };
    let mut newest_first = state.player(player).cemetery.iter().rev();
    newest_first
        .find(|c| c.card == card)
        .is_some_and(|c| c.kind == CardKind::Spell)
}

fn pay_resource(
    db: &CardDb,
    state: &mut State,
    who: PlayerId,
    res: PayResource,
    n: i32,
    events: &mut Vec<Event>,
) -> Result<bool, Illegal> {
    if !resource_payable(state, who, res, n) {
        return Ok(false);
    }
    match res {
        PayResource::Shadows => {
            state.player_mut(who).shadows -= n;
            Ok(true)
        }
        PayResource::Earth => {
            let p = state.player_mut(who);
            if p.earth >= n {
                p.earth -= n;
                if p.earth <= 0 {
                    if let Some(slot) = p.earth_slot.take() {
                        if let Some(inst) = p.field[slot as usize].take() {
                            p.shadows += 1;
                            p.cemetery.push(inst);
                            p.compact_field();
                        }
                    }
                    p.earth = 0;
                }
                Ok(true)
            } else {
                Ok(false)
            }
        }
        PayResource::Pp => {
            state.player_mut(who).spend_pp(n);
            Ok(true)
        }
        PayResource::Faith => {
            state.player_mut(who).faith -= n;
            Ok(true)
        }
        PayResource::Clues => {
            let slot = state
                .player(who)
                .field
                .iter()
                .enumerate()
                .find_map(|(i, s)| s.as_ref().filter(|c| c.is_clue()).map(|_| i as u8));
            let Some(slot) = slot else {
                return Ok(false);
            };
            let Some(inst) = state.field_inst_mut(who, slot) else {
                return Ok(false);
            };
            if inst.clue_count < n {
                return Ok(false);
            }
            inst.clue_count -= n;
            if inst.clue_count <= 0 {
                // Zero destroys (shadow, LW, destroy reactions) — not banish.
                destroy_slot(db, state, who, slot, false, events)?;
            }
            Ok(true)
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn apply_counter(
    db: &CardDb,
    state: &mut State,
    who: PlayerId,
    source: SourceRef,
    key: &CounterKey,
    how: CounterHow,
    n: i32,
    events: &mut Vec<Event>,
) -> Result<(), Illegal> {
    match key {
        CounterKey::Named(NamedCounter::Combo) => {
            let p = state.player_mut(who);
            p.combo = if how == CounterHow::Set {
                n
            } else {
                p.combo + n
            };
            events.push(Event::Counter {
                key: "combo".into(),
                value: p.combo,
            });
        }
        CounterKey::Named(NamedCounter::Earth) => {
            if how == CounterHow::Set {
                let p = state.player_mut(who);
                p.earth = n;
                events.push(Event::Counter {
                    key: "earth".into(),
                    value: p.earth,
                });
                return Ok(());
            }
            if state.player(who).earth_slot.is_some() {
                // Holder on the field: spells (and Engage) raise the stack.
                // Owner 2026-09-10: a full board still allows this.
                let p = state.player_mut(who);
                p.earth += n;
                events.push(Event::Counter {
                    key: "earth".into(),
                    value: p.earth,
                });
                return Ok(());
            }
            // No holder: summon one Magic Sediment with sigil count X
            // (glossary). Full field → excess skipped, the sigil is lost.
            let sediment = CardId::parse("90031210").expect("sediment id");
            let src = CardSource::Named { named: sediment };
            summon_source(db, state, who, &src, source, false, &[], false, events)?;
            if state.player(who).earth_slot.is_some() && n > 1 {
                state.player_mut(who).earth = n;
            }
            events.push(Event::Counter {
                key: "earth".into(),
                value: state.player(who).earth,
            });
        }
        CounterKey::Named(NamedCounter::Faith) => {
            let p = state.player_mut(who);
            p.faith = if how == CounterHow::Set {
                n
            } else {
                p.faith + n
            };
            events.push(Event::Counter {
                key: "faith".into(),
                value: p.faith,
            });
        }
        CounterKey::Named(NamedCounter::Shadows) => {
            let p = state.player_mut(who);
            p.shadows = if how == CounterHow::Set {
                n
            } else {
                p.shadows + n
            };
        }
        CounterKey::Var { var } => {
            if let SourceRef::Field { player, id } | SourceRef::Hand { player, id } = source {
                let p = state.player_mut(player);
                if let Some(h) = p.hand.iter_mut().find(|c| c.id == id) {
                    let e = h.vars.entry(*var).or_insert(0);
                    *e = if how == CounterHow::Set { n } else { *e + n };
                }
                if let Some(slot) = p.field.iter_mut().flatten().find(|c| c.id == id) {
                    let e = slot.vars.entry(*var).or_insert(0);
                    *e = if how == CounterHow::Set { n } else { *e + n };
                }
            }
        }
        _ => {}
    }
    Ok(())
}

/// Between the Strike / Clash wave and combat damage (rulebook "Combat Timing Specifics" 5 and 6,
/// official Q&A Medusa): a super-evolved attacker whose Strike or Clash destroyed its target deals
/// the 1 damage now. The Last Words raised by that wave are next in the queue and resolve before
/// the damage exchange, because `AfterCombat` is the next frame.
fn after_strikes(db: &CardDb, state: &mut State, events: &mut Vec<Event>) {
    if let Some(WorkFrame::Aftermath(Aftermath::AfterCombat {
        attacker_player,
        defender_id: Some(defender_id),
        knockback: true,
        ..
    })) = state.pending_work.last()
    {
        let (opp, id) = (attacker_player.opponent(), *defender_id);
        if state.find_field(opp, id).is_none() {
            deal_leader(db, state, opp, 1, events);
        }
    }
}

/// Official glossary (Ambush): "Ambush is lost when the follower attacks or deals damage with an
/// ability."
fn end_ambush_of(db: &CardDb, state: &mut State, source: SourceRef) {
    let SourceRef::Field { player, id } = source else {
        return;
    };
    if old_rules(db) {
        return;
    }
    let Some(slot) = state.find_field(player, id) else {
        return;
    };
    if state
        .field_inst(player, slot)
        .is_some_and(|c| c.ambush_blocks())
    {
        if let Some(f) = state.field_inst_mut(player, slot) {
            f.traits.ambush = None;
            f.flags.ambush_active = false;
        }
    }
}

fn fighter(player: PlayerId, slot: u8, inst: &CardInstance) -> Fighter {
    Fighter {
        player,
        slot: Slot(slot),
        attack: inst.attack,
        defense: inst.defense,
    }
}

fn combat_damage(
    db: &CardDb,
    state: &mut State,
    me: PlayerId,
    attacker_id: u32,
    target: AttackTarget,
    defender_id: Option<u32>,
    events: &mut Vec<Event>,
) -> Result<(), Illegal> {
    let Some(slot) = state.find_field(me, attacker_id) else {
        return Ok(());
    };
    let Some(att) = state.field_inst(me, slot).cloned() else {
        return Ok(());
    };
    let knockback = att.super_evolved;
    let opp = me.opponent();
    match target {
        AttackTarget::Leader => {
            events.push(Event::Combat {
                attacker: fighter(me, slot, &att),
                defender: None,
            });
            let dealt = deal_leader(db, state, opp, att.attack.max(0), events);
            if att.is_drain() {
                restore_leader(db, state, me, dealt, events);
            }
        }
        AttackTarget::Slot(ds) => {
            // Knockback keys off the defender captured at declaration, not
            // whoever compacted into `ds` after other deaths (E23).
            let def_slot = match defender_id {
                Some(id) => match state.find_field(opp, id) {
                    Some(slot) => slot,
                    None => {
                        // New order: `after_strikes` has already dealt the knockback.
                        if knockback && old_rules(db) {
                            deal_leader(db, state, opp, 1, events);
                        }
                        return Ok(());
                    }
                },
                None => ds.0,
            };
            let Some(def) = state.field_inst(opp, def_slot).cloned() else {
                return Ok(());
            };
            // Strike / Clash resolve first. A follower already at 0 defense
            // (or an attacker killed by Clash) does not exchange combat damage.
            if att.defense <= 0 || def.defense <= 0 {
                return Ok(());
            }
            events.push(Event::Combat {
                attacker: fighter(me, slot, &att),
                defender: Some(fighter(opp, def_slot, &def)),
            });
            let dealt = deal_follower(db, state, opp, def_slot, att.attack.max(0), me, events);
            let _ = deal_follower(db, state, me, slot, def.attack.max(0), opp, events);
            if att.is_drain() {
                // Barrier (and own-turn SE protection) can reduce the instance
                // to 0; Drain restores the damage actually dealt (rulebook).
                restore_leader(db, state, me, dealt, events);
            }
            // Bane even at 0 — rulebook Bane
            if att.is_bane() {
                if let Some(dslot) = state.find_field(opp, def.id) {
                    if let Some(d) = state.field_inst(opp, dslot) {
                        if !bane_blocked(state, opp, d) {
                            destroy_slot(db, state, opp, dslot, false, events)?;
                        }
                    }
                }
            }
            if def.is_bane() {
                if let Some(a) = state.field_inst(me, slot) {
                    if !bane_blocked(state, me, a) {
                        destroy_slot(db, state, me, slot, false, events)?;
                    }
                }
            }
            settle_deaths(db, state, events)?;
            let target_dead = state.find_field(opp, def.id).is_none();
            if knockback && target_dead {
                deal_leader(db, state, opp, 1, events);
            }
        }
    }
    Ok(())
}

/// Cannot be destroyed by abilities/effects (including Bane): printed
/// `cantBeDestroyedByAbilities`, Earth Sigil (official glossary 2026-09-10),
/// or super-evolved on the owner's turn (E31).
fn bane_blocked(state: &State, owner: PlayerId, inst: &CardInstance) -> bool {
    inst.traits.cant_be_destroyed_by_abilities == Some(true)
        || inst.is_earth_sigil()
        || (inst.super_evolved && state.active == owner)
}

fn deal_to_opt(
    db: &CardDb,
    state: &mut State,
    _ctrl: PlayerId,
    t: &TargetOpt,
    n: i32,
    events: &mut Vec<Event>,
) -> Result<(), Illegal> {
    match t {
        TargetOpt::Leader { player } => {
            let _ = deal_leader(db, state, *player, n, events);
        }
        TargetOpt::Slot { player, slot } => {
            let _ = deal_follower(db, state, *player, *slot, n, *player, events);
        }
        _ => {}
    }
    Ok(())
}

fn deal_leader(
    db: &CardDb,
    state: &mut State,
    who: PlayerId,
    raw: i32,
    events: &mut Vec<Event>,
) -> i32 {
    let bonus = state.player(who).damage_taken_bonus();
    let mut amt = raw + bonus;
    if let Some(cap) = state.player(who).damage_cap() {
        amt = amt.min(cap);
    }
    amt = amt.max(0);
    // Barrier on leader is modeled as a leader_mod? skip — no M1 card
    let track = state.track_leader_damage_this_turn;
    let p = state.player_mut(who);
    p.leader_defense = (p.leader_defense - amt).max(0);
    let lethal = p.leader_defense <= 0;
    // 0 damage still counts as damage taken (official FAQ; Almina / Snow Day).
    if track {
        p.leader_taken_damage_this_turn = true;
    }
    events.push(Event::Damage {
        target: EventTarget::Leader(who),
        amount: amt,
        lethal,
    });
    // Crests such as Vania fire even on 0. No listeners in games without those cards.
    raise_when(db, state, who, EventName::LeaderDamaged, None, who);
    if lethal {
        check_leader_lethal(state);
    }
    amt
}

/// Simultaneous leader lethal ⇒ the **active** player loses. Rulebook Win/Loss.
fn check_leader_lethal(state: &mut State) {
    let a_dead = state.player(PlayerId::A).leader_defense <= 0;
    let b_dead = state.player(PlayerId::B).leader_defense <= 0;
    if a_dead && b_dead {
        state.winner = Some(state.active.opponent());
        state.phase = Phase::Terminal;
    } else if a_dead {
        state.winner = Some(PlayerId::B);
        state.phase = Phase::Terminal;
    } else if b_dead {
        state.winner = Some(PlayerId::A);
        state.phase = Phase::Terminal;
    }
}

fn deal_follower(
    db: &CardDb,
    state: &mut State,
    who: PlayerId,
    slot: u8,
    raw: i32,
    _src_player: PlayerId,
    events: &mut Vec<Event>,
) -> i32 {
    let active = state.active;
    let Some(f) = state.field_inst_mut(who, slot) else {
        return 0;
    };
    let mut amt = raw;
    // "takes N more damage" stacks and applies to a 0-damage event — 2026-08-31
    // (follower-level bonus not separately stored in M1 beyond leader mods)
    // 0 damage is damage taken: it also uses up Barrier (official FAQ: "takes damage and isn't
    // destroyed" activates against a 0-attack follower; GameWith and the Japanese wiki on Barrier).
    if raw <= 0 && old_rules(db) {
        amt = 0;
    } else if f.is_barrier() {
        f.traits.barrier = None;
        amt = 0;
    } else if f.super_evolved && active == who {
        // own-turn protection: damage to 0 but counts as taking damage — 2026-08-23
        amt = 0;
    }
    if let Some(cap) = f.traits.damage_cap {
        amt = amt.min(cap);
    }
    amt = amt.max(0);
    f.defense -= amt;
    let lethal = f.defense <= 0;
    events.push(Event::Damage {
        target: EventTarget::Slot(who, Slot(slot)),
        amount: amt,
        lethal,
    });
    amt
}

fn restore_opt(db: &CardDb, state: &mut State, t: &TargetOpt, n: i32, events: &mut Vec<Event>) {
    match t {
        TargetOpt::Leader { player } => restore_leader(db, state, *player, n, events),
        TargetOpt::Slot { player, slot } => {
            if let Some(f) = state.field_inst_mut(*player, *slot) {
                let room = (f.max_defense - f.defense).max(0);
                let g = n.min(room);
                f.defense += g;
                events.push(Event::Restore {
                    target: EventTarget::Slot(*player, Slot(*slot)),
                    amount: g,
                });
            }
        }
        _ => {}
    }
}

fn restore_leader(db: &CardDb, state: &mut State, who: PlayerId, n: i32, events: &mut Vec<Event>) {
    let p = state.player_mut(who);
    let room = (p.leader_max - p.leader_defense).max(0);
    let g = n.min(room);
    p.leader_defense += g;
    events.push(Event::Restore {
        target: EventTarget::Leader(who),
        amount: g,
    });
    // Any restore effect that resolves counts as "restored", including a
    // 0-heal at max defense (official Q&A Burnite `10144110`).
    raise_when(db, state, who, EventName::LeaderRestored, None, who);
}

#[derive(Clone, Copy)]
enum MdChange {
    Set(i32),
    Delta(i32),
    Halve,
}

fn buff_opt(db: &CardDb, state: &mut State, t: &TargetOpt, da: i32, dd: i32, eot: bool) {
    match t {
        TargetOpt::Slot { player, slot } => {
            if let Some(f) = state.field_inst_mut(*player, *slot) {
                f.attack += da;
                f.max_defense += dd;
                f.defense += dd;
                if eot {
                    f.flags.eot_attack += da;
                    f.flags.eot_defense += dd;
                }
            }
            if (da > 0 || dd > 0) && state.field_inst(*player, *slot).is_some() {
                if let Some(inst) = state.field_inst(*player, *slot).cloned() {
                    raise_when(
                        db,
                        state,
                        *player,
                        EventName::SelfBuffedUp,
                        Some(&inst),
                        *player,
                    );
                }
            }
        }
        TargetOpt::Hand { player, pos } => {
            if let Some(h) = state.player_mut(*player).hand.get_mut(*pos as usize) {
                h.attack += da;
                h.max_defense += dd;
                h.defense += dd;
            }
        }
        TargetOpt::Deck { player, id } => {
            if let Some(c) = state
                .player_mut(*player)
                .deck
                .iter_mut()
                .find(|c| c.id == *id)
            {
                c.attack += da;
                c.max_defense += dd;
                c.defense += dd;
            }
        }
        _ => {}
    }
}

fn set_stats_opt(state: &mut State, t: &TargetOpt, atk: i32, def: i32) {
    match t {
        TargetOpt::Slot { player, slot } => {
            if let Some(f) = state.field_inst_mut(*player, *slot) {
                f.attack = atk;
                f.defense = def;
                f.max_defense = def;
            }
        }
        TargetOpt::Hand { player, pos } => {
            if let Some(h) = state.player_mut(*player).hand.get_mut(*pos as usize) {
                h.attack = atk;
                h.defense = def;
                h.max_defense = def;
            }
        }
        TargetOpt::Deck { player, id } => {
            if let Some(c) = state
                .player_mut(*player)
                .deck
                .iter_mut()
                .find(|c| c.id == *id)
            {
                c.attack = atk;
                c.defense = def;
                c.max_defense = def;
            }
        }
        _ => {}
    }
}

fn swap_stats_opt(state: &mut State, t: &TargetOpt) {
    match t {
        TargetOpt::Slot { player, slot } => {
            if let Some(f) = state.field_inst_mut(*player, *slot) {
                let old_atk = f.attack;
                let old_def = f.defense;
                f.attack = old_def;
                f.defense = old_atk;
                f.max_defense = old_atk;
            }
        }
        TargetOpt::Hand { player, pos } => {
            if let Some(h) = state.player_mut(*player).hand.get_mut(*pos as usize) {
                let old_atk = h.attack;
                let old_def = h.defense;
                h.attack = old_def;
                h.defense = old_atk;
                h.max_defense = old_atk;
            }
        }
        TargetOpt::Deck { player, id } => {
            if let Some(c) = state
                .player_mut(*player)
                .deck
                .iter_mut()
                .find(|c| c.id == *id)
            {
                let old_atk = c.attack;
                let old_def = c.defense;
                c.attack = old_def;
                c.defense = old_atk;
                c.max_defense = old_atk;
            }
        }
        _ => {}
    }
}

/// Grant keywords and return how many more attacks the follower has this turn.
///
/// "Can attack N times per turn" is a budget, not N extra attacks: a second grant of the same N adds
/// nothing (rulebook "Attacks per turn"; official Q&As Verdilia & Castelle and Send 'Em Packing on
/// Armes). Recording switch: every grant added attacks, so Crest: Verdilia & Castelle never ran out.
///
/// A temporary grant remembers only what it adds, so its end never takes away a printed or lasting
/// ability (Maximum Love Bomb on Galleon). A lasting grant takes over an ability that was only
/// temporary until then (Leona's Ambush on Agent of the Testaments).
fn grant_traits_to(
    inst: &mut CardInstance,
    traits: &Traits,
    until: Option<&Until>,
    caster: PlayerId,
    old_rules: bool,
) -> i32 {
    let mut traits = traits.clone();
    if let Some(n) = traits.attacks_per_turn.filter(|_| !old_rules) {
        let now = inst.traits.attacks_per_turn.unwrap_or(1);
        traits.attacks_per_turn = (n > now).then_some(1 + n - now);
    }
    let more_attacks = traits.attacks_per_turn.map_or(0, |n| (n - 1).max(0));
    if let Some(until) = until {
        let mut added = traits.clone();
        if !old_rules {
            let mut lasting = inst.traits.clone();
            for g in &inst.temp_traits {
                lasting = lasting.without_keywords_of(&g.traits);
            }
            added = added.without_keywords_of(&lasting);
        }
        inst.temp_traits.push(TempTraitGrant {
            traits: added,
            until: *until,
            caster,
        });
    } else if !old_rules {
        for g in &mut inst.temp_traits {
            g.traits = std::mem::take(&mut g.traits).without_keywords_of(&traits);
        }
    }
    inst.traits.merge_grant(&traits);
    more_attacks
}

fn grant_tribes_opt(state: &mut State, t: &TargetOpt, tribes: &[crate::card::Tribe]) {
    // Reanimate's Departed grant: on the instance only — a later printed copy
    // does not inherit it (official glossary). Bergent `11134110` is the same
    // shape for Snowman.
    let inst = match t {
        TargetOpt::Slot { player, slot } => state.field_inst_mut(*player, *slot),
        TargetOpt::Hand { player, pos } => state.player_mut(*player).hand.get_mut(*pos as usize),
        TargetOpt::Deck { player, id } => state
            .player_mut(*player)
            .deck
            .iter_mut()
            .find(|c| c.id == *id),
        _ => None,
    };
    let Some(c) = inst else {
        return;
    };
    for tribe in tribes {
        if !c.statics.tribes.contains(tribe) {
            c.statics.tribes.push(*tribe);
        }
    }
}

fn grant_traits_opt(
    db: &CardDb,
    state: &mut State,
    caster: PlayerId,
    t: &TargetOpt,
    traits: &Traits,
    until: Option<&Until>,
) {
    let old = old_rules(db);
    match t {
        TargetOpt::Slot { player, slot } => {
            if let Some(f) = state.field_inst_mut(*player, *slot) {
                f.flags.attacks_left += grant_traits_to(f, traits, until, caster, old);
                if traits.ambush == Some(true) {
                    f.flags.ambush_active = true;
                }
            }
        }
        TargetOpt::Hand { player, pos } => {
            if let Some(h) = state.player_mut(*player).hand.get_mut(*pos as usize) {
                grant_traits_to(h, traits, until, caster, old);
            }
        }
        TargetOpt::Deck { player, id } => {
            if let Some(c) = state
                .player_mut(*player)
                .deck
                .iter_mut()
                .find(|c| c.id == *id)
            {
                grant_traits_to(c, traits, until, caster, old);
            }
        }
        _ => {}
    }
}

fn remove_abilities_opt(db: &CardDb, state: &mut State, t: &TargetOpt, on: Option<&[TriggerTag]>) {
    // Recording switch: "remove all abilities" left the keywords.
    let keywords = !old_rules(db);
    match t {
        TargetOpt::Slot { player, slot } => {
            if let Some(f) = state.field_inst_mut(*player, *slot) {
                f.remove_granted_abilities(on, keywords);
            }
        }
        TargetOpt::Hand { player, pos } => {
            if let Some(h) = state.player_mut(*player).hand.get_mut(*pos as usize) {
                h.remove_granted_abilities(on, keywords);
            }
        }
        TargetOpt::Deck { player, id } => {
            if let Some(c) = state
                .player_mut(*player)
                .deck
                .iter_mut()
                .find(|c| c.id == *id)
            {
                c.remove_granted_abilities(on, keywords);
            }
        }
        _ => {}
    }
}

fn target_as_card(state: &State, t: &TargetOpt) -> Option<TargetOpt> {
    match t {
        TargetOpt::Slot { player, slot } => state
            .field_inst(*player, *slot)
            .map(|c| TargetOpt::Card(c.card)),
        TargetOpt::Hand { player, pos } => state
            .player(*player)
            .hand
            .get(*pos as usize)
            .map(|c| TargetOpt::Card(c.card)),
        TargetOpt::Deck { player, id } => state
            .player(*player)
            .deck
            .iter()
            .find(|c| c.id == *id)
            .map(|c| TargetOpt::Card(c.card)),
        TargetOpt::Card(id) => Some(TargetOpt::Card(*id)),
        _ => None,
    }
}

fn remove_traits_opt(state: &mut State, t: &TargetOpt, traits: &Traits) {
    if let TargetOpt::Slot { player, slot } = t {
        if let Some(f) = state.field_inst_mut(*player, *slot) {
            f.traits.merge_remove(traits);
            if traits.ambush == Some(true) {
                f.flags.ambush_active = false;
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn cost_opt(
    state: &mut State,
    t: &TargetOpt,
    delta: Option<&Amount>,
    set: Option<&Amount>,
    eot: bool,
    db: &CardDb,
    controller: PlayerId,
    source: SourceRef,
) {
    let set_v = set.map(|s| eval_amount(db, state, controller, Some(source), s));
    let delta_v = delta.map(|d| eval_amount(db, state, controller, Some(source), d));
    let inst = match t {
        TargetOpt::Hand { player, pos } => state.player_mut(*player).hand.get_mut(*pos as usize),
        TargetOpt::Slot { player, slot } => state.field_inst_mut(*player, *slot),
        TargetOpt::Deck { player, id } => state
            .player_mut(*player)
            .deck
            .iter_mut()
            .find(|c| c.id == *id),
        _ => None,
    };
    if let Some(inst) = inst {
        change_cost(inst, set_v, delta_v, eot, old_rules(db));
    }
}

/// One cost change. While an "until the end of the turn" change is running, `eot_cost` holds the
/// cost the card goes back to, so a lasting change has to reach that value as well.
fn change_cost(
    inst: &mut CardInstance,
    set: Option<i32>,
    delta: Option<i32>,
    eot: bool,
    old_rules: bool,
) {
    let changed = |cost: i32| match (set, delta) {
        (Some(s), _) => s.max(0),
        (None, Some(d)) => (cost + d).max(0),
        (None, None) => cost.max(0),
    };
    if eot {
        inst.flags.eot_cost.get_or_insert(inst.cost);
    } else if let Some(back_to) = inst.flags.eot_cost.as_mut().filter(|_| !old_rules) {
        *back_to = changed(*back_to);
    }
    inst.cost = changed(inst.cost);
}

fn leave_redirects_to_banish(db: &CardDb, inst: &CardInstance) -> bool {
    let printed = db
        .card(inst.card)
        .map_or(&[][..], |card| form_abilities(db, card, inst));
    printed
        .iter()
        .chain(inst.granted.iter())
        .enumerate()
        .any(|(ord, a)| {
            matches!(a, Ability::Leave { .. })
                && (old_rules(db) || is_live(printed, inst, ord, a))
                && a.effects().iter().any(effect_is_banish_self)
        })
}

/// Raise banished-from-field observers for a field card that is leaving via
/// banish (including Ghost leave-redirect). Same events as `banish_from_field`.
fn raise_banished_from_field(db: &CardDb, state: &mut State, who: PlayerId, inst: &CardInstance) {
    raise_when(db, state, who, EventName::SelfBanished, Some(inst), who);
    raise_when(db, state, who, EventName::AllyCardBanished, Some(inst), who);
    if inst.kind == CardKind::Follower {
        raise_when(
            db,
            state,
            who.opponent(),
            EventName::EnemyFollowerBanished,
            Some(inst),
            who,
        );
    }
}

fn effect_is_banish_self(e: &Effect) -> bool {
    match e {
        Effect::Banish { select, .. } => {
            matches!(select.as_ref(), Selector::Ref(r) if r.pick == RefPick::Self_)
        }
        Effect::Seq { effects, .. } | Effect::Pay { effects, .. } => {
            effects.iter().any(effect_is_banish_self)
        }
        _ => false,
    }
}

fn queue_last_words(db: &CardDb, state: &mut State, who: PlayerId, inst: &CardInstance, slot: u8) {
    if static_suppresses_tag(db, state, inst, who, TriggerTag::LastWords) {
        return;
    }
    let cat = if who == state.active { 4 } else { 6 };
    let src = SourceRef::Spell {
        player: who,
        card: inst.card,
    };
    let mut printed = 0u8;
    if inst.kind == CardKind::Amulet {
        if let Ok(card) = db.card(inst.card) {
            if card.kind() == CardKind::Follower {
                // Crystallize form: Last Words from the amulet mode, not the follower.
                for m in card.modes() {
                    if let Mode::Crystallize {
                        abilities: Some(abs),
                        ..
                    } = m
                    {
                        for a in abs {
                            if matches!(a, Ability::LastWords { .. }) {
                                state.queue.push(QueuedTrigger {
                                    category: cat,
                                    entry: slot as u32,
                                    printed_order: printed,
                                    controller: who,
                                    source: src,
                                    tag: TriggerTag::LastWords,
                                    effects: a.effects_shared(),
                                    subject: None,
                                    subject_id: None,
                                });
                                printed += 1;
                            }
                        }
                    }
                }
                for a in &inst.granted {
                    if matches!(a, Ability::LastWords { .. }) {
                        state.queue.push(QueuedTrigger {
                            category: cat,
                            entry: slot as u32,
                            printed_order: printed,
                            controller: who,
                            source: src,
                            tag: TriggerTag::LastWords,
                            effects: a.effects_shared(),
                            subject: None,
                            subject_id: None,
                        });
                        printed += 1;
                    }
                }
                return;
            }
        }
    }
    if inst.statics.printed_tags.contains("lastWords") {
        if let Ok(card) = db.card(inst.card) {
            for a in card.abilities() {
                if matches!(a, Ability::LastWords { .. }) {
                    state.queue.push(QueuedTrigger {
                        category: cat,
                        entry: slot as u32,
                        printed_order: printed,
                        controller: who,
                        source: src,
                        tag: TriggerTag::LastWords,
                        effects: a.effects_shared(),
                        subject: None,
                        subject_id: None,
                    });
                    printed += 1;
                }
            }
        }
    }
    for a in &inst.granted {
        if matches!(a, Ability::LastWords { .. }) {
            state.queue.push(QueuedTrigger {
                category: cat,
                entry: slot as u32,
                printed_order: printed,
                controller: who,
                source: src,
                tag: TriggerTag::LastWords,
                effects: a.effects_shared(),
                subject: None,
                subject_id: None,
            });
            printed += 1;
        }
    }
}

/// Super-evolve own-turn: legal candidate, destroy from an ability/effect
/// fizzles (E31). Lethal 0-defense still goes through `destroy_slot`.
fn destroy_by_ability(
    db: &CardDb,
    state: &mut State,
    who: PlayerId,
    slot: u8,
    events: &mut Vec<Event>,
) -> Result<(), Illegal> {
    let Some(peek) = state.player(who).field[slot as usize].as_ref() else {
        return Ok(());
    };
    if bane_blocked(state, who, peek) {
        return Ok(());
    }
    destroy_slot(db, state, who, slot, false, events)
}

fn destroy_slot(
    db: &CardDb,
    state: &mut State,
    who: PlayerId,
    slot: u8,
    no_lw: bool,
    events: &mut Vec<Event>,
) -> Result<(), Illegal> {
    let Some(inst) = state.player_mut(who).field[slot as usize].take() else {
        return Ok(());
    };
    if leave_redirects_to_banish(db, &inst) {
        // Ghost-style "When this card leaves the field, banish it."
        // JA 場を離れる場合、これを消滅 — banished from the field (Nocturne
        // `11054110` / Solemn `11052110` / Amanuensis `11053110` ally_card_banished).
        // Keep destroy-observer raises for pre-existing destroy reactions; also
        // raise banished-from-field observers (brief: all four banish routes).
        events.push(Event::Banish {
            card: inst.card,
            from: ZoneLabel::Field,
        });
        raise_banished_from_field(db, state, who, &inst);
        raise_when(
            db,
            state,
            who,
            EventName::AllyFollowerDestroyed,
            Some(&inst),
            who,
        );
        raise_when(
            db,
            state,
            who.opponent(),
            EventName::EnemyFollowerDestroyed,
            Some(&inst),
            who,
        );
        state.player_mut(who).banished.push(inst);
        state.player_mut(who).compact_field();
        return Ok(());
    }
    events.push(Event::Destroy {
        slot: Slot(slot),
        card: inst.card,
    });
    match inst.kind {
        CardKind::Follower => {
            raise_when(
                db,
                state,
                who,
                EventName::AllyFollowerDestroyed,
                Some(&inst),
                who,
            );
            raise_when(
                db,
                state,
                who.opponent(),
                EventName::EnemyFollowerDestroyed,
                Some(&inst),
                who,
            );
        }
        CardKind::Amulet => {
            raise_when(
                db,
                state,
                who,
                EventName::AllyAmuletDestroyed,
                Some(&inst),
                who,
            );
        }
        CardKind::Spell => {}
    }
    if inst.kind == CardKind::Follower || inst.kind == CardKind::Amulet {
        state
            .player_mut(who)
            .destroyed_history
            .push(DestroyedRecord {
                card: inst.card,
                base_cost: inst.base_cost,
                kind: inst.kind,
                owner: who,
                from_field: true,
            });
    }
    if !no_lw {
        queue_last_words(db, state, who, &inst, slot);
    }
    state.player_mut(who).shadows += 1;
    state.player_mut(who).cemetery.push(inst);
    state.player_mut(who).compact_field();
    Ok(())
}

fn banish_opt(db: &CardDb, state: &mut State, t: &TargetOpt, events: &mut Vec<Event>) {
    match t {
        TargetOpt::Slot { player, slot } => {
            let _ = banish_from_field(db, state, *player, *slot, events);
        }
        TargetOpt::Hand { player, pos } if (*pos as usize) < state.player(*player).hand.len() => {
            let inst = state.player_mut(*player).hand.remove(*pos as usize);
            events.push(Event::Banish {
                card: inst.card,
                from: ZoneLabel::Hand,
            });
            state.note_public_removal(*player, inst.card);
            state.player_mut(*player).banished.push(inst);
        }
        TargetOpt::Deck { player, id } => {
            if let Some(i) = state.player(*player).deck.iter().position(|c| c.id == *id) {
                let inst = state.player_mut(*player).deck.remove(i);
                events.push(Event::Banish {
                    card: inst.card,
                    from: ZoneLabel::Deck,
                });
                state.note_public_removal(*player, inst.card);
                state.player_mut(*player).banished.push(inst);
            }
        }
        _ => {}
    }
}

fn bounce_opt(
    db: &CardDb,
    state: &mut State,
    controller: PlayerId,
    t: &TargetOpt,
    events: &mut Vec<Event>,
) -> Result<(), Illegal> {
    match t {
        TargetOpt::Slot { player, slot } => {
            if let Some(inst) = state.player_mut(*player).field[*slot as usize].take() {
                queue_leave(db, state, *player, &inst, *slot);
                forget_sigils_of(db, state, *player, &inst);
                state.player_mut(*player).compact_field();
                let inst = reset_off_field(db, inst);
                let card = inst.card;
                if put_in_hand(state, *player, inst, events) {
                    state.note_public_addition(*player, card);
                }
            }
        }
        TargetOpt::Card(id) => {
            // Search / put-from-deck: the pick (if random) already ran.
            for who in [controller, controller.opponent()] {
                if let Some(inst) = remove_from_deck_by_id(state, who, *id) {
                    put_in_hand(state, controller, inst, events);
                    break;
                }
            }
        }
        TargetOpt::Deck { player, id } => {
            if let Some(pos) = state.player(*player).deck.iter().position(|c| c.id == *id) {
                let inst = state.player_mut(*player).deck.remove(pos);
                put_in_hand(state, controller, inst, events);
            }
        }
        _ => {}
    }
    Ok(())
}

fn return_deck_opt(db: &CardDb, state: &mut State, t: &TargetOpt) {
    match t {
        TargetOpt::Hand { player, pos } if (*pos as usize) < state.player(*player).hand.len() => {
            let inst = state.player_mut(*player).hand.remove(*pos as usize);
            insert_deck_random(state, *player, inst);
        }
        TargetOpt::Slot { player, slot } => {
            if let Some(inst) = state.player_mut(*player).field[*slot as usize].take() {
                queue_leave(db, state, *player, &inst, *slot);
                forget_sigils_of(db, state, *player, &inst);
                state.player_mut(*player).compact_field();
                let inst = reset_off_field(db, inst);
                state.note_public_addition(*player, inst.card);
                insert_deck_random(state, *player, inst);
            }
        }
        _ => {}
    }
}

/// `position: random` — the old emitter records a `raw` shuffle that replay
/// ignores, so this must not emit a comparable pick. Deck order is not in
/// CanonicalState (multiset). Append so the oldest copy of an id stays first;
/// draws take that copy when the recorded pick is only the id. Only a deck that
/// is drawn in its order gives the card a place by chance.
fn insert_deck_random(state: &mut State, who: PlayerId, inst: CardInstance) {
    let len = state.player(who).deck.len();
    let at = state.rng.place_in_deck(who, len);
    state.player_mut(who).deck.insert(at, inst);
}

/// Field → hand/deck is a fresh printed copy. `was_fused` is the one flag
/// that stays (ruling 2026-08-29).
fn reset_off_field(db: &CardDb, inst: CardInstance) -> CardInstance {
    let Ok(card) = db.card(inst.card) else {
        return inst;
    };
    let mut neu = CardInstance::from_card(card, inst.id);
    neu.flags.was_fused = inst.flags.was_fused;
    neu
}

fn discard_opt(
    db: &CardDb,
    state: &mut State,
    t: &TargetOpt,
    events: &mut Vec<Event>,
) -> Result<(), Illegal> {
    if let TargetOpt::Hand { player, pos } = t {
        if (*pos as usize) < state.player(*player).hand.len() {
            let inst = state.player_mut(*player).hand.remove(*pos as usize);
            if let Ok(card) = db.card(inst.card) {
                for a in card.abilities() {
                    if matches!(a, Ability::Discarded { .. }) {
                        if static_suppresses_tag(db, state, &inst, *player, TriggerTag::Discarded) {
                            continue;
                        }
                        state.queue.push(QueuedTrigger {
                            category: if *player == state.active { 4 } else { 6 },
                            entry: *pos as u32,
                            printed_order: 0,
                            controller: *player,
                            source: SourceRef::Spell {
                                player: *player,
                                card: inst.card,
                            },
                            tag: TriggerTag::Discarded,
                            effects: a.effects_shared(),
                            subject: None,
                            subject_id: None,
                        });
                    }
                }
            }
            state.player_mut(*player).shadows += 1;
            state.note_public_removal(*player, inst.card);
            if discard_is_hidden(db, inst.card) {
                state.note_hidden_removal(*player, inst.id, inst.card);
            }
            state.player_mut(*player).cemetery.push(inst);
        }
    }
    let _ = events;
    Ok(())
}

fn countdown_opt(
    db: &CardDb,
    state: &mut State,
    t: &TargetOpt,
    delta: i32,
    events: &mut Vec<Event>,
) -> Result<(), Illegal> {
    if let TargetOpt::Slot { player, slot } = t {
        if let Some(f) = state.field_inst_mut(*player, *slot) {
            if let Some(cd) = f.countdown.as_mut() {
                *cd += delta;
                if *cd <= 0 {
                    destroy_slot(db, state, *player, *slot, false, events)?;
                }
            }
        }
    }
    Ok(())
}

fn apply_crest_countdown(
    db: &CardDb,
    state: &mut State,
    controller: PlayerId,
    source: SourceRef,
    select: &Selector,
    delta: i32,
    events: &mut Vec<Event>,
) -> Result<(), Illegal> {
    let (sides, want) = match select {
        Selector::Pool(p) if p.zone == Zone::Crests => {
            let sides = side_resolve::players_for_side(p.side, controller);
            (sides, p.filter.as_ref().and_then(|f| f.card))
        }
        _ => return Ok(()),
    };
    let _ = source;
    let mut doomed: Vec<(PlayerId, u32)> = Vec::new();
    for who in sides {
        for c in state.player_mut(who).crests.iter_mut() {
            let match_id = want
                .map(|id| c.id == format!("crest:{}", id.as_str()) || c.id.ends_with(&id.as_str()))
                .unwrap_or(true);
            if !match_id {
                continue;
            }
            if let Some(cd) = c.countdown.as_mut() {
                *cd += delta;
                if *cd <= 0 {
                    doomed.push((who, c.granted_order));
                }
            }
        }
    }
    for (who, order) in doomed {
        expire_crest(db, state, who, order, events)?;
    }
    Ok(())
}

fn settle_deaths(db: &CardDb, state: &mut State, events: &mut Vec<Event>) -> Result<(), Illegal> {
    let mut dead = Vec::new();
    for p in PlayerId::ALL {
        for c in state.player(p).field.iter().flatten() {
            if c.kind == CardKind::Follower && c.defense <= 0 {
                dead.push((p, c.id));
            }
        }
    }
    for (p, id) in dead {
        if let Some(slot) = state.find_field(p, id) {
            destroy_slot(db, state, p, slot, false, events)?;
        }
    }
    Ok(())
}

fn random_split_counts(
    state: &mut State,
    keys: &[VarKey],
    times: i32,
) -> Result<Vec<i32>, Illegal> {
    let k = keys.len();
    let mut counts = vec![0i32; k];
    if k == 0 {
        return Ok(counts);
    }
    if state.rng.peek_what() == Some(PickWhat::RandomSplit) {
        counts = state
            .rng
            .take_scripted_split()
            .map_err(Illegal::OraclePickNotLegal)?;
        if counts.len() != k {
            return Err(Illegal::OraclePickNotLegal(
                crate::error::OraclePickNotLegal {
                    what: PickWhat::RandomSplit,
                    chose: format!("expected {} counts, got {}", k, counts.len()),
                    candidates: vec![],
                },
            ));
        }
        return Ok(counts);
    }
    let n = times.max(0);
    for _ in 0..n {
        let idx = state.rng.gen_range(k as u32) as usize;
        counts[idx] += 1;
    }
    state.picks.push(Pick {
        what: PickWhat::RandomSplit,
        among: None,
        chose: PickChose::Counts(counts.clone()),
        copy: None,
    });
    Ok(counts)
}

fn set_source_vars(state: &mut State, source: SourceRef, keys: &[VarKey], counts: &[i32]) {
    match source {
        SourceRef::Spell { player, card } => {
            if let Some(corpse) = state
                .player_mut(player)
                .cemetery
                .iter_mut()
                .rev()
                .find(|c| c.card == card)
            {
                for (key, &val) in keys.iter().zip(counts.iter()) {
                    corpse.vars.insert(*key, val);
                }
            }
        }
        SourceRef::Field { player, id } | SourceRef::Hand { player, id } => {
            let p = state.player_mut(player);
            if let Some(h) = p.hand.iter_mut().find(|c| c.id == id) {
                for (key, &val) in keys.iter().zip(counts.iter()) {
                    h.vars.insert(*key, val);
                }
            }
            if let Some(slot) = p.field.iter_mut().flatten().find(|c| c.id == id) {
                for (key, &val) in keys.iter().zip(counts.iter()) {
                    slot.vars.insert(*key, val);
                }
            }
        }
        _ => {}
    }
}

fn split_damage(
    db: &CardDb,
    state: &mut State,
    ctrl: PlayerId,
    targets: &[TargetOpt],
    pool: i32,
    events: &mut Vec<Event>,
) -> Result<(), Illegal> {
    // Live: oldest first — Barrier consumes allocation — 2026-08-29.
    // Scripted: the old engine records `random_split` counts per target in
    // field order; consume and apply those so the pick stream stays aligned.
    let caps = capture_targets(state, targets);
    if state.rng.peek_what() == Some(PickWhat::RandomSplit) {
        if let Ok(counts) = state.rng.take_scripted_split() {
            for (cap, take) in caps.iter().zip(counts.iter()) {
                if *take <= 0 {
                    continue;
                }
                let Some(TargetOpt::Slot { player, slot }) = live_captured(state, cap) else {
                    continue;
                };
                let _ = deal_follower(db, state, player, slot, *take, ctrl, events);
            }
            let _ = db;
            return Ok(());
        }
    }
    let mut counts = vec![0i32; caps.len()];
    let mut live: Vec<usize> = Vec::new();
    let mut leader_i: Option<usize> = None;
    for (i, cap) in caps.iter().enumerate() {
        match live_captured(state, cap) {
            Some(TargetOpt::Slot { .. }) => live.push(i),
            Some(TargetOpt::Leader { .. }) => leader_i = Some(i),
            _ => {}
        }
    }
    let mut remaining = pool;
    let last = live.len().saturating_sub(1);
    for (k, &i) in live.iter().enumerate() {
        let Some(TargetOpt::Slot { player, slot }) = live_captured(state, &caps[i]) else {
            continue;
        };
        let def = state
            .field_inst(player, slot)
            .map(|c| c.defense.max(0))
            .unwrap_or(0);
        if leader_i.is_none() && k == last {
            // Glossary: leftover is one hit on the last follower when the
            // ability only targets followers (`includeLeader` is the
            // leader-spill case and is kept apart).
            counts[i] = remaining;
            remaining = 0;
        } else {
            let take = remaining.min(def);
            counts[i] = take;
            remaining -= take;
        }
    }
    if let Some(i) = leader_i {
        counts[i] = remaining;
        remaining = 0;
    }
    let _ = remaining;
    for (i, cap) in caps.iter().enumerate() {
        let take = counts[i];
        if take <= 0 {
            continue;
        }
        match live_captured(state, cap) {
            Some(TargetOpt::Slot { player, slot }) => {
                let _ = deal_follower(db, state, player, slot, take, ctrl, events);
            }
            Some(TargetOpt::Leader { player }) => {
                let _ = deal_leader(db, state, player, take, events);
            }
            _ => {}
        }
    }
    state.picks.push(crate::trace::Pick {
        what: PickWhat::RandomSplit,
        among: None,
        chose: crate::trace::PickChose::Counts(counts),
        copy: None,
    });
    let _ = db;
    Ok(())
}

/// A copy does not keep whether the original had attacked or been engaged that turn (official
/// glossary, Exact Copy). Recording switch: an exact copy kept the attacks it had left.
fn forget_attacks(db: &CardDb, inst: &mut CardInstance) {
    if old_rules(db) {
        return;
    }
    inst.flags.attacks_left = inst.traits.attacks_per_turn.unwrap_or(1);
    inst.flags.attacked_this_turn = false;
    inst.flags.engaged_this_turn = false;
}

#[allow(clippy::too_many_arguments)]
fn summon_source(
    db: &CardDb,
    state: &mut State,
    who: PlayerId,
    src: &CardSource,
    source: SourceRef,
    exact: bool,
    used_names: &[CardId],
    as_crystallize: bool,
    events: &mut Vec<Event>,
) -> Result<Option<TargetOpt>, Illegal> {
    if state.player(who).first_empty_slot().is_none() {
        // Excess summons are skipped with no Rally and no RNG — ruling 2026-08-12.
        let earth = match src {
            CardSource::Named { named } => db
                .card(*named)
                .map(|c| c.tribes().contains(&crate::card::Tribe::EarthSigil))
                .unwrap_or(false),
            _ => false,
        };
        if !earth {
            return Ok(None);
        }
    }
    let inst = match src {
        CardSource::Named { named } => {
            let card = db.require_supported(*named).map_err(|e| {
                eprintln!("summon require_supported {named} {e}");
                match e {
                    LoadError::Unsupported(u) => Illegal::Unsupported(u),
                    _ => Illegal::NotLegal,
                }
            })?;
            CardInstance::from_card(card, state.alloc_id())
        }
        CardSource::From { from } => {
            let ts = resolve_select(db, state, who, source, from);
            // Full field already returned above — the card stays where it is.
            match ts.first() {
                Some(TargetOpt::Hand { player, pos }) => {
                    if (*pos as usize) >= state.player(*player).hand.len() {
                        return Ok(None);
                    }
                    let mut taken = state.player_mut(*player).hand.remove(*pos as usize);
                    state.note_public_removal(*player, taken.card);
                    taken.flags.summoning_sick = true;
                    taken
                }
                Some(TargetOpt::Deck { player, id }) => {
                    let Some(pos) = state.player(*player).deck.iter().position(|c| c.id == *id)
                    else {
                        return Ok(None);
                    };
                    let mut taken = state.player_mut(*player).deck.remove(pos);
                    state.note_public_removal(*player, taken.card);
                    taken.flags.summoning_sick = true;
                    taken
                }
                _ => return Ok(None),
            }
        }
        CardSource::Copy { copy_of, exact: ex } => {
            let ts = resolve_select_rolling(db, state, who, source, copy_of)?;
            let pick = ts
                .into_iter()
                .find(|t| card_id_of(state, t).is_some_and(|id| !used_names.contains(&id)));
            if let Some(t) = pick {
                if let Some(mut n) = copy_target_instance(db, state, &t, *ex)? {
                    if matches!(copy_of, Selector::Pool(p) if p.kind == SelectorKind::Amulet) {
                        crystallize(db, &mut n);
                    }
                    n.flags.summoning_sick = true;
                    n
                } else {
                    return Ok(None);
                }
            } else if matches!(
                copy_of,
                Selector::Ref(r) if r.pick == RefPick::Self_
            ) {
                // Last Words after death: host is gone; "a copy" is a fresh print
                // (owner 2026-08-13 / 2026-09-05).
                let card_id = match source {
                    SourceRef::Spell { card, .. } => card,
                    SourceRef::Field { player, id } => {
                        if let Some(c) = state
                            .find_field(player, id)
                            .and_then(|s| state.field_inst(player, s).map(|c| c.card))
                        {
                            c
                        } else if let Some(c) = state.player(who).cemetery.last() {
                            c.card
                        } else {
                            return Ok(None);
                        }
                    }
                    _ => return Ok(None),
                };
                let card = db.card(card_id).map_err(|_| Illegal::NotLegal)?;
                let mut n = CardInstance::from_card(card, state.alloc_id());
                n.flags.summoning_sick = true;
                n
            } else if let Some(c) = bound_copy_from_banished(state, copy_of) {
                // Allure of the Mightiest: bind then banish; the field ref is
                // gone, but the instance is still in that player's banished pile.
                let mut n = if *ex {
                    c
                } else {
                    let card = db.card(c.card).map_err(|_| Illegal::NotLegal)?;
                    CardInstance::from_card(card, 0)
                };
                n.id = state.alloc_id();
                n.flags.summoning_sick = true;
                n
            } else if let Some(c) = entering_copy_from_banished(state, copy_of) {
                // Parareligious Idol `11064120`: enemy_follower_banished queues
                // with subject still on field; by resolution the instance is
                // in the banished pile — look it up via event_inst_id.
                let mut n = if *ex {
                    c
                } else {
                    let card = db.card(c.card).map_err(|_| Illegal::NotLegal)?;
                    CardInstance::from_card(card, 0)
                };
                n.id = state.alloc_id();
                n.flags.summoning_sick = true;
                n
            } else {
                return Ok(None);
            }
        }
        CardSource::RandomFrom { random_from } => {
            let idxs: Vec<usize> = state
                .player(who)
                .deck
                .iter()
                .enumerate()
                .filter(|(_, c)| {
                    !used_names.contains(&c.card) && inst_matches_filter(state, who, c, random_from)
                })
                .map(|(i, _)| i)
                .collect();
            if idxs.is_empty() {
                return Ok(None);
            }
            let keys: Vec<String> = idxs
                .iter()
                .map(|&i| state.player(who).deck[i].card.as_str())
                .collect();
            let mut emit = Vec::new();
            let i = state
                .rng
                .pick_index_among(PickWhat::MultisetPick, Some("deck"), &keys, &mut emit)
                .map_err(Illegal::OraclePickNotLegal)?;
            let rolled = idxs[i.min(idxs.len() - 1)];
            let pos = copy_taken(db, state, who, &idxs, rolled, &mut emit);
            state.picks.extend(emit);
            let mut taken = state.player_mut(who).deck.remove(pos);
            state.note_public_removal(who, taken.card);
            taken.id = state.alloc_id();
            taken.flags.summoning_sick = true;
            taken
        }
        CardSource::RandomNamed { random_named } => {
            if random_named.is_empty() {
                return Ok(None);
            }
            let keys: Vec<String> = random_named.iter().map(|c| c.as_str()).collect();
            let mut emit = Vec::new();
            let i = state
                .rng
                .pick_index_among(PickWhat::RandomCard, None, &keys, &mut emit)
                .map_err(Illegal::OraclePickNotLegal)?;
            state.picks.extend(emit);
            let chosen = random_named[i.min(random_named.len() - 1)];
            let card = db.require_supported(chosen).map_err(|e| match e {
                LoadError::Unsupported(u) => Illegal::Unsupported(u),
                _ => Illegal::NotLegal,
            })?;
            CardInstance::from_card(card, state.alloc_id())
        }
    };
    let _ = exact;
    let mut inst = inst;
    if as_crystallize {
        crystallize(db, &mut inst);
    }
    inst.flags.summoning_sick = true;
    forget_attacks(db, &mut inst);
    // Clue: full field skips merge entirely (unlike Earth Sigil).
    if inst.is_clue() {
        if state.player(who).first_empty_slot().is_none() {
            return Ok(None);
        }
        merge_clue(db, state, who, &mut inst, events)?;
    } else if inst.is_earth_sigil() && merge_earth(db, state, who, &inst, events)? {
        return Ok(None);
    }
    let Some(slot) = state.player(who).first_empty_slot() else {
        return Ok(None);
    };
    if inst.kind == CardKind::Follower {
        state.player_mut(who).rally += 1;
        *state
            .player_mut(who)
            .enter_counts
            .entry(inst.card)
            .or_insert(0) += 1;
    }
    let id = inst.card;
    let kind = inst.kind;
    let is_sigil = inst.is_earth_sigil();
    state.player_mut(who).field[slot as usize] = Some(inst);
    if is_sigil {
        state.player_mut(who).earth_slot = Some(slot);
        state.player_mut(who).earth += 1;
    }
    events.push(Event::Summon {
        player: who,
        card: id,
        slot: Slot(slot),
    });
    if kind == CardKind::Follower {
        if let Some(entered) = state.field_inst(who, slot).cloned() {
            raise_follower_enter(db, state, who, &entered);
        }
        queue_enter_reactions(
            db,
            state,
            who,
            id,
            state.field_inst(who, slot).map(|c| c.id).unwrap_or(0),
            false,
        );
    }
    Ok(Some(TargetOpt::Slot { player: who, slot }))
}

fn bound_copy_from_banished(state: &State, copy_of: &Selector) -> Option<CardInstance> {
    let Selector::Bound(b) = copy_of else {
        return None;
    };
    let refs = state.bindings.get(&b.ref_name)?;
    for r in refs {
        if let BoundRef::Field { player, id, .. } = r {
            if let Some(c) = state.player(*player).banished.iter().find(|c| c.id == *id) {
                return Some(c.clone());
            }
            if let Some(c) = state.player(*player).cemetery.iter().find(|c| c.id == *id) {
                return Some(c.clone());
            }
        }
    }
    None
}

fn entering_copy_from_banished(state: &State, copy_of: &Selector) -> Option<CardInstance> {
    let Selector::Ref(r) = copy_of else {
        return None;
    };
    if r.pick != RefPick::Entering {
        return None;
    }
    let id = state.event_inst_id?;
    for p in PlayerId::ALL {
        if let Some(c) = state.player(p).banished.iter().find(|c| c.id == id) {
            return Some(c.clone());
        }
    }
    None
}

fn add_source_to_deck(
    db: &CardDb,
    state: &mut State,
    who: PlayerId,
    source: SourceRef,
    src: &CardSource,
    position: DeckPosition,
) -> Result<Option<TargetOpt>, Illegal> {
    let inst = match src {
        CardSource::Named { named } => {
            let card = db.require_supported(*named).map_err(|e| match e {
                LoadError::Unsupported(u) => Illegal::Unsupported(u),
                _ => Illegal::NotLegal,
            })?;
            Some(CardInstance::from_card(card, state.alloc_id()))
        }
        CardSource::Copy { copy_of, exact } => {
            // "a copy of a random allied follower … with the highest base cost": ties are rolled
            // (owner 2026-09-02).
            let ts = if old_rules(db) {
                resolve_select(db, state, who, source, copy_of)
            } else {
                resolve_select_rolling(db, state, who, source, copy_of)?
            };
            let Some(t) = ts.first() else {
                return Ok(None);
            };
            copy_target_instance(db, state, t, *exact)?
        }
        CardSource::RandomFrom { random_from } => {
            let _ = random_from;
            return Ok(None);
        }
        CardSource::RandomNamed { .. } => {
            return Err(Illegal::Unsupported(Unsupported {
                card: who.as_str().into(),
                construct: "CardSource.randomNamed".into(),
            }));
        }
        CardSource::From { .. } => {
            return Err(Illegal::Unsupported(Unsupported {
                card: who.as_str().into(),
                construct: "CardSource.from (addToDeck)".into(),
            }));
        }
    };
    let Some(inst) = inst else {
        return Ok(None);
    };
    // `position: random` — CanonicalState is a deck multiset; do not emit a pick.
    let _ = position;
    let id = inst.id;
    insert_deck_random(state, who, inst);
    Ok(Some(TargetOpt::Deck { player: who, id }))
}

fn add_source_to_hand(
    db: &CardDb,
    state: &mut State,
    who: PlayerId,
    source: SourceRef,
    src: &CardSource,
    events: &mut Vec<Event>,
) -> Result<Option<TargetOpt>, Illegal> {
    match src {
        CardSource::Named { named } => {
            let card = db.require_supported(*named).map_err(|e| match e {
                LoadError::Unsupported(u) => Illegal::Unsupported(u),
                _ => Illegal::NotLegal,
            })?;
            let inst = CardInstance::from_card(card, state.alloc_id());
            Ok(push_hand_target(state, who, inst, events))
        }
        CardSource::Copy { copy_of, exact } => {
            let ts = resolve_select_rolling(db, state, who, source, copy_of).unwrap_or_default();
            let mut last = None;
            for t in &ts {
                last = copy_target_to_hand(db, state, who, t, *exact, events)?;
            }
            Ok(last)
        }
        CardSource::From { .. } => Err(Illegal::Unsupported(Unsupported {
            card: who.as_str().into(),
            construct: "CardSource.from (addToHand)".into(),
        })),
        CardSource::RandomFrom { .. } => Err(Illegal::Unsupported(Unsupported {
            card: who.as_str().into(),
            construct: "CardSource.randomFrom".into(),
        })),
        CardSource::RandomNamed { .. } => Err(Illegal::Unsupported(Unsupported {
            card: who.as_str().into(),
            construct: "CardSource.randomNamed".into(),
        })),
    }
}

fn push_hand_target(
    state: &mut State,
    who: PlayerId,
    inst: CardInstance,
    events: &mut Vec<Event>,
) -> Option<TargetOpt> {
    let before = state.player(who).hand.len();
    let card = inst.card;
    if put_in_hand(state, who, inst, events) {
        state.note_public_addition(who, card);
        Some(TargetOpt::Hand {
            player: who,
            pos: before as u8,
        })
    } else {
        None
    }
}

fn copy_target_to_hand(
    db: &CardDb,
    state: &mut State,
    who: PlayerId,
    t: &TargetOpt,
    exact: bool,
    events: &mut Vec<Event>,
) -> Result<Option<TargetOpt>, Illegal> {
    let src_inst = match t {
        TargetOpt::Slot { player, slot } => state.field_inst(*player, *slot).cloned(),
        TargetOpt::Hand { player, pos } => state.player(*player).hand.get(*pos as usize).cloned(),
        TargetOpt::Deck { player, id } => state
            .player(*player)
            .deck
            .iter()
            .find(|c| c.id == *id)
            .cloned(),
        TargetOpt::Card(id) => db.card(*id).ok().map(|c| CardInstance::from_card(c, 0)),
        _ => None,
    };
    let Some(c) = src_inst else {
        return Ok(None);
    };
    copy_instance_to_hand(db, state, who, c, exact, events)
}

fn copy_instance_to_hand(
    db: &CardDb,
    state: &mut State,
    who: PlayerId,
    c: CardInstance,
    exact: bool,
    events: &mut Vec<Event>,
) -> Result<Option<TargetOpt>, Illegal> {
    let mut n = if exact {
        c
    } else {
        // A copy, not an exact copy: fresh printed card — ruling 2026-09-05.
        let card = db.card(c.card).map_err(|_| Illegal::NotLegal)?;
        CardInstance::from_card(card, 0)
    };
    n.id = state.alloc_id();
    Ok(push_hand_target(state, who, n, events))
}

/// Field transform: original ceases in place (no Last Words, no shadow, no
/// cemetery, not a leave). `exact: false` is a fresh print; `exact: true`
/// clones the rolled instance (cost modifiers included — Grandeur / glossary
/// Exact Copy). The replacement did not enter (no Rally, no enter triggers,
/// no enteredThisMatch). Rush/Storm still allow attacking that turn — owner
/// 2026-09-10.
fn transform_slot(
    db: &CardDb,
    state: &mut State,
    player: PlayerId,
    slot: u8,
    into: &CardSource,
    events: &mut Vec<Event>,
) -> Result<(), Illegal> {
    let Some(mut neu) = materialize_transform(db, state, player, into)? else {
        return Ok(());
    };
    let Some(old) = state.player_mut(player).field[slot as usize].take() else {
        return Ok(());
    };
    if old.is_earth_sigil() && state.player(player).earth_slot == Some(slot) {
        state.player_mut(player).earth_slot = None;
        state.player_mut(player).earth = 0;
    }
    let named = neu.card;
    neu.flags.summoning_sick = true;
    neu.flags.attacks_left = neu.traits.attacks_per_turn.unwrap_or(1);
    state.player_mut(player).field[slot as usize] = Some(neu);
    events.push(Event::Transform {
        slot: Slot(slot),
        into: named,
    });
    let _ = old;
    Ok(())
}

enum ResolvedTransform {
    Fresh(CardId),
    Exact(Box<CardInstance>),
}

fn resolve_transform_into(
    db: &CardDb,
    state: &mut State,
    controller: PlayerId,
    into: &CardSource,
) -> Result<Option<ResolvedTransform>, Illegal> {
    match into {
        CardSource::Named { named } => Ok(Some(ResolvedTransform::Fresh(*named))),
        CardSource::Copy { copy_of, exact } => {
            // Independent roll per target (Grandeur official Q&A: two Clay
            // Golems each 50/50, not the same card for both).
            let ts = resolve_select_rolling(
                db,
                state,
                controller,
                SourceRef::Leader { player: controller },
                copy_of,
            )?;
            let inst = match ts.first() {
                Some(TargetOpt::Slot { player, slot }) => state.field_inst(*player, *slot).cloned(),
                Some(TargetOpt::Hand { player, pos }) => {
                    state.player(*player).hand.get(*pos as usize).cloned()
                }
                Some(TargetOpt::Deck { player, id }) => state
                    .player(*player)
                    .deck
                    .iter()
                    .find(|c| c.id == *id)
                    .cloned(),
                Some(TargetOpt::Card(id)) => {
                    return Ok(Some(ResolvedTransform::Fresh(*id)));
                }
                _ => None,
            };
            Ok(match inst {
                Some(c) if *exact => Some(ResolvedTransform::Exact(Box::new(c))),
                Some(c) => Some(ResolvedTransform::Fresh(c.card)),
                None => None,
            })
        }
        CardSource::From { .. } => Err(Illegal::Unsupported(Unsupported {
            card: controller.as_str().into(),
            construct: "transform from".into(),
        })),
        CardSource::RandomFrom { .. } => Err(Illegal::Unsupported(Unsupported {
            card: controller.as_str().into(),
            construct: "transform randomFrom".into(),
        })),
        CardSource::RandomNamed { .. } => Err(Illegal::Unsupported(Unsupported {
            card: controller.as_str().into(),
            construct: "transform randomNamed".into(),
        })),
    }
}

fn materialize_transform(
    db: &CardDb,
    state: &mut State,
    controller: PlayerId,
    into: &CardSource,
) -> Result<Option<CardInstance>, Illegal> {
    match resolve_transform_into(db, state, controller, into)? {
        None => Ok(None),
        Some(ResolvedTransform::Fresh(named)) => {
            let card = db.require_supported(named).map_err(|e| match e {
                LoadError::Unsupported(u) => Illegal::Unsupported(u),
                _ => Illegal::NotLegal,
            })?;
            Ok(Some(CardInstance::from_card(card, state.alloc_id())))
        }
        Some(ResolvedTransform::Exact(mut inst)) => {
            inst.id = state.alloc_id();
            Ok(Some(*inst))
        }
    }
}

fn transform_opt(
    db: &CardDb,
    state: &mut State,
    t: &TargetOpt,
    into: &CardSource,
    events: &mut Vec<Event>,
) -> Result<(), Illegal> {
    match t {
        TargetOpt::Slot { player, slot } => transform_slot(db, state, *player, *slot, into, events),
        TargetOpt::Hand { player, pos } => {
            let Some(neu) = materialize_transform(db, state, *player, into)? else {
                return Ok(());
            };
            if (*pos as usize) < state.player(*player).hand.len() {
                state.player_mut(*player).hand[*pos as usize] = neu;
            }
            Ok(())
        }
        TargetOpt::Deck { player, id } => {
            let Some(mut neu) = materialize_transform(db, state, *player, into)? else {
                return Ok(());
            };
            if let Some(c) = state
                .player_mut(*player)
                .deck
                .iter_mut()
                .find(|c| c.id == *id)
            {
                neu.id = *id;
                *c = neu;
            }
            Ok(())
        }
        _ => Ok(()),
    }
}

fn card_id_of(state: &State, t: &TargetOpt) -> Option<CardId> {
    match t {
        TargetOpt::Slot { player, slot } => state.field_inst(*player, *slot).map(|c| c.card),
        TargetOpt::Hand { player, pos } => state
            .player(*player)
            .hand
            .get(*pos as usize)
            .map(|c| c.card),
        TargetOpt::Deck { player, id } => state
            .player(*player)
            .deck
            .iter()
            .find(|c| c.id == *id)
            .map(|c| c.card),
        TargetOpt::Card(id) => Some(*id),
        _ => None,
    }
}

fn sequence_index_of(state: &State, source: SourceRef) -> u32 {
    match source {
        SourceRef::Field { player, id } => state
            .find_field(player, id)
            .and_then(|s| state.field_inst(player, s))
            .map(|c| c.sequence_index)
            .unwrap_or(0),
        SourceRef::Crest {
            player,
            granted_order,
        } => crest_by_order(state, player, granted_order)
            .map(|c| c.sequence_index)
            .unwrap_or(0),
        _ => 0,
    }
}

fn set_sequence_index(state: &mut State, source: SourceRef, v: u32) {
    match source {
        SourceRef::Field { player, id } => {
            if let Some(slot) = state.find_field(player, id) {
                if let Some(c) = state.field_inst_mut(player, slot) {
                    c.sequence_index = v;
                }
            }
        }
        SourceRef::Crest {
            player,
            granted_order,
        } => {
            if let Some(c) = crest_by_order_mut(state, player, granted_order) {
                c.sequence_index = v;
            }
        }
        _ => {}
    }
}

fn choose_used_of(state: &State, source: SourceRef) -> std::collections::BTreeSet<u8> {
    match source {
        SourceRef::Field { player, id } => state
            .find_field(player, id)
            .and_then(|s| state.field_inst(player, s))
            .map(|c| c.choose_used.clone())
            .unwrap_or_default(),
        SourceRef::Crest {
            player,
            granted_order,
        } => crest_by_order(state, player, granted_order)
            .map(|c| c.choose_used.clone())
            .unwrap_or_default(),
        _ => std::collections::BTreeSet::new(),
    }
}

fn mark_choose_used(state: &mut State, source: SourceRef, i: u8) {
    match source {
        SourceRef::Field { player, id } => {
            if let Some(slot) = state.find_field(player, id) {
                if let Some(c) = state.field_inst_mut(player, slot) {
                    c.choose_used.insert(i);
                }
            }
        }
        SourceRef::Crest {
            player,
            granted_order,
        } => {
            if let Some(c) = crest_by_order_mut(state, player, granted_order) {
                c.choose_used.insert(i);
            }
        }
        _ => {}
    }
}

fn crest_matches_filter(c: &CrestInstance, filter: Option<&Filter>) -> bool {
    let Some(f) = filter else {
        return !c.faith;
    };
    if let Some(id) = f.card {
        let want = format!("crest:{id}");
        return c.id == want || c.id == id.as_str();
    }
    true
}

fn remove_matching_crests(
    db: &CardDb,
    state: &mut State,
    controller: PlayerId,
    select: &Selector,
    banish: bool,
    events: &mut Vec<Event>,
) {
    let (sides, filter) = match select {
        Selector::Pool(p) => {
            let sides = side_resolve::players_for_side(p.side, controller);
            (sides, p.filter.as_ref())
        }
        _ => (vec![controller], None),
    };
    for who in sides {
        let mut kept = Vec::new();
        let mut gone = Vec::new();
        for c in state.player_mut(who).crests.drain(..) {
            if crest_matches_filter(&c, filter) {
                gone.push(c);
            } else {
                kept.push(c);
            }
        }
        state.player_mut(who).crests = kept.into();
        for c in gone {
            events.push(Event::CrestRemove {
                player: who,
                id: c.id.clone(),
            });
            if !banish {
                queue_crest_last_words(db, state, who, &c);
            }
        }
    }
}

fn queue_crest_last_words(db: &CardDb, state: &mut State, who: PlayerId, crest: &CrestInstance) {
    let Ok(def) = db.crest(&crest.id) else {
        return;
    };
    let cat = match (who == state.active, old_rules(db)) {
        // Crests before the board, like every other crest trigger.
        (true, false) => 3,
        (false, false) => 5,
        (true, true) => 4,
        (false, true) => 6,
    };
    let src = SourceRef::Leader { player: who };
    for (ord, a) in def.abilities().iter().enumerate() {
        if matches!(a, Ability::LastWords { .. }) {
            state.queue.push(QueuedTrigger {
                category: cat,
                entry: crest.granted_order,
                printed_order: ord as u8,
                controller: who,
                source: src,
                tag: TriggerTag::LastWords,
                effects: a.effects_shared(),
                subject: None,
                subject_id: None,
            });
        }
    }
}

fn copy_target_instance(
    db: &CardDb,
    state: &mut State,
    t: &TargetOpt,
    exact: bool,
) -> Result<Option<CardInstance>, Illegal> {
    let src_inst = match t {
        TargetOpt::Slot { player, slot } => state.field_inst(*player, *slot).cloned(),
        TargetOpt::Hand { player, pos } => state.player(*player).hand.get(*pos as usize).cloned(),
        TargetOpt::Deck { player, id } => state
            .player(*player)
            .deck
            .iter()
            .find(|c| c.id == *id)
            .cloned(),
        TargetOpt::Card(id) => {
            let card = db.card(*id).map_err(|_| Illegal::NotLegal)?;
            Some(CardInstance::from_card(card, 0))
        }
        _ => None,
    };
    let Some(c) = src_inst else {
        return Ok(None);
    };
    let mut n = if exact {
        c
    } else {
        let card = db.card(c.card).map_err(|_| Illegal::NotLegal)?;
        CardInstance::from_card(card, 0)
    };
    n.id = state.alloc_id();
    Ok(Some(n))
}

/// Invoke: named deck summon, no pick. One copy per card id per window.
/// Full field: stay in deck, Invoked does not fire. Rally and enter do count
/// (ruling 2026-08-12). Then `on: invoked`.
fn apply_invoke(
    db: &CardDb,
    state: &mut State,
    controller: PlayerId,
    source: SourceRef,
    events: &mut Vec<Event>,
) -> Result<(), Illegal> {
    let inst_id = match source {
        SourceRef::Hand { id, .. } | SourceRef::Field { id, .. } => id,
        _ => return Ok(()),
    };
    let Some(pos) = state
        .player(controller)
        .deck
        .iter()
        .position(|c| c.id == inst_id)
    else {
        return Ok(());
    };
    let card_id = state.player(controller).deck[pos].card;
    if state.invoked_ids.contains(&card_id) {
        return Ok(());
    }
    if state.player(controller).first_empty_slot().is_none() {
        return Ok(());
    }
    let mut inst = state.player_mut(controller).deck.remove(pos);
    state.note_public_removal(controller, inst.card);
    state.invoked_ids.insert(card_id);
    inst.flags.summoning_sick = true;
    inst.flags.attacks_left = inst.traits.attacks_per_turn.unwrap_or(1);
    // Free-slot check already ran above; Clue merges before place.
    if inst.is_clue() {
        merge_clue(db, state, controller, &mut inst, events)?;
    } else if inst.is_earth_sigil() && merge_earth(db, state, controller, &inst, events)? {
        return Ok(());
    }
    let Some(slot) = state.player(controller).first_empty_slot() else {
        return Ok(());
    };
    if inst.kind == CardKind::Follower {
        state.player_mut(controller).rally += 1;
        *state
            .player_mut(controller)
            .enter_counts
            .entry(inst.card)
            .or_insert(0) += 1;
    }
    let id = inst.card;
    let kind = inst.kind;
    let inst_uid = inst.id;
    let is_sigil = inst.is_earth_sigil();
    state.player_mut(controller).field[slot as usize] = Some(inst);
    if is_sigil {
        state.player_mut(controller).earth_slot = Some(slot);
        if state.player(controller).earth == 0 {
            state.player_mut(controller).earth = 1;
        }
    }
    events.push(Event::Summon {
        player: controller,
        card: id,
        slot: Slot(slot),
    });
    if kind == CardKind::Follower {
        if let Some(entered) = state.field_inst(controller, slot).cloned() {
            raise_follower_enter(db, state, controller, &entered);
        }
        queue_enter_reactions(db, state, controller, id, inst_uid, false);
        if let Some(entered) = state.field_inst(controller, slot).cloned() {
            if !static_suppresses_tag(db, state, &entered, controller, TriggerTag::Invoked) {
                enqueue_card_triggers(db, state, controller, inst_uid, TriggerTag::Invoked, 4);
            }
        } else {
            enqueue_card_triggers(db, state, controller, inst_uid, TriggerTag::Invoked, 4);
        }
    }
    Ok(())
}

fn card_source_choose_pool(src: &CardSource) -> Option<&PoolSelector> {
    match src {
        CardSource::Copy {
            copy_of: Selector::Pool(p),
            ..
        }
        | CardSource::From {
            from: Selector::Pool(p),
        } if p.pick == PoolPick::Choose => Some(p),
        _ => None,
    }
}

pub(crate) fn resolve_choose_options(
    db: &CardDb,
    state: &State,
    source: SourceRef,
    e: &Effect,
) -> Option<Vec<ChooseOption>> {
    let Effect::Choose {
        options,
        options_from,
        ..
    } = e
    else {
        return None;
    };
    if let Some(opts) = options {
        return Some(opts.clone());
    }
    let from = options_from.as_ref()?;
    let card_id = source_card_id(state, source)?;
    let card = db.card(card_id).ok()?;
    let tag = match from {
        OptionsFrom::Fanfare => TriggerTag::Fanfare,
        OptionsFrom::LastWords => TriggerTag::LastWords,
        OptionsFrom::Evolve => TriggerTag::Evolve,
        OptionsFrom::SuperEvolve => TriggerTag::SuperEvolve,
        OptionsFrom::AnyEvolve => TriggerTag::AnyEvolve,
        OptionsFrom::AnySuperEvolve => TriggerTag::AnySuperEvolve,
        OptionsFrom::Strike => TriggerTag::Strike,
        OptionsFrom::FollowerStrike => TriggerTag::FollowerStrike,
        OptionsFrom::Clash => TriggerTag::Clash,
        OptionsFrom::Enter => TriggerTag::Enter,
        OptionsFrom::Leave => TriggerTag::Leave,
        OptionsFrom::Discarded => TriggerTag::Discarded,
        OptionsFrom::Invoked => TriggerTag::Invoked,
        OptionsFrom::Fused => TriggerTag::Fused,
        OptionsFrom::Spellboost => TriggerTag::Spellboost,
        OptionsFrom::Engage => TriggerTag::Engage,
        OptionsFrom::StartOfTurn => TriggerTag::StartOfTurn,
        OptionsFrom::EndOfTurn => TriggerTag::EndOfTurn,
        OptionsFrom::When => TriggerTag::When,
    };
    for a in card.abilities() {
        if a.tag() == tag {
            if let Some(opts) = first_choose_options(a.effects()) {
                return Some(opts);
            }
        }
    }
    None
}

fn first_choose_options(effects: &[Effect]) -> Option<Vec<ChooseOption>> {
    for e in effects {
        match e {
            Effect::Choose {
                options: Some(opts),
                ..
            } => return Some(opts.clone()),
            Effect::If {
                then, else_effects, ..
            } => {
                if let Some(o) = first_choose_options(then) {
                    return Some(o);
                }
                if let Some(els) = else_effects {
                    if let Some(o) = first_choose_options(els) {
                        return Some(o);
                    }
                }
            }
            Effect::Seq { effects, .. }
            | Effect::Pay { effects, .. }
            | Effect::Repeat { effects, .. } => {
                if let Some(o) = first_choose_options(effects) {
                    return Some(o);
                }
            }
            _ => {}
        }
    }
    None
}

/// Card id for a `SourceRef`, including last-known information when the instance
/// left the field. Sacrifice Engage destroys its amulet before the rest of its
/// printed text resolves; that text still refers to that card (cemetery, then
/// banished pile, newest first).
pub(crate) fn source_card_id(state: &State, source: SourceRef) -> Option<CardId> {
    match source {
        SourceRef::Field { player, id } => state
            .find_field(player, id)
            .and_then(|s| state.field_inst(player, s).map(|c| c.card))
            .or_else(|| {
                state
                    .player(player)
                    .cemetery
                    .iter()
                    .rev()
                    .find(|c| c.id == id)
                    .map(|c| c.card)
            })
            .or_else(|| {
                state
                    .player(player)
                    .banished
                    .iter()
                    .rev()
                    .find(|c| c.id == id)
                    .map(|c| c.card)
            }),
        SourceRef::Hand { player, id } => state
            .player(player)
            .hand
            .iter()
            .find(|c| c.id == id)
            .map(|c| c.card)
            .or_else(|| {
                state
                    .player(player)
                    .deck
                    .iter()
                    .find(|c| c.id == id)
                    .map(|c| c.card)
            })
            .or_else(|| {
                state
                    .player(player)
                    .cemetery
                    .iter()
                    .rev()
                    .find(|c| c.id == id)
                    .map(|c| c.card)
            }),
        SourceRef::Spell { card, .. } => Some(card),
        _ => None,
    }
}

/// Reanimate: field-destroyed only, highest cost ≤ X, random among ties
/// weighted by destroyed *instances* (not distinct names), summoning-sick,
/// no Fanfare, Departed on the instance — glossary 2026-09-10 / rulings 2026-09-02.
fn reanimate(
    db: &CardDb,
    state: &mut State,
    who: PlayerId,
    max_cost: i32,
    events: &mut Vec<Event>,
) -> Result<Option<TargetOpt>, Illegal> {
    let cands: Vec<(CardId, i32)> = state
        .player(who)
        .destroyed_history
        .iter()
        .filter(|r| r.from_field && r.kind == CardKind::Follower && r.base_cost <= max_cost)
        .map(|r| (r.card, r.base_cost))
        .collect();
    if cands.is_empty() {
        return Ok(None);
    }
    let best = cands.iter().map(|(_, c)| *c).max().unwrap_or(0);
    let tied: Vec<CardId> = cands
        .into_iter()
        .filter(|(_, c)| *c == best)
        .map(|(id, _)| id)
        .collect();
    let keys: Vec<String> = tied.iter().map(|c| c.as_str()).collect();
    let mut emit = Vec::new();
    let i = state
        .rng
        .pick_index(PickWhat::Reanimate, &keys, &mut emit)
        .map_err(Illegal::OraclePickNotLegal)?;
    state.picks.extend(emit);
    let id = tied[i.min(tied.len() - 1)];
    let card = db.card(id).map_err(|_| Illegal::NotLegal)?;
    let mut inst = CardInstance::from_card(card, state.alloc_id());
    inst.flags.summoning_sick = true;
    // Official glossary, 2026-09-10: Reanimate "gives it the Departed trait."
    // On the instance only — a later printed copy does not inherit it.
    if !inst.statics.tribes.contains(&crate::card::Tribe::Departed) {
        inst.statics.tribes.push(crate::card::Tribe::Departed);
    }
    let Some(slot) = state.player(who).first_empty_slot() else {
        return Ok(None);
    };
    state.player_mut(who).rally += 1;
    *state.player_mut(who).enter_counts.entry(id).or_insert(0) += 1;
    state.player_mut(who).field[slot as usize] = Some(inst);
    events.push(Event::Summon {
        player: who,
        card: id,
        slot: Slot(slot),
    });
    if let Some(entered) = state.field_inst(who, slot).cloned() {
        raise_follower_enter(db, state, who, &entered);
        queue_enter_reactions(db, state, who, id, entered.id, false);
    }
    Ok(Some(TargetOpt::Slot { player: who, slot }))
}

fn replicate(
    db: &CardDb,
    state: &mut State,
    controller: PlayerId,
    source: SourceRef,
    key: ReplicateKey,
    activate: bool,
) -> Result<(), Illegal> {
    let Some(cid) = source_card_id(state, source) else {
        return Ok(());
    };
    let card = db.card(cid).map_err(|_| Illegal::NotLegal)?;
    let tag = match key {
        ReplicateKey::Fanfare => TriggerTag::Fanfare,
        ReplicateKey::Evolve => TriggerTag::Evolve,
        ReplicateKey::SuperEvolve => TriggerTag::SuperEvolve,
        ReplicateKey::LastWords => TriggerTag::LastWords,
        ReplicateKey::Engage => TriggerTag::Engage,
        ReplicateKey::Strike => TriggerTag::Strike,
        ReplicateKey::FollowerStrike => TriggerTag::FollowerStrike,
        ReplicateKey::Clash => TriggerTag::Clash,
    };
    // Official Q&A Omegotep + Crest: Milteo & Luzen: +4/+4, but the Fanfare won't activate.
    if activate && !old_rules(db) && source_tag_suppressed(db, state, source, tag) {
        return Ok(());
    }
    let fx: Effects = card
        .abilities()
        .iter()
        .filter(|a| a.tag() == tag)
        .flat_map(|a| a.effects().iter().cloned())
        .collect();
    push_effects(state, controller, source, fx);
    Ok(())
}

fn gain_crest(db: &CardDb, state: &mut State, who: PlayerId, id: &str, events: &mut Vec<Event>) {
    if state.player(who).crests.iter().any(|c| c.id == id) {
        // duplicate bounces — 2026-09-05
        return;
    }
    let icons = state.player(who).crests.len();
    if icons >= CREST_CAP {
        return;
    }
    let cd = db.crest(id).ok().and_then(|c| c.countdown);
    let faith = db.crest(id).map(|c| c.faith).unwrap_or(false);
    let order = state.crest_order;
    state.crest_order += 1;
    state.player_mut(who).crests.push(CrestInstance {
        id: id.to_string(),
        countdown: cd,
        faith,
        once_used: Vec::new(),
        granted_order: order,
        granted: Vec::new(),
        choose_used: std::collections::BTreeSet::new(),
        sequence_index: 0,
    });
    events.push(Event::CrestGain {
        player: who,
        id: id.to_string(),
    });
}

// ----- selectors / filters / conditions / amounts -----

fn bind_discard_as_cards(state: &mut State, e: &Effect, targets: &[TargetOpt]) {
    let Some(name) = e.as_bind() else {
        return;
    };
    let refs: Vec<BoundRef> = targets
        .iter()
        .filter_map(|t| match t {
            TargetOpt::Hand { player, pos } => state
                .player(*player)
                .hand
                .get(*pos as usize)
                .map(|c| BoundRef::Card(c.card)),
            TargetOpt::Card(id) => Some(BoundRef::Card(*id)),
            other => opt_to_bound(state, other),
        })
        .collect();
    state.bindings.insert(name.to_string(), refs);
}

fn target_matches_count_filter(
    db: &CardDb,
    state: &State,
    who: PlayerId,
    t: &TargetOpt,
    f: &Filter,
) -> bool {
    match t {
        TargetOpt::Slot { player, slot } => state
            .field_inst(*player, *slot)
            .map(|c| inst_matches_filter(state, who, c, f))
            .unwrap_or(false),
        TargetOpt::Hand { player, pos } => state
            .player(*player)
            .hand
            .get(*pos as usize)
            .map(|c| inst_matches_filter(state, who, c, f))
            .unwrap_or(false),
        TargetOpt::Deck { player, id } => state
            .player(*player)
            .deck
            .iter()
            .find(|c| c.id == *id)
            .map(|c| inst_matches_filter(state, who, c, f))
            .unwrap_or(false),
        TargetOpt::Card(id) => db
            .card(*id)
            .ok()
            .map(|c| {
                let inst = CardInstance::from_card(c, 0);
                inst_matches_filter(state, who, &inst, f)
            })
            .unwrap_or(false),
        _ => false,
    }
}

fn summon_from_opt(
    db: &CardDb,
    state: &mut State,
    who: PlayerId,
    t: &TargetOpt,
    exact: bool,
    move_instance: bool,
    events: &mut Vec<Event>,
) -> Result<Option<TargetOpt>, Illegal> {
    if state.player(who).first_empty_slot().is_none() {
        return Ok(None);
    }
    let inst = match t {
        TargetOpt::Hand { player, pos } => {
            if (*pos as usize) >= state.player(*player).hand.len() {
                return Ok(None);
            }
            if move_instance {
                let mut taken = state.player_mut(*player).hand.remove(*pos as usize);
                state.note_public_removal(*player, taken.card);
                taken.flags.summoning_sick = true;
                taken
            } else {
                let c = state.player(*player).hand[*pos as usize].clone();
                let mut n = if exact {
                    c
                } else {
                    let card = db.card(c.card).map_err(|_| Illegal::NotLegal)?;
                    CardInstance::from_card(card, 0)
                };
                n.id = state.alloc_id();
                n.flags.summoning_sick = true;
                n
            }
        }
        TargetOpt::Deck { player, id } => {
            let Some(pos) = state.player(*player).deck.iter().position(|c| c.id == *id) else {
                return Ok(None);
            };
            if move_instance {
                let mut taken = state.player_mut(*player).deck.remove(pos);
                state.note_public_removal(*player, taken.card);
                taken.flags.summoning_sick = true;
                taken
            } else {
                let c = state.player(*player).deck[pos].clone();
                let mut n = if exact {
                    c
                } else {
                    let card = db.card(c.card).map_err(|_| Illegal::NotLegal)?;
                    CardInstance::from_card(card, 0)
                };
                n.id = state.alloc_id();
                n.flags.summoning_sick = true;
                n
            }
        }
        TargetOpt::Slot { player, slot } => {
            if move_instance {
                return Ok(None);
            }
            let Some(c) = state.field_inst(*player, *slot).cloned() else {
                return Ok(None);
            };
            let mut n = if exact {
                c
            } else {
                let card = db.card(c.card).map_err(|_| Illegal::NotLegal)?;
                CardInstance::from_card(card, 0)
            };
            n.id = state.alloc_id();
            n.flags.summoning_sick = true;
            n
        }
        TargetOpt::Card(id) => {
            let card = db.card(*id).map_err(|_| Illegal::NotLegal)?;
            let mut n = CardInstance::from_card(card, state.alloc_id());
            n.flags.summoning_sick = true;
            n
        }
        _ => return Ok(None),
    };
    // Reuse the named-summon placement by wrapping as a one-off Named path
    // is awkward; place the instance here the same way summon_source does.
    let mut inst = inst;
    inst.flags.summoning_sick = true;
    forget_attacks(db, &mut inst);
    if inst.is_clue() {
        if state.player(who).first_empty_slot().is_none() {
            return Ok(None);
        }
        merge_clue(db, state, who, &mut inst, events)?;
    } else if inst.is_earth_sigil() && merge_earth(db, state, who, &inst, events)? {
        return Ok(None);
    }
    let Some(slot) = state.player(who).first_empty_slot() else {
        return Ok(None);
    };
    if inst.kind == CardKind::Follower {
        state.player_mut(who).rally += 1;
        *state
            .player_mut(who)
            .enter_counts
            .entry(inst.card)
            .or_insert(0) += 1;
    }
    let id = inst.card;
    let kind = inst.kind;
    let is_sigil = inst.is_earth_sigil();
    state.player_mut(who).field[slot as usize] = Some(inst);
    if is_sigil {
        state.player_mut(who).earth_slot = Some(slot);
        state.player_mut(who).earth += 1;
    }
    events.push(Event::Summon {
        player: who,
        card: id,
        slot: Slot(slot),
    });
    if kind == CardKind::Follower {
        if let Some(entered) = state.field_inst(who, slot).cloned() {
            raise_follower_enter(db, state, who, &entered);
        }
        queue_enter_reactions(
            db,
            state,
            who,
            id,
            state.field_inst(who, slot).map(|c| c.id).unwrap_or(0),
            false,
        );
    }
    Ok(Some(TargetOpt::Slot { player: who, slot }))
}

fn maybe_bind(state: &mut State, e: &Effect, targets: &[TargetOpt]) {
    if let Some(name) = e.as_bind() {
        let refs: Vec<BoundRef> = targets
            .iter()
            .filter_map(|t| opt_to_bound(state, t))
            .collect();
        if state.bind_append {
            state
                .bindings
                .entry(name.to_string())
                .or_default()
                .extend(refs);
        } else {
            state.bindings.insert(name.to_string(), refs);
        }
    }
}

fn opt_to_bound(state: &State, t: &TargetOpt) -> Option<BoundRef> {
    match t {
        TargetOpt::Slot { player, slot } => {
            state.field_inst(*player, *slot).map(|c| BoundRef::Field {
                player: *player,
                id: c.id,
                card: c.card,
                kind: c.kind,
            })
        }
        TargetOpt::Leader { player } => Some(BoundRef::Leader { player: *player }),
        TargetOpt::Hand { player, pos } => {
            state
                .player(*player)
                .hand
                .get(*pos as usize)
                .map(|c| BoundRef::Hand {
                    player: *player,
                    id: c.id,
                })
        }
        TargetOpt::Deck { player, id } => Some(BoundRef::Deck {
            player: *player,
            id: *id,
        }),
        TargetOpt::Card(id) => Some(BoundRef::Card(*id)),
        TargetOpt::Mode(_) => None,
    }
}

fn resolve_bound(state: &State, name: &str) -> Vec<TargetOpt> {
    let Some(refs) = state.bindings.get(name) else {
        return Vec::new();
    };
    refs.iter()
        .filter_map(|r| match r {
            BoundRef::Field { player, id, .. } => {
                state.find_field(*player, *id).map(|slot| TargetOpt::Slot {
                    player: *player,
                    slot,
                })
            }
            BoundRef::Leader { player } => Some(TargetOpt::Leader { player: *player }),
            BoundRef::Hand { player, id } => state
                .player(*player)
                .hand
                .iter()
                .position(|c| c.id == *id)
                .map(|pos| TargetOpt::Hand {
                    player: *player,
                    pos: pos as u8,
                }),
            BoundRef::Deck { player, id } => {
                let live = state.player(*player).deck.iter().any(|c| c.id == *id);
                live.then_some(TargetOpt::Deck {
                    player: *player,
                    id: *id,
                })
            }
            BoundRef::Card(id) => Some(TargetOpt::Card(*id)),
        })
        .collect()
}

fn resolve_select_rolling(
    db: &CardDb,
    state: &mut State,
    controller: PlayerId,
    source: SourceRef,
    sel: &Selector,
) -> Result<Vec<TargetOpt>, Illegal> {
    match sel {
        Selector::Pool(p) if p.pick == PoolPick::Random || p.pick == PoolPick::RandomDistinct => {
            let cands = pool_target_opts(db, state, controller, source, p);
            let n = p
                .count
                .as_ref()
                .map(|a| eval_amount(db, state, controller, Some(source), a))
                .unwrap_or(1);
            if n <= 0 {
                return Ok(Vec::new());
            }
            random_pool_apply(
                db,
                state,
                cands,
                n as usize,
                p.pick == PoolPick::RandomDistinct,
            )
        }
        Selector::Pool(p) if p.pick == PoolPick::Highest || p.pick == PoolPick::Lowest => {
            let cands = pool_target_opts(db, state, controller, source, p);
            pick_extremum(db, state, p, cands, p.pick == PoolPick::Highest)
        }
        _ => Ok(resolve_select(db, state, controller, source, sel)),
    }
}

pub(crate) fn resolve_select(
    db: &CardDb,
    state: &State,
    controller: PlayerId,
    source: SourceRef,
    sel: &Selector,
) -> Vec<TargetOpt> {
    match sel {
        Selector::Ref(r) => match r.pick {
            RefPick::Self_ => source_as_target(state, source).into_iter().collect(),
            RefPick::Entering => {
                live_field_subject(state, state.event_subject.clone(), state.event_inst_id)
                    .into_iter()
                    .collect()
            }
            RefPick::Opposing => resolve_opposing(db, state, source),
            RefPick::Selected | RefPick::Attacker | RefPick::Defender => Vec::new(),
        },
        Selector::Bound(b) => resolve_bound(state, &b.ref_name),
        Selector::Pool(p) => {
            let mut c = pool_target_opts(db, state, controller, source, p);
            match p.pick {
                PoolPick::All | PoolPick::Choose => c,
                PoolPick::Leftmost => {
                    let n = match &p.count {
                        Some(Amount::Int(k)) => (*k).max(1) as usize,
                        _ => 1,
                    };
                    c.into_iter().take(n).collect()
                }
                PoolPick::Random | PoolPick::RandomDistinct => {
                    // caller that needs RNG should use pick; here take first for
                    // non-choice resolution — apply_effect rolls below via helper
                    pick_random_targets(state, p, &mut c)
                }
                PoolPick::Highest | PoolPick::Lowest => extremum_without_roll(state, p, c),
            }
        }
    }
}

/// `opposing` is the other combatant relative to the trigger source.
/// Match on instance id: slots compact when a follower leaves mid-combat.
fn resolve_opposing(db: &CardDb, state: &State, source: SourceRef) -> Vec<TargetOpt> {
    let source_id = match source {
        SourceRef::Field { id, .. } => Some(id),
        _ => None,
    };
    let attacker_id = state.pending_work.iter().rev().find_map(|f| match f {
        WorkFrame::Aftermath(Aftermath::AfterCombat { attacker_id, .. }) => Some(*attacker_id),
        _ => None,
    });
    let (stored, id) = if source_id.is_some() && source_id == state.combat_defender_id {
        (&state.combat_attacker, attacker_id)
    } else {
        (&state.combat_opposing, state.combat_defender_id)
    };
    // Recording switch: the slot counted, even after another follower had moved into it.
    let found = if old_rules(db) {
        stored.clone()
    } else {
        live_field_subject(state, stored.clone(), id)
    };
    found.into_iter().collect()
}

fn pick_random_targets(state: &State, p: &PoolSelector, cands: &mut [TargetOpt]) -> Vec<TargetOpt> {
    let n = p.count.as_ref().map(|_| 1).unwrap_or(1);
    let _ = (state, n);
    if cands.is_empty() {
        return Vec::new();
    }
    // Live roll happens in apply_effect via dedicated path; here we return all
    // and let damage/random use rng in a wrapper. For random pick we take 1
    // via a deterministic fallback only when scripted consumed elsewhere.
    cands.iter().take(1).cloned().collect()
}

fn source_as_target(state: &State, source: SourceRef) -> Option<TargetOpt> {
    match source {
        SourceRef::Field { player, id } => state
            .find_field(player, id)
            .map(|slot| TargetOpt::Slot { player, slot }),
        SourceRef::Hand { player, id } => state
            .player(player)
            .hand
            .iter()
            .position(|c| c.id == id)
            .map(|pos| TargetOpt::Hand {
                player,
                pos: pos as u8,
            }),
        SourceRef::Leader { player } => Some(TargetOpt::Leader { player }),
        SourceRef::Spell { player, .. } => Some(TargetOpt::Leader { player }),
        SourceRef::Crest { player, .. } => Some(TargetOpt::Leader { player }),
    }
}

fn pool_target_opts(
    db: &CardDb,
    state: &State,
    controller: PlayerId,
    source: SourceRef,
    p: &PoolSelector,
) -> Vec<TargetOpt> {
    pool_candidates(db, state, controller, Some(source), p, None)
}

/// Lloyd (`90074120`): while an enemy `onlySelectable` card is among the
/// current legal choices, the opponent may select only those cards.
/// Random, attacks, hand, and allied-only selections are untouched.
fn gate_only_selectable(state: &State, controller: PlayerId, options: &mut Vec<TargetOpt>) {
    let taunts: Vec<TargetOpt> = options
        .iter()
        .filter(|opt| is_enemy_only_selectable(state, controller, opt))
        .cloned()
        .collect();
    if !taunts.is_empty() {
        *options = taunts;
    }
}

fn is_enemy_only_selectable(state: &State, controller: PlayerId, opt: &TargetOpt) -> bool {
    let TargetOpt::Slot { player, slot } = *opt else {
        return false;
    };
    if player == controller {
        return false;
    }
    state
        .field_inst(player, slot)
        .is_some_and(CardInstance::is_only_selectable)
}

fn pool_candidates(
    db: &CardDb,
    state: &State,
    controller: PlayerId,
    source: Option<SourceRef>,
    p: &PoolSelector,
    exclude_hand: Option<usize>,
) -> Vec<TargetOpt> {
    let sides: Vec<PlayerId> = side_resolve::players_for_side(p.side, controller);
    if p.filter.as_ref().is_some_and(filter_wants_destroyed) {
        return pool_destroyed_history(db, state, controller, p);
    }
    let mut out = Vec::new();
    for who in sides {
        if p.filter.as_ref().and_then(|f| f.destroyed_this_match) == Some(true) {
            let mut seen = std::collections::BTreeSet::new();
            for r in &state.player(who).destroyed_history {
                if !r.from_field {
                    continue;
                }
                if p.kind == SelectorKind::Follower && r.kind != CardKind::Follower {
                    continue;
                }
                if let Some(f) = &p.filter {
                    if let Some(t) = &f.tribe {
                        let Ok(card) = db.card(r.card) else { continue };
                        let ok = match t {
                            crate::card::TribeOrList::One(tr) => card.tribes().contains(tr),
                            crate::card::TribeOrList::Many(ts) => {
                                ts.iter().any(|tr| card.tribes().contains(tr))
                            }
                        };
                        if !ok {
                            continue;
                        }
                    }
                    if let Some(id) = f.card {
                        if r.card != id {
                            continue;
                        }
                    }
                }
                if p.pick == PoolPick::RandomDistinct && !seen.insert(r.card) {
                    continue;
                }
                out.push(TargetOpt::Card(r.card));
            }
            continue;
        }
        match p.zone {
            Zone::Leader => {
                if matches!(
                    p.kind,
                    SelectorKind::Leader | SelectorKind::Character | SelectorKind::Card
                ) {
                    out.push(TargetOpt::Leader { player: who });
                }
            }
            Zone::Field => {
                for (i, s) in state.player(who).field.iter().enumerate() {
                    let Some(c) = s else { continue };
                    if p.other == Some(true) {
                        if let Some(SourceRef::Field { id, .. }) = source {
                            if c.id == id {
                                continue;
                            }
                        }
                    }
                    if !kind_ok(c, p.kind) {
                        continue;
                    }
                    if c.kind == CardKind::Follower && c.defense <= 0 {
                        continue;
                    }
                    if let Some(f) = &p.filter {
                        if !inst_matches_filter(state, who, c, f) {
                            continue;
                        }
                    }
                    // Aura: not selectable by the enemy for `pick: choose`.
                    // Clue cards carry `traits.aura: true` (one mechanism).
                    // Random still rolls them (M1 ramp traces); Earth Sigil
                    // amulets are also `kind: amulet` so follower random skips them.
                    if who != controller && c.is_aura() && p.pick == PoolPick::Choose {
                        continue;
                    }
                    if who != controller && c.ambush_blocks() && p.pick == PoolPick::Choose {
                        continue;
                    }
                    out.push(TargetOpt::Slot {
                        player: who,
                        slot: i as u8,
                    });
                }
                // `kind: character` includes the leader; `includeLeader` includes
                // it for any kind. docs/schema.md `includeLeader`.
                if p.kind == SelectorKind::Character || p.include_leader == Some(true) {
                    out.push(TargetOpt::Leader { player: who });
                }
            }
            Zone::Hand => {
                for (i, c) in state.player(who).hand.iter().enumerate() {
                    if exclude_hand == Some(i) && who == controller {
                        continue;
                    }
                    // Recording switch: hand selections ignored the card kind.
                    if !kind_ok(c, p.kind) && !old_rules(db) {
                        continue;
                    }
                    if let Some(f) = &p.filter {
                        if !inst_matches_filter(state, who, c, f) {
                            continue;
                        }
                    }
                    out.push(TargetOpt::Hand {
                        player: who,
                        pos: i as u8,
                    });
                }
            }
            Zone::Deck => {
                for c in &state.player(who).deck {
                    if !kind_ok(c, p.kind) {
                        continue;
                    }
                    if let Some(f) = &p.filter {
                        if !inst_matches_filter(state, who, c, f) {
                            continue;
                        }
                    }
                    out.push(TargetOpt::Deck {
                        player: who,
                        id: c.id,
                    });
                }
            }
            Zone::Cemetery => {
                // Cemetery is a real pool (return / copy / count). Crests stay
                // on the special-case paths (countdown / removeCrests /
                // grantAbility) — they are not card instances.
                for c in &state.player(who).cemetery {
                    if !kind_ok(c, p.kind) {
                        continue;
                    }
                    if let Some(f) = &p.filter {
                        if !inst_matches_filter(state, who, c, f) {
                            continue;
                        }
                    }
                    out.push(TargetOpt::Card(c.card));
                }
            }
            Zone::Crests => {}
        }
    }
    let _ = db;
    out
}

fn filter_wants_destroyed(f: &Filter) -> bool {
    if f.destroyed_this_match == Some(true) {
        return true;
    }
    if let Some(all) = &f.all {
        return all.iter().any(filter_wants_destroyed);
    }
    false
}

fn pool_destroyed_history(
    db: &CardDb,
    state: &State,
    controller: PlayerId,
    p: &PoolSelector,
) -> Vec<TargetOpt> {
    let sides: Vec<PlayerId> = side_resolve::players_for_side(p.side, controller);
    let mut out = Vec::new();
    for who in sides {
        for rec in &state.player(who).destroyed_history {
            if rec.owner != who {
                continue;
            }
            let kind_ok = match p.kind {
                SelectorKind::Follower => rec.kind == CardKind::Follower,
                SelectorKind::Amulet => rec.kind == CardKind::Amulet,
                SelectorKind::Card | SelectorKind::Character => true,
                SelectorKind::Leader | SelectorKind::Faith => false,
            };
            if !kind_ok {
                continue;
            }
            let Ok(card) = db.card(rec.card) else {
                continue;
            };
            let mut inst = CardInstance::from_card(card, 0);
            if rec.kind == CardKind::Amulet {
                crystallize(db, &mut inst);
            }
            inst.base_cost = rec.base_cost;
            inst.kind = rec.kind;
            if let Some(f) = &p.filter {
                if !inst_matches_filter(state, who, &inst, f) {
                    continue;
                }
            }
            out.push(TargetOpt::Card(rec.card));
        }
    }
    let _ = db;
    out
}

fn kind_ok(c: &CardInstance, k: SelectorKind) -> bool {
    match k {
        SelectorKind::Follower => c.kind == CardKind::Follower,
        SelectorKind::Amulet => c.kind == CardKind::Amulet,
        SelectorKind::Card => true,
        SelectorKind::Character => c.kind == CardKind::Follower,
        SelectorKind::Leader | SelectorKind::Faith => false,
    }
}

/// Any field card or crest whose printed abilities include `on: static`
/// with a non-empty `suppress`. Id lookup only — no ability walk.
#[inline]
fn board_has_static_suppressor(db: &CardDb, state: &State) -> bool {
    if !db.has_any_static_suppress() {
        return false;
    }
    for who in PlayerId::ALL {
        if state
            .player(who)
            .field
            .iter()
            .flatten()
            .any(|c| db.card_has_static_suppress(c.card))
        {
            return true;
        }
        if state
            .player(who)
            .crests
            .iter()
            .any(|c| db.crest_has_static_suppress(&c.id))
        {
            return true;
        }
    }
    false
}

/// Crest / field `on: static` `modifier.suppress` — Milteo & Luzen
/// (`crest:10554110`) silences Fanfare and Enhance on allied followers.
/// Evaluated as if `inst` were already an allied field card so play-time
/// Fanfare / Enhance (Mino Q&A) are covered before enter.
fn static_suppresses_tag(
    db: &CardDb,
    state: &State,
    inst: &CardInstance,
    inst_owner: PlayerId,
    tag: TriggerTag,
) -> bool {
    if !board_has_static_suppressor(db, state) {
        return false;
    }
    for who in PlayerId::ALL {
        for slot in state.player(who).field.iter().flatten() {
            if !db.card_has_static_suppress(slot.card) {
                continue;
            }
            if let Ok(card) = db.card(slot.card) {
                for a in card.abilities().iter().chain(slot.granted.iter()) {
                    if static_modifier_hits(db, state, who, a, inst, inst_owner, tag) {
                        return true;
                    }
                }
            }
        }
        for c in &state.player(who).crests {
            if !db.crest_has_static_suppress(&c.id) {
                continue;
            }
            if let Ok(def) = db.crest(&c.id) {
                for a in def.abilities().iter().chain(c.granted.iter()) {
                    if static_modifier_hits(db, state, who, a, inst, inst_owner, tag) {
                        return true;
                    }
                }
            }
        }
    }
    false
}

fn source_tag_suppressed(db: &CardDb, state: &State, source: SourceRef, tag: TriggerTag) -> bool {
    match source {
        SourceRef::Field { player, id } => {
            let Some(slot) = state.find_field(player, id) else {
                return false;
            };
            let Some(inst) = state.field_inst(player, slot) else {
                return false;
            };
            static_suppresses_tag(db, state, inst, player, tag)
        }
        SourceRef::Hand { player, id } => {
            if let Some(inst) = state
                .player(player)
                .hand
                .iter()
                .chain(state.player(player).deck.iter())
                .find(|c| c.id == id)
            {
                return static_suppresses_tag(db, state, inst, player, tag);
            }
            false
        }
        _ => false,
    }
}

fn static_modifier_hits(
    db: &CardDb,
    state: &State,
    static_owner: PlayerId,
    a: &Ability,
    inst: &CardInstance,
    inst_owner: PlayerId,
    tag: TriggerTag,
) -> bool {
    let Ability::Static { modifier, when, .. } = a else {
        return false;
    };
    if !modifier.suppress.contains(&tag) {
        return false;
    }
    if let Some(cond) = when {
        if !eval_cond(
            db,
            state,
            static_owner,
            Some(SourceRef::Field {
                player: static_owner,
                id: 0,
            }),
            cond,
        ) {
            return false;
        }
    }
    match &modifier.select {
        Selector::Pool(p) => {
            let side_ok = side_resolve::static_pool_side_ok(p.side, inst_owner, static_owner);
            if !side_ok {
                return false;
            }
            if !kind_ok(inst, p.kind) {
                return false;
            }
            if let Some(f) = &p.filter {
                if !inst_matches_filter(state, inst_owner, inst, f) {
                    return false;
                }
            }
            true
        }
        _ => false,
    }
}

fn queue_leave(db: &CardDb, state: &mut State, who: PlayerId, inst: &CardInstance, slot: u8) {
    if static_suppresses_tag(db, state, inst, who, TriggerTag::Leave) {
        return;
    }
    let Ok(card) = db.card(inst.card) else {
        return;
    };
    let cat = if who == state.active { 4 } else { 6 };
    let src = SourceRef::Spell {
        player: who,
        card: inst.card,
    };
    for (ord, a) in card.abilities().iter().enumerate() {
        if !matches!(a, Ability::Leave { .. }) {
            continue;
        }
        if a.effects().iter().any(effect_is_banish_self) {
            continue;
        }
        if let Some(cond) = a.when_cond() {
            if !eval_cond(db, state, who, Some(src), cond) {
                continue;
            }
        }
        enqueue(state, cat, slot as u32, ord as u8, who, src, a);
    }
}

fn inst_matches_filter(_state: &State, _who: PlayerId, c: &CardInstance, f: &Filter) -> bool {
    if let Some(all) = &f.all {
        return all.iter().all(|x| inst_matches_filter(_state, _who, c, x));
    }
    if let Some(any) = &f.any {
        return any.iter().any(|x| inst_matches_filter(_state, _who, c, x));
    }
    if let Some(n) = &f.not {
        return !inst_matches_filter(_state, _who, c, n);
    }
    if let Some(t) = &f.tribe {
        let ok = match t {
            crate::card::TribeOrList::One(tr) => c.statics.tribes.contains(tr),
            crate::card::TribeOrList::Many(ts) => ts.iter().any(|tr| c.statics.tribes.contains(tr)),
        };
        if !ok {
            return false;
        }
    }
    if let Some(id) = f.card {
        if c.card != id {
            return false;
        }
    }
    if let Some(ids) = &f.cards {
        if !ids.contains(&c.card) {
            return false;
        }
    }
    if let Some(id) = f.not_card {
        if c.card == id {
            return false;
        }
    }
    if let Some(k) = f.kind {
        let ok = match k {
            FilterKind::Follower => c.kind == CardKind::Follower,
            FilterKind::Spell => c.kind == CardKind::Spell,
            FilterKind::Amulet => c.kind == CardKind::Amulet,
            FilterKind::Card => true,
        };
        if !ok {
            return false;
        }
    }
    if let Some(cl) = f.class {
        if c.class != cl {
            return false;
        }
    }
    if let Some(n) = &f.cost_eq {
        if c.cost != eval_amount_simple(n) {
            return false;
        }
    }
    if let Some(n) = &f.cost_lte {
        if c.cost > eval_amount_simple(n) {
            return false;
        }
    }
    if let Some(n) = &f.cost_gte {
        if c.cost < eval_amount_simple(n) {
            return false;
        }
    }
    if let Some(ns) = &f.cost_in {
        if !ns.contains(&c.cost) {
            return false;
        }
    }
    if let Some(n) = &f.base_cost_eq {
        if c.base_cost != eval_amount_simple(n) {
            return false;
        }
    }
    if let Some(n) = &f.base_cost_lte {
        if c.base_cost > eval_amount_simple(n) {
            return false;
        }
    }
    if let Some(n) = &f.base_cost_gte {
        if c.base_cost < eval_amount_simple(n) {
            return false;
        }
    }
    if let Some(ns) = &f.base_cost_in {
        if !ns.contains(&c.base_cost) {
            return false;
        }
    }
    if let Some(n) = &f.attack_lte {
        if c.attack > eval_amount_simple(n) {
            return false;
        }
    }
    if let Some(n) = &f.attack_gte {
        if c.attack < eval_amount_simple(n) {
            return false;
        }
    }
    if let Some(n) = &f.defense_lte {
        if c.defense > eval_amount_simple(n) {
            return false;
        }
    }
    if let Some(n) = &f.defense_gte {
        if c.defense < eval_amount_simple(n) {
            return false;
        }
    }
    if let Some(b) = f.evolved {
        if c.evolved != b {
            return false;
        }
    }
    if let Some(b) = f.unevolved {
        if c.evolved == b {
            return false;
        }
    }
    if let Some(b) = f.damaged {
        if c.damaged() != b {
            return false;
        }
    }
    if let Some(n) = &f.defense_lte {
        if c.defense > eval_amount_simple(n) {
            return false;
        }
    }
    if let Some(n) = &f.defense_gte {
        if c.defense < eval_amount_simple(n) {
            return false;
        }
    }
    if let Some(n) = &f.base_cost_lte {
        if c.base_cost > eval_amount_simple(n) {
            return false;
        }
    }
    if let Some(n) = &f.base_cost_eq {
        if c.base_cost != eval_amount_simple(n) {
            return false;
        }
    }
    if let Some(tk) = f.has_trait {
        if !c.traits.is_set(tk) {
            return false;
        }
    }
    if let Some(b) = f.has_last_words {
        let has = c.statics.printed_tags.contains("lastWords")
            || c.granted
                .iter()
                .any(|a| matches!(a, Ability::LastWords { .. }));
        if has != b {
            return false;
        }
    }
    if let Some(b) = f.has_spellboost {
        let has = c.statics.printed_tags.contains("spellboost");
        if has != b {
            return false;
        }
    }
    if let Some(b) = f.enhanced {
        if c.flags.enhanced != b {
            return false;
        }
    }
    if f.same_cost_group == Some(true) {
        let Some(base) = _state.event_base_cost else {
            return false;
        };
        if c.base_cost != base {
            return false;
        }
        if _state.event_inst_id == Some(c.id) {
            return false;
        }
    }
    if let Some(b) = f.did_not_attack_this_turn {
        if c.flags.attacked_this_turn == b {
            return false;
        }
    }
    if let Some(b) = f.super_evolved {
        if c.super_evolved != b {
            return false;
        }
    }
    if let Some(name) = &f.not_bound {
        if let Some(refs) = _state.bindings.get(name) {
            for r in refs {
                if let BoundRef::Field { id, .. } = r {
                    if c.id == *id {
                        return false;
                    }
                }
            }
        }
    }
    if let Some(b) = f.has_fuse {
        if c.statics.has_fuse != b {
            return false;
        }
    }
    if let Some(sel) = &f.same_name_as {
        let Some(refs) = _state.bindings.get(&sel.ref_name) else {
            return false;
        };
        let mut any = false;
        let mut matched = false;
        for r in refs {
            if let Some(name) = bound_instance_name(_state, r) {
                any = true;
                if name == c.statics.name {
                    matched = true;
                    break;
                }
            } else if let BoundRef::Field { card, .. } = r {
                // Instance gone from every zone — same printed card ⇒ same name.
                any = true;
                if c.card == *card {
                    matched = true;
                    break;
                }
            }
        }
        if !any || !matched {
            return false;
        }
    }
    true
}

fn bound_instance_name(state: &State, r: &BoundRef) -> Option<String> {
    match r {
        BoundRef::Field { player, id, .. } => {
            if let Some(slot) = state.find_field(*player, *id) {
                if let Some(c) = state.field_inst(*player, slot) {
                    return Some(c.statics.name.clone());
                }
            }
            if let Some(c) = state.player(*player).cemetery.iter().find(|c| c.id == *id) {
                return Some(c.statics.name.clone());
            }
            if let Some(c) = state.player(*player).banished.iter().find(|c| c.id == *id) {
                return Some(c.statics.name.clone());
            }
            None
        }
        BoundRef::Hand { player, id } => state
            .player(*player)
            .hand
            .iter()
            .find(|c| c.id == *id)
            .map(|c| c.statics.name.clone()),
        BoundRef::Deck { player, id } => state
            .player(*player)
            .deck
            .iter()
            .find(|c| c.id == *id)
            .map(|c| c.statics.name.clone()),
        BoundRef::Card(_) | BoundRef::Leader { .. } => None,
    }
}

fn filter_matches_card(state: &State, who: PlayerId, inst: &CardInstance, f: &Filter) -> bool {
    inst_matches_filter(state, who, inst, f)
}

fn eval_amount_simple(a: &Amount) -> i32 {
    match a {
        Amount::Int(n) => *n,
        _ => 0,
    }
}

pub(crate) fn eval_amount(
    db: &CardDb,
    state: &State,
    who: PlayerId,
    source: Option<SourceRef>,
    a: &Amount,
) -> i32 {
    match a {
        Amount::Int(n) => *n,
        Amount::Count { count } => {
            if let Some(src) = source {
                resolve_select(db, state, who, src, count).len() as i32
            } else {
                0
            }
        }
        Amount::Counter { counter } => match counter {
            CounterKey::Named(NamedCounter::Combo) => state.player(who).combo,
            CounterKey::Named(NamedCounter::Earth) => state.player(who).earth,
            CounterKey::Named(NamedCounter::Shadows) => state.player(who).shadows,
            CounterKey::Named(NamedCounter::Faith) => state.player(who).faith,
            CounterKey::Named(NamedCounter::Clues) => allied_clue_count(state, who),
            _ => 0,
        },
        Amount::Add { add } => {
            eval_amount(db, state, who, source, &add[0])
                + eval_amount(db, state, who, source, &add[1])
        }
        Amount::Sub { sub } => {
            eval_amount(db, state, who, source, &sub[0])
                - eval_amount(db, state, who, source, &sub[1])
        }
        Amount::Max { max } => eval_amount(db, state, who, source, &max[0])
            .max(eval_amount(db, state, who, source, &max[1])),
        Amount::Min { min } => eval_amount(db, state, who, source, &min[0])
            .min(eval_amount(db, state, who, source, &min[1])),
        Amount::Neg { neg } => -eval_amount(db, state, who, source, neg),
        Amount::DistinctNames { distinct_names } => match distinct_names.as_ref() {
            Amount::EnteredThisMatch { entered_this_match } => {
                entered_ids_matching(db, state, who, entered_this_match).len() as i32
            }
            inner => eval_amount(db, state, who, source, inner),
        },
        Amount::EnteredThisMatch { entered_this_match } => {
            entered_ids_matching(db, state, who, entered_this_match)
                .into_iter()
                .map(|(_, n)| n)
                .sum()
        }
        Amount::Var { var } => vars_of(state, source, *var),
        Amount::Stat { stat } => {
            let Some(src) = source else {
                return 0;
            };
            // "X is this card's cost" on a spell (Beheading Eld Blades `10643310`): the card is
            // already in the cemetery with the cost that was paid, like `Condition::CostEq`.
            if stat.which == StatWhich::Cost
                && !old_rules(db)
                && matches!(src, SourceRef::Spell { .. })
                && matches!(stat.of.as_ref(), Selector::Ref(r) if r.pick == RefPick::Self_)
            {
                return source_instance_cost(state, source).unwrap_or(0);
            }
            // "X is this crest's count" — Lecia & Nano crest `11124120`.
            // `source_as_target` maps Crest → Leader, so pick:self would miss.
            if stat.which == StatWhich::Countdown
                && matches!(src, SourceRef::Crest { .. })
                && matches!(stat.of.as_ref(), Selector::Ref(r) if r.pick == RefPick::Self_)
            {
                return match src {
                    SourceRef::Crest {
                        player,
                        granted_order,
                    } => crest_by_order(state, player, granted_order)
                        .and_then(|c| c.countdown)
                        .unwrap_or(0),
                    _ => 0,
                };
            }
            resolve_select(db, state, who, src, &stat.of)
                .first()
                .and_then(|t| inst_stat(state, t, stat.which))
                .unwrap_or(0)
        }
        Amount::SumHighestBaseCosts {
            sum_highest_base_costs,
        } => {
            let Some(src) = source else {
                return 0;
            };
            let mut costs: Vec<i32> =
                resolve_select(db, state, who, src, &sum_highest_base_costs.select)
                    .iter()
                    .filter_map(|t| inst_stat(state, t, StatWhich::BaseCost))
                    .collect();
            costs.sort_by(|a, b| b.cmp(a));
            costs
                .into_iter()
                .take(sum_highest_base_costs.n.max(0) as usize)
                .sum()
        }
    }
}

fn inst_stat(state: &State, t: &TargetOpt, which: StatWhich) -> Option<i32> {
    if let TargetOpt::Leader { player } = t {
        return Some(match which {
            StatWhich::Defense => state.player(*player).leader_defense,
            StatWhich::MaxDefense => state.player(*player).leader_max,
            StatWhich::Attack | StatWhich::Cost | StatWhich::BaseCost | StatWhich::Countdown => 0,
        });
    }
    let c = match t {
        TargetOpt::Slot { player, slot } => state.field_inst(*player, *slot)?,
        TargetOpt::Hand { player, pos } => state.player(*player).hand.get(*pos as usize)?,
        TargetOpt::Deck { player, id } => {
            state.player(*player).deck.iter().find(|c| c.id == *id)?
        }
        _ => return None,
    };
    Some(match which {
        StatWhich::Attack => c.attack,
        StatWhich::Defense => c.defense,
        StatWhich::Cost => c.cost,
        StatWhich::BaseCost => c.base_cost,
        StatWhich::MaxDefense => c.max_defense,
        StatWhich::Countdown => c.countdown.unwrap_or(0),
    })
}

fn card_tracks_skybound(db: &CardDb, id: CardId) -> bool {
    let Ok(card) = db.card(id) else {
        return false;
    };
    card.abilities()
        .iter()
        .any(|a| a.effects().iter().any(effect_has_skybound))
        || card.modes().iter().any(|m| match m {
            Mode::Enhance { effects, .. } | Mode::Accelerate { effects, .. } => {
                effects.iter().any(effect_has_skybound)
            }
            Mode::Crystallize { abilities, .. } => abilities.as_ref().is_some_and(|abs| {
                abs.iter()
                    .any(|a| a.effects().iter().any(effect_has_skybound))
            }),
        })
}

fn effect_has_skybound(e: &Effect) -> bool {
    match e {
        Effect::If {
            cond,
            then,
            else_effects,
            ..
        } => {
            cond_has_skybound(cond)
                || then.iter().any(effect_has_skybound)
                || else_effects
                    .as_ref()
                    .is_some_and(|els| els.iter().any(effect_has_skybound))
        }
        Effect::Pay { effects, .. }
        | Effect::Seq { effects, .. }
        | Effect::Repeat { effects, .. } => effects.iter().any(effect_has_skybound),
        Effect::Choose { options, .. } => options.as_ref().is_some_and(|opts| {
            opts.iter()
                .any(|o| o.effects.iter().any(effect_has_skybound))
        }),
        _ => false,
    }
}

fn cond_has_skybound(c: &Condition) -> bool {
    match c {
        Condition::SkyboundArt { .. } => true,
        Condition::All { all } => all.iter().any(cond_has_skybound),
        Condition::Any { any } => any.iter().any(cond_has_skybound),
        Condition::Not { not } => cond_has_skybound(not),
        _ => false,
    }
}

fn skybound_of(state: &State, source: Option<SourceRef>) -> i32 {
    match source {
        Some(SourceRef::Field { player, id }) => state
            .find_field(player, id)
            .and_then(|s| state.field_inst(player, s).map(|c| c.skybound))
            .unwrap_or(0),
        Some(SourceRef::Hand { player, id }) => state
            .player(player)
            .hand
            .iter()
            .find(|c| c.id == id)
            .map(|c| c.skybound)
            .unwrap_or(0),
        Some(SourceRef::Spell { player, card }) => state
            .player(player)
            .cemetery
            .iter()
            .rev()
            .find(|c| c.card == card)
            .map(|c| c.skybound)
            .unwrap_or(0),
        _ => 0,
    }
}

fn vars_of(state: &State, source: Option<SourceRef>, key: crate::card::VarKey) -> i32 {
    match source {
        Some(SourceRef::Field { player, id } | SourceRef::Hand { player, id }) => {
            if let Some(c) = state.player(player).hand.iter().find(|c| c.id == id) {
                return *c.vars.get(&key).unwrap_or(&0);
            }
            state
                .find_field(player, id)
                .and_then(|s| state.field_inst(player, s))
                .and_then(|c| c.vars.get(&key).copied())
                .unwrap_or(0)
        }
        Some(SourceRef::Spell { player, card }) => state
            .player(player)
            .cemetery
            .iter()
            .rev()
            .find(|c| c.card == card)
            .and_then(|c| c.vars.get(&key).copied())
            .unwrap_or(0),
        _ => 0,
    }
}

pub(crate) fn eval_cond(
    db: &CardDb,
    state: &State,
    who: PlayerId,
    source: Option<SourceRef>,
    c: &Condition,
) -> bool {
    match c {
        Condition::All { all } => all.iter().all(|x| eval_cond(db, state, who, source, x)),
        Condition::Any { any } => any.iter().any(|x| eval_cond(db, state, who, source, x)),
        Condition::Not { not } => !eval_cond(db, state, who, source, not),
        Condition::Combo { combo } => {
            state.player(who).combo >= eval_amount(db, state, who, source, &combo.n)
        }
        Condition::Rally { rally } => {
            state.player(who).rally >= eval_amount(db, state, who, source, &rally.n)
        }
        Condition::Overflow { overflow } => {
            // Overflow: max PP ≥ 7; Bonus PP does not count — rulebook Overflow
            (state.player(who).pp_max >= 7) == *overflow
        }
        Condition::CostEq { cost_eq } => {
            // Played instance's current cost (Severed Ties). Spells read the
            // cemetery corpse written at play (`cost = paid`).
            source_instance_cost(state, source)
                == Some(eval_amount(db, state, who, source, cost_eq))
        }
        Condition::CostLte { cost_lte } => {
            // Fennie `11144110`: cost she had when played, after every change.
            source_instance_cost(state, source)
                .is_some_and(|c| c <= eval_amount(db, state, who, source, cost_lte))
        }
        Condition::LeaderTakenDamageThisTurn {
            leader_taken_damage_this_turn,
        } => state.player(who).leader_taken_damage_this_turn == *leader_taken_damage_this_turn,
        Condition::MaxPpAtLeast { max_pp_at_least } => {
            // Dragonsign / schema `maxPpAtLeast` — current pp_max vs n at resolution.
            state.player(who).pp_max >= eval_amount(db, state, who, source, &max_pp_at_least.n)
        }
        Condition::Evolved { evolved } => {
            if let Some(SourceRef::Field { player, id }) = source {
                state
                    .find_field(player, id)
                    .and_then(|s| state.field_inst(player, s))
                    .map(|c| c.evolved == *evolved)
                    .unwrap_or(false)
            } else {
                false
            }
        }
        Condition::WasFused { was_fused } => {
            // Spells resolve from the cemetery corpse (same as skybound / vars).
            // Hand of Extinction `11072310` Fanfare reads wasFused after the spell
            // has already left hand.
            let flag = match source {
                Some(SourceRef::Field { player, id } | SourceRef::Hand { player, id }) => state
                    .player(player)
                    .hand
                    .iter()
                    .find(|c| c.id == id)
                    .map(|c| c.flags.was_fused)
                    .or_else(|| {
                        state
                            .find_field(player, id)
                            .and_then(|s| state.field_inst(player, s).map(|c| c.flags.was_fused))
                    })
                    .unwrap_or(false),
                Some(SourceRef::Spell { player, card }) => state
                    .player(player)
                    .cemetery
                    .iter()
                    .rev()
                    .find(|c| c.card == card)
                    .map(|c| c.flags.was_fused)
                    .unwrap_or(false),
                _ => false,
            };
            match was_fused {
                crate::card::WasFused::Flag(b) => flag == *b,
                crate::card::WasFused::Both(_) => flag,
            }
        }
        Condition::AttackedLeaderLastTurn {
            attacked_leader_last_turn,
        } => state.player(who).attacked_leader_last_turn == *attacked_leader_last_turn,
        Condition::EngagedAmuletThisTurn {
            engaged_amulet_this_turn,
        } => state.player(who).engaged_amulet_this_turn == *engaged_amulet_this_turn,
        Condition::EngagedClueAmuletThisTurn {
            engaged_clue_amulet_this_turn,
        } => state.player(who).engaged_clue_amulet_this_turn == *engaged_clue_amulet_this_turn,
        Condition::AttackingFollower { attacking_follower } => {
            state.attacking_follower == *attacking_follower
        }
        Condition::SuperEvolutionUnlocked {
            super_evolution_unlocked,
        } => {
            let p = state.player(who);
            let unlock = if p.is_second { 6 } else { 7 };
            (p.turns_taken >= unlock) == *super_evolution_unlocked
        }
        Condition::CountAtLeast { count_at_least } => {
            if let Some(src) = source {
                let ts = resolve_select(db, state, who, src, &count_at_least.select);
                let n = eval_amount(db, state, who, source, &count_at_least.n);
                if let Some(f) = &count_at_least.filter {
                    ts.iter()
                        .filter(|t| target_matches_count_filter(db, state, who, t, f))
                        .count() as i32
                        >= n
                } else {
                    ts.len() as i32 >= n
                }
            } else {
                false
            }
        }
        Condition::Did { did } => state
            .bindings
            .get(did)
            .map(|v| !v.is_empty())
            .unwrap_or(false),
        Condition::HandHas { hand_has } => {
            let n = eval_amount(db, state, who, source, &hand_has.n);
            state
                .player(who)
                .hand
                .iter()
                .filter(|c| inst_matches_filter(state, who, c, &hand_has.filter))
                .count() as i32
                >= n
        }
        Condition::CounterAtLeast { counter_at_least } => {
            eval_amount(
                db,
                state,
                who,
                source,
                &Amount::Counter {
                    counter: counter_at_least.key.clone(),
                },
            ) >= eval_amount(db, state, who, source, &counter_at_least.n)
        }
        Condition::LeaderDefenseLte { leader_defense_lte } => {
            state.player(who).leader_defense
                <= eval_amount(db, state, who, source, leader_defense_lte)
        }
        Condition::SkyboundArt { skybound_art } => {
            let n = eval_amount(db, state, who, source, &skybound_art.n);
            // Rulebook: gauge = current turn number (trace `turn`) + evolves
            // witnessed while this copy was in hand. `skybound` on the
            // instance is only the evolve count; the turn is added here.
            // `turns_taken` equals the round for the player who is acting.
            state.turn as i32 + skybound_of(state, source) >= n
        }
        Condition::TurnOwner { turn_owner } => match turn_owner {
            TurnOwner::Self_ => state.active == who,
            TurnOwner::Opponent => state.active != who,
        },
        Condition::FieldHas { field_has } => {
            let n = field_has
                .n
                .as_ref()
                .map(|a| eval_amount(db, state, who, source, a))
                .unwrap_or(1);
            let sides = side_resolve::players_for_option_side(field_has.side, who);
            let mut count = 0i32;
            for p in sides {
                for c in state.player(p).field.iter().flatten() {
                    if let Some(k) = field_has.kind {
                        let ok = match k {
                            FieldHasKind::Follower => c.kind == CardKind::Follower,
                            FieldHasKind::Amulet => c.kind == CardKind::Amulet,
                            FieldHasKind::Card | FieldHasKind::Character => true,
                        };
                        if !ok {
                            continue;
                        }
                    }
                    if inst_matches_filter(state, who, c, &field_has.filter) {
                        count += 1;
                    }
                }
            }
            count >= n
        }
        Condition::AmountAtLeast { amount_at_least } => {
            eval_amount(db, state, who, source, &amount_at_least.of)
                >= eval_amount(db, state, who, source, &amount_at_least.n)
        }
        Condition::PlayedBaseCostsThisMatch {
            played_base_costs_this_match,
        } => {
            let have: std::collections::BTreeSet<i32> = state
                .player(who)
                .played_base_costs_this_match
                .iter()
                .copied()
                .collect();
            played_base_costs_this_match
                .iter()
                .all(|c| have.contains(c))
        }
        Condition::BoundHas { bound_has } => {
            let Some(refs) = state.bindings.get(&bound_has.ref_name) else {
                return false;
            };
            let side_ok =
                |player: PlayerId| side_resolve::bound_has_side_ok(bound_has.side, who, player);
            refs.iter().any(|r| match r {
                BoundRef::Field {
                    player, card, kind, ..
                } => {
                    if !side_ok(*player) {
                        return false;
                    }
                    let Ok(def) = db.card(*card) else {
                        return false;
                    };
                    let mut inst = CardInstance::from_card(def, 0);
                    inst.kind = *kind;
                    inst_matches_filter(state, *player, &inst, &bound_has.filter)
                }
                BoundRef::Hand { player, id } => {
                    if !side_ok(*player) {
                        return false;
                    }
                    state
                        .player(*player)
                        .hand
                        .iter()
                        .find(|c| c.id == *id)
                        .is_some_and(|c| inst_matches_filter(state, *player, c, &bound_has.filter))
                }
                BoundRef::Deck { player, id } => {
                    if !side_ok(*player) {
                        return false;
                    }
                    state
                        .player(*player)
                        .deck
                        .iter()
                        .find(|c| c.id == *id)
                        .is_some_and(|c| inst_matches_filter(state, *player, c, &bound_has.filter))
                }
                BoundRef::Card(id) => {
                    let Ok(def) = db.card(*id) else {
                        return false;
                    };
                    let inst = CardInstance::from_card(def, 0);
                    inst_matches_filter(state, who, &inst, &bound_has.filter)
                }
                _ => false,
            })
        }
        Condition::EvolvedCountAtLeast {
            evolved_count_at_least,
        } => {
            state.player(who).evolves_used
                >= eval_amount(db, state, who, source, &evolved_count_at_least.n)
        }
        Condition::VarAtLeast { var_at_least } => {
            let n = eval_amount(db, state, who, source, &var_at_least.n);
            vars_of(state, source, var_at_least.key) >= n
        }
        Condition::HandSameCostAtLeast {
            hand_same_cost_at_least,
        } => {
            let n = eval_amount(db, state, who, source, &hand_same_cost_at_least.n);
            let mut counts: std::collections::BTreeMap<i32, i32> =
                std::collections::BTreeMap::new();
            for c in &state.player(who).hand {
                *counts.entry(c.cost).or_insert(0) += 1;
            }
            counts.values().any(|&c| c >= n)
        }
        Condition::DeckHasNoDuplicates {
            deck_has_no_duplicates,
        } => {
            let mut seen = std::collections::BTreeSet::new();
            let unique = state.player(who).deck.iter().all(|c| seen.insert(c.card));
            unique == *deck_has_no_duplicates
        }
        Condition::AttackingLeader { attacking_leader } => {
            state.attack_target_is_leader == *attacking_leader
        }
        Condition::EnterCountAtLeast {
            enter_count_at_least,
        } => {
            let n = eval_amount(db, state, who, source, &enter_count_at_least.n);
            let side = side_resolve::player_enter_count_at_least(enter_count_at_least.side, who);
            let mut count = state
                .player(side)
                .enter_counts
                .get(&enter_count_at_least.card)
                .copied()
                .unwrap_or(0);
            if enter_count_at_least.other == Some(true) {
                count = count.saturating_sub(1);
            }
            count >= n
        }
    }
}

fn entered_ids_matching(
    db: &CardDb,
    state: &State,
    who: PlayerId,
    filter: &Filter,
) -> Vec<(CardId, i32)> {
    state
        .player(who)
        .enter_counts
        .iter()
        .filter(|(id, _)| {
            let Ok(card) = db.card(**id) else {
                return false;
            };
            let inst = CardInstance::from_card(card, 0);
            inst_matches_filter(state, who, &inst, filter)
        })
        .map(|(id, n)| (*id, *n))
        .collect()
}

enum CapturedTarget {
    Field { player: PlayerId, id: u32 },
    Hand { player: PlayerId, id: u32 },
    Keep(TargetOpt),
}

fn capture_targets(state: &State, ts: &[TargetOpt]) -> Vec<CapturedTarget> {
    ts.iter()
        .filter_map(|t| match t {
            TargetOpt::Slot { player, slot } => {
                state
                    .field_inst(*player, *slot)
                    .map(|c| CapturedTarget::Field {
                        player: *player,
                        id: c.id,
                    })
            }
            TargetOpt::Hand { player, pos } => {
                if let Some(c) = state.player(*player).hand.get(*pos as usize) {
                    Some(CapturedTarget::Hand {
                        player: *player,
                        id: c.id,
                    })
                } else {
                    Some(CapturedTarget::Keep(t.clone()))
                }
            }
            other => Some(CapturedTarget::Keep(other.clone())),
        })
        .collect()
}

fn live_captured(state: &State, cap: &CapturedTarget) -> Option<TargetOpt> {
    match cap {
        CapturedTarget::Field { player, id } => {
            state.find_field(*player, *id).map(|slot| TargetOpt::Slot {
                player: *player,
                slot,
            })
        }
        CapturedTarget::Hand { player, id } => state
            .player(*player)
            .hand
            .iter()
            .position(|c| c.id == *id)
            .map(|pos| TargetOpt::Hand {
                player: *player,
                pos: pos as u8,
            }),
        CapturedTarget::Keep(t) => Some(t.clone()),
    }
}

fn apply_each_captured<F>(state: &mut State, ts: &[TargetOpt], mut f: F) -> Result<(), Illegal>
where
    F: FnMut(&mut State, &TargetOpt) -> Result<(), Illegal>,
{
    let caps = capture_targets(state, ts);
    for cap in caps {
        if let Some(t) = live_captured(state, &cap) {
            f(state, &t)?;
        }
    }
    Ok(())
}

fn order_key(state: &State, t: &TargetOpt, order: Option<OrderBy>) -> i32 {
    if let TargetOpt::Leader { player } = t {
        return match order {
            Some(OrderBy::Defense) | None => state.player(*player).leader_defense,
            Some(OrderBy::Attack) => 0,
            Some(OrderBy::Cost) | Some(OrderBy::BaseCost) => 0,
        };
    }
    let Some(c) = (match t {
        TargetOpt::Slot { player, slot } => state.field_inst(*player, *slot),
        TargetOpt::Hand { player, pos } => state.player(*player).hand.get(*pos as usize),
        _ => None,
    }) else {
        return 0;
    };
    match order {
        Some(OrderBy::Attack) => c.attack,
        Some(OrderBy::Defense) => c.defense,
        Some(OrderBy::Cost) => c.cost,
        Some(OrderBy::BaseCost) => c.base_cost,
        None => 0,
    }
}

fn extremum_without_roll(state: &State, p: &PoolSelector, cands: Vec<TargetOpt>) -> Vec<TargetOpt> {
    if cands.is_empty() {
        return cands;
    }
    let high = p.pick == PoolPick::Highest;
    let best = cands.iter().map(|t| order_key(state, t, p.order_by)).fold(
        if high { i32::MIN } else { i32::MAX },
        |acc, k| if high { acc.max(k) } else { acc.min(k) },
    );
    let tied: Vec<TargetOpt> = cands
        .into_iter()
        .filter(|t| order_key(state, t, p.order_by) == best)
        .collect();
    // `lowest` = all with the lowest (Tyrannical Fists ties hit both leaders).
    if p.pick == PoolPick::Lowest {
        tied
    } else {
        tied.into_iter().take(1).collect()
    }
}

fn pick_extremum(
    db: &CardDb,
    state: &mut State,
    p: &PoolSelector,
    cands: Vec<TargetOpt>,
    highest: bool,
) -> Result<Vec<TargetOpt>, Illegal> {
    if cands.is_empty() {
        return Ok(cands);
    }
    let best = cands.iter().map(|t| order_key(state, t, p.order_by)).fold(
        if highest { i32::MIN } else { i32::MAX },
        |acc, k| if highest { acc.max(k) } else { acc.min(k) },
    );
    let tied: Vec<TargetOpt> = cands
        .into_iter()
        .filter(|t| order_key(state, t, p.order_by) == best)
        .collect();
    if !highest {
        // No count → all tied (Tyrannical Fists `10552310`).
        // `count: 1` → one random among lowest (Bunnies of Desolation `90061140`).
        if let Some(c) = &p.count {
            let n = eval_amount_simple(c).max(0) as usize;
            return random_pool_apply(db, state, tied, n, false);
        }
        return Ok(tied);
    }
    random_pool_apply(db, state, tied, 1, false)
}

fn board_card_survives(c: &CardInstance) -> bool {
    match c.kind {
        CardKind::Follower => c.defense > 0,
        CardKind::Amulet => c.countdown.is_none_or(|n| n > 0),
        CardKind::Spell => true,
    }
}

/// 0-based index among surviving cards on that player's field (E36).
/// Followers at 0 defense / marked for destruction and amulets at
/// countdown 0 are skipped; order of the rest is preserved.
/// `skip` is slots already chosen in this `randomDistinct` wave — they are
/// gone at the next roll even though destroy has not applied yet.
fn surviving_board_index(
    state: &State,
    player: PlayerId,
    slot: u8,
    skip: &[(PlayerId, u8)],
) -> Option<u8> {
    let mut i = 0u8;
    for (si, cell) in state.player(player).field.iter().enumerate() {
        let Some(c) = cell else {
            continue;
        };
        if skip.iter().any(|(p, s)| *p == player && *s == si as u8) {
            continue;
        }
        if !board_card_survives(c) {
            continue;
        }
        if si == slot as usize {
            return Some(i);
        }
        i = i.saturating_add(1);
    }
    None
}

fn surviving_slot_key(
    state: &State,
    player: PlayerId,
    slot: u8,
    skip: &[(PlayerId, u8)],
) -> String {
    match surviving_board_index(state, player, slot, skip) {
        Some(i) => format!("slot:{i}"),
        None => format!("slot:{slot}"),
    }
}

fn random_pool_apply(
    db: &CardDb,
    state: &mut State,
    cands: Vec<TargetOpt>,
    n: usize,
    distinct: bool,
) -> Result<Vec<TargetOpt>, Illegal> {
    if cands.is_empty() {
        return Ok(Vec::new());
    }
    let deck_search = cands
        .iter()
        .all(|t| matches!(t, TargetOpt::Card(_) | TargetOpt::Deck { .. }));
    let mut left = cands;
    let mut out = Vec::new();
    let mut skipped: Vec<(PlayerId, u8)> = Vec::new();
    for _ in 0..n {
        if left.is_empty() {
            break;
        }
        let multi_player = {
            let mut seen = [false, false];
            for t in &left {
                let p = match t {
                    TargetOpt::Slot { player, .. } | TargetOpt::Leader { player } => Some(*player),
                    _ => None,
                };
                if let Some(p) = p {
                    seen[p.idx()] = true;
                }
            }
            seen[0] && seen[1]
        };
        let mut keys: Vec<String> = left
            .iter()
            .map(|t| match t {
                TargetOpt::Slot { player, slot } => {
                    let k = surviving_slot_key(state, *player, *slot, &skipped);
                    if multi_player {
                        format!("{}:{k}", player.as_str())
                    } else {
                        k
                    }
                }
                TargetOpt::Leader { player } => {
                    if multi_player {
                        format!("leader:{}", player.as_str())
                    } else {
                        "leader".into()
                    }
                }
                TargetOpt::Card(c) => c.as_str(),
                TargetOpt::Deck { player, id } => state
                    .player(*player)
                    .deck
                    .iter()
                    .find(|c| c.id == *id)
                    .map(|c| c.card.as_str())
                    .unwrap_or_default(),
                TargetOpt::Hand { pos, .. } => format!("hand:{pos}"),
                TargetOpt::Mode(m) => format!("mode:{m}"),
            })
            .collect();
        alias_scripted_raw_slot(state, &left, &mut keys);
        let mut emit = Vec::new();
        let i = if deck_search {
            state
                .rng
                .pick_index_among(PickWhat::MultisetPick, Some("deck"), &keys, &mut emit)
                .map_err(Illegal::OraclePickNotLegal)?
        } else {
            state
                .rng
                .pick_index(PickWhat::RandomTarget, &keys, &mut emit)
                .map_err(Illegal::OraclePickNotLegal)?
        };
        let i = i.min(left.len() - 1);
        if deck_search {
            name_copy(db, state, &left, i, &mut emit);
        }
        state.picks.extend(emit);
        let picked = if distinct {
            left.remove(i)
        } else {
            left[i].clone()
        };
        if distinct {
            if let TargetOpt::Slot { player, slot } = &picked {
                skipped.push((*player, *slot));
            }
            if let TargetOpt::Card(id) = &picked {
                left.retain(|t| !matches!(t, TargetOpt::Card(x) if x == id));
            }
        }
        out.push(picked);
    }
    Ok(out)
}

/// Scripted `random_target` matches survivor-index keys first (E36). If the
/// recorded `chose` is not among those keys, a raw field slot is accepted as
/// an alias when that label is not already a survivor key of another
/// candidate — M1 ramp traces numbered by raw slot. Live RNG is unchanged
/// (one key per candidate; expanding would bias the roll).
fn alias_scripted_raw_slot(state: &State, left: &[TargetOpt], keys: &mut [String]) {
    if !state.rng.is_scripted() || state.rng.peek_what() != Some(PickWhat::RandomTarget) {
        return;
    }
    let Some(chose) = state.rng.peek_chose_key() else {
        return;
    };
    if keys.iter().any(|k| k == &chose) {
        return;
    }
    for (i, t) in left.iter().enumerate() {
        let TargetOpt::Slot { slot, .. } = t else {
            continue;
        };
        let raw = format!("slot:{slot}");
        if raw == chose && !keys.iter().any(|k| k == &raw) {
            keys[i] = raw;
            return;
        }
    }
}

/// Remove one copy of `id` from `who`'s deck. No extra pick — the caller
/// already recorded `multiset_pick` (or the player chose).
fn remove_from_deck_by_id(state: &mut State, who: PlayerId, id: CardId) -> Option<CardInstance> {
    let pos = state.player(who).deck.iter().position(|c| c.card == id)?;
    Some(state.player_mut(who).deck.remove(pos))
}

/// Used by soak / accounting.
pub fn zone_count(p: &PlayerState) -> usize {
    p.deck.len() + p.hand.len() + p.field_count() + p.cemetery.len() + p.banished.len()
}

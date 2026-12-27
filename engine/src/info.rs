//! Read-only hand / board presentation helpers for the M4 client.
//! Not on the apply / legal_actions / snapshot / hash path.

use serde::Serialize;

use crate::action::{acting_player, Action};
use crate::apply::{
    eval_amount, eval_cond, legal_actions, resolve_choose_options, resolve_select, source_card_id,
};
use crate::card::{
    Ability, Amount, CardId, CardKind, CardSource, Class, Condition, CounterKey, Effect,
    FieldHasKind, Filter, FilterKind, Mode, NamedCounter, PayResource, Selector, SelectorKind,
    Side, Tribe, TribeOrList, VarKey, Zone,
};
use crate::db::CardDb;
use crate::ids::{AttackTarget, PlayerId};
use crate::state::{
    CardInstance, ChoiceNode, PendingKind, Phase, PlayForm, PlayPickStep, SourceRef, State,
    TargetOpt, WorkFrame,
};
use crate::support;

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct GateInfo {
    pub kind: String,
    pub label: String,
    pub need: i32,
    pub have: i32,
    pub met: bool,
    pub glow: bool,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct HandCardInfo {
    pub pos: u8,
    pub id: String,
    pub base_cost: i32,
    pub cost: Option<i32>,
    pub form: Option<String>,
    pub playable: bool,
    pub gates: Vec<GateInfo>,
    /// Why this card cannot be played right now; `None` when `playable`.
    pub blocked_reason: Option<String>,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct BoardCardInfo {
    pub slot: u8,
    pub id: String,
    pub can_attack: bool,
    pub can_attack_leader: bool,
    /// Yellow ring: this follower's *own* permission denies the leader
    /// (entry-turn without Storm, or printed `cant_attack_leader`). Not Ward.
    pub rush_only: bool,
    /// Entered this turn without Storm and has a legal attack. Subset of
    /// `rush_only`. An enemy Ward does not set this.
    pub followers_only_this_turn: bool,
    pub evolved: bool,
    pub super_evolved: bool,
    pub gates: Vec<GateInfo>,
    /// Total printed lock (`Cannot attack.`) or a leader-only restriction
    /// (`Cannot attack the leader: …`). Client: chains overlay only for the
    /// total lock; the leader-only strings are the last tooltip line.
    pub cannot_attack_reason: Option<String>,
    /// First numeric `vars` key (X, then Y, then Z) when this is an amulet
    /// with no countdown.
    pub named_counter: Option<i32>,
}

/// Printed mode labels for the open `ChoiceNode::Modes`, if any.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct ModeChoiceInfo {
    pub source: String,
    pub options: Vec<String>,
}

/// While a player mode choice is open, return the resolving card and every
/// option's `printed` text for the active `Effect::Choose` (indexed by mode).
pub fn mode_choice_info(db: &CardDb, state: &State) -> Option<ModeChoiceInfo> {
    let Phase::Choice {
        node: ChoiceNode::Modes { pending, .. },
        ..
    } = &state.phase
    else {
        return None;
    };
    if pending.kind == PendingKind::PlaySelect {
        if let Some(play) = &state.pending_play_choices {
            if let Some(PlayPickStep::Mode(e)) = play.steps.get(play.step_idx) {
                let opts = resolve_choose_options(db, state, play.source, e)?;
                let card_id = source_card_id(state, play.source)?;
                return Some(ModeChoiceInfo {
                    source: card_id.as_str(),
                    options: opts.into_iter().map(|o| o.printed).collect(),
                });
            }
        }
    }
    let WorkFrame::Effects {
        source,
        effects,
        index,
        ..
    } = state.pending_work.last()?
    else {
        return None;
    };
    let e = effects.get(*index)?;
    let opts = resolve_choose_options(db, state, *source, e)?;
    let card_id = source_card_id(state, *source)?;
    Some(ModeChoiceInfo {
        source: card_id.as_str(),
        options: opts.into_iter().map(|o| o.printed).collect(),
    })
}

/// Per-player evolve / super-evolve unlock presentation (A9 / A10).
/// Thresholds match `can_evolve` and `Condition::SuperEvolutionUnlocked`:
/// second player 4 / 6, first player 5 / 7 (`turns_taken` vs those values).
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct PlayerInfo {
    pub evolve_unlocked: bool,
    pub super_evolve_unlocked: bool,
    /// Own turns still to start before the unlock; `0` once unlocked.
    pub evolve_unlock_in: u32,
    pub super_evolve_unlock_in: u32,
    /// Leader Barrier / damage cap is live.
    pub has_leader_barrier: bool,
}

/// Same turn-count gate `legal_actions` / `can_evolve` use. Not EP, not
/// `evolved_this_turn`, not whether a follower is currently eligible.
fn evolve_unlock_at(is_second: bool) -> u32 {
    if is_second {
        4
    } else {
        5
    }
}

fn super_evolve_unlock_at(is_second: bool) -> u32 {
    if is_second {
        6
    } else {
        7
    }
}

fn unlock_in(turns_taken: u32, at: u32) -> u32 {
    at.saturating_sub(turns_taken)
}

/// Unlock flags and remaining-turn countdowns for `player`.
pub fn player_info(_db: &CardDb, state: &State, player: PlayerId) -> PlayerInfo {
    let p = state.player(player);
    let evo_at = evolve_unlock_at(p.is_second);
    let super_at = super_evolve_unlock_at(p.is_second);
    let evolve_unlocked = p.turns_taken >= evo_at;
    let super_evolve_unlocked = p.turns_taken >= super_at;
    PlayerInfo {
        evolve_unlocked,
        super_evolve_unlocked,
        evolve_unlock_in: unlock_in(p.turns_taken, evo_at),
        super_evolve_unlock_in: unlock_in(p.turns_taken, super_at),
        has_leader_barrier: p.damage_cap().is_some(),
    }
}

/// Per-card presentation for `player`'s hand (draw order).
pub fn hand_info(db: &CardDb, state: &State, player: PlayerId) -> Vec<HandCardInfo> {
    let actor = acting_player(state);
    let legal = legal_actions(db, state);
    let p = state.player(player);
    let pp = p.usable_pp();
    p.hand
        .iter()
        .enumerate()
        .map(|(i, inst)| {
            let playable = player == actor
                && legal
                    .iter()
                    .any(|a| matches!(a, Action::Play { hand } if *hand == i as u8));
            let form = resolve_play_form(db, inst, pp);
            let (cost, form_label) = match form {
                Some((paid, kind)) => (Some(paid), Some(form_label(kind).to_string())),
                None => (None, None),
            };
            HandCardInfo {
                pos: i as u8,
                id: inst.card.as_str(),
                base_cost: inst.base_cost,
                cost,
                form: form_label,
                playable,
                gates: collect_hand_gates(db, state, player, inst, pp),
                blocked_reason: if playable {
                    None
                } else {
                    Some(blocked_reason(
                        db,
                        state,
                        player,
                        actor,
                        inst,
                        form.as_ref(),
                    ))
                },
            }
        })
        .collect()
}

/// Occupied field slots for `player` in engine slot order (compacted, 0 leftmost).
pub fn board_info(db: &CardDb, state: &State, player: PlayerId) -> Vec<BoardCardInfo> {
    let actor = acting_player(state);
    let legal = legal_actions(db, state);
    let p = state.player(player);
    p.field
        .iter()
        .enumerate()
        .filter_map(|(i, slot)| {
            let inst = slot.as_ref()?;
            let acting = player == actor;
            let can_attack = acting
                && legal.iter().any(|a| {
                    matches!(
                        a,
                        Action::Attack { attacker, .. } if attacker.0 == i as u8
                    )
                });
            let can_attack_leader = acting
                && legal.iter().any(|a| {
                    matches!(
                        a,
                        Action::Attack {
                            attacker,
                            target: AttackTarget::Leader,
                        } if attacker.0 == i as u8
                    )
                });
            let followers_only_this_turn =
                can_attack && inst.flags.summoning_sick && !inst.is_storm();
            let printed_leader_lock = can_attack && inst.traits.cant_attack_leader == Some(true);
            Some(BoardCardInfo {
                slot: i as u8,
                id: inst.card.as_str(),
                can_attack,
                can_attack_leader,
                rush_only: followers_only_this_turn || printed_leader_lock,
                followers_only_this_turn,
                evolved: inst.evolved,
                super_evolved: inst.super_evolved,
                gates: collect_board_gates(db, state, player, inst),
                cannot_attack_reason: cannot_attack_reason(
                    state,
                    player,
                    inst,
                    can_attack,
                    can_attack_leader,
                ),
                named_counter: named_counter(inst),
            })
        })
        .collect()
}

fn blocked_reason(
    db: &CardDb,
    state: &State,
    player: PlayerId,
    actor: PlayerId,
    inst: &CardInstance,
    form: Option<&(i32, PlayForm)>,
) -> String {
    if player != actor {
        return "Not your turn.".into();
    }
    if !matches!(state.phase, Phase::Main) {
        return "Wrong phase.".into();
    }
    if inst.cant_be_played() {
        return "Cannot be played.".into();
    }
    if let Ok(card) = db.card(inst.card) {
        if support::card_unsupported(card).is_some() {
            return "Cannot be played.".into();
        }
        if form.is_none() {
            return "Not enough PP.".into();
        }
        let as_spell = matches!(form, Some((_, PlayForm::Accelerate { .. })))
            || card.kind() == CardKind::Spell;
        if !as_spell && state.player(player).field_free() == 0 {
            return "Board is full.".into();
        }
    } else if form.is_none() {
        return "Not enough PP.".into();
    }
    "No legal target.".into()
}

fn named_counter(inst: &CardInstance) -> Option<i32> {
    if inst.kind != CardKind::Amulet || inst.countdown.is_some() {
        return None;
    }
    for key in [VarKey::X, VarKey::Y, VarKey::Z] {
        if let Some(&v) = inst.vars.get(&key) {
            return Some(v);
        }
    }
    None
}

fn enemy_ward_gates_leader(state: &State, me: PlayerId, inst: &CardInstance) -> bool {
    if inst.ignores_ward() {
        return false;
    }
    state.player(me.opponent()).field.iter().flatten().any(|f| {
        f.kind == CardKind::Follower
            && f.defense > 0
            && !f.ambush_blocks()
            && !f.is_intimidate()
            && f.is_ward()
    })
}

fn cannot_attack_reason(
    state: &State,
    player: PlayerId,
    inst: &CardInstance,
    can_attack: bool,
    can_attack_leader: bool,
) -> Option<String> {
    let overflow = state.player(player).pp_max >= 7;
    let locked = inst.traits.cant_attack_unless_overflow == Some(true) && !overflow;
    let no_fol = inst.traits.cant_attack_followers == Some(true) || locked;
    let no_lead = inst.traits.cant_attack_leader == Some(true) || locked;
    if locked {
        return Some("Cannot attack unless Overflow.".into());
    }
    if no_fol && no_lead {
        return Some("Cannot attack.".into());
    }
    if no_fol {
        return Some("Cannot attack followers.".into());
    }
    if no_lead {
        return Some("Cannot attack the leader: printed restriction".into());
    }
    if can_attack && !can_attack_leader {
        if enemy_ward_gates_leader(state, player, inst) {
            return Some("Cannot attack the leader: an enemy Ward is in play".into());
        }
        if inst.flags.summoning_sick {
            return Some("Cannot attack the leader: it entered the field this turn".into());
        }
    }
    None
}

fn form_label(form: PlayForm) -> &'static str {
    match form {
        PlayForm::Normal => "normal",
        PlayForm::Enhance { .. } => "enhance",
        PlayForm::Accelerate { .. } => "accelerate",
        PlayForm::Crystallize { .. } => "crystallize",
    }
}

/// Same selection rules as `apply::play_form` (cost / mode only; no target scan).
fn resolve_play_form(db: &CardDb, inst: &CardInstance, pp: i32) -> Option<(i32, PlayForm)> {
    let Ok(card) = db.card(inst.card) else {
        return None;
    };
    let effective = inst.cost;
    let enhance: Vec<&Mode> = if !inst.statics.printed_tags.contains("enhance") {
        Vec::new()
    } else {
        card.modes()
            .iter()
            .filter(|m| matches!(m, Mode::Enhance { cost, .. } if pp >= *cost))
            .collect()
    };
    let accel = card.modes().iter().find_map(|m| match m {
        Mode::Accelerate { cost, .. } if pp < effective && pp >= *cost => Some(*cost),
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
        return Some((paid, PlayForm::Enhance { paid }));
    }
    if let Some(cost) = accel {
        return Some((cost, PlayForm::Accelerate { paid: cost }));
    }
    let crystal = card.modes().iter().find_map(|m| match m {
        Mode::Crystallize { cost, .. } if pp < effective && pp >= *cost => Some(*cost),
        _ => None,
    });
    if let Some(cost) = crystal {
        return Some((cost, PlayForm::Crystallize { paid: cost }));
    }
    if pp >= effective {
        Some((effective, PlayForm::Normal))
    } else {
        None
    }
}

fn collect_hand_gates(
    db: &CardDb,
    state: &State,
    player: PlayerId,
    inst: &CardInstance,
    _pp: i32,
) -> Vec<GateInfo> {
    let Ok(card) = db.card(inst.card) else {
        return Vec::new();
    };
    let hand_eval = hand_self_entry_eval_state(state, player, inst, card);
    let eval_state: &State = hand_eval.as_ref().unwrap_or(state);
    let mut gates = Vec::new();
    let ctx = WalkCtx {
        db,
        state,
        eval_state,
        player,
        inst,
        source: SourceRef::Hand {
            player,
            id: inst.id,
        },
        zone: Zone::Hand,
        artifact_glow: true,
        field_fanfare: false,
    };
    for mode in card.modes() {
        match mode {
            Mode::Enhance { effects, .. } => {
                walk_effects(ctx, effects, &mut gates);
            }
            Mode::Accelerate { effects, .. } => {
                walk_effects(ctx, effects, &mut gates);
            }
            Mode::Crystallize { abilities, .. } => {
                if let Some(abs) = abilities {
                    for a in abs {
                        if matches!(a, Ability::Fanfare { .. }) {
                            walk_ability(ctx, a, &mut gates);
                        }
                    }
                }
            }
        }
    }
    for a in card.abilities() {
        if matches!(a, Ability::Fanfare { .. }) {
            walk_ability(ctx, a, &mut gates);
        }
    }
    let ctx_info = WalkCtx {
        artifact_glow: false,
        ..ctx
    };
    for a in card.abilities() {
        if !matches!(a, Ability::Fanfare { .. }) {
            let mut extra = Vec::new();
            walk_ability(ctx_info, a, &mut extra);
            for g in extra {
                if g.kind == "artifacts" {
                    gates.push(GateInfo { glow: false, ..g });
                }
            }
        }
    }
    if inst.statics.printed_tags.contains("spellboost")
        || card
            .abilities()
            .iter()
            .any(|a| matches!(a, Ability::Spellboost { .. }))
    {
        push_gate(
            &mut gates,
            "spellboost",
            "spellboost",
            0,
            inst.spellboost_count,
            false,
            false,
        );
    }
    gates
}

fn collect_board_gates(
    db: &CardDb,
    state: &State,
    player: PlayerId,
    inst: &CardInstance,
) -> Vec<GateInfo> {
    let Ok(card) = db.card(inst.card) else {
        return Vec::new();
    };
    let mut gates = Vec::new();
    let ctx = WalkCtx {
        db,
        state,
        eval_state: state,
        player,
        inst,
        source: SourceRef::Field {
            player,
            id: inst.id,
        },
        zone: Zone::Field,
        artifact_glow: true,
        field_fanfare: false,
    };
    for a in card.abilities() {
        walk_ability(ctx, a, &mut gates);
    }
    for a in &inst.granted {
        walk_ability(ctx, a, &mut gates);
    }
    let unevolved = !inst.evolved && !inst.super_evolved;
    gates.retain(|g| {
        matches!(
            g.kind.as_str(),
            "rally" | "combo" | "overflow" | "enterCount"
        ) || (g.kind == "artifacts" && unevolved)
    });
    for g in &mut gates {
        g.glow = false;
    }
    gates
}

#[derive(Clone, Copy)]
struct WalkCtx<'a> {
    db: &'a CardDb,
    state: &'a State,
    eval_state: &'a State,
    player: PlayerId,
    inst: &'a CardInstance,
    source: SourceRef,
    zone: Zone,
    artifact_glow: bool,
    field_fanfare: bool,
}

fn walk_ability(ctx: WalkCtx<'_>, ability: &Ability, gates: &mut Vec<GateInfo>) {
    let ctx = WalkCtx {
        field_fanfare: ctx.zone == Zone::Field && matches!(ability, Ability::Fanfare { .. }),
        ..ctx
    };
    if let Some(c) = ability.when_cond() {
        walk_condition(ctx, c, gates);
    }
    walk_effects(ctx, ability.effects(), gates);
}

fn walk_effects(ctx: WalkCtx<'_>, effects: &[Effect], gates: &mut Vec<GateInfo>) {
    for e in effects {
        walk_effect(ctx, e, gates);
    }
}

fn walk_effect(ctx: WalkCtx<'_>, effect: &Effect, gates: &mut Vec<GateInfo>) {
    if let Some(c) = effect.when_cond() {
        walk_condition(ctx, c, gates);
    }
    match effect {
        Effect::Pay {
            resource,
            amount,
            effects,
            ..
        } => {
            if let Some(need) = amount_int(amount) {
                match resource {
                    PayResource::Shadows => {
                        let have = ctx.state.player(ctx.player).shadows;
                        push_gate(
                            gates,
                            "necromancy",
                            "necromancy",
                            need,
                            have,
                            have >= need,
                            true,
                        );
                    }
                    PayResource::Earth => {
                        let have = ctx.state.player(ctx.player).earth;
                        push_gate(
                            gates,
                            "earth_rite",
                            "earth rite",
                            need,
                            have,
                            have >= need,
                            true,
                        );
                    }
                    PayResource::Pp | PayResource::Faith | PayResource::Clues => {}
                }
            }
            walk_effects(ctx, effects, gates);
        }
        Effect::If {
            cond,
            then,
            else_effects,
            ..
        } => {
            walk_condition(ctx, cond, gates);
            walk_effects(ctx, then, gates);
            if let Some(els) = else_effects {
                walk_effects(ctx, els, gates);
            }
        }
        Effect::Seq { effects, .. } | Effect::Repeat { effects, .. } => {
            walk_effects(ctx, effects, gates);
        }
        Effect::Choose {
            options: Some(opts),
            ..
        } => {
            for o in opts {
                walk_effects(ctx, &o.effects, gates);
            }
        }
        Effect::Sequence { steps, .. } => {
            for s in steps {
                walk_effects(ctx, &s.effects, gates);
            }
        }
        Effect::Damage { amount, .. } => {
            maybe_push_artifact_x_line(ctx, amount, gates);
        }
        Effect::Summon {
            card: CardSource::Named { named },
            controller,
            ..
        } if source_is_follower(ctx.db, ctx.inst)
            && card_has_self_enter_count_gate(ctx.db, *named) =>
        {
            let need = enter_count_threshold(ctx.db, *named).unwrap_or(0);
            let side = crate::side_resolve::player_for_controller(*controller, ctx.player);
            let have = ctx
                .state
                .player(side)
                .enter_counts
                .get(named)
                .copied()
                .unwrap_or(0);
            let label = enter_count_summon_label(ctx.db, *named);
            push_gate(gates, "enterCount", &label, need, have, have >= need, false);
        }
        _ => {}
    }
}

fn walk_condition(ctx: WalkCtx<'_>, cond: &Condition, gates: &mut Vec<GateInfo>) {
    match cond {
        Condition::Not { .. } => {}
        Condition::All { all } => {
            for c in all {
                walk_condition(ctx, c, gates);
            }
        }
        Condition::Any { any } => {
            for c in any {
                walk_condition(ctx, c, gates);
            }
        }
        Condition::Did { .. }
        | Condition::AttackingFollower { .. }
        | Condition::AttackingLeader { .. }
        | Condition::BoundHas { .. }
        | Condition::Evolved { .. }
        | Condition::CostEq { .. } => {}
        Condition::Rally { rally } => {
            if let Some(need) = amount_int(&rally.n) {
                let have = ctx.state.player(ctx.player).rally;
                push_gate(gates, "rally", "rally", need, have, have >= need, true);
            }
        }
        Condition::Combo { combo } => {
            if let Some(need) = amount_int(&combo.n) {
                let owners_turn = ctx.state.active == ctx.player;
                let raw = if owners_turn {
                    ctx.state.player(ctx.player).combo
                } else {
                    0
                };
                let (label, have, met, glow) = if ctx.zone == Zone::Hand {
                    let have = raw + 1;
                    ("combo after playing", have, have >= need, true)
                } else {
                    ("combo", raw, raw >= need, false)
                };
                push_gate(gates, "combo", label, need, have, met, glow);
            }
        }
        Condition::Overflow { overflow } if *overflow => {
            let have = ctx.state.player(ctx.player).pp_max;
            push_gate(gates, "overflow", "overflow", 7, have, have >= 7, true);
        }
        Condition::Overflow { .. } => {}
        other => push_evaluated(
            ctx.db,
            other,
            ctx.eval_state,
            ctx.player,
            ctx.inst,
            ctx.source,
            ctx.artifact_glow,
            ctx.field_fanfare,
            gates,
        ),
    }
}

#[allow(clippy::too_many_arguments)]
fn push_evaluated(
    db: &CardDb,
    cond: &Condition,
    eval_state: &State,
    player: PlayerId,
    inst: &CardInstance,
    source: SourceRef,
    artifact_glow: bool,
    field_fanfare: bool,
    gates: &mut Vec<GateInfo>,
) {
    let met = eval_cond(db, eval_state, player, Some(source), cond);
    let p = eval_state.player(player);
    match cond {
        Condition::CountAtLeast { count_at_least } => {
            if matches!(count_at_least.select, Selector::Ref(_) | Selector::Bound(_)) {
                return;
            }
            let ts = resolve_select(db, eval_state, player, source, &count_at_least.select);
            let have = match &count_at_least.filter {
                Some(f) => ts
                    .iter()
                    .filter(|t| target_matches_simple(db, eval_state, t, f))
                    .count() as i32,
                None => ts.len() as i32,
            };
            let need = amount_int(&count_at_least.n).unwrap_or(0);
            let label =
                count_at_least_label(&count_at_least.select, count_at_least.filter.as_ref());
            push_gate(gates, "countAtLeast", &label, need, have, met, true);
        }
        Condition::FieldHas { field_has } => {
            let need = field_has.n.as_ref().and_then(amount_int).unwrap_or(1);
            let have = field_has_count(eval_state, player, field_has);
            let label = field_has_label(field_has);
            push_gate(gates, "fieldHas", &label, need, have, met, true);
        }
        Condition::HandHas { hand_has } => {
            let need = amount_int(&hand_has.n).unwrap_or(0);
            let have = p
                .hand
                .iter()
                .filter(|c| inst_matches_simple(c, &hand_has.filter))
                .count() as i32;
            let label = filter_noun(Some(&hand_has.filter), "cards in your hand");
            push_gate(gates, "handHas", &label, need, have, met, true);
        }
        Condition::HandSameCostAtLeast {
            hand_same_cost_at_least,
        } => {
            let need = amount_int(&hand_same_cost_at_least.n).unwrap_or(0);
            let mut counts = std::collections::BTreeMap::<i32, i32>::new();
            for c in &p.hand {
                *counts.entry(c.cost).or_insert(0) += 1;
            }
            let have = counts.values().copied().max().unwrap_or(0);
            push_gate(
                gates,
                "handSameCostAtLeast",
                "cards of the same cost in hand",
                need,
                have,
                met,
                true,
            );
        }
        Condition::MaxPpAtLeast { max_pp_at_least } => {
            let need = amount_int(&max_pp_at_least.n).unwrap_or(0);
            push_gate(gates, "maxPpAtLeast", "max PP", need, p.pp_max, met, true);
        }
        Condition::LeaderDefenseLte { leader_defense_lte } => {
            let need = amount_int(leader_defense_lte).unwrap_or(0);
            push_gate(
                gates,
                "leaderDefenseLte",
                "leader defense",
                need,
                p.leader_defense,
                met,
                true,
            );
        }
        Condition::EvolvedCountAtLeast {
            evolved_count_at_least,
        } => {
            let need = amount_int(&evolved_count_at_least.n).unwrap_or(0);
            push_gate(
                gates,
                "evolvedCountAtLeast",
                "evolved followers",
                need,
                p.evolves_used,
                met,
                true,
            );
        }
        Condition::EnterCountAtLeast {
            enter_count_at_least,
        } => {
            let need = amount_int(&enter_count_at_least.n).unwrap_or(0);
            let side =
                crate::side_resolve::player_enter_count_at_least(enter_count_at_least.side, player);
            let mut have = eval_state
                .player(side)
                .enter_counts
                .get(&enter_count_at_least.card)
                .copied()
                .unwrap_or(0);
            if enter_count_at_least.other == Some(true) {
                have = have.saturating_sub(1);
            }
            push_gate(
                gates,
                "enterCountAtLeast",
                "enters this match",
                need,
                have,
                met,
                true,
            );
        }
        Condition::CounterAtLeast { counter_at_least } => {
            let need = amount_int(&counter_at_least.n).unwrap_or(0);
            let (label, have) = counter_have(p, inst, &counter_at_least.key);
            push_gate(gates, "counterAtLeast", &label, need, have, met, true);
        }
        Condition::AmountAtLeast { amount_at_least } => {
            let need = eval_amount(db, eval_state, player, Some(source), &amount_at_least.n);
            let have = eval_amount(db, eval_state, player, Some(source), &amount_at_least.of);
            if is_artifact_distinct_enter_count(&amount_at_least.of) && !field_fanfare {
                push_gate(
                    gates,
                    "artifacts",
                    "artifacts",
                    need,
                    have,
                    met,
                    artifact_glow,
                );
            } else if is_other_copies_entered(&amount_at_least.of) {
                push_gate(
                    gates,
                    "amountAtLeast",
                    "other copies entered",
                    need,
                    have,
                    met,
                    met,
                );
            } else {
                push_gate(gates, "amountAtLeast", "amount", need, have, met, true);
            }
        }
        Condition::SkyboundArt { skybound_art } => {
            let need = amount_int(&skybound_art.n).unwrap_or(0);
            let have = eval_state.turn as i32 + inst.skybound;
            push_gate(gates, "skyboundArt", "skybound art", need, have, met, true);
        }
        Condition::VarAtLeast { var_at_least } => {
            let need = amount_int(&var_at_least.n).unwrap_or(0);
            let have = inst.vars.get(&var_at_least.key).copied().unwrap_or(0);
            push_gate(gates, "varAtLeast", "variable", need, have, met, true);
        }
        Condition::SuperEvolutionUnlocked { .. } => {
            push_gate(
                gates,
                "superEvolutionUnlocked",
                "super-evolution unlocked",
                0,
                0,
                met,
                true,
            );
        }
        Condition::WasFused { .. } => {
            push_gate(gates, "wasFused", "fused", 0, 0, met, true);
        }
        Condition::DeckHasNoDuplicates { .. } => {
            push_gate(
                gates,
                "deckHasNoDuplicates",
                "no duplicate cards in deck",
                0,
                0,
                met,
                true,
            );
        }
        Condition::PlayedBaseCostsThisMatch { .. } => {
            push_gate(
                gates,
                "playedBaseCostsThisMatch",
                "played those costs this match",
                0,
                0,
                met,
                true,
            );
        }
        Condition::AttackedLeaderLastTurn { .. } => {
            push_gate(
                gates,
                "attackedLeaderLastTurn",
                "attacked the enemy leader last turn",
                0,
                0,
                met,
                true,
            );
        }
        Condition::TurnOwner { .. } => {
            push_gate(gates, "turnOwner", "your turn", 0, 0, met, true);
        }
        Condition::LeaderTakenDamageThisTurn { .. } => {
            push_gate(
                gates,
                "leaderTakenDamageThisTurn",
                "your leader has taken damage this turn",
                0,
                0,
                met,
                true,
            );
        }
        Condition::EngagedAmuletThisTurn { .. } => {
            push_gate(
                gates,
                "engagedAmuletThisTurn",
                "engaged an amulet this turn",
                0,
                0,
                met,
                true,
            );
        }
        Condition::EngagedClueAmuletThisTurn { .. } => {
            push_gate(
                gates,
                "engagedClueAmuletThisTurn",
                "engaged a Clue amulet this turn",
                0,
                0,
                met,
                true,
            );
        }
        Condition::CostLte { cost_lte } => {
            let n = eval_amount(db, eval_state, player, Some(source), cost_lte);
            let label = format!("this card costs {n} or less");
            push_gate(gates, "costLte", &label, 0, 0, met, true);
        }
        // Dealt with in `walk_condition`. No `_` here: a new condition without a gate would leave
        // its card green for good.
        Condition::All { .. }
        | Condition::Any { .. }
        | Condition::Not { .. }
        | Condition::Combo { .. }
        | Condition::Rally { .. }
        | Condition::Overflow { .. }
        | Condition::Did { .. }
        | Condition::AttackingFollower { .. }
        | Condition::AttackingLeader { .. }
        | Condition::BoundHas { .. }
        | Condition::Evolved { .. }
        | Condition::CostEq { .. } => {}
    }
}

fn counter_have(
    p: &crate::state::PlayerState,
    inst: &CardInstance,
    key: &CounterKey,
) -> (String, i32) {
    match key {
        CounterKey::Named(NamedCounter::Combo) => ("combo".into(), p.combo),
        CounterKey::Named(NamedCounter::Earth) => ("earth rite".into(), p.earth),
        CounterKey::Named(NamedCounter::Faith) => ("faith".into(), p.faith),
        CounterKey::Named(NamedCounter::Shadows) => ("shadows".into(), p.shadows),
        CounterKey::Named(NamedCounter::SkyboundHand) => ("skybound art".into(), inst.skybound),
        CounterKey::Named(NamedCounter::Clues) => (
            "clues".into(),
            p.field
                .iter()
                .flatten()
                .filter(|c| c.is_clue())
                .map(|c| c.clue_count)
                .sum(),
        ),
        CounterKey::Var { var } => ("variable".into(), inst.vars.get(var).copied().unwrap_or(0)),
    }
}

fn field_has_count(state: &State, who: PlayerId, field_has: &crate::card::FieldHas) -> i32 {
    let sides = crate::side_resolve::players_for_option_side(field_has.side, who);
    let mut count = 0i32;
    for p in sides {
        for c in state.player(p).field.iter().flatten() {
            if let Some(k) = field_has.kind {
                let ok = match k {
                    FieldHasKind::Follower => c.kind == crate::card::CardKind::Follower,
                    FieldHasKind::Amulet => c.kind == crate::card::CardKind::Amulet,
                    FieldHasKind::Card | FieldHasKind::Character => true,
                };
                if !ok {
                    continue;
                }
            }
            if inst_matches_simple(c, &field_has.filter) {
                count += 1;
            }
        }
    }
    count
}

fn field_has_label(field_has: &crate::card::FieldHas) -> String {
    let side = match field_has.side {
        Some(Side::Enemy) => "enemy",
        Some(Side::Any) => "",
        None | Some(Side::Ally) => "allied",
    };
    let kind = match field_has.kind {
        Some(FieldHasKind::Follower) => "followers",
        Some(FieldHasKind::Amulet) => "amulets",
        Some(FieldHasKind::Card) | Some(FieldHasKind::Character) | None => "cards",
    };
    let noun = filter_noun(Some(&field_has.filter), kind);
    let mut parts = Vec::new();
    if !side.is_empty() {
        parts.push(side.to_string());
    }
    parts.push(noun);
    parts.push("on the field".into());
    parts.join(" ")
}

fn count_at_least_label(sel: &Selector, filter: Option<&Filter>) -> String {
    let Selector::Pool(p) = sel else {
        return "cards".into();
    };
    let side = match p.side {
        Side::Ally => "allied",
        Side::Enemy => "enemy",
        Side::Any => "",
    };
    let zone = match p.zone {
        Zone::Field => "on the field",
        Zone::Hand => {
            if p.side == Side::Ally {
                "in your hand"
            } else {
                "in hand"
            }
        }
        Zone::Deck => "in the deck",
        Zone::Cemetery => "in the cemetery",
        Zone::Leader => "leaders",
        Zone::Crests => "crests",
    };
    let kind = match p.kind {
        SelectorKind::Follower => "followers",
        SelectorKind::Amulet => "amulets",
        SelectorKind::Card => "cards",
        SelectorKind::Leader => "leaders",
        SelectorKind::Character => "characters",
        SelectorKind::Faith => "faith",
    };
    let filt = filter.or(p.filter.as_ref());
    let noun = filter_noun(filt, kind);
    if p.zone == Zone::Hand && p.side == Side::Ally && filt.is_none() {
        return "cards in your hand".into();
    }
    let mut parts = Vec::new();
    if !side.is_empty() && p.zone != Zone::Hand {
        parts.push(side.to_string());
    }
    parts.push(noun);
    if p.zone != Zone::Leader {
        parts.push(zone.into());
    }
    parts.join(" ")
}

fn filter_noun(filter: Option<&Filter>, fallback: &str) -> String {
    let Some(f) = filter else {
        return fallback.to_string();
    };
    if let Some(t) = &f.tribe {
        let name = match t {
            TribeOrList::One(tr) => tribe_name(*tr),
            TribeOrList::Many(ts) => {
                return if ts.len() == 1 {
                    format!("{} {}", tribe_name(ts[0]), fallback)
                } else {
                    fallback.to_string()
                };
            }
        };
        return format!("{name} {fallback}");
    }
    if let Some(cl) = f.class {
        return format!("{} {}", class_name(cl), fallback);
    }
    if let Some(id) = f.card {
        return format!("copies of {id}");
    }
    if let Some(k) = f.kind {
        return match k {
            FilterKind::Follower => "followers".into(),
            FilterKind::Spell => "spells".into(),
            FilterKind::Amulet => "amulets".into(),
            FilterKind::Card => fallback.into(),
        };
    }
    fallback.to_string()
}

fn tribe_name(t: Tribe) -> &'static str {
    match t {
        Tribe::Anathema => "anathema",
        Tribe::Artifact => "artifact",
        Tribe::Clue => "clue",
        Tribe::Departed => "departed",
        Tribe::EarthSigil => "earth sigil",
        Tribe::Encroacher => "encroacher",
        Tribe::Golem => "golem",
        Tribe::Loot => "loot",
        Tribe::Marine => "marine",
        Tribe::Mysteria => "mysteria",
        Tribe::Officer => "officer",
        Tribe::Pixie => "pixie",
        Tribe::Puppetry => "puppetry",
        Tribe::Snowman => "snowman",
        Tribe::Levin => "levin",
    }
}

fn class_name(c: Class) -> &'static str {
    match c {
        Class::Neutral => "neutral",
        Class::Forestcraft => "forestcraft",
        Class::Swordcraft => "swordcraft",
        Class::Runecraft => "runecraft",
        Class::Dragoncraft => "dragoncraft",
        Class::Abysscraft => "abysscraft",
        Class::Havencraft => "havencraft",
        Class::Portalcraft => "portalcraft",
    }
}

fn target_matches_simple(db: &CardDb, state: &State, t: &TargetOpt, f: &Filter) -> bool {
    match t {
        TargetOpt::Slot { player, slot } => state
            .field_inst(*player, *slot)
            .map(|c| inst_matches_simple(c, f))
            .unwrap_or(false),
        TargetOpt::Hand { player, pos } => state
            .player(*player)
            .hand
            .get(*pos as usize)
            .map(|c| inst_matches_simple(c, f))
            .unwrap_or(false),
        TargetOpt::Deck { player, id } => state
            .player(*player)
            .deck
            .iter()
            .find(|c| c.id == *id)
            .map(|c| inst_matches_simple(c, f))
            .unwrap_or(false),
        TargetOpt::Card(id) => db
            .card(*id)
            .ok()
            .map(|c| inst_matches_simple(&CardInstance::from_card(c, 0), f))
            .unwrap_or(false),
        _ => false,
    }
}

fn inst_matches_simple(c: &CardInstance, f: &Filter) -> bool {
    if let Some(all) = &f.all {
        return all.iter().all(|x| inst_matches_simple(c, x));
    }
    if let Some(any) = &f.any {
        return any.iter().any(|x| inst_matches_simple(c, x));
    }
    if let Some(n) = &f.not {
        return !inst_matches_simple(c, n);
    }
    if let Some(t) = &f.tribe {
        let ok = match t {
            TribeOrList::One(tr) => c.statics.tribes.contains(tr),
            TribeOrList::Many(ts) => ts.iter().any(|tr| c.statics.tribes.contains(tr)),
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
            FilterKind::Follower => c.kind == crate::card::CardKind::Follower,
            FilterKind::Spell => c.kind == crate::card::CardKind::Spell,
            FilterKind::Amulet => c.kind == crate::card::CardKind::Amulet,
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
    true
}

fn amount_int(amount: &Amount) -> Option<i32> {
    match amount {
        Amount::Int(n) => Some(*n),
        _ => None,
    }
}

fn is_artifact_distinct_enter_count(amount: &Amount) -> bool {
    match amount {
        Amount::DistinctNames { distinct_names } => match distinct_names.as_ref() {
            Amount::EnteredThisMatch { entered_this_match } => {
                filter_is_artifact_follower(entered_this_match)
            }
            _ => false,
        },
        _ => false,
    }
}

fn filter_is_artifact_follower(filter: &Filter) -> bool {
    if filter.kind != Some(FilterKind::Follower) {
        return false;
    }
    match &filter.tribe {
        Some(TribeOrList::One(Tribe::Artifact)) => true,
        Some(TribeOrList::Many(ts)) => ts.contains(&Tribe::Artifact),
        _ => false,
    }
}

fn source_is_follower(db: &CardDb, inst: &CardInstance) -> bool {
    db.card(inst.card)
        .map(|c| c.kind() == CardKind::Follower)
        .unwrap_or(false)
}

fn enter_count_threshold(db: &CardDb, card_id: CardId) -> Option<i32> {
    let Ok(card) = db.card(card_id) else {
        return None;
    };
    for ability in card.abilities() {
        if let Some(n) = enter_count_at_least_threshold(card_id, ability.when_cond()) {
            return Some(n);
        }
    }
    for mode in card.modes() {
        match mode {
            Mode::Enhance { effects, .. } | Mode::Accelerate { effects, .. } => {
                for effect in effects {
                    if let Some(n) = enter_count_at_least_threshold(card_id, effect.when_cond()) {
                        return Some(n);
                    }
                }
            }
            Mode::Crystallize { abilities, .. } => {
                if let Some(abs) = abilities {
                    for a in abs {
                        if let Some(n) = enter_count_at_least_threshold(card_id, a.when_cond()) {
                            return Some(n);
                        }
                    }
                }
            }
        }
    }
    None
}

fn enter_count_at_least_threshold(card_id: CardId, cond: Option<&Condition>) -> Option<i32> {
    match cond {
        Some(Condition::EnterCountAtLeast {
            enter_count_at_least,
        }) if enter_count_at_least.card == card_id => amount_int(&enter_count_at_least.n),
        Some(Condition::All { all }) => all
            .iter()
            .find_map(|c| enter_count_at_least_threshold(card_id, Some(c))),
        Some(Condition::Any { any }) => any
            .iter()
            .find_map(|c| enter_count_at_least_threshold(card_id, Some(c))),
        Some(Condition::Not { not }) => enter_count_at_least_threshold(card_id, Some(not)),
        _ => None,
    }
}

fn card_has_self_enter_count_gate(db: &CardDb, card_id: CardId) -> bool {
    let Ok(card) = db.card(card_id) else {
        return false;
    };
    for ability in card.abilities() {
        if condition_targets_self_enter_count(card_id, ability.when_cond()) {
            return true;
        }
        if effects_have_self_enter_count(card_id, ability.effects()) {
            return true;
        }
    }
    for mode in card.modes() {
        match mode {
            Mode::Enhance { effects, .. } | Mode::Accelerate { effects, .. } => {
                if effects_have_self_enter_count(card_id, effects) {
                    return true;
                }
            }
            Mode::Crystallize { abilities, .. } => {
                if let Some(abs) = abilities {
                    for a in abs {
                        if condition_targets_self_enter_count(card_id, a.when_cond())
                            || effects_have_self_enter_count(card_id, a.effects())
                        {
                            return true;
                        }
                    }
                }
            }
        }
    }
    false
}

fn condition_targets_self_enter_count(card_id: CardId, cond: Option<&Condition>) -> bool {
    match cond {
        Some(Condition::EnterCountAtLeast {
            enter_count_at_least,
        }) => enter_count_at_least.card == card_id,
        Some(Condition::All { all }) => all
            .iter()
            .any(|c| condition_targets_self_enter_count(card_id, Some(c))),
        Some(Condition::Any { any }) => any
            .iter()
            .any(|c| condition_targets_self_enter_count(card_id, Some(c))),
        Some(Condition::Not { not }) => condition_targets_self_enter_count(card_id, Some(not)),
        _ => false,
    }
}

fn effects_have_self_enter_count(card_id: CardId, effects: &[Effect]) -> bool {
    effects
        .iter()
        .any(|e| effect_has_self_enter_count(card_id, e))
}

fn effect_has_self_enter_count(card_id: CardId, effect: &Effect) -> bool {
    if condition_targets_self_enter_count(card_id, effect.when_cond()) {
        return true;
    }
    match effect {
        Effect::Pay { effects, .. }
        | Effect::Seq { effects, .. }
        | Effect::Repeat { effects, .. } => effects_have_self_enter_count(card_id, effects),
        Effect::If {
            cond,
            then,
            else_effects,
            ..
        } => {
            condition_targets_self_enter_count(card_id, Some(cond))
                || effects_have_self_enter_count(card_id, then)
                || else_effects
                    .as_ref()
                    .is_some_and(|els| effects_have_self_enter_count(card_id, els))
        }
        Effect::Choose {
            options: Some(opts),
            ..
        } => opts
            .iter()
            .any(|o| effects_have_self_enter_count(card_id, &o.effects)),
        Effect::Sequence { steps, .. } => steps
            .iter()
            .any(|s| effects_have_self_enter_count(card_id, &s.effects)),
        _ => false,
    }
}

fn enter_count_summon_label(db: &CardDb, card_id: CardId) -> String {
    let name = match db.card(card_id) {
        Ok(c) => c.name().to_string(),
        Err(_) => card_id.to_string(),
    };
    format!("{name}s entered")
}

fn maybe_push_artifact_x_line(ctx: WalkCtx<'_>, amount: &Amount, gates: &mut Vec<GateInfo>) {
    if ctx.field_fanfare || !is_artifact_distinct_enter_count(amount) {
        return;
    }
    let have = eval_amount(ctx.db, ctx.eval_state, ctx.player, Some(ctx.source), amount);
    push_gate(gates, "artifacts", "artifacts", 0, have, false, false);
}

fn hand_self_entry_eval_state(
    state: &State,
    player: PlayerId,
    inst: &CardInstance,
    card: &crate::card::Card,
) -> Option<State> {
    if !matches!(card.kind(), CardKind::Follower | CardKind::Amulet) {
        return None;
    }
    let mut s = state.clone();
    *s.player_mut(player)
        .enter_counts
        .entry(inst.card)
        .or_insert(0) += 1;
    Some(s)
}

fn is_other_copies_entered(amount: &Amount) -> bool {
    match amount {
        Amount::Sub { sub } if sub.len() == 2 => {
            matches!(&*sub[1], Amount::Int(1))
                && matches!(
                    &*sub[0],
                    Amount::EnteredThisMatch { entered_this_match } if entered_this_match.card.is_some()
                )
        }
        _ => false,
    }
}

fn push_gate(
    gates: &mut Vec<GateInfo>,
    kind: &str,
    label: &str,
    need: i32,
    have: i32,
    met: bool,
    glow: bool,
) {
    if gates
        .iter()
        .any(|g| g.kind == kind && g.label == label && g.need == need)
    {
        return;
    }
    gates.push(GateInfo {
        kind: kind.to_string(),
        label: label.to_string(),
        need,
        have,
        met,
        glow,
    });
}

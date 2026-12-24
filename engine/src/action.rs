//! Actions and the NeutralAction ↔ Action map (`docs/engine-api.md`,
//! `docs/trace-format.md`).

use crate::ids::{AttackTarget, PlayerId, Slot};
use crate::search_key::same_content;
use crate::state::{ChoiceNode, Phase, PlayForm, State, TargetOpt};
use crate::trace::{AttackTargetJson, ChooseOptionJson, LeaderWord, NeutralAction};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Action {
    MulliganConfirm {
        swap: [bool; 4],
    },
    Play {
        hand: u8,
    },
    Attack {
        attacker: Slot,
        target: AttackTarget,
    },
    Evolve {
        slot: Slot,
        super_evolve: bool,
    },
    Engage {
        slot: Slot,
    },
    Fuse {
        host: u8,
    },
    BonusPp,
    Choose(u8),
    Confirm,
    EndTurn,
}

pub fn acting_player(state: &State) -> PlayerId {
    match &state.phase {
        Phase::Mulligan { player } | Phase::Choice { player, .. } => *player,
        _ => state.active,
    }
}

pub fn to_neutral(state: &State, action: &Action) -> NeutralAction {
    let p = acting_player(state).as_str().to_string();
    match action {
        Action::MulliganConfirm { swap } => NeutralAction::Mulligan {
            player: p,
            swap: *swap,
        },
        Action::Play { hand } => {
            let card = state
                .player(acting_player(state))
                .hand
                .get(*hand as usize)
                .map(|c| c.card.as_str())
                .unwrap_or_default();
            NeutralAction::Play {
                player: p,
                hand_pos: *hand,
                card,
            }
        }
        Action::Attack { attacker, target } => NeutralAction::Attack {
            player: p,
            attacker_slot: attacker.0,
            target: match target {
                AttackTarget::Slot(s) => AttackTargetJson::Slot { slot: s.0 },
                AttackTarget::Leader => AttackTargetJson::Leader(LeaderWord::Leader),
            },
        },
        Action::Evolve { slot, super_evolve } => NeutralAction::Evolve {
            player: p,
            slot: slot.0,
            super_evolve: *super_evolve,
        },
        Action::Engage { slot } => NeutralAction::Engage {
            player: p,
            slot: slot.0,
        },
        // Fuse *start* — partners are chosen next. Completed old-engine lines
        // carry pre-action hand positions in `partner_pos`; `apply_neutral`
        // maps those onto `options`. Arena traces emit Choose/Confirm instead.
        Action::Fuse { host } => NeutralAction::Fuse {
            player: p,
            host_pos: *host,
            partner_pos: Vec::new(),
        },
        Action::BonusPp => NeutralAction::BonusPp { player: p },
        Action::Choose(i) => NeutralAction::Choose {
            player: p,
            option: choose_option_json(state, *i),
        },
        Action::Confirm => NeutralAction::Confirm { player: p },
        Action::EndTurn => NeutralAction::EndTurn { player: p },
    }
}

fn choose_option_json(state: &State, i: u8) -> ChooseOptionJson {
    if let Phase::Choice { node, .. } = &state.phase {
        match node {
            ChoiceNode::Targets { options, .. } | ChoiceNode::MultiPick { options, .. } => {
                return match options.get(i as usize) {
                    Some(TargetOpt::Slot { player, slot }) => {
                        // `{slot}` alone = one-board pool. When the pool spans
                        // both boards, every option carries `player` (the board
                        // owner) — not only colliding slot numbers (PR #392 /
                        // Practice-Tool b3bd5473).
                        let mut saw_a = false;
                        let mut saw_b = false;
                        for t in options {
                            if let TargetOpt::Slot { player: p, .. } = t {
                                match p {
                                    PlayerId::A => saw_a = true,
                                    PlayerId::B => saw_b = true,
                                }
                            }
                        }
                        ChooseOptionJson::Slot {
                            slot: *slot,
                            player: (saw_a && saw_b).then(|| player.as_str().to_string()),
                        }
                    }
                    Some(TargetOpt::Leader { .. }) => ChooseOptionJson::Leader(LeaderWord::Leader),
                    Some(TargetOpt::Card(id)) => ChooseOptionJson::Card { card: id.as_str() },
                    Some(TargetOpt::Mode(m)) => ChooseOptionJson::Mode { mode: *m },
                    Some(TargetOpt::Hand { player, pos }) => {
                        let offered = options.iter().filter_map(|t| match t {
                            TargetOpt::Hand { player: p, pos } if p == player => Some(*pos),
                            _ => None,
                        });
                        hand_card_json(state, *player, offered, *pos)
                            .unwrap_or(ChooseOptionJson::Mode { mode: i })
                    }
                    Some(TargetOpt::Deck { player, id }) => {
                        match state.player(*player).deck.iter().find(|c| c.id == *id) {
                            Some(c) => ChooseOptionJson::Card {
                                card: c.card.as_str(),
                            },
                            None => ChooseOptionJson::Mode { mode: i },
                        }
                    }
                    None => ChooseOptionJson::Mode { mode: i },
                };
            }
            ChoiceNode::Modes { options, .. } => {
                let m = options.get(i as usize).copied().unwrap_or(i);
                return ChooseOptionJson::Mode { mode: m };
            }
            ChoiceNode::Cards { options, .. } => {
                if let Some(c) = options.get(i as usize) {
                    return ChooseOptionJson::Card { card: c.as_str() };
                }
            }
            ChoiceNode::FusePartners {
                options, picked, ..
            } => {
                // A partner is a card in hand: `{card}`, or with its position (E30, E54).
                let who = match &state.phase {
                    Phase::Choice { player, .. } => *player,
                    _ => acting_player(state),
                };
                if let Some(&pos) = options.get(i as usize) {
                    let offered = options.iter().copied().filter(|p| !picked.contains(p));
                    if let Some(json) = hand_card_json(state, who, offered, pos) {
                        return json;
                    }
                }
            }
        }
    }
    ChooseOptionJson::Mode { mode: i }
}

/// The name of an offered card in hand. `{card}` is the leftmost copy (E30). A copy that differs
/// from it carries its position as well, and equal copies share the name of the first of them (E54).
fn hand_card_json(
    state: &State,
    player: PlayerId,
    offered: impl Iterator<Item = u8>,
    pos: u8,
) -> Option<ChooseOptionJson> {
    let hand = &state.player(player).hand;
    let this = hand.get(pos as usize)?;
    let card = this.card.as_str();
    let mut copies = offered
        .filter_map(|p| hand.get(p as usize).map(|c| (p, c)))
        .filter(|(_, c)| c.card == this.card)
        .enumerate();
    Some(match copies.find(|(_, (_, c))| same_content(c, this)) {
        Some((n, (hand_pos, _))) if n > 0 => ChooseOptionJson::HandCard { card, hand_pos },
        _ => ChooseOptionJson::Card { card },
    })
}

/// Map a NeutralAction onto the current state. `None` if `play.card` is not
/// the id at `hand_pos`, or if `choose.option.card` is not in the offered
/// set. `fuse` is positions only — no card-id check. Replay treats `None`
/// as `Illegal::NotLegal` at that line.
pub fn from_neutral(state: &State, n: &NeutralAction) -> Option<Action> {
    match n {
        NeutralAction::Mulligan { swap, .. } => Some(Action::MulliganConfirm { swap: *swap }),
        NeutralAction::Play { hand_pos, card, .. } => {
            let inst = state
                .player(acting_player(state))
                .hand
                .get(*hand_pos as usize)?;
            if inst.card.as_str() != *card {
                return None;
            }
            Some(Action::Play { hand: *hand_pos })
        }
        NeutralAction::Attack {
            attacker_slot,
            target,
            ..
        } => Some(Action::Attack {
            attacker: Slot(*attacker_slot),
            target: match target {
                AttackTargetJson::Slot { slot } => AttackTarget::Slot(Slot(*slot)),
                AttackTargetJson::Leader(_) => AttackTarget::Leader,
            },
        }),
        NeutralAction::Evolve {
            slot, super_evolve, ..
        } => Some(Action::Evolve {
            slot: Slot(*slot),
            super_evolve: *super_evolve,
        }),
        NeutralAction::Engage { slot, .. } => Some(Action::Engage { slot: Slot(*slot) }),
        NeutralAction::Fuse { host_pos, .. } => Some(Action::Fuse { host: *host_pos }),
        NeutralAction::BonusPp { .. } => Some(Action::BonusPp),
        NeutralAction::Choose { option, .. } => Some(Action::Choose(option_index(state, option)?)),
        NeutralAction::Confirm { .. } => Some(Action::Confirm),
        NeutralAction::EndTurn { .. } => Some(Action::EndTurn),
    }
}

fn option_index(state: &State, opt: &ChooseOptionJson) -> Option<u8> {
    if let Phase::Choice { node, .. } = &state.phase {
        if let ChoiceNode::Targets { options, .. } | ChoiceNode::MultiPick { options, .. } = node {
            if let ChooseOptionJson::Slot { slot, player } = opt {
                if let Some(p) = player.as_deref().and_then(crate::trace::parse_player) {
                    return options
                        .iter()
                        .position(|t| {
                            matches!(t, TargetOpt::Slot { player, slot: s } if *player == p && *s == *slot)
                        })
                        .map(|i| i as u8);
                }
                // Old traces omit player. Enemy board first, then self —
                // Practice-Tool CHOOSE_TARGET.
                let chooser = acting_player(state);
                let enemy = chooser.opponent();
                return options
                    .iter()
                    .position(|t| {
                        matches!(t, TargetOpt::Slot { player, slot: s } if *player == enemy && *s == *slot)
                    })
                    .or_else(|| {
                        options.iter().position(|t| {
                            matches!(t, TargetOpt::Slot { player, slot: s } if *player == chooser && *s == *slot)
                        })
                    })
                    .map(|i| i as u8);
            }
            if let ChooseOptionJson::HandCard { card, hand_pos } = opt {
                return options
                    .iter()
                    .position(|t| {
                        matches!(t, TargetOpt::Hand { player, pos } if pos == hand_pos
                            && is_hand_card(state, *player, *pos, card))
                    })
                    .map(|i| i as u8);
            }
        }
        let opts: Vec<ChooseOptionJson> = match node {
            ChoiceNode::Targets { options, .. } | ChoiceNode::MultiPick { options, .. } => options
                .iter()
                .enumerate()
                .map(|(i, _)| choose_option_json(state, i as u8))
                .collect(),
            ChoiceNode::Modes { options, .. } => options
                .iter()
                .map(|m| ChooseOptionJson::Mode { mode: *m })
                .collect(),
            ChoiceNode::Cards { options, .. } => options
                .iter()
                .map(|c| ChooseOptionJson::Card { card: c.as_str() })
                .collect(),
            ChoiceNode::FusePartners {
                options, picked, ..
            } => {
                let who = match &state.phase {
                    Phase::Choice { player, .. } => *player,
                    _ => acting_player(state),
                };
                return options
                    .iter()
                    .enumerate()
                    .position(|(i, pos)| {
                        if picked.contains(pos) {
                            return false;
                        }
                        match opt {
                            ChooseOptionJson::Card { card } => is_hand_card(state, who, *pos, card),
                            ChooseOptionJson::HandCard { card, hand_pos } => {
                                pos == hand_pos && is_hand_card(state, who, *pos, card)
                            }
                            _ => choose_option_json(state, i as u8) == *opt,
                        }
                    })
                    .map(|i| i as u8);
            }
        };
        return opts.iter().position(|o| o == opt).map(|i| i as u8);
    }
    None
}

fn is_hand_card(state: &State, player: PlayerId, pos: u8, card: &str) -> bool {
    let inst = state.player(player).hand.get(pos as usize);
    inst.is_some_and(|c| c.card.as_str() == card)
}

pub fn play_form_label(form: PlayForm) -> &'static str {
    match form {
        PlayForm::Normal => "normal",
        PlayForm::Enhance { .. } => "enhance",
        PlayForm::Accelerate { .. } => "accelerate",
        PlayForm::Crystallize { .. } => "crystallize",
    }
}

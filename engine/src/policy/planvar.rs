//! One-step-away plan lines (`planvar`): actions follow cards, not places.

use crate::action::{acting_player, to_neutral, Action};
use crate::apply::{apply, legal_actions};
use crate::db::CardDb;
use crate::ids::{AttackTarget, PlayerId};
use crate::state::{Phase, State, FIELD_SIZE};
use crate::trace::{AttackTargetJson, ChooseOptionJson, NeutralAction};

const TAIL_CHOOSE: usize = 2;
const TAIL_CHOICE_CAP: usize = 12;
const GO_CHOOSE_FORCE: usize = 4;
const GO_FINISH: usize = 6;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum InstId {
    Id(u32),
    None,
    Missing(u8),
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum TargetRef {
    Leader,
    Slot(InstId),
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum ActionRef {
    Play(InstId),
    Attack(InstId, TargetRef),
    Evolve(InstId, bool),
    Engage(InstId),
    Fuse(InstId, Vec<InstId>),
    ChooseLeader,
    ChooseMode(u8),
    ChooseSlot {
        player: Option<String>,
        ids: Vec<InstId>,
    },
    ChooseCard {
        card: Option<String>,
        hand: Option<InstId>,
    },
    Confirm,
    BonusPp,
    EndTurn,
    Other(&'static str),
}

impl ActionRef {
    fn kind(&self) -> &'static str {
        match self {
            Self::Play(_) => "play",
            Self::Attack(_, _) => "attack",
            Self::Evolve(_, _) => "evolve",
            Self::Engage(_) => "engage",
            Self::Fuse(_, _) => "fuse",
            Self::ChooseLeader
            | Self::ChooseMode(_)
            | Self::ChooseSlot { .. }
            | Self::ChooseCard { .. } => "choose",
            Self::Confirm => "confirm",
            Self::BonusPp => "bonus_pp",
            Self::EndTurn => "end_turn",
            Self::Other(s) => s,
        }
    }
}

struct SideIds {
    hand: Vec<u32>,
    field: [Option<u32>; FIELD_SIZE],
}

fn side_ids(pos: &State, who: PlayerId) -> SideIds {
    let p = pos.player(who);
    let hand: Vec<u32> = p.hand.iter().map(|c| c.id).collect();
    let mut field = [None; FIELD_SIZE];
    for (i, slot) in p.field.iter().enumerate() {
        if i < FIELD_SIZE {
            field[i] = slot.as_ref().map(|c| c.id);
        }
    }
    SideIds { hand, field }
}

fn at_hand(h: &[u32], j: u8) -> InstId {
    h.get(j as usize)
        .copied()
        .map(InstId::Id)
        .unwrap_or(InstId::Missing(j))
}

fn at_field(f: &[Option<u32>; FIELD_SIZE], j: u8) -> InstId {
    match f.get(j as usize) {
        Some(Some(id)) => InstId::Id(*id),
        Some(None) => InstId::None,
        None => InstId::Missing(j),
    }
}

fn mine(pos: &State, who: PlayerId, turn: u32) -> bool {
    pos.winner.is_none()
        && !matches!(pos.phase, Phase::Terminal)
        && acting_player(pos) == who
        && pos.turn == turn
}

fn choosing(legal: &[Action]) -> bool {
    legal
        .iter()
        .any(|a| matches!(a, Action::Choose(_) | Action::Confirm))
}

fn same_action(a: &Action, legal: &[Action]) -> Option<Action> {
    if let Some(y) = legal.iter().find(|x| *x == a) {
        return Some(y.clone());
    }
    match a {
        Action::Play { hand } => legal
            .iter()
            .find(|y| matches!(y, Action::Play { hand: h } if h == hand))
            .cloned(),
        Action::Fuse { host } => legal
            .iter()
            .find(|y| matches!(y, Action::Fuse { host: h } if h == host))
            .cloned(),
        _ => None,
    }
}

fn action_ref(y: &Action, pos: &State, me: PlayerId) -> ActionRef {
    let n = to_neutral(pos, y);
    let mine_ids = side_ids(pos, me);
    let opp_ids = side_ids(pos, me.opponent());
    match n {
        NeutralAction::Play { hand_pos, .. } => ActionRef::Play(at_hand(&mine_ids.hand, hand_pos)),
        NeutralAction::Attack {
            attacker_slot,
            target,
            ..
        } => {
            let atk = at_field(&mine_ids.field, attacker_slot);
            let tgt = match target {
                AttackTargetJson::Leader(_) => TargetRef::Leader,
                AttackTargetJson::Slot { slot } => TargetRef::Slot(at_field(&opp_ids.field, slot)),
            };
            ActionRef::Attack(atk, tgt)
        }
        NeutralAction::Evolve {
            slot, super_evolve, ..
        } => ActionRef::Evolve(at_field(&mine_ids.field, slot), super_evolve),
        NeutralAction::Engage { slot, .. } => ActionRef::Engage(at_field(&mine_ids.field, slot)),
        NeutralAction::Fuse {
            host_pos,
            partner_pos,
            ..
        } => ActionRef::Fuse(
            at_hand(&mine_ids.hand, host_pos),
            partner_pos
                .iter()
                .map(|&j| at_hand(&mine_ids.hand, j))
                .collect(),
        ),
        NeutralAction::Choose { option, .. } => match option {
            ChooseOptionJson::Leader(_) => ActionRef::ChooseLeader,
            ChooseOptionJson::Mode { mode } => ActionRef::ChooseMode(mode),
            ChooseOptionJson::Slot { slot, player } => {
                let ids = if let Some(p) = player.as_deref() {
                    let board = if p == me.as_str() {
                        &mine_ids
                    } else {
                        &opp_ids
                    };
                    vec![at_field(&board.field, slot)]
                } else {
                    vec![
                        at_field(&opp_ids.field, slot),
                        at_field(&mine_ids.field, slot),
                    ]
                };
                ActionRef::ChooseSlot { player, ids }
            }
            ChooseOptionJson::Card { card } => ActionRef::ChooseCard {
                card: Some(card),
                hand: None,
            },
            ChooseOptionJson::HandCard { card, hand_pos } => ActionRef::ChooseCard {
                card: Some(card),
                hand: Some(at_hand(&mine_ids.hand, hand_pos)),
            },
        },
        NeutralAction::Confirm { .. } => ActionRef::Confirm,
        NeutralAction::BonusPp { .. } => ActionRef::BonusPp,
        NeutralAction::EndTurn { .. } => ActionRef::EndTurn,
        NeutralAction::Mulligan { .. } => ActionRef::Other("mulligan"),
    }
}

fn match_ref(
    legal: &[Action],
    pos: &State,
    me: PlayerId,
    rr: &ActionRef,
    y0: &Action,
) -> Option<Action> {
    if let Some(z) = legal.iter().find(|z| action_ref(z, pos, me) == *rr) {
        return Some(z.clone());
    }
    if rr.kind() == "choose" && legal.iter().any(|z| z == y0) {
        return Some(y0.clone());
    }
    None
}

fn apply_one(db: &CardDb, pos: &mut State, a: Action) -> bool {
    apply(db, pos, a).is_ok()
}

fn go(
    db: &CardDb,
    mut x: State,
    rs: &[(ActionRef, Action)],
    mut out: Vec<Action>,
    who: PlayerId,
    turn: u32,
) -> Vec<Action> {
    for (rr, y0) in rs {
        for _ in 0..GO_CHOOSE_FORCE {
            if !mine(&x, who, turn) {
                return out;
            }
            let lg = legal_actions(db, &x);
            if choosing(&lg) && rr.kind() != "choose" && rr.kind() != "confirm" {
                let y = lg[0].clone();
                if !apply_one(db, &mut x, y.clone()) {
                    return out;
                }
                out.push(y);
                continue;
            }
            break;
        }
        if !mine(&x, who, turn) {
            return out;
        }
        let lg = legal_actions(db, &x);
        if (rr.kind() == "choose" || rr.kind() == "confirm") && !choosing(&lg) {
            continue;
        }
        let Some(y) = match_ref(&lg, &x, who, rr, y0) else {
            continue;
        };
        if !apply_one(db, &mut x, y.clone()) {
            continue;
        }
        out.push(y);
    }
    let mut n = 0;
    while mine(&x, who, turn) && n < GO_FINISH {
        let lg = legal_actions(db, &x);
        if lg.is_empty() {
            break;
        }
        let y = lg
            .iter()
            .find(|a| matches!(a, Action::EndTurn))
            .cloned()
            .unwrap_or_else(|| lg[0].clone());
        if !apply_one(db, &mut x, y.clone()) {
            break;
        }
        out.push(y);
        n += 1;
    }
    out
}

fn tails(db: &CardDb, x: &State, y: &Action, who: PlayerId, turn: u32) -> Vec<Vec<Action>> {
    let mut out = vec![vec![y.clone()]];
    for _ in 0..TAIL_CHOOSE {
        let mut new = Vec::new();
        for tl in &out {
            let mut z = x.clone();
            let mut ok = true;
            for q in tl {
                if apply(db, &mut z, q.clone()).is_err() {
                    ok = false;
                    break;
                }
            }
            if !ok {
                new.push(tl.clone());
                continue;
            }
            let lg = if mine(&z, who, turn) {
                legal_actions(db, &z)
            } else {
                Vec::new()
            };
            if lg.iter().any(|q| matches!(q, Action::Choose(_))) {
                let extra: Vec<Action> = lg
                    .into_iter()
                    .filter(|q| matches!(q, Action::Choose(_) | Action::Confirm))
                    .take(TAIL_CHOICE_CAP)
                    .collect();
                for q in extra {
                    let mut t = tl.clone();
                    t.push(q);
                    new.push(t);
                }
            } else {
                new.push(tl.clone());
            }
        }
        out = new;
    }
    out
}

/// Plans one step away from `plan` in `world0`. Only what stands before (and with) the first own
/// drawn card is changed. `past_draw` (`vardraw=1`): the rest of the plan stays behind the change,
/// so an action can also move behind a draw; otherwise the lines end with that draw.
/// Order matches the Python `local` reference.
pub fn local_plan_lines(
    db: &CardDb,
    world0: &State,
    who: PlayerId,
    plan: &[Action],
    past_draw: bool,
) -> Vec<Vec<Action>> {
    if plan.is_empty() {
        return Vec::new();
    }
    // Blocks before and with the first own draw.
    let mut known: Option<usize> = None;
    let turn = world0.turn;
    let mut x = world0.clone();
    let mut s: Vec<State> = Vec::new();
    let mut r: Vec<(ActionRef, Action)> = Vec::new();
    let mut blocks: Vec<(usize, usize)> = Vec::new();
    let d0 = x.player(who).deck.len();
    for a in plan {
        if !mine(&x, who, turn) {
            break;
        }
        let lg = legal_actions(db, &x);
        let Some(y) = same_action(a, &lg) else {
            continue;
        };
        if !choosing(&lg) {
            blocks.push((r.len(), r.len()));
        }
        s.push(x.clone());
        r.push((action_ref(&y, &x, who), y.clone()));
        if let Some(last) = blocks.last_mut() {
            last.1 = r.len();
        }
        if apply(db, &mut x, y).is_err() {
            break;
        }
        if known.is_none() && mine(&x, who, turn) && x.player(who).deck.len() < d0 {
            if !past_draw {
                break;
            }
            known = Some(blocks.len());
        }
    }
    let known = known.unwrap_or(blocks.len());
    if r.is_empty() {
        return Vec::new();
    }

    let mut res = Vec::new();
    for (bi, &(i, j)) in blocks.iter().enumerate().take(known) {
        let pre: Vec<Action> = r[..i].iter().map(|(_, y)| y.clone()).collect();
        let x_at = &s[i];
        let blk = &r[i..j];
        let rest = &r[j..];
        let end = blk
            .first()
            .is_some_and(|(rr, _)| matches!(rr, ActionRef::EndTurn));
        if !end {
            res.push(go(db, x_at.clone(), rest, pre.clone(), who, turn));
            for &(bj_i, bj_j) in blocks.iter().skip(bi + 1) {
                if matches!(r[bj_i].0, ActionRef::EndTurn) {
                    break;
                }
                let mut mid: Vec<(ActionRef, Action)> = r[j..bj_j].to_vec();
                mid.extend(blk.iter().cloned());
                mid.extend(r[bj_j..].iter().cloned());
                res.push(go(db, x_at.clone(), &mid, pre.clone(), who, turn));
            }
        }
        let legal = legal_actions(db, x_at);
        for y in &legal {
            if matches!(y, Action::EndTurn) {
                continue;
            }
            for tl in tails(db, x_at, y, who, turn) {
                if Some(y) == blk.first().map(|(_, a)| a) {
                    let blk_acts: Vec<Action> = blk.iter().map(|(_, a)| a.clone()).collect();
                    if blk_acts != tl && tl.len() > 1 {
                        let mut z = x_at.clone();
                        let mut ok = true;
                        for q in &tl {
                            if apply(db, &mut z, q.clone()).is_err() {
                                ok = false;
                                break;
                            }
                        }
                        if ok {
                            let mut line = pre.clone();
                            line.extend(tl);
                            res.push(go(db, z, rest, line, who, turn));
                        }
                    }
                    continue;
                }
                let mut z = x_at.clone();
                let mut ok = true;
                for q in &tl {
                    if apply(db, &mut z, q.clone()).is_err() {
                        ok = false;
                        break;
                    }
                }
                if !ok {
                    continue;
                }
                let mut line = pre.clone();
                line.extend(tl.iter().cloned());
                res.push(go(db, z.clone(), &r[i..], line.clone(), who, turn));
                if !end {
                    res.push(go(db, z, rest, line, who, turn));
                }
            }
        }
    }
    res
}

/// `drawfirst`: the lines that play the first own draw of `plan` earlier, the earliest place first.
/// Every action of the plan (by card, not by place) has to be there again.
pub(crate) fn draw_earlier_lines(
    db: &CardDb,
    world0: &State,
    who: PlayerId,
    plan: &[Action],
) -> Vec<Vec<Action>> {
    let turn = world0.turn;
    let mut x = world0.clone();
    let mut r: Vec<(ActionRef, Action)> = Vec::new();
    let mut blocks: Vec<(usize, usize)> = Vec::new();
    let mut draw: Option<usize> = None;
    for a in plan {
        if !mine(&x, who, turn) {
            break;
        }
        let lg = legal_actions(db, &x);
        let Some(y) = same_action(a, &lg) else {
            continue;
        };
        let deck = x.player(who).deck.len();
        if !choosing(&lg) {
            blocks.push((r.len(), r.len()));
        }
        r.push((action_ref(&y, &x, who), y.clone()));
        if let Some(last) = blocks.last_mut() {
            last.1 = r.len();
        }
        if apply(db, &mut x, y).is_err() {
            return Vec::new();
        }
        if draw.is_none() && mine(&x, who, turn) && x.player(who).deck.len() < deck {
            draw = Some(blocks.len().saturating_sub(1));
        }
    }
    let Some(d) = draw.filter(|&d| d > 0) else {
        return Vec::new();
    };
    let (di, dj) = blocks[d];
    let mut res = Vec::new();
    for &(pi, _) in blocks.iter().take(d) {
        let mut line: Vec<(ActionRef, Action)> = r[..pi].to_vec();
        line.extend(r[di..dj].iter().cloned());
        line.extend(r[pi..di].iter().cloned());
        line.extend(r[dj..].iter().cloned());
        let out = go(db, world0.clone(), &line, Vec::new(), who, turn);
        if out.len() == r.len() {
            res.push(out);
        }
    }
    res
}

/// True when every action of `plan` is legal (or a forced choice) when applied
/// from `world0` on `who`'s turn.
pub fn plan_legal_in_world0(db: &CardDb, world0: &State, who: PlayerId, plan: &[Action]) -> bool {
    let turn = world0.turn;
    let mut x = world0.clone();
    for a in plan {
        if !mine(&x, who, turn) {
            return matches!(a, Action::EndTurn);
        }
        let lg = legal_actions(db, &x);
        if !lg.iter().any(|y| y == a) {
            return false;
        }
        if apply(db, &mut x, a.clone()).is_err() {
            return false;
        }
    }
    true
}

#[allow(dead_code)]
pub(crate) fn attack_keeps_instance(a: &Action) -> Option<u8> {
    match a {
        Action::Attack {
            attacker,
            target: AttackTarget::Leader,
        } => Some(attacker.0),
        Action::Attack { attacker, .. } => Some(attacker.0),
        _ => None,
    }
}

//! Who finishes the turn in the games that the review plays on (`finbot=`).
//!
//! A line is a list of actions for the whole turn. After its first draw or random result the rest of
//! the list is only a guess: in a match anyone thinks again there. A quick finish makes a line that
//! begins with chance look up to 25 % worse than it is. So a thinking bot finishes the turn from there
//! before the quick bots play on to the end, in `GAMES` games.

use super::super::H0;
use super::bestof::{bot_plan_view_key, mix_seed};
use super::plans::{planadapt_split, up_to_chance};
use super::rounds::{deal_round_world, reset_quick};
use crate::action::{acting_player, Action};
use crate::apply::{apply_known_legal, legal_actions};
use crate::db::CardDb;
use crate::ids::PlayerId;
use crate::policy::Policy;
use crate::rng::policy_rng;
use crate::state::{Phase, State};
use std::collections::HashMap;

/// So often the bot may think in one turn (it does after every draw and random result).
const MAX_THINKS: u32 = 40;
/// Longest turn it may play without one.
const MAX_ACTIONS: usize = 60;
/// Games to the end after each turn, all from the same position with luck of their own. A finish takes seconds, a
/// game milliseconds, and almost all of the noise is theirs (122 decisions: half of it with four games as with two).
pub(crate) const GAMES: u16 = 16;

/// The thinking bot, and what it has decided so far, by what it sees: many dealt worlds show it the
/// same cards, and in a match it would not know them apart either.
#[derive(Clone, Debug)]
pub(crate) struct Finisher {
    bot: H0,
    seed: u64,
    decided: HashMap<u64, Vec<Action>>,
}

impl Finisher {
    /// `None` without `finbot=`.
    pub fn of(h: &H0) -> Option<Self> {
        let mut bot = h.finbot.as_deref()?.clone();
        bot.threads = 1;
        Some(Self {
            bot,
            seed: 0,
            decided: HashMap::new(),
        })
    }

    /// The position after the turn in one dealt world: the plan up to its first draw or random result,
    /// then what the bot decides. Depends on the world, the plan and `plan_seed` only, not on what was
    /// asked before.
    #[allow(clippy::too_many_arguments)]
    pub fn play_line(
        &mut self,
        judge: &H0,
        db: &CardDb,
        origin: &State,
        me: PlayerId,
        plan: &[Action],
        plan_seed: u64,
        world: u32,
    ) -> State {
        let mut pos = deal_round_world(judge, origin, me, plan_seed, world, None);
        if planadapt_split(db, &mut pos, plan, me, false, true).is_some() {
            self.finish(db, &mut pos, me, plan_seed);
        }
        pos
    }

    fn finish(&mut self, db: &CardDb, pos: &mut State, me: PlayerId, plan_seed: u64) {
        if self.seed != plan_seed {
            self.decided.clear();
            self.seed = plan_seed;
        }
        let turn = pos.turn;
        for _ in 0..MAX_THINKS {
            if !on_turn(pos, me, turn) {
                return;
            }
            let key = bot_plan_view_key(pos, me);
            if !self.decided.contains_key(&key) {
                let part = self.think(db, pos, me, key);
                self.decided.insert(key, part);
            }
            for a in &self.decided[&key] {
                if !on_turn(pos, me, turn) || apply_known_legal(db, pos, a.clone()).is_err() {
                    return;
                }
            }
        }
    }

    /// What the bot plays from here up to the next draw or random result, or the end of the turn.
    fn think(&mut self, db: &CardDb, pos: &State, me: PlayerId, key: u64) -> Vec<Action> {
        reset_quick(&mut self.bot);
        let seed = mix_seed(self.seed, key);
        let (mut p, turn, mut out) = (pos.clone(), pos.turn, Vec::new());
        while on_turn(&p, me, turn) && out.len() < MAX_ACTIONS {
            let legal = legal_actions(db, &p);
            let ix = match legal.len() {
                0 => break,
                1 => 0,
                _ => {
                    let mut rng = policy_rng(mix_seed(seed, out.len() as u64));
                    self.bot.choose(db, &p, &legal, &mut rng)
                }
            };
            let Some(a) = legal.get(ix).cloned() else {
                break;
            };
            let before = p.clone();
            if apply_known_legal(db, &mut p, a.clone()).is_err() {
                break;
            }
            let drawn = p.player(me).deck.len() < before.player(me).deck.len();
            let chance = on_turn(&p, me, turn) && (drawn || up_to_chance(db, &before, &a, &p));
            out.push(a);
            if chance {
                break;
            }
        }
        out
    }
}

fn on_turn(pos: &State, me: PlayerId, turn: u32) -> bool {
    pos.winner.is_none()
        && !matches!(pos.phase, Phase::Terminal)
        && acting_player(pos) == me
        && pos.turn == turn
}

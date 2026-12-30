//! The opening hand, played on (`mulldeals=`).
//!
//! `mull=leaf` asks the network about the hand right after the swap. What the cards do together shows
//! only later: beyond that score the swaps of one opening hand still differ by about 4 % win chance. So quick
//! bots play the best of them on, all in the same deals, and the network speaks again at the starts of
//! the own turns 5 and 8: the later word sees more of what a hand is worth, the earlier one has less luck
//! in it, and their mean chooses better than either.

use std::ops::Range;

use super::super::H0;
use super::bestof::mix_seed;
use super::rounds::{
    deal_round_world, on_bots, play_quick_turn, race_bots, reset_quick, ROUNDS_STAGE,
};
use super::{encode_plan_lists, JobStep, PlanTask};
use crate::action::{acting_player, Action};
use crate::apply::apply;
use crate::card::CardId;
use crate::db::CardDb;
use crate::ids::PlayerId;
use crate::state::{Phase, State};

/// So many swaps are played on, the best by the first score.
const SWAPS: usize = 8;
/// After a quarter of the deals only so many go on: the first choice, and the best of the others.
const STAY: usize = 4;
const QUARTER: u32 = 4;
/// Fewer deals than this in a quarter say too little to drop a swap.
const ENOUGH: u32 = 8;
/// The own turns at whose starts the network speaks again.
const TURNS: [u32; 2] = [5, 8];
/// It takes at most a swap and fourteen turns to get there.
const MAX_QUICK_TURNS: u64 = 18;
/// How far the first score is off, in points: the deals have to say as much before they count as much.
const SPREAD: f32 = 4.5;
/// Points of a game that is won before.
const WON: f32 = 60.0;

/// The swaps of one opening hand that are played on.
#[derive(Clone, Debug)]
pub(crate) struct MullDeals {
    /// Legal actions, the choice by the first score first.
    swaps: Vec<usize>,
    scores: Vec<f32>,
    /// What the network said of each of them, deal by deal.
    said: Vec<Vec<f32>>,
    seed: u64,
    deals: u32,
    /// Those that are played on now (places in `swaps`), and in which deals.
    playing: Vec<usize>,
    now: Range<u32>,
}

impl MullDeals {
    /// `chosen` is the choice by the first `scores`. `None` if the spec wants no deals, or if there is
    /// nothing to choose. Swaps that keep the same cards count once.
    pub fn new(
        h: &H0,
        state: &State,
        legal: &[Action],
        chosen: usize,
        scores: &[f32],
        seed: impl FnOnce() -> u64,
    ) -> Option<Self> {
        if h.mulldeals == 0 || h.roundbot.is_none() {
            return None;
        }
        let hand = &state.player(acting_player(state)).hand;
        let kept = |i: usize| -> Vec<CardId> {
            let Action::MulliganConfirm { swap } = &legal[i] else {
                return Vec::new();
            };
            let mut cards: Vec<CardId> = (0..4)
                .filter(|&p| !swap[p])
                .filter_map(|p| hand.get(p).map(|c| c.card))
                .collect();
            cards.sort();
            cards
        };
        let mut order: Vec<usize> = (0..legal.len())
            .filter(|&i| scores[i].is_finite())
            .collect();
        order.sort_by(|&a, &b| {
            (b == chosen)
                .cmp(&(a == chosen))
                .then(scores[b].total_cmp(&scores[a]))
        });
        let mut swaps: Vec<usize> = Vec::new();
        for i in order {
            if swaps.len() < SWAPS && swaps.iter().all(|&j| kept(j) != kept(i)) {
                swaps.push(i);
            }
        }
        (swaps.len() > 1).then(|| {
            let scores = swaps.iter().map(|&i| scores[i]).collect();
            Self::of(swaps, scores, seed(), h.mulldeals)
        })
    }

    fn of(swaps: Vec<usize>, scores: Vec<f32>, seed: u64, deals: u32) -> Self {
        let k = swaps.len();
        let quarter = deals / QUARTER;
        let first = if k > STAY && quarter >= ENOUGH {
            quarter
        } else {
            deals
        };
        Self {
            swaps,
            scores,
            said: vec![Vec::new(); k],
            seed,
            deals,
            playing: (0..k).collect(),
            now: 0..first,
        }
    }

    /// Which swap (a place in `swaps`) in which deal.
    fn tasks(&self) -> Vec<(u32, u32)> {
        self.now
            .clone()
            .flat_map(|deal| self.playing.iter().map(move |&q| (q as u32, deal)))
            .collect()
    }

    /// For the workers of the browser: `rounds_look_world` answers these.
    pub fn step(&self, legal: &[Action]) -> JobStep {
        let plans: Vec<Vec<Action>> = self.swaps.iter().map(|&i| vec![legal[i].clone()]).collect();
        JobStep::Tasks {
            stage: ROUNDS_STAGE,
            plan_seed: self.seed,
            plans: encode_plan_lists(&plans),
            tasks: self
                .tasks()
                .into_iter()
                .map(|(plan, world)| PlanTask {
                    stage: ROUNDS_STAGE,
                    plan,
                    world,
                })
                .collect(),
        }
    }

    /// All of it here, on `threads`.
    pub fn play(&mut self, h: &H0, db: &CardDb, state: &State, legal: &[Action]) {
        let quick = h.roundbot.as_deref().expect("checked in new");
        let mut bots = race_bots(quick, h.threads as usize);
        loop {
            let tasks = self.tasks();
            let values = on_bots(&mut bots, tasks.len(), &|bot: &mut H0, t: usize| {
                let (q, deal) = tasks[t];
                let swap = &legal[self.swaps[q as usize]];
                play_on(h, bot, db, state, swap, self.seed, deal)
            });
            if !self.take(&values) {
                return;
            }
        }
    }

    /// The answers to the tasks, in their order. `true` if there are more tasks now. Without all of them
    /// what is there already has to do.
    pub fn take(&mut self, values: &[f32]) -> bool {
        let k = self.playing.len();
        if values.len() != k * self.now.len() {
            return false;
        }
        for (n, &value) in values.iter().enumerate() {
            self.said[self.playing[n % k]].push(value);
        }
        self.now = self.now.end..self.deals;
        if self.now.is_empty() {
            return false;
        }
        let mut others: Vec<(f32, usize)> =
            (1..self.swaps.len()).map(|q| (self.lead(q), q)).collect();
        others.sort_by(|a, b| b.0.total_cmp(&a.0).then(a.1.cmp(&b.1)));
        others.truncate(STAY - 1);
        self.playing = std::iter::once(0)
            .chain(others.into_iter().map(|(_, q)| q))
            .collect();
        true
    }

    /// By how much a swap was better than the first choice in the deals that both were played in, and the
    /// variance of that mean.
    fn ahead(&self, q: usize) -> (f32, f32) {
        let by: Vec<f32> = self.said[q]
            .iter()
            .zip(&self.said[0])
            .map(|(a, b)| a - b)
            .collect();
        let n = by.len().max(1) as f32;
        let mean = by.iter().sum::<f32>() / n;
        let square = by.iter().map(|d| (d - mean).powi(2)).sum::<f32>();
        (mean, square / (n - 1.0).max(1.0) / n)
    }

    /// The same with the first score, which counts as much as deals that leave it `SPREAD` points off.
    fn lead(&self, q: usize) -> f32 {
        let first = self.scores[q] - self.scores[0];
        if self.said[q].is_empty() {
            return first;
        }
        let (by, noise) = self.ahead(q);
        (by * SPREAD * SPREAD + first * noise) / (SPREAD * SPREAD + noise)
    }

    /// The choice, and what the deals say of each swap that was played on, in points.
    pub fn choose(&self) -> (usize, Vec<(usize, f32)>) {
        let mut best = (0, 0.0);
        for q in 1..self.swaps.len() {
            let lead = self.lead(q);
            if lead > best.1 {
                best = (q, lead);
            }
        }
        let base = self.said[0].iter().sum::<f32>() / self.said[0].len().max(1) as f32;
        let said = self.swaps.iter().enumerate();
        let said = said.map(|(q, &i)| (i, base + self.ahead(q).0));
        (self.swaps[best.0], said.collect())
    }
}

/// One deal: the swap, then quick bots on both sides. The mean of what the network says at `TURNS`, points.
pub(crate) fn play_on(
    h: &H0,
    quick: &mut H0,
    db: &CardDb,
    origin: &State,
    swap: &Action,
    seed: u64,
    deal: u32,
) -> f32 {
    let me = acting_player(origin);
    let mut pos = deal_round_world(h, origin, me, seed, deal, None);
    if apply(db, &mut pos, swap.clone()).is_err() {
        return -WON;
    }
    reset_quick(quick);
    let seed = mix_seed(mix_seed(seed, 0x4d55_4c4c), u64::from(deal));
    let mut n = 0;
    let said = TURNS.map(|turn| {
        while n < MAX_QUICK_TURNS && !there(&pos, me, turn) {
            play_quick_turn(db, &mut pos, quick, mix_seed(seed, n));
            n += 1;
        }
        match pos.winner {
            Some(w) if w == me => WON,
            Some(_) => -WON,
            None => h.evaluate(db, &pos, me).clamp(-WON, WON),
        }
    });
    said.iter().sum::<f32>() / said.len() as f32
}

fn there(pos: &State, me: PlayerId, turn: u32) -> bool {
    pos.winner.is_some()
        || matches!(pos.phase, Phase::Terminal)
        || (!matches!(pos.phase, Phase::Mulligan { .. })
            && acting_player(pos) == me
            && pos.turn >= turn)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Plays them all: in a deal swap `q` is `by[q]` points ahead of the first, give or take `noise`.
    /// The choice, and how many deals each swap was played in.
    fn choice(scores: &[f32], deals: u32, by: &[f32], noise: f32) -> (usize, Vec<usize>) {
        let swaps = (0..scores.len()).map(|q| 10 + q).collect();
        let mut hand = MullDeals::of(swaps, scores.to_vec(), 0, deals);
        loop {
            let values: Vec<f32> = hand
                .tasks()
                .into_iter()
                .map(|(q, deal)| {
                    let off = if deal % 2 == 0 { noise } else { -noise };
                    deal as f32 + by[q as usize] + if q == 0 { 0.0 } else { off }
                })
                .collect();
            if !hand.take(&values) {
                break;
            }
        }
        let played = hand.said.iter().map(Vec::len).collect();
        (hand.choose().0, played)
    }

    #[test]
    fn the_deals_have_the_last_word() {
        let three =
            |scores: [f32; 3], deals, by, noise| choice(&scores, deals, &[0.0, by, 0.0], noise).0;
        // Clear: whatever the first score says.
        assert_eq!(three([10.0, 0.0, 0.0], 64, 3.0, 1.0), 11);
        assert_eq!(three([0.0, 0.0, 0.0], 64, -3.0, 1.0), 10);
        // Four deals with a spread of 40 points say little, and the first score is 5 points against it.
        assert_eq!(three([5.0, 0.0, 0.0], 4, 3.0, 40.0), 10);
        // The same spread in 4,000 deals: that is something.
        assert_eq!(three([5.0, 0.0, 0.0], 4000, 3.0, 40.0), 11);
        // Nothing between them: it stays with the first.
        assert_eq!(three([0.0, 0.0, 0.0], 64, 0.0, 10.0), 10);
    }

    #[test]
    fn after_a_quarter_of_the_deals_four_go_on() {
        let by = [0.0, -9.0, 1.0, -8.0, 3.0, 2.0, -7.0, -6.0];
        let (chosen, played) = choice(&[0.0; 8], 64, &by, 1.0);
        assert_eq!(chosen, 14);
        assert_eq!(played, [64, 16, 64, 16, 64, 64, 16, 16]);
        // The first choice goes on whatever happens: the others are measured against it.
        let (chosen, played) = choice(&[0.0; 6], 64, &[0.0, 5.0, 4.0, 3.0, 2.0, 1.0], 1.0);
        assert_eq!((chosen, played), (11, vec![64, 64, 64, 64, 16, 16]));
        // Four swaps, or only a few deals: all of them in every deal.
        assert_eq!(choice(&[0.0; 4], 64, &by, 1.0).1, [64; 4]);
        assert_eq!(choice(&[0.0; 8], 16, &by, 1.0).1, [16; 8]);
    }

    #[test]
    fn without_all_answers_what_is_there_decides() {
        let mut hand = MullDeals::of(vec![5, 9], vec![0.0, -1.0], 0, 2);
        assert!(!hand.take(&[0.0, 60.0, 0.0]));
        assert_eq!(hand.choose().0, 5);
        assert!(!hand.take(&[0.0, 60.0, 0.0, 50.0]));
        assert_eq!(hand.choose(), (9, vec![(5, 0.0), (9, 55.0)]));
        // Broken off in the second part: the first quarter counts.
        let mut hand = MullDeals::of((0..5).collect(), vec![0.0; 5], 0, 32);
        let quarter: Vec<f32> = (0..40)
            .map(|n| if n % 5 == 3 { 7.0 } else { 0.0 })
            .collect();
        assert!(hand.take(&quarter));
        assert!(!hand.take(&[1.0]));
        assert_eq!(hand.choose().0, 3);
    }
}

//! xoshiro256** inside the state, plus a `ScriptedRng` mode that consumes
//! recorded `Pick`s **by outcome**.
//!
//! # Algorithm
//!
//! The generator is [xoshiro256**](https://prng.di.unimi.it/) (Blackman &
//! Vigna). A `u64` seed is expanded with SplitMix64 into the four 64-bit
//! words (`s0..s3`):
//!
//! ```text
//! splitmix64(z):
//!   z += 0x9E3779B97F4A7C15
//!   z = (z ^ (z >> 30)) * 0xBF58476D1CE4E5B9
//!   z = (z ^ (z >> 27)) * 0x94D049BB133111EB
//!   return z ^ (z >> 31)
//!
//! seed(s):
//!   sm = s
//!   s0,s1,s2,s3 = splitmix64(sm) four times
//!   if all-zero, set s0 = 1
//!
//! next():
//!   result = rotl(s1 * 5, 7) * 9
//!   t = s1 << 17
//!   s2 ^= s0; s3 ^= s1; s1 ^= s2; s0 ^= s3
//!   s2 ^= t
//!   s3 = rotl(s3, 45)
//!   return result
//! ```
//!
//! `gen_range(n)` (n > 0) uses rejection sampling on the high 32 bits of
//! `next()` so the distribution is uniform. `n == 0` is a bug and returns 0.
//!
//! # Scripted mode
//!
//! Replay feeds the trace's `rng` array. Each game-level random decision
//! (`draw`, `random_target`, `random_card`, `random_unused`, `random_split`,
//! `coin`, `reanimate`, `multiset_pick`) consumes the next recorded `Pick`
//! whose `chose` must be among the current candidates; otherwise
//! `OraclePickNotLegal`. The live generator is not advanced in scripted mode.
//!
//! The random-legal *policy* (arena-trace) uses a **separate** xoshiro256**
//! stream so the trace's `rng` array contains only the game's rolls.
//!
//! # A deal that can be played again
//!
//! With one stream for everything, two matches with the same seed part as soon as one of them has rolled once more than
//! the other: from then on each draw is another card. A seed that ends in [`ORDERED_SEED`] shuffles both decks once
//! instead, and the cards come in that order whatever is played ([`GameRng::Ordered`]). The client makes its seeds so
//! since 2 January 2027. Every other seed rolls each draw, as in all matches recorded before.

use crate::error::OraclePickNotLegal;
use crate::ids::PlayerId;
use crate::trace::{Pick, PickChose, PickWhat};

const SPLITMIX_GAMMA: u64 = 0x9E37_79B9_7F4A_7C15;
const SPLITMIX_M1: u64 = 0xBF58_476D_1CE4_E5B9;
const SPLITMIX_M2: u64 = 0x94D0_49BB_1331_11EB;

/// The last six hex digits of a seed whose decks keep their order.
pub const ORDERED_SEED: u64 = 0xDE_A1ED;

/// Does this seed deal the same cards in the same order, whatever is played?
pub fn is_ordered_seed(seed: u64) -> bool {
    seed & 0xFF_FFFF == ORDERED_SEED
}

fn splitmix64(state: &mut u64) -> u64 {
    *state = state.wrapping_add(SPLITMIX_GAMMA);
    let mut z = *state;
    z = (z ^ (z >> 30)).wrapping_mul(SPLITMIX_M1);
    z = (z ^ (z >> 27)).wrapping_mul(SPLITMIX_M2);
    z ^ (z >> 31)
}

fn rotl(x: u64, k: u32) -> u64 {
    x.rotate_left(k)
}

/// Cloneable xoshiro256** core.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Xoshiro256ss {
    s: [u64; 4],
}

impl Xoshiro256ss {
    pub fn from_seed(seed: u64) -> Self {
        let mut sm = seed;
        let mut s = [
            splitmix64(&mut sm),
            splitmix64(&mut sm),
            splitmix64(&mut sm),
            splitmix64(&mut sm),
        ];
        if s.iter().all(|&w| w == 0) {
            s[0] = 1;
        }
        Self { s }
    }

    pub fn next_u64(&mut self) -> u64 {
        let result = rotl(self.s[1].wrapping_mul(5), 7).wrapping_mul(9);
        let t = self.s[1] << 17;
        self.s[2] ^= self.s[0];
        self.s[3] ^= self.s[1];
        self.s[1] ^= self.s[2];
        self.s[0] ^= self.s[3];
        self.s[2] ^= t;
        self.s[3] = rotl(self.s[3], 45);
        result
    }

    pub fn gen_range(&mut self, n: u32) -> u32 {
        if n == 0 {
            return 0;
        }
        if n.is_power_of_two() {
            return (self.next_u64() as u32) & (n - 1);
        }
        let limit = (u32::MAX / n) * n;
        loop {
            let x = (self.next_u64() >> 32) as u32;
            if x < limit {
                return x % n;
            }
        }
    }

    /// Stable mix of the four words. Used as a transposition key, not as
    /// a stream output.
    pub fn fingerprint(&self) -> u64 {
        let mut h = self.s[0];
        h ^= self.s[1].rotate_left(17);
        h ^= self.s[2].rotate_left(31);
        h ^= self.s[3].rotate_left(47);
        h
    }
}

/// Live generator or a scripted replay of recorded outcomes.
#[derive(Debug, Clone)]
pub enum GameRng {
    Live(Xoshiro256ss),
    /// Practice games that are compared with each other (lab, `rsync=1`): a draw takes the card of the
    /// deck with the smallest hash of `(order, instance id)`, as from a deck whose order is fixed,
    /// and all other rolls start afresh with every turn.
    Synced {
        g: Xoshiro256ss,
        order: u64,
        drawn: u32,
    },
    /// A match whose seed has shuffled both decks ([`is_ordered_seed`]): a draw takes the first card of the deck that may
    /// be drawn, a card that goes into the deck gets a place by chance, and all other rolls start afresh with every turn.
    Ordered {
        g: Xoshiro256ss,
        seed: u64,
        drawn: u32,
        /// So many cards have gone into the deck of each player.
        placed: [u32; 2],
    },
    Scripted {
        picks: Vec<Pick>,
        index: usize,
        /// Advanced only if a call falls through (should not happen in a green replay).
        fallback: Xoshiro256ss,
    },
}

impl GameRng {
    pub fn live(seed: u64) -> Self {
        GameRng::Live(Xoshiro256ss::from_seed(seed))
    }

    pub fn scripted(picks: Vec<Pick>, seed: u64) -> Self {
        GameRng::Scripted {
            picks,
            index: 0,
            fallback: Xoshiro256ss::from_seed(seed),
        }
    }

    pub fn reseed(&mut self, seed: u64) {
        *self = GameRng::live(seed);
    }

    pub fn synced(seed: u64) -> Self {
        GameRng::Synced {
            g: Xoshiro256ss::from_seed(seed),
            order: seed,
            drawn: 0,
        }
    }

    /// For a match whose decks have been shuffled with this seed.
    pub fn ordered(seed: u64) -> Self {
        GameRng::Ordered {
            g: Xoshiro256ss::from_seed(!seed),
            seed,
            drawn: 0,
            placed: [0, 0],
        }
    }

    /// Start of a turn: where the order of the decks is fixed, the other rolls depend only on the number of the turn.
    pub fn next_turn(&mut self, turn: u32, second: bool) {
        if let GameRng::Synced { g, order: seed, .. } | GameRng::Ordered { g, seed, .. } = self {
            let mut z =
                *seed ^ (u64::from(turn) * 2 + u64::from(second) + 1).wrapping_mul(SPLITMIX_M1);
            *g = Xoshiro256ss::from_seed(splitmix64(&mut z));
        }
    }

    /// Index of the card that a synced generator draws among the instance ids of the candidates.
    pub fn synced_draw(&mut self, ids: &[u32]) -> Option<usize> {
        let GameRng::Synced { order, drawn, .. } = self else {
            return None;
        };
        *drawn += 1;
        let key = |id: u32| {
            let mut z = *order ^ u64::from(id).wrapping_mul(SPLITMIX_M2);
            splitmix64(&mut z)
        };
        (0..ids.len()).min_by_key(|&i| key(ids[i]))
    }

    /// Where the decks keep their order the first of the candidates is drawn.
    pub fn ordered_draw(&mut self) -> Option<usize> {
        let GameRng::Ordered { drawn, .. } = self else {
            return None;
        };
        *drawn += 1;
        Some(0)
    }

    /// Where a card goes that is put into a deck of `len` cards: simply to its end, unless the order of the deck counts.
    /// Then the seed has a place for the first such card of each player, for the second and so on, whatever the other
    /// one does.
    pub fn place_in_deck(&mut self, who: PlayerId, len: usize) -> usize {
        let GameRng::Ordered { seed, placed, .. } = self else {
            return len;
        };
        let second = usize::from(who == PlayerId::B);
        placed[second] += 1;
        let nth = u64::from(placed[second]) * 2 + second as u64;
        let mut z = *seed ^ nth.wrapping_mul(SPLITMIX_M2);
        Xoshiro256ss::from_seed(splitmix64(&mut z)).gen_range(len as u32 + 1) as usize
    }

    pub fn is_scripted(&self) -> bool {
        matches!(self, GameRng::Scripted { .. })
    }

    /// Identity of the live/scripted generator, excluding recorded pick
    /// payloads. Two states with the same board and this fingerprint will
    /// draw the same next roll.
    pub fn fingerprint(&self) -> u64 {
        match self {
            GameRng::Live(g) => g.fingerprint(),
            GameRng::Synced { g, order, drawn } => {
                g.fingerprint()
                    ^ order.rotate_left(9)
                    ^ u64::from(*drawn).wrapping_mul(SPLITMIX_GAMMA)
            }
            GameRng::Ordered {
                g,
                seed,
                drawn,
                placed: [a, b],
            } => {
                let moved = u64::from(*drawn) | u64::from(*a) << 16 | u64::from(*b) << 32;
                g.fingerprint() ^ seed.rotate_left(9) ^ moved.wrapping_mul(SPLITMIX_GAMMA)
            }
            GameRng::Scripted {
                index, fallback, ..
            } => fallback
                .fingerprint()
                .wrapping_mul(0x9E37_79B9_7F4A_7C15)
                .wrapping_add(*index as u64),
        }
    }

    pub fn peek_what(&self) -> Option<PickWhat> {
        match self {
            GameRng::Scripted { picks, index, .. } => picks.get(*index).map(|p| p.what),
            GameRng::Live(_) | GameRng::Synced { .. } | GameRng::Ordered { .. } => None,
        }
    }

    pub fn peek_chose_key(&self) -> Option<String> {
        match self {
            GameRng::Scripted { picks, index, .. } => picks.get(*index).map(|p| p.chose.as_key()),
            GameRng::Live(_) | GameRng::Synced { .. } | GameRng::Ordered { .. } => None,
        }
    }

    pub fn gen_range(&mut self, n: u32) -> u32 {
        match self {
            GameRng::Live(g) | GameRng::Synced { g, .. } | GameRng::Ordered { g, .. } => {
                g.gen_range(n)
            }
            GameRng::Scripted { fallback, .. } => fallback.gen_range(n),
        }
    }

    /// Consume a recorded pick or roll `gen_range(candidates.len())`.
    pub fn pick_index(
        &mut self,
        what: PickWhat,
        candidates: &[String],
        emit: &mut Vec<Pick>,
    ) -> Result<usize, OraclePickNotLegal> {
        self.pick_index_among(what, None, candidates, emit)
    }

    /// Like `pick_index`, but records `among` (e.g. `"deck"` for `multiset_pick`).
    pub fn pick_index_among(
        &mut self,
        what: PickWhat,
        among: Option<&str>,
        candidates: &[String],
        emit: &mut Vec<Pick>,
    ) -> Result<usize, OraclePickNotLegal> {
        if candidates.is_empty() {
            return Ok(0);
        }
        match self {
            GameRng::Live(g) | GameRng::Synced { g, .. } | GameRng::Ordered { g, .. } => {
                let i = g.gen_range(candidates.len() as u32) as usize;
                emit.push(Pick {
                    what,
                    among: among.map(str::to_string),
                    chose: PickChose::Id(candidates[i].clone()),
                    copy: None,
                });
                Ok(i)
            }
            GameRng::Scripted { picks, index, .. } => {
                if *index >= picks.len() {
                    return Err(OraclePickNotLegal {
                        what,
                        chose: "<missing>".into(),
                        candidates: candidates.to_vec(),
                    });
                }
                let pick = picks[*index].clone();
                *index += 1;
                let chose = pick.chose.as_key();
                let copy_n = pick.copy.filter(|&n| n > 0).unwrap_or(0);
                let mut seen = 0u8;
                let mut found = None;
                for (i, c) in candidates.iter().enumerate() {
                    if c == &chose {
                        if seen == copy_n {
                            found = Some(i);
                            break;
                        }
                        seen = seen.saturating_add(1);
                    }
                }
                match found {
                    Some(i) => Ok(i),
                    None => Err(OraclePickNotLegal {
                        what: pick.what,
                        chose,
                        candidates: candidates.to_vec(),
                    }),
                }
            }
        }
    }

    /// [`GameRng::pick_index_among`] with the candidates given as card ids, each standing for its key
    /// `id.as_str()`: the same draw, the same recorded pick and the same oracle matching, without formatting every
    /// candidate's key when only the chosen one is recorded.
    pub fn pick_index_among_ids(
        &mut self,
        what: PickWhat,
        among: Option<&str>,
        candidates: &[crate::card::CardId],
        emit: &mut Vec<Pick>,
    ) -> Result<usize, OraclePickNotLegal> {
        if candidates.is_empty() {
            return Ok(0);
        }
        match self {
            GameRng::Live(g) | GameRng::Synced { g, .. } | GameRng::Ordered { g, .. } => {
                let i = g.gen_range(candidates.len() as u32) as usize;
                emit.push(Pick {
                    what,
                    among: among.map(str::to_string),
                    chose: PickChose::Id(candidates[i].as_str()),
                    copy: None,
                });
                Ok(i)
            }
            GameRng::Scripted { .. } => {
                let keys: Vec<String> = candidates.iter().map(|c| c.as_str()).collect();
                self.pick_index_among(what, among, &keys, emit)
            }
        }
    }

    pub fn pick_player_coin(
        &mut self,
        emit: &mut Vec<Pick>,
    ) -> Result<PlayerId, OraclePickNotLegal> {
        let cands = ["a".to_string(), "b".to_string()];
        let i = self.pick_index(PickWhat::Coin, &cands, emit)?;
        Ok(if i == 0 { PlayerId::A } else { PlayerId::B })
    }

    pub fn take_scripted_split(&mut self) -> Result<Vec<i32>, OraclePickNotLegal> {
        match self {
            GameRng::Scripted { picks, index, .. } => {
                if *index >= picks.len() {
                    return Err(OraclePickNotLegal {
                        what: PickWhat::RandomSplit,
                        chose: "<missing>".into(),
                        candidates: vec![],
                    });
                }
                let pick = picks[*index].clone();
                *index += 1;
                match pick.chose {
                    PickChose::Counts(c) => Ok(c),
                    other => Err(OraclePickNotLegal {
                        what: PickWhat::RandomSplit,
                        chose: other.as_key(),
                        candidates: vec!["[counts]".into()],
                    }),
                }
            }
            GameRng::Live(_) | GameRng::Synced { .. } | GameRng::Ordered { .. } => {
                Err(OraclePickNotLegal {
                    what: PickWhat::RandomSplit,
                    chose: "<live>".into(),
                    candidates: vec![],
                })
            }
        }
    }
}

/// Policy stream — never mixed with the game's `State.rng`.
pub fn policy_rng(seed: u64) -> Xoshiro256ss {
    Xoshiro256ss::from_seed(seed.wrapping_add(0xA5A5_A5A5_A5A5_A5A5))
}

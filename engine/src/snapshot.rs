//! CanonicalState JSON — `docs/trace-format.md`. Keys sorted; five field slots.

use std::collections::BTreeMap;

use serde::Serialize;

use crate::card::{CardId, VarKey};
use crate::ids::PlayerId;
use crate::state::{Phase, PlayerState, State, FIELD_SIZE};
use crate::trace::{fnv1a64, sort_json};

#[derive(Debug, Clone, Serialize)]
pub struct CanonicalState {
    pub active: String,
    pub phase: String,
    pub players: CanonicalPlayers,
    pub turn: u32,
    pub winner: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct CanonicalPlayers {
    pub a: CanonicalPlayer,
    pub b: CanonicalPlayer,
}

#[derive(Debug, Clone, Serialize)]
pub struct CanonicalPlayer {
    pub banished: BTreeMap<String, u32>,
    pub cemetery: BTreeMap<String, u32>,
    pub combo: i32,
    pub crests: Vec<CanonicalCrest>,
    pub deck: BTreeMap<String, u32>,
    pub earth: i32,
    /// Present only when [`State::track_engage_history`] (Set-10-free games omit).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub engaged_amulet_this_turn: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub engaged_clue_amulet_this_turn: Option<bool>,
    pub ep: i32,
    pub evolves_used: i32,
    pub faith: i32,
    pub field: [Option<CanonicalField>; 5],
    pub hand: Vec<CanonicalHand>,
    pub leader_defense: i32,
    pub leader_max: i32,
    /// Present only when [`State::track_leader_damage_this_turn`].
    #[serde(skip_serializing_if = "Option::is_none")]
    pub leader_taken_damage_this_turn: Option<bool>,
    pub pp: i32,
    pub pp_bonus: i32,
    pub pp_max: i32,
    pub rally: i32,
    pub sep: i32,
    pub shadows: i32,
}

#[derive(Debug, Clone, Serialize)]
pub struct CanonicalCrest {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub countdown: Option<i32>,
    pub id: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct CanonicalHand {
    pub card: String,
    pub cost: i32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub vars: Option<BTreeMap<String, i32>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub skybound: Option<i32>,
}

#[derive(Debug, Clone, Serialize)]
pub struct CanonicalField {
    pub attack: i32,
    pub attacks_left: i32,
    pub can_attack: bool,
    pub card: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub clue_count: Option<i32>,
    pub countdown: Option<i32>,
    pub defense: i32,
    pub evolved: bool,
    pub max_defense: i32,
    #[serde(rename = "super")]
    pub super_evolved: bool,
    pub traits: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub vars: Option<BTreeMap<String, i32>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub granted: Option<Vec<String>>,
}

fn multiset(cards: &[crate::state::CardInstance]) -> BTreeMap<String, u32> {
    let mut m = BTreeMap::new();
    for c in cards {
        *m.entry(c.card.as_str()).or_insert(0) += 1;
    }
    m
}

/// Earth Sigil's glossary `cantBeDestroyedByAbilities` stays on the card and
/// instance; CanonicalState still lists only `aura`, matching the old engine.
fn field_trait_tags(c: &crate::state::CardInstance) -> Vec<String> {
    let mut t = c.traits.snapshot_tags();
    if c.is_earth_sigil() {
        t.retain(|s| s != "cantBeDestroyedByAbilities");
    }
    t
}

/// Runtime grants only: instance trigger tags minus the printed card's tags.
/// Omitted when empty — `docs/trace-format.md` Conventions.
fn granted_tags(c: &crate::state::CardInstance) -> Option<Vec<String>> {
    let mut tags: std::collections::BTreeSet<String> = c
        .granted
        .iter()
        .map(|a| a.snapshot_tag().to_string())
        .collect();
    for printed in &c.statics.printed_tags {
        tags.remove(printed);
    }
    if tags.is_empty() {
        None
    } else {
        Some(tags.into_iter().collect())
    }
}

fn vars_map(v: &BTreeMap<VarKey, i32>) -> Option<BTreeMap<String, i32>> {
    if v.is_empty() {
        return None;
    }
    let mut m = BTreeMap::new();
    for (k, n) in v {
        if *n == 0 {
            continue;
        }
        let key = match k {
            VarKey::X => "X",
            VarKey::Y => "Y",
            VarKey::Z => "Z",
        };
        m.insert(key.into(), *n);
    }
    if m.is_empty() {
        None
    } else {
        Some(m)
    }
}

fn snap_player(
    p: &PlayerState,
    track_engage_history: bool,
    track_leader_damage_this_turn: bool,
) -> CanonicalPlayer {
    let mut field: [Option<CanonicalField>; FIELD_SIZE] = Default::default();
    for (i, slot) in p.field.iter().enumerate() {
        field[i] = slot.as_ref().map(|c| CanonicalField {
            attack: c.attack,
            attacks_left: c.flags.attacks_left,
            can_attack: can_attack_now(c, p.pp_max >= 7),
            card: c.card.as_str(),
            clue_count: if c.is_clue() && c.clue_count > 0 {
                Some(c.clue_count)
            } else {
                None
            },
            countdown: c.countdown,
            defense: c.defense,
            evolved: c.evolved,
            max_defense: c.max_defense,
            super_evolved: c.super_evolved,
            traits: field_trait_tags(c),
            vars: vars_map(&c.vars),
            granted: granted_tags(c),
        });
    }
    let hand = p
        .hand
        .iter()
        .map(|c| CanonicalHand {
            card: c.card.as_str(),
            cost: c.cost,
            vars: vars_map(&c.vars),
            skybound: if c.skybound != 0 {
                Some(c.skybound)
            } else {
                None
            },
        })
        .collect();
    let (engaged_amulet_this_turn, engaged_clue_amulet_this_turn) = if track_engage_history {
        (
            Some(p.engaged_amulet_this_turn),
            Some(p.engaged_clue_amulet_this_turn),
        )
    } else {
        (None, None)
    };
    let leader_taken_damage_this_turn = if track_leader_damage_this_turn {
        Some(p.leader_taken_damage_this_turn)
    } else {
        None
    };
    CanonicalPlayer {
        banished: multiset(&p.banished),
        cemetery: multiset(&p.cemetery),
        combo: p.combo,
        crests: p
            .crests
            .iter()
            .map(|c| CanonicalCrest {
                countdown: c.countdown,
                id: c.id.clone(),
            })
            .collect(),
        deck: multiset(&p.deck),
        earth: p.earth,
        engaged_amulet_this_turn,
        engaged_clue_amulet_this_turn,
        ep: p.ep,
        evolves_used: p.evolves_used,
        faith: p.faith,
        field,
        hand,
        leader_defense: p.leader_defense,
        leader_max: p.leader_max,
        leader_taken_damage_this_turn,
        pp: p.pp,
        pp_bonus: i32::from(p.bonus_pp.active),
        pp_max: p.pp_max,
        rally: p.rally,
        sep: p.sep,
        shadows: p.shadows,
    }
}

fn can_attack_now(c: &crate::state::CardInstance, overflow: bool) -> bool {
    if c.kind != crate::card::CardKind::Follower {
        return false;
    }
    if c.flags.attacks_left <= 0 {
        return false;
    }
    if c.traits.cant_attack_followers == Some(true) && c.traits.cant_attack_leader == Some(true) {
        return false;
    }
    if c.traits.cant_attack_unless_overflow == Some(true) && !overflow {
        return false;
    }
    if c.flags.summoning_sick && !c.is_storm() && !c.is_rush() && !c.evolved {
        return false;
    }
    true
}

fn phase_str(p: &Phase) -> String {
    match p {
        Phase::Mulligan { .. } => "mulligan".into(),
        Phase::Main | Phase::Combat => "main".into(),
        Phase::Choice { .. } => "choice".into(),
        Phase::End => "end".into(),
        Phase::Terminal => "terminal".into(),
    }
}

pub fn snapshot(state: &State) -> CanonicalState {
    CanonicalState {
        active: state.active.as_str().into(),
        phase: phase_str(&state.phase),
        players: CanonicalPlayers {
            a: snap_player(
                &state.players[0],
                state.track_engage_history,
                state.track_leader_damage_this_turn,
            ),
            b: snap_player(
                &state.players[1],
                state.track_engage_history,
                state.track_leader_damage_this_turn,
            ),
        },
        turn: state.turn,
        winner: state.winner.map(|w| w.as_str().to_string()),
    }
}

pub fn snapshot_json(state: &State) -> serde_json::Value {
    let v = serde_json::to_value(snapshot(state)).expect("canonical state");
    sort_json(v)
}

pub fn hash(state: &State) -> u64 {
    let snap = snapshot(state);
    let mut w = Fnv1aWriter(0xcbf2_9ce4_8422_2325);
    serde_json::to_writer(&mut w, &SortedState::of(&snap)).expect("canonical json");
    w.0
}

/// Folded 128-bit multiply: one step per 8 bytes.
struct IdHash(u64);

impl IdHash {
    #[inline]
    fn put(&mut self, x: u64) {
        let m =
            u128::from(self.0 ^ x ^ 0x9E37_79B9_7F4A_7C15) * u128::from(0xD6E8_FEB8_6659_FD93u64);
        self.0 = (m as u64) ^ ((m >> 64) as u64) ^ x.rotate_left(32);
    }
    #[inline]
    fn two(&mut self, a: i32, b: i32) {
        self.put(u64::from(a as u32) | (u64::from(b as u32) << 32));
    }
    fn text(&mut self, s: &str) {
        self.put(s.len() as u64);
        for c in s.as_bytes().chunks(8) {
            let mut b = [0u8; 8];
            b[..c.len()].copy_from_slice(c);
            self.put(u64::from_le_bytes(b));
        }
    }
}

#[inline]
fn card_mix(card: u32) -> u64 {
    let mut z = u64::from(card).wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ 0x5851_F42D_4C95_7F2D;
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

/// Order-free: a pile counts as a multiset of cards.
#[inline]
fn pile_id(cards: &[crate::state::CardInstance]) -> u64 {
    cards.iter().fold(cards.len() as u64, |a, c| {
        a.wrapping_add(card_mix(c.card.0))
    })
}

fn vars_id(h: &mut IdHash, v: &BTreeMap<VarKey, i32>) {
    for (k, n) in v {
        if *n != 0 {
            h.two(*k as i32 + 1, *n);
        }
    }
    h.put(u64::MAX);
}

fn field_id(h: &mut IdHash, c: &crate::state::CardInstance, overflow: bool) {
    let t = &c.traits;
    let mut bits = 0u64;
    for (i, b) in [
        t.ambush,
        t.aura,
        t.bane,
        t.barrier,
        t.cant_attack_followers,
        t.cant_attack_leader,
        t.cant_be_played,
        t.drain,
        t.ignores_ward,
        t.intimidate,
        t.rush,
        t.storm,
        t.ward,
    ]
    .into_iter()
    .enumerate()
    {
        bits |= u64::from(b == Some(true)) << i;
    }
    bits |= u64::from(t.cant_be_destroyed_by_abilities == Some(true) && !c.is_earth_sigil()) << 13;
    bits |= u64::from(can_attack_now(c, overflow)) << 14;
    bits |= u64::from(c.evolved) << 15;
    bits |= u64::from(c.super_evolved) << 16;
    bits |= u64::from(c.countdown.is_some()) << 17;
    bits |= u64::from(t.only_selectable == Some(true)) << 18;
    bits |= u64::from(t.cant_attack_unless_overflow == Some(true)) << 19;
    h.put(u64::from(c.card.0) | (bits << 32));
    h.two(c.attack, c.defense);
    h.two(c.max_defense, c.flags.attacks_left);
    h.two(
        c.countdown.unwrap_or(0),
        if c.is_clue() && c.clue_count > 0 {
            c.clue_count
        } else {
            0
        },
    );
    vars_id(h, &c.vars);
    if !c.granted.is_empty() {
        if let Some(tags) = granted_tags(c) {
            for t in &tags {
                h.text(t);
            }
        }
    }
    h.put(u64::MAX - 1);
}

fn player_id(
    h: &mut IdHash,
    p: &PlayerState,
    track_engage_history: bool,
    track_leader_damage_this_turn: bool,
) {
    h.put(pile_id(&p.banished));
    h.put(pile_id(&p.cemetery));
    h.put(pile_id(&p.deck));
    h.two(p.combo, p.earth);
    h.two(p.ep, p.evolves_used);
    h.two(p.faith, p.leader_defense);
    h.two(p.leader_max, p.pp);
    h.two(i32::from(p.bonus_pp.active), p.pp_max);
    h.two(p.rally, p.sep);
    h.two(p.shadows, p.crests.len() as i32);
    if track_engage_history {
        h.two(
            i32::from(p.engaged_amulet_this_turn),
            i32::from(p.engaged_clue_amulet_this_turn),
        );
    }
    if track_leader_damage_this_turn {
        h.two(i32::from(p.leader_taken_damage_this_turn), 0);
    }
    for c in p.crests.iter() {
        h.two(c.countdown.unwrap_or(0), i32::from(c.countdown.is_some()));
        h.text(&c.id);
    }
    for slot in p.field.iter() {
        match slot {
            Some(c) => field_id(h, c, p.pp_max >= 7),
            None => h.put(7),
        }
    }
    h.put(p.hand.len() as u64);
    for c in p.hand.iter() {
        h.two(c.card.0 as i32, c.cost);
        h.two(c.skybound, 0);
        vars_id(h, &c.vars);
    }
}

/// Equality key of the snapshot: equal exactly when [`hash`] is equal (up to 64-bit collisions), without building
/// the snapshot or its JSON. Identity only, never a seed.
pub fn public_id(state: &State) -> u64 {
    let mut h = IdHash(0x1234_5678_9ABC_DEF1);
    let phase = match &state.phase {
        Phase::Mulligan { .. } => 1u64,
        Phase::Main | Phase::Combat => 2,
        Phase::Choice { .. } => 3,
        Phase::End => 4,
        Phase::Terminal => 5,
    };
    let winner = state.winner.map_or(0u64, |w| 1 + w as u64);
    h.put(state.active as u64 | (phase << 8) | (winner << 16) | (u64::from(state.turn) << 32));
    h.put(u64::from(state.track_engage_history));
    for p in &state.players {
        player_id(
            &mut h,
            p,
            state.track_engage_history,
            state.track_leader_damage_this_turn,
        );
    }
    h.0
}

/// The old route, kept to check [`hash`] against: `serde_json::Value`, sorted, serialized, then FNV-1a.
pub fn hash_via_value(state: &State) -> u64 {
    let json = snapshot_json(state);
    let bytes = serde_json::to_vec(&json).expect("canonical json");
    fnv1a64(&bytes)
}

/// FNV-1a 64 as an `io::Write` sink: the same value as `fnv1a64` of everything written.
struct Fnv1aWriter(u64);

impl std::io::Write for Fnv1aWriter {
    #[inline]
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        let mut h = self.0;
        for &b in buf {
            h ^= b as u64;
            h = h.wrapping_mul(0x0100_0000_01b3);
        }
        self.0 = h;
        Ok(buf.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

// `snapshot_json` turns every struct into a map, and serde_json's maps are sorted by key, so the bytes `hash` covers
// have every object's keys in byte order. These views serialize a `CanonicalState` with their fields declared in that
// order, which gives the same bytes without building the `Value` tree. `CanonicalState`, `CanonicalPlayers`,
// `CanonicalPlayer` and `CanonicalCrest` already declare their fields sorted; `CanonicalHand` and `CanonicalField`
// do not, so they get their own view.
#[derive(Serialize)]
struct SortedState<'a> {
    active: &'a str,
    phase: &'a str,
    players: SortedPlayers<'a>,
    turn: u32,
    winner: &'a Option<String>,
}

#[derive(Serialize)]
struct SortedPlayers<'a> {
    a: SortedPlayer<'a>,
    b: SortedPlayer<'a>,
}

#[derive(Serialize)]
struct SortedPlayer<'a> {
    banished: &'a BTreeMap<String, u32>,
    cemetery: &'a BTreeMap<String, u32>,
    combo: i32,
    crests: &'a [CanonicalCrest],
    deck: &'a BTreeMap<String, u32>,
    earth: i32,
    #[serde(skip_serializing_if = "Option::is_none")]
    engaged_amulet_this_turn: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    engaged_clue_amulet_this_turn: Option<bool>,
    ep: i32,
    evolves_used: i32,
    faith: i32,
    field: [Option<SortedField<'a>>; 5],
    hand: Vec<SortedHand<'a>>,
    leader_defense: i32,
    leader_max: i32,
    #[serde(skip_serializing_if = "Option::is_none")]
    leader_taken_damage_this_turn: Option<bool>,
    pp: i32,
    pp_bonus: i32,
    pp_max: i32,
    rally: i32,
    sep: i32,
    shadows: i32,
}

#[derive(Serialize)]
struct SortedHand<'a> {
    card: &'a str,
    cost: i32,
    #[serde(skip_serializing_if = "Option::is_none")]
    skybound: Option<i32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    vars: Option<&'a BTreeMap<String, i32>>,
}

#[derive(Serialize)]
struct SortedField<'a> {
    attack: i32,
    attacks_left: i32,
    can_attack: bool,
    card: &'a str,
    #[serde(skip_serializing_if = "Option::is_none")]
    clue_count: Option<i32>,
    countdown: Option<i32>,
    defense: i32,
    evolved: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    granted: Option<&'a Vec<String>>,
    max_defense: i32,
    #[serde(rename = "super")]
    super_evolved: bool,
    traits: &'a [String],
    #[serde(skip_serializing_if = "Option::is_none")]
    vars: Option<&'a BTreeMap<String, i32>>,
}

impl<'a> SortedState<'a> {
    fn of(s: &'a CanonicalState) -> Self {
        SortedState {
            active: &s.active,
            phase: &s.phase,
            players: SortedPlayers {
                a: SortedPlayer::of(&s.players.a),
                b: SortedPlayer::of(&s.players.b),
            },
            turn: s.turn,
            winner: &s.winner,
        }
    }
}

impl<'a> SortedPlayer<'a> {
    fn of(p: &'a CanonicalPlayer) -> Self {
        let mut field: [Option<SortedField<'a>>; 5] = Default::default();
        for (i, slot) in p.field.iter().enumerate() {
            field[i] = slot.as_ref().map(|f| SortedField {
                attack: f.attack,
                attacks_left: f.attacks_left,
                can_attack: f.can_attack,
                card: &f.card,
                clue_count: f.clue_count,
                countdown: f.countdown,
                defense: f.defense,
                evolved: f.evolved,
                granted: f.granted.as_ref(),
                max_defense: f.max_defense,
                super_evolved: f.super_evolved,
                traits: &f.traits,
                vars: f.vars.as_ref(),
            });
        }
        SortedPlayer {
            banished: &p.banished,
            cemetery: &p.cemetery,
            combo: p.combo,
            crests: &p.crests,
            deck: &p.deck,
            earth: p.earth,
            engaged_amulet_this_turn: p.engaged_amulet_this_turn,
            engaged_clue_amulet_this_turn: p.engaged_clue_amulet_this_turn,
            ep: p.ep,
            evolves_used: p.evolves_used,
            faith: p.faith,
            field,
            hand: p
                .hand
                .iter()
                .map(|h| SortedHand {
                    card: &h.card,
                    cost: h.cost,
                    skybound: h.skybound,
                    vars: h.vars.as_ref(),
                })
                .collect(),
            leader_defense: p.leader_defense,
            leader_max: p.leader_max,
            leader_taken_damage_this_turn: p.leader_taken_damage_this_turn,
            pp: p.pp,
            pp_bonus: p.pp_bonus,
            pp_max: p.pp_max,
            rally: p.rally,
            sep: p.sep,
            shadows: p.shadows,
        }
    }
}

pub fn card_id_key(id: CardId) -> String {
    id.as_str()
}

pub fn player_letter(p: PlayerId) -> &'static str {
    p.as_str()
}

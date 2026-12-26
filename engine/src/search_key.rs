//! Search key: FNV-1a 64 (`search_key`) or xxh3 (`search_key_id`) over a
//! hand-rolled canonical walk of `State` except the RNG. Stable across
//! runs of the same binary. `search_key_id` is an identity key only.

use crate::card::{Ability, CardId, Effect, Traits, TriggerTag, Until, VarKey};
use crate::shared::CanonicalBytes;
use crate::state::{
    BoundRef, CardInstance, ChoiceNode, CrestInstance, DestroyedRecord, InstanceFlags, LeaderMod,
    PendingChoice, PendingKind, PendingPlayChoices, Phase, PlayCapture, PlayCapturedTarget,
    PlayPickState, PlayPickStep, PlayerState, QueuedTrigger, SourceRef, State, TargetOpt,
    TempTraitGrant, WorkFrame,
};

/// Stream the same canonical bytes as the old concatenated walk, excluding `State.rng`.
fn write_canonical(w: &mut Writer, state: &State) {
    w.u8(state.active as u8);
    w.u8(state.first as u8);
    w.u32(state.turn);
    match state.winner {
        Some(p) => {
            w.u8(1);
            w.u8(p as u8);
        }
        None => w.u8(0),
    }
    hash_phase(w, &state.phase);
    w.u64(state.step_counter);
    w.u32(state.next_instance);
    w.u32(state.crest_order);
    // Emitted only while non-empty (identity: empty ≡ absent from the key).
    if !state.crest_step2_lost.is_empty() {
        w.u32(state.crest_step2_lost.len() as u32);
        for (who, c) in &state.crest_step2_lost {
            w.u8(*who as u8);
            hash_crest(w, c);
        }
    }
    w.bool(state.suppress_last_words);
    match state.pending_play_rally {
        Some(p) => {
            w.u8(1);
            w.u8(p as u8);
        }
        None => w.u8(0),
    }
    match &state.deferred_play_rx {
        Some(rx) => {
            w.u8(1);
            w.u32(rx.len() as u32);
            for q in rx {
                hash_queued(w, state, q);
            }
        }
        None => w.u8(0),
    }
    match &state.play_picks {
        Some(picks) => {
            w.u8(1);
            hash_play_picks(w, picks);
        }
        None => w.u8(0),
    }
    match &state.pending_play_choices {
        Some(p) => {
            w.u8(1);
            hash_pending_play_choices(w, state, p);
        }
        None => w.u8(0),
    }
    hash_opt_target(w, state.event_subject.as_ref());
    w.u32(state.invoked_ids.len() as u32);
    for id in &state.invoked_ids {
        w.card(*id);
    }
    match state.event_base_cost {
        Some(n) => {
            w.u8(1);
            w.i32(n);
        }
        None => w.u8(0),
    }
    match state.event_inst_id {
        Some(n) => {
            w.u8(1);
            w.u32(n);
        }
        None => w.u8(0),
    }
    w.bool(state.attack_target_is_leader);
    w.bool(state.bind_append);
    w.bool(state.attacking_follower);
    hash_opt_target(w, state.combat_opposing.as_ref());
    hash_opt_target(w, state.combat_attacker.as_ref());
    match state.combat_defender_id {
        Some(n) => {
            w.u8(1);
            w.u32(n);
        }
        None => w.u8(0),
    }
    for p in &state.players {
        hash_player(w, p, state.track_engage_history);
    }
    w.u32(state.picks.len() as u32);
    for pick in &state.picks {
        w.debug(pick);
    }
    w.u32(state.pending_work.len() as u32);
    for frame in &state.pending_work {
        hash_work(w, state, frame);
    }
    w.u32(state.queue.len() as u32);
    for q in &state.queue {
        hash_queued(w, state, q);
    }
    w.u32(state.bindings.len() as u32);
    for (k, refs) in &state.bindings {
        w.str(k);
        w.u32(refs.len() as u32);
        for r in refs {
            hash_bound(w, r);
        }
    }
}

/// FNV-1a 64 of every field that can change the future, excluding `State.rng`.
pub fn search_key(state: &State) -> u64 {
    let mut w = Writer::fnv();
    write_canonical(&mut w, state);
    w.fnv
}

/// xxh3 64 of the same canonical walk as [`search_key`]. Identity only
/// (line repetition and transposition); not a seed.
pub fn search_key_id(state: &State) -> u64 {
    let mut w = Writer::xxh();
    write_canonical(&mut w, state);
    w.xxh.expect("xxh writer").digest()
}

/// Key for forced_lethal's cycle check and transposition set: the public snapshot hash at a quiescent state,
/// plus the in-flight state everywhere else.
pub fn lethal_key(state: &State) -> u64 {
    lethal_key_with(state, crate::snapshot::hash(state))
}

pub(crate) fn lethal_key_with(state: &State, public: u64) -> u64 {
    if is_lethal_quiescent(state) {
        return public;
    }
    let mut w = Writer::fnv();
    w.u64(public);
    w.u8(state.active as u8);
    w.u8(state.first as u8);
    w.u32(state.turn);
    match state.winner {
        Some(p) => {
            w.u8(1);
            w.u8(p as u8);
        }
        None => w.u8(0),
    }
    hash_phase_lethal(&mut w, &state.phase);
    w.bool(state.suppress_last_words);
    match state.pending_play_rally {
        Some(p) => {
            w.u8(1);
            w.u8(p as u8);
        }
        None => w.u8(0),
    }
    match &state.deferred_play_rx {
        Some(rx) => {
            w.u8(1);
            w.u32(rx.len() as u32);
            for q in rx {
                hash_queued(&mut w, state, q);
            }
        }
        None => w.u8(0),
    }
    match &state.play_picks {
        Some(picks) => {
            w.u8(1);
            hash_play_picks(&mut w, picks);
        }
        None => w.u8(0),
    }
    match &state.pending_play_choices {
        Some(p) => {
            w.u8(1);
            hash_pending_play_choices(&mut w, state, p);
        }
        None => w.u8(0),
    }
    hash_opt_target(&mut w, state.event_subject.as_ref());
    w.u32(state.invoked_ids.len() as u32);
    for id in &state.invoked_ids {
        w.card(*id);
    }
    match state.event_base_cost {
        Some(n) => {
            w.u8(1);
            w.i32(n);
        }
        None => w.u8(0),
    }
    match state.event_inst_id {
        Some(n) => {
            w.u8(1);
            w.u32(n);
        }
        None => w.u8(0),
    }
    w.bool(state.attack_target_is_leader);
    w.bool(state.bind_append);
    w.bool(state.attacking_follower);
    hash_opt_target(&mut w, state.combat_opposing.as_ref());
    hash_opt_target(&mut w, state.combat_attacker.as_ref());
    match state.combat_defender_id {
        Some(n) => {
            w.u8(1);
            w.u32(n);
        }
        None => w.u8(0),
    }
    w.u32(state.pending_work.len() as u32);
    for frame in &state.pending_work {
        hash_work(&mut w, state, frame);
    }
    w.u32(state.queue.len() as u32);
    for q in &state.queue {
        hash_queued(&mut w, state, q);
    }
    w.u32(state.bindings.len() as u32);
    for (k, refs) in &state.bindings {
        w.str(k);
        w.u32(refs.len() as u32);
        for r in refs {
            hash_bound(&mut w, r);
        }
    }
    w.fnv
}

fn is_lethal_quiescent(state: &State) -> bool {
    matches!(state.phase, Phase::Main)
        && state.pending_work.is_empty()
        && state.queue.is_empty()
        && state.play_picks.is_none()
        && state.pending_play_choices.is_none()
        && state.deferred_play_rx.is_none()
        && state.pending_play_rally.is_none()
}

fn hash_phase_lethal(w: &mut Writer, phase: &Phase) {
    match phase {
        Phase::Choice { player, node } => {
            let node = match node {
                ChoiceNode::Modes {
                    options,
                    pending,
                    picked,
                } => {
                    let mut picked = picked.clone();
                    picked.sort_unstable();
                    ChoiceNode::Modes {
                        options: options.clone(),
                        pending: pending.clone(),
                        picked,
                    }
                }
                ChoiceNode::FusePartners {
                    host,
                    options,
                    picked,
                } => {
                    let mut picked = picked.clone();
                    picked.sort_unstable();
                    ChoiceNode::FusePartners {
                        host: *host,
                        options: options.clone(),
                        picked,
                    }
                }
                other => other.clone(),
            };
            w.u8(3);
            w.u8(*player as u8);
            hash_choice(w, &node);
        }
        other => hash_phase(w, other),
    }
}

struct Writer {
    /// Zone-memo builder only. Empty while hashing a whole state.
    buf: Vec<u8>,
    fnv: u64,
    xxh: Option<xxhash_rust::xxh3::Xxh3>,
    hashing: bool,
    want_fnv: bool,
    /// Length-prefixed json/debug payload while hashing.
    scratch: Vec<u8>,
}

impl Writer {
    const FNV_OFFSET: u64 = 0xcbf2_9ce4_8422_2325;
    const FNV_PRIME: u64 = 0x0100_0000_01b3;

    fn fnv() -> Self {
        Self {
            buf: Vec::new(),
            fnv: Self::FNV_OFFSET,
            xxh: None,
            hashing: true,
            want_fnv: true,
            scratch: Vec::new(),
        }
    }

    fn xxh() -> Self {
        Self {
            buf: Vec::new(),
            fnv: Self::FNV_OFFSET,
            xxh: Some(xxhash_rust::xxh3::Xxh3::new()),
            hashing: true,
            want_fnv: false,
            scratch: Vec::new(),
        }
    }

    fn write(&mut self, b: &[u8]) {
        if self.hashing {
            if self.want_fnv {
                let mut h = self.fnv;
                for &x in b {
                    h ^= x as u64;
                    h = h.wrapping_mul(Self::FNV_PRIME);
                }
                self.fnv = h;
            }
            if let Some(xxh) = self.xxh.as_mut() {
                xxh.update(b);
            }
        } else {
            self.buf.extend_from_slice(b);
        }
    }

    fn u8(&mut self, v: u8) {
        self.write(&[v]);
    }
    fn bool(&mut self, v: bool) {
        self.write(&[u8::from(v)]);
    }
    fn u32(&mut self, v: u32) {
        self.write(&v.to_le_bytes());
    }
    fn i32(&mut self, v: i32) {
        self.write(&v.to_le_bytes());
    }
    fn u64(&mut self, v: u64) {
        self.write(&v.to_le_bytes());
    }
    fn str(&mut self, s: &str) {
        self.u32(s.len() as u32);
        self.write(s.as_bytes());
    }
    fn card(&mut self, id: CardId) {
        self.u32(id.0);
    }
    /// The same bytes as `self.bytes(&serde_json::to_vec(v).unwrap_or_default())`, without the temporary `Vec`.
    fn json<T: serde::Serialize + ?Sized>(&mut self, v: &T) {
        if !self.hashing {
            let at = self.buf.len();
            self.buf.extend_from_slice(&[0; 4]);
            if serde_json::to_writer(&mut self.buf, v).is_err() {
                self.buf.truncate(at + 4);
            }
            let n = (self.buf.len() - at - 4) as u32;
            self.buf[at..at + 4].copy_from_slice(&n.to_le_bytes());
            return;
        }
        self.scratch.clear();
        if serde_json::to_writer(&mut self.scratch, v).is_err() {
            self.scratch.clear();
        }
        let n = self.scratch.len() as u32;
        let payload = std::mem::take(&mut self.scratch);
        self.u32(n);
        self.write(&payload);
        self.scratch = payload;
        self.scratch.clear();
    }
    fn raw(&mut self, b: &[u8]) {
        self.write(b);
    }
    fn with_capacity(n: usize) -> Self {
        Self {
            buf: Vec::with_capacity(n),
            fnv: Self::FNV_OFFSET,
            xxh: None,
            hashing: false,
            want_fnv: false,
            scratch: Vec::new(),
        }
    }
    /// The same bytes as `self.bytes(format!("{v:?}").as_bytes())`, without the temporary `String`.
    fn debug<T: std::fmt::Debug + ?Sized>(&mut self, v: &T) {
        use std::io::Write as _;
        if !self.hashing {
            let at = self.buf.len();
            self.buf.extend_from_slice(&[0; 4]);
            write!(self.buf, "{v:?}").expect("write to Vec");
            let n = (self.buf.len() - at - 4) as u32;
            self.buf[at..at + 4].copy_from_slice(&n.to_le_bytes());
            return;
        }
        self.scratch.clear();
        write!(self.scratch, "{v:?}").expect("write to Vec");
        let n = self.scratch.len() as u32;
        let payload = std::mem::take(&mut self.scratch);
        self.u32(n);
        self.write(&payload);
        self.scratch = payload;
        self.scratch.clear();
    }
}

fn hash_phase(w: &mut Writer, phase: &Phase) {
    match phase {
        Phase::Mulligan { player } => {
            w.u8(0);
            w.u8(*player as u8);
        }
        Phase::Main => w.u8(1),
        Phase::Combat => w.u8(2),
        Phase::Choice { player, node } => {
            w.u8(3);
            w.u8(*player as u8);
            hash_choice(w, node);
        }
        Phase::End => w.u8(4),
        Phase::Terminal => w.u8(5),
    }
}

fn hash_choice(w: &mut Writer, node: &ChoiceNode) {
    match node {
        ChoiceNode::Targets { options, pending } => {
            w.u8(0);
            w.u32(options.len() as u32);
            for o in options {
                hash_target(w, o);
            }
            hash_pending(w, pending);
        }
        ChoiceNode::Modes {
            options,
            pending,
            picked,
        } => {
            w.u8(1);
            w.u32(options.len() as u32);
            for o in options {
                w.u8(*o);
            }
            hash_pending(w, pending);
            w.u32(picked.len() as u32);
            for p in picked {
                w.u8(*p);
            }
        }
        ChoiceNode::Cards { options, pending } => {
            w.u8(2);
            w.u32(options.len() as u32);
            for o in options {
                w.card(*o);
            }
            hash_pending(w, pending);
        }
        ChoiceNode::FusePartners {
            host,
            options,
            picked,
        } => {
            w.u8(3);
            w.u8(*host);
            w.u32(options.len() as u32);
            for o in options {
                w.u8(*o);
            }
            w.u32(picked.len() as u32);
            for p in picked {
                w.u8(*p);
            }
        }
        ChoiceNode::MultiPick {
            options,
            picked,
            pending,
        } => {
            w.u8(4);
            w.u32(options.len() as u32);
            for o in options {
                hash_target(w, o);
            }
            w.u32(picked.len() as u32);
            for p in picked {
                w.u8(*p);
            }
            hash_pending(w, pending);
        }
    }
}

fn hash_pending(w: &mut Writer, p: &PendingChoice) {
    w.u8(match p.kind {
        PendingKind::PlaySelect => 0,
        PendingKind::EffectSelect => 1,
        PendingKind::ModeSelect => 2,
        PendingKind::DiscardSelect => 3,
        PendingKind::EvolveSelect => 4,
    });
    w.u8(p.remaining);
}

fn hash_target(w: &mut Writer, t: &TargetOpt) {
    match t {
        TargetOpt::Slot { player, slot } => {
            w.u8(0);
            w.u8(*player as u8);
            w.u8(*slot);
        }
        TargetOpt::Leader { player } => {
            w.u8(1);
            w.u8(*player as u8);
        }
        TargetOpt::Hand { player, pos } => {
            w.u8(2);
            w.u8(*player as u8);
            w.u8(*pos);
        }
        TargetOpt::Deck { player, id } => {
            w.u8(3);
            w.u8(*player as u8);
            w.u32(*id);
        }
        TargetOpt::Card(id) => {
            w.u8(4);
            w.card(*id);
        }
        TargetOpt::Mode(m) => {
            w.u8(5);
            w.u8(*m);
        }
    }
}

fn hash_opt_target(w: &mut Writer, t: Option<&TargetOpt>) {
    match t {
        Some(t) => {
            w.u8(1);
            hash_target(w, t);
        }
        None => w.u8(0),
    }
}

fn hash_player(w: &mut Writer, p: &PlayerState, track_engage_history: bool) {
    w.i32(p.leader_defense);
    w.i32(p.leader_max);
    w.i32(p.pp);
    w.i32(p.pp_max);
    w.bool(p.bonus_pp.early_charge);
    w.bool(p.bonus_pp.late_charge);
    w.bool(p.bonus_pp.active);
    w.bool(p.bonus_pp.locked);
    w.i32(p.ep);
    w.i32(p.sep);
    w.i32(p.evolves_used);
    w.bool(p.evolved_this_turn);
    w.i32(p.shadows);
    w.i32(p.combo);
    w.i32(p.earth);
    match p.earth_slot {
        Some(s) => {
            w.u8(1);
            w.u8(s);
        }
        None => w.u8(0),
    }
    w.i32(p.faith);
    w.i32(p.rally);
    w.raw(p.leader_mods.canonical());
    w.raw(p.crests.canonical());
    w.raw(p.hand.canonical());
    w.raw(p.field.canonical());
    w.raw(p.deck.canonical());
    w.raw(p.cemetery.canonical());
    w.raw(p.banished.canonical());
    w.raw(p.destroyed_history.canonical());
    w.raw(p.played_this_turn.canonical());
    w.raw(p.played_base_costs_this_match.canonical());
    w.bool(p.attacked_leader_this_turn);
    w.bool(p.attacked_leader_last_turn);
    w.u32(p.turns_taken);
    w.bool(p.is_second);
    w.raw(p.enter_counts.canonical());
    w.raw(p.starting_deck.canonical());
    w.raw(p.public_removals.canonical());
    w.raw(p.public_hand_additions.canonical());
    // Only when this game can read Engage history (else Set-10-free identity).
    // When tracking, always emit both bools so true/false distinguish.
    if track_engage_history {
        w.u8(1);
        w.bool(p.engaged_amulet_this_turn);
        w.bool(p.engaged_clue_amulet_this_turn);
    }
}

// Each zone's part of the walk: its length, then each element, exactly as `hash_player` wrote them inline. A
// `Memo` zone keeps these bytes until the zone changes.
impl CanonicalBytes for Vec<CardInstance> {
    fn canonical_bytes(&self) -> Vec<u8> {
        let mut w = Writer::with_capacity(16 + 160 * self.len());
        w.u32(self.len() as u32);
        for c in self {
            hash_inst(&mut w, c);
        }
        w.buf
    }
}

impl CanonicalBytes for [Option<CardInstance>; crate::state::FIELD_SIZE] {
    fn canonical_bytes(&self) -> Vec<u8> {
        let mut w = Writer::with_capacity(8 + 180 * crate::state::FIELD_SIZE);
        for slot in self {
            match slot {
                Some(c) => {
                    w.u8(1);
                    hash_inst(&mut w, c);
                }
                None => w.u8(0),
            }
        }
        w.buf
    }
}

impl CanonicalBytes for Vec<CardId> {
    fn canonical_bytes(&self) -> Vec<u8> {
        let mut w = Writer::with_capacity(4 + 4 * self.len());
        w.u32(self.len() as u32);
        for id in self {
            w.card(*id);
        }
        w.buf
    }
}

impl CanonicalBytes for Vec<i32> {
    fn canonical_bytes(&self) -> Vec<u8> {
        let mut w = Writer::with_capacity(4 + 4 * self.len());
        w.u32(self.len() as u32);
        for n in self {
            w.i32(*n);
        }
        w.buf
    }
}

impl CanonicalBytes for Vec<LeaderMod> {
    fn canonical_bytes(&self) -> Vec<u8> {
        let mut w = Writer::with_capacity(64);
        w.u32(self.len() as u32);
        for m in self {
            hash_leader_mod(&mut w, m);
        }
        w.buf
    }
}

impl CanonicalBytes for Vec<CrestInstance> {
    fn canonical_bytes(&self) -> Vec<u8> {
        let mut w = Writer::with_capacity(64);
        w.u32(self.len() as u32);
        for c in self {
            hash_crest(&mut w, c);
        }
        w.buf
    }
}

impl CanonicalBytes for Vec<DestroyedRecord> {
    fn canonical_bytes(&self) -> Vec<u8> {
        let mut w = Writer::with_capacity(4 + 16 * self.len());
        w.u32(self.len() as u32);
        for d in self {
            hash_destroyed(&mut w, d);
        }
        w.buf
    }
}

impl CanonicalBytes for std::collections::BTreeMap<CardId, i32> {
    fn canonical_bytes(&self) -> Vec<u8> {
        let mut w = Writer::with_capacity(4 + 8 * self.len());
        w.u32(self.len() as u32);
        for (id, n) in self {
            w.card(*id);
            w.i32(*n);
        }
        w.buf
    }
}

fn hash_leader_mod(w: &mut Writer, m: &LeaderMod) {
    match m.max_defense {
        Some(n) => {
            w.u8(1);
            w.i32(n);
        }
        None => w.u8(0),
    }
    match m.damage_cap {
        Some(n) => {
            w.u8(1);
            w.i32(n);
        }
        None => w.u8(0),
    }
    w.i32(m.damage_taken_bonus);
    match m.until {
        Some(Until::EndOfTurn) => w.u8(1),
        Some(Until::EndOfOpponentTurn) => w.u8(2),
        None => w.u8(0),
    }
}

fn hash_crest(w: &mut Writer, c: &CrestInstance) {
    w.str(&c.id);
    match c.countdown {
        Some(n) => {
            w.u8(1);
            w.i32(n);
        }
        None => w.u8(0),
    }
    w.bool(c.faith);
    w.u32(c.once_used.len() as u32);
    for t in &c.once_used {
        hash_tag(w, *t);
    }
    w.u32(c.granted_order);
    w.u32(c.granted.len() as u32);
    for a in &c.granted {
        hash_ability(w, a);
    }
    w.u32(c.choose_used.len() as u32);
    for i in &c.choose_used {
        w.u8(*i);
    }
    // Trailing optional: omit at default so pre-sequence crest states stay
    // bit-identical (identity golden / hard rule).
    if c.sequence_index != 0 {
        w.u8(1);
        w.u32(c.sequence_index);
    }
}

fn hash_destroyed(w: &mut Writer, d: &DestroyedRecord) {
    w.card(d.card);
    w.i32(d.base_cost);
    w.u8(d.kind as u8);
    w.u8(d.owner as u8);
    w.bool(d.from_field);
}

fn hash_inst(w: &mut Writer, c: &CardInstance) {
    w.u32(c.id);
    hash_inst_content(w, c);
}

/// Copies of one card that differ in nothing: same cost, stats, abilities and counters (E54).
pub(crate) fn same_content(a: &CardInstance, b: &CardInstance) -> bool {
    let bytes = |c: &CardInstance| {
        let mut w = Writer::with_capacity(256);
        hash_inst_content(&mut w, c);
        w.buf
    };
    a.card == b.card && bytes(a) == bytes(b)
}

fn hash_inst_content(w: &mut Writer, c: &CardInstance) {
    w.card(c.card);
    w.i32(c.cost);
    w.i32(c.base_cost);
    w.i32(c.attack);
    w.i32(c.defense);
    w.i32(c.max_defense);
    w.bool(c.evolved);
    w.bool(c.super_evolved);
    hash_traits(w, &c.traits);
    w.u32(c.granted.len() as u32);
    for a in &c.granted {
        hash_ability(w, a);
    }
    w.u8(c.granted_whens);
    w.u32(c.statics.printed_tags.len() as u32);
    for t in &c.statics.printed_tags {
        w.str(t);
    }
    hash_flags(w, &c.flags);
    w.u32(c.vars.len() as u32);
    for (k, n) in &c.vars {
        w.u8(match k {
            VarKey::X => 0,
            VarKey::Y => 1,
            VarKey::Z => 2,
        });
        w.i32(*n);
    }
    w.i32(c.skybound);
    match c.countdown {
        Some(n) => {
            w.u8(1);
            w.i32(n);
        }
        None => w.u8(0),
    }
    w.i32(c.spellboost_count);
    w.u8(c.kind as u8);
    w.u8(c.class as u8);
    w.u32(c.statics.tribes.len() as u32);
    for t in &c.statics.tribes {
        w.debug(t);
    }
    w.str(&c.statics.name);
    w.u32(c.once_used.len() as u32);
    for t in &c.once_used {
        hash_tag(w, *t);
    }
    w.u32(c.sequence_index);
    w.u32(c.temp_traits.len() as u32);
    for g in &c.temp_traits {
        hash_temp(w, g);
    }
    w.u32(c.choose_used.len() as u32);
    for i in &c.choose_used {
        w.u8(*i);
    }
    // Trailing optional: emit nothing at the default so pre-Clue states
    // keep a bit-identical walk.
    if c.clue_count != 0 {
        w.u8(1);
        w.i32(c.clue_count);
    }
}

fn hash_temp(w: &mut Writer, g: &TempTraitGrant) {
    hash_traits(w, &g.traits);
    w.u8(match g.until {
        Until::EndOfTurn => 0,
        Until::EndOfOpponentTurn => 1,
    });
    w.u8(g.caster as u8);
}

fn hash_flags(w: &mut Writer, f: &InstanceFlags) {
    w.bool(f.was_fused);
    w.u32(f.fused_kinds.len() as u32);
    for id in &f.fused_kinds {
        w.card(*id);
    }
    w.bool(f.ambush_active);
    w.bool(f.summoning_sick);
    w.bool(f.attacked_this_turn);
    w.i32(f.attacks_left);
    w.bool(f.engaged_this_turn);
    w.bool(f.fused_this_turn);
    w.i32(f.eot_attack);
    w.i32(f.eot_defense);
    match f.eot_cost {
        Some(n) => {
            w.u8(1);
            w.i32(n);
        }
        None => w.u8(0),
    }
    w.bool(f.enhanced);
    w.u32(f.temp_traits.len() as u32);
    for (until, traits, caster) in &f.temp_traits {
        w.u8(match until {
            Until::EndOfTurn => 0,
            Until::EndOfOpponentTurn => 1,
        });
        hash_traits(w, traits);
        w.u8(*caster as u8);
    }
}

fn hash_traits(w: &mut Writer, t: &Traits) {
    w.json(t);
}

fn hash_ability(w: &mut Writer, a: &Ability) {
    w.json(a);
}

fn hash_tag(w: &mut Writer, t: TriggerTag) {
    w.u8(t as u8);
}

fn hash_work(w: &mut Writer, state: &State, frame: &WorkFrame) {
    w.json(&work_tag(frame));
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
            w.u8(*controller as u8);
            hash_source(w, state, source);
            w.u32(effects.len() as u32);
            for e in effects {
                w.json(e);
            }
            w.u32(*index as u32);
            hash_opt_target(w, subject.as_ref());
            match subject_id {
                Some(id) => {
                    w.u8(1);
                    w.u32(*id);
                }
                None => w.u8(0),
            }
            w.bool(*e40);
        }
        WorkFrame::Aftermath(a) => {
            hash_debug_omitting_add_to_hand_player_none(w, a);
        }
    }
}

fn work_tag(frame: &WorkFrame) -> u8 {
    match frame {
        WorkFrame::Effects { .. } => 0,
        WorkFrame::Aftermath(_) => 1,
    }
}

fn hash_queued(w: &mut Writer, state: &State, q: &QueuedTrigger) {
    w.u8(q.category);
    w.u32(q.entry);
    w.u8(q.printed_order);
    w.u8(q.controller as u8);
    hash_source(w, state, &q.source);
    hash_tag(w, q.tag);
    w.u32(q.effects.len() as u32);
    for e in &q.effects {
        w.json(e);
    }
    hash_opt_target(w, q.subject.as_ref());
    match q.subject_id {
        Some(id) => {
            w.u8(1);
            w.u32(id);
        }
        None => w.u8(0),
    }
}

fn hash_source(w: &mut Writer, state: &State, s: &SourceRef) {
    match s {
        SourceRef::Field { player, id } => {
            w.u8(0);
            w.u8(*player as u8);
            w.u32(*id);
        }
        SourceRef::Hand { player, id } => {
            w.u8(1);
            w.u8(*player as u8);
            w.u32(*id);
        }
        SourceRef::Crest {
            player,
            granted_order,
        } => {
            // Identity: while the crest is on the board, write its current
            // position (same bytes as the old index-keyed SourceRef).
            w.u8(2);
            w.u8(*player as u8);
            if let Some(i) = state
                .player(*player)
                .crests
                .iter()
                .position(|c| c.granted_order == *granted_order)
            {
                w.u32(i as u32);
            } else if state
                .crest_step2_lost
                .iter()
                .any(|(p, c)| *p == *player && c.granted_order == *granted_order)
            {
                // Step-2-lost only: marker so search keys diverge when a SoT
                // crest is retained past Countdown 0.
                w.u32(0x8000_0000 | granted_order);
            } else {
                // Absent (e.g. Last Words after expire_crest): same as main's
                // `index: 0`.
                w.u32(0);
            }
        }
        SourceRef::Spell { player, card } => {
            w.u8(3);
            w.u8(*player as u8);
            w.card(*card);
        }
        SourceRef::Leader { player } => {
            w.u8(4);
            w.u8(*player as u8);
        }
    }
}

fn hash_play_captured(w: &mut Writer, t: &PlayCapturedTarget) {
    match t {
        PlayCapturedTarget::Field { player, id } => {
            w.u8(0);
            w.u8(*player as u8);
            w.u32(*id);
        }
        PlayCapturedTarget::Hand { player, id } => {
            w.u8(1);
            w.u8(*player as u8);
            w.u32(*id);
        }
        PlayCapturedTarget::Leader { player } => {
            w.u8(2);
            w.u8(*player as u8);
        }
        PlayCapturedTarget::Deck { player, id } => {
            w.u8(3);
            w.u8(*player as u8);
            w.u32(*id);
        }
        PlayCapturedTarget::Card(c) => {
            w.u8(4);
            w.card(*c);
        }
        PlayCapturedTarget::Mode(m) => {
            w.u8(5);
            w.u8(*m);
        }
    }
}

fn hash_play_picks(w: &mut Writer, picks: &PlayPickState) {
    w.u32(picks.cursor as u32);
    w.u32(picks.captures.len() as u32);
    for cap in &picks.captures {
        match cap {
            PlayCapture::Target(t) => {
                w.u8(0);
                hash_play_captured(w, t);
            }
            PlayCapture::Targets(ts) => {
                w.u8(2);
                w.u32(ts.len() as u32);
                for t in ts {
                    hash_play_captured(w, t);
                }
            }
            PlayCapture::Modes(idxs) => {
                w.u8(1);
                w.u32(idxs.len() as u32);
                for i in idxs {
                    w.u8(*i);
                }
            }
        }
    }
    w.u32(picks.partial_targets.len() as u32);
    for t in &picks.partial_targets {
        hash_play_captured(w, t);
    }
}

fn hash_pending_play_choices(w: &mut Writer, state: &State, p: &PendingPlayChoices) {
    // `played_id` and `body_insert_idx` are not hashed: `source`
    // already distinguishes Spell vs Field and the played instance id; plays only
    // happen at quiescence with empty `pending_work`, so `body_insert_idx` is 0.
    w.u32(p.step_idx as u32);
    w.u8(p.controller as u8);
    hash_source(w, state, &p.source);
    w.u32(p.deferred_rx.len() as u32);
    for q in &p.deferred_rx {
        hash_queued(w, state, q);
    }
    w.u32(p.steps.len() as u32);
    for step in &p.steps {
        match step {
            PlayPickStep::Target(e) | PlayPickStep::Mode(e) => {
                hash_play_pick_effect(w, e);
            }
        }
    }
}

/// `PlayPickStep` (and Aftermath that Debug-walks queued effects) hash via
/// `fmt::Debug`. `AddToHand.player` must not appear at `None` or Depths of the
/// Eld Axe `90074320` — a `Seq` whose nested `addToHand` has `pick: choose` —
/// moves the search key. Strip it from every `AddToHand { … }` block, including
/// nested ones; leave `Draw.player: None` (historical) alone.
fn hash_play_pick_effect(w: &mut Writer, e: &Effect) {
    hash_debug_omitting_add_to_hand_player_none(w, e);
}

fn hash_debug_omitting_add_to_hand_player_none<T: std::fmt::Debug + ?Sized>(w: &mut Writer, v: &T) {
    let raw = format!("{v:?}");
    let stripped = omit_add_to_hand_player_none(&raw);
    w.str(&stripped);
}

fn omit_add_to_hand_player_none(s: &str) -> String {
    const START: &str = "AddToHand {";
    const TRAIL: &str = ", player: None";
    let mut out = String::with_capacity(s.len());
    let mut i = 0;
    while let Some(rel) = s[i..].find(START) {
        let start = i + rel;
        out.push_str(&s[i..start]);
        let open = start + START.len() - 1;
        let Some(close) = matching_debug_brace(s, open) else {
            out.push_str(&s[start..]);
            return out;
        };
        let block = &s[start..=close];
        if let Some(head) = block
            .strip_suffix('}')
            .map(str::trim_end)
            .and_then(|b| b.strip_suffix(TRAIL))
        {
            out.push_str(head.trim_end());
            out.push_str(" }");
        } else {
            out.push_str(block);
        }
        i = close + 1;
    }
    out.push_str(&s[i..]);
    out
}

fn matching_debug_brace(s: &str, open: usize) -> Option<usize> {
    let bytes = s.as_bytes();
    let mut depth = 0usize;
    let mut in_str = false;
    let mut k = open;
    while k < bytes.len() {
        let c = bytes[k];
        if in_str {
            if c == b'\\' {
                k = k.saturating_add(2);
                continue;
            }
            if c == b'"' {
                in_str = false;
            }
            k += 1;
            continue;
        }
        match c {
            b'"' => in_str = true,
            b'{' => depth += 1,
            b'}' => {
                depth = depth.saturating_sub(1);
                if depth == 0 {
                    return Some(k);
                }
            }
            _ => {}
        }
        k += 1;
    }
    None
}

fn hash_bound(w: &mut Writer, r: &BoundRef) {
    match r {
        BoundRef::Field {
            player,
            id,
            card,
            kind,
        } => {
            w.u8(0);
            w.u8(*player as u8);
            w.u32(*id);
            w.card(*card);
            w.u8(*kind as u8);
        }
        BoundRef::Leader { player } => {
            w.u8(1);
            w.u8(*player as u8);
        }
        BoundRef::Hand { player, id } => {
            w.u8(2);
            w.u8(*player as u8);
            w.u32(*id);
        }
        BoundRef::Deck { player, id } => {
            w.u8(3);
            w.u8(*player as u8);
            w.u32(*id);
        }
        BoundRef::Card(id) => {
            w.u8(4);
            w.card(*id);
        }
    }
}

#[cfg(test)]
mod omit_player_none_tests {
    use super::omit_add_to_hand_player_none;

    #[test]
    fn strips_nested_add_to_hand_keeps_draw() {
        let seq = "Seq { printed: None, as_bind: None, when: None, effects: [AddToHand { printed: None, as_bind: Some(\"c\"), when: None, card: Named(\"90074320\"), count: Const(1), player: None }, Draw { printed: None, as_bind: None, when: None, count: Const(1), filter: None, distinct_names: None, player: None }] }";
        let got = omit_add_to_hand_player_none(seq);
        assert!(
            !got.contains("AddToHand { printed: None, as_bind: Some(\"c\"), when: None, card: Named(\"90074320\"), count: Const(1), player: None }"),
            "AddToHand.player None must drop: {got}"
        );
        assert!(
            got.contains("AddToHand { printed: None, as_bind: Some(\"c\"), when: None, card: Named(\"90074320\"), count: Const(1) }"),
            "AddToHand without player: {got}"
        );
        assert!(
            got.contains("Draw { printed: None, as_bind: None, when: None, count: Const(1), filter: None, distinct_names: None, player: None }"),
            "Draw.player None stays: {got}"
        );
    }

    #[test]
    fn keeps_add_to_hand_player_some() {
        let s = "AddToHand { printed: None, as_bind: None, when: None, card: Named(\"11121110\"), count: Const(1), player: Some(Opponent) }";
        assert_eq!(omit_add_to_hand_player_none(s), s);
    }
}

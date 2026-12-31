//! Shared test harness. Not a `#[cfg(test)]` unit; integration tests `mod common`.
#![allow(dead_code)]

pub mod decide;
pub mod identity;

use std::path::{Path, PathBuf};

use arena_engine::{
    apply, legal_actions, new_game, Action, CardDb, CardId, CardInstance, First, GameConfig, Phase,
    PlayerId, State,
};

pub fn crate_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

pub fn repo_root() -> PathBuf {
    crate_dir().parent().unwrap().to_path_buf()
}

/// Absolute path to the committed `h0-linear-v1` leaf (pre-v2 default).
pub fn h0_linear_v1_path() -> String {
    crate_dir()
        .join("models/h0-linear-v1.json")
        .display()
        .to_string()
}

/// Absolute path to the committed `h0-linear-v2` leaf (pre-v3 default).
pub fn h0_linear_v2_path() -> String {
    crate_dir()
        .join("models/h0-linear-v2.json")
        .display()
        .to_string()
}

/// Absolute path to the committed `h0-linear-v3` leaf (encoding-2 stacking base;
/// pre-v4 default).
pub fn h0_linear_v3_path() -> String {
    crate_dir()
        .join("models/h0-linear-v3.json")
        .display()
        .to_string()
}

/// Absolute path to the committed `h0-linear-v4` leaf (built-in default).
pub fn h0_linear_v4_path() -> String {
    crate_dir()
        .join("models/h0-linear-v4.json")
        .display()
        .to_string()
}

/// Absolute path to the committed `mulligan-v1` table (pre-v2 built-in).
pub fn mulligan_v1_path() -> String {
    crate_dir()
        .join("models/mulligan-v1.json")
        .display()
        .to_string()
}

/// Pin opening keeps to `mulligan-v1` when the spec does not set `mull=`.
pub fn with_v1_mull(spec: &str) -> String {
    if spec.contains("mull=") {
        return spec.to_string();
    }
    if spec == "h0" {
        format!("h0:mull={}", mulligan_v1_path())
    } else if let Some(rest) = spec.strip_prefix("h0:") {
        format!("h0:mull={},{}", mulligan_v1_path(), rest)
    } else {
        spec.to_string()
    }
}

/// Append `net=<v3 path>` when the spec does not already set `net=`.
pub fn with_v3_net(spec: &str) -> String {
    if spec.contains("net=") || spec.contains("value=v0") || spec.contains("value=v1") {
        spec.to_string()
    } else if spec == "h0" {
        format!("h0:net={}", h0_linear_v3_path())
    } else if spec.starts_with("h0:") {
        format!("{spec},net={}", h0_linear_v3_path())
    } else {
        spec.to_string()
    }
}

/// Parse an [`arena_engine::H0`] pinned to the committed v3 leaf.
pub fn parse_h0_v3(spec: &str) -> arena_engine::H0 {
    match arena_engine::AnyPolicy::parse_spec(&with_v3_net(spec))
        .unwrap_or_else(|e| panic!("{spec}: {e}"))
    {
        arena_engine::AnyPolicy::H0(h) => h,
        other => panic!("{spec} parsed as {other:?}"),
    }
}

/// Append `net=<v2 path>` when the spec does not already set `net=`.
pub fn with_v2_net(spec: &str) -> String {
    if spec.contains("net=") || spec.contains("value=v0") || spec.contains("value=v1") {
        spec.to_string()
    } else if spec == "h0" {
        format!("h0:net={}", h0_linear_v2_path())
    } else if spec.starts_with("h0:") {
        format!("{spec},net={}", h0_linear_v2_path())
    } else {
        spec.to_string()
    }
}

/// Parse an [`arena_engine::H0`] pinned to the committed v2 leaf.
pub fn parse_h0_v2(spec: &str) -> arena_engine::H0 {
    match arena_engine::AnyPolicy::parse_spec(&with_v2_net(spec))
        .unwrap_or_else(|e| panic!("{spec}: {e}"))
    {
        arena_engine::AnyPolicy::H0(h) => h,
        other => panic!("{spec} parsed as {other:?}"),
    }
}

/// Append `net=<v1 path>` when the spec does not already set `net=`.
pub fn with_v1_net(spec: &str) -> String {
    if spec.contains("net=") || spec.contains("value=v0") || spec.contains("value=v1") {
        spec.to_string()
    } else if spec == "h0" {
        format!("h0:net={}", h0_linear_v1_path())
    } else if spec.starts_with("h0:") {
        format!("{spec},net={}", h0_linear_v1_path())
    } else {
        spec.to_string()
    }
}

/// Parse an [`arena_engine::H0`] pinned to the committed v1 leaf.
pub fn parse_h0_v1(spec: &str) -> arena_engine::H0 {
    match arena_engine::AnyPolicy::parse_spec(&with_v1_net(spec))
        .unwrap_or_else(|e| panic!("{spec}: {e}"))
    {
        arena_engine::AnyPolicy::H0(h) => h,
        other => panic!("{spec} parsed as {other:?}"),
    }
}

pub fn fixtures_dir() -> PathBuf {
    crate_dir().join("tests/fixtures")
}

pub fn load_db() -> CardDb {
    let mut db = CardDb::load(repo_root()).expect("CardDb");
    db.load_extra_dir(fixtures_dir().join("cards"))
        .expect("fixtures");
    db
}

/// Current pool plus recording-time overrides in `oracle/cards-as-recorded/`
/// for anything recorded before the 2026-09-29 balance patch. Use for oracle
/// traces and pre-patch fixture replays; generated games use [`load_db`].
/// Also loads the Earrings Engage as-recorded overlay (see
/// `fixtures/as-recorded/earrings-engage-noop/`).
pub fn load_recorded_db() -> CardDb {
    with_boundary_deaths_as_recorded(with_crest_turn_start_as_recorded(
        with_play_reactions_as_recorded(with_kukishiro_crest_as_recorded(
            with_earrings_engage_as_recorded({
                let mut db = load_db();
                db.load_replace_dir(repo_root().join("oracle/cards-as-recorded"))
                    .expect("recorded overlay");
                db
            }),
        )),
    ))
}

/// 2026-09-29 overlay ids — traces recorded *before* that patch. Do not load
/// them onto fixtures recorded afterwards (`set10_identity`).
const PRE_20260929_RECORDED: &[&str] = &[
    "10423110", "10633310", "10921110", "10922110", "10972310", "10973310", "10974110",
];

/// Overlay `oracle/cards-as-recorded/` except the 2026-09-29 pre-patch files.
/// Use for goldens recorded after 09-29 that still play a 2026-11-26 card
/// (Wolfraud in forest-pool, Rampaging Commander, …).
pub fn overlay_recorded_after_20260929(db: &mut CardDb) {
    let root = repo_root().join("oracle/cards-as-recorded");
    overlay_recorded_dir_skipping(db, &root, PRE_20260929_RECORDED);
}

fn overlay_recorded_dir_skipping(db: &mut CardDb, dir: &Path, skip: &[&str]) {
    if !dir.exists() {
        return;
    }
    let rd = std::fs::read_dir(dir).unwrap_or_else(|e| panic!("read {}: {e}", dir.display()));
    for ent in rd {
        let ent = ent.unwrap_or_else(|e| panic!("read {}: {e}", dir.display()));
        let path = ent.path();
        if path.is_dir() {
            overlay_recorded_dir_skipping(db, &path, skip);
            continue;
        }
        if path.extension().and_then(|s| s.to_str()) != Some("json") {
            continue;
        }
        let stem = path.file_stem().and_then(|s| s.to_str()).unwrap_or("");
        if skip.contains(&stem) {
            continue;
        }
        db.load_replace_file(&path)
            .unwrap_or_else(|e| panic!("overlay {}: {e}", path.display()));
    }
}

/// Recording-time play order before PR #172: every play reaction flushed before
/// the played body (E39). Used for `tkroll/fa-play-150-ply0086`,
/// `tkroll/fb-play-122-ply0064`, `h0_exact/meta_games.json` game 0, and
/// `load_recorded_db()` overlays — never new games.
pub fn with_play_reactions_as_recorded(db: CardDb) -> CardDb {
    let mut db = db;
    db.as_recorded.play_reactions_before_body = true;
    db
}

/// Recordings before the crest turn-start PR: crest Countdowns advanced before
/// crest start-of-turn triggers were queued (Slaus's crest fired twice). Used
/// with [`with_play_reactions_as_recorded`] for h0_exact pins / games and
/// [`load_recorded_db`] — never new games.
pub fn with_crest_turn_start_as_recorded(db: CardDb) -> CardDb {
    let mut db = db;
    db.as_recorded.crest_countdown_before_start_triggers = true;
    db
}

/// Recordings before E47: a follower killed by end-of-turn / start-of-turn
/// damage or −X/−X stayed on the field until after the turn passed. Used
/// with [`load_recorded_db`] — never new games.
pub fn with_boundary_deaths_as_recorded(db: CardDb) -> CardDb {
    let mut db = with_rules_before_2026_12_24(db);
    db.as_recorded.turn_passes_before_boundary_deaths = true;
    db
}

/// Recordings before E55 (26 December 2026): a draw of an id always took the
/// oldest copy. Goldens frozen between the 24 December review and E55 load
/// this switch alone — not [`with_rules_before_2026_12_24`].
pub fn with_oldest_copy_drawn(mut db: CardDb) -> CardDb {
    db.as_recorded.oldest_copy_drawn = true;
    db
}

/// Recordings before the rules review of 2026-12-24 (E48 to E54), with Mari's old filter. Every
/// recording older than E47 is older than the review, so [`with_boundary_deaths_as_recorded`]
/// includes it. Never new games.
pub fn with_rules_before_2026_12_24(db: CardDb) -> CardDb {
    let mut db = db;
    db.as_recorded.rules_before_2026_12_24 = true;
    db.as_recorded.oldest_copy_drawn = true;
    db.load_replace_dir(fixtures_dir().join("as-recorded/mari-evolved-filter"))
        .expect("mari as-recorded");
    db
}

/// Recording-time Kukishiro crest used `randomFrom` (deck pull). Chained by
/// [`load_recorded_db`] after the Earrings Engage overlay.
pub fn with_kukishiro_crest_as_recorded(db: CardDb) -> CardDb {
    let mut db = db;
    db.load_replace_dir(fixtures_dir().join("as-recorded/kukishiro-crest-from-deck"))
        .expect("kukishiro crest as-recorded");
    db
}

/// Recording-time Earrings Engage was a no-op (destroy only). Fixtures pinned at
/// those positions load this overlay on top of their usual db.
pub fn with_earrings_engage_as_recorded(db: CardDb) -> CardDb {
    let mut db = db;
    db.load_replace_dir(fixtures_dir().join("as-recorded/earrings-engage-noop"))
        .expect("earrings engage as-recorded");
    db
}

/// The bot's fingerprints pin the search, not the rules: they were made under the rules from before
/// the review of 2026-12-24 and stay on them.
pub fn load_pinned_rules_db() -> CardDb {
    with_rules_before_2026_12_24(load_db())
}

pub fn cid(s: &str) -> CardId {
    CardId::parse(s).unwrap_or_else(|| panic!("bad id {s}"))
}

pub fn pad_deck(ids: &[&str], n: usize) -> Vec<CardId> {
    let mut v: Vec<CardId> = ids.iter().map(|s| cid(s)).collect();
    let pad = cid("88001110");
    while v.len() < n {
        v.push(pad);
    }
    v
}

/// New game, both players keep their opening four, first player to act is A.
pub fn started(db: &CardDb, seed: u64) -> State {
    started_decks(db, seed, &["88001110"], &["88001110"])
}

pub fn started_decks(db: &CardDb, seed: u64, a: &[&str], b: &[&str]) -> State {
    let mut state = new_game(
        db,
        GameConfig {
            seed,
            deck_a: pad_deck(a, 40),
            deck_b: pad_deck(b, 40),
            first: First::A,
            opening_hands: None,
        },
    )
    .expect("new_game");
    apply(db, &mut state, Action::MulliganConfirm { swap: [false; 4] }).expect("mull A");
    apply(db, &mut state, Action::MulliganConfirm { swap: [false; 4] }).expect("mull B");
    assert!(matches!(state.phase, Phase::Main));
    state
}

pub fn give_pp(state: &mut State, who: PlayerId, pp: i32, pp_max: i32) {
    let p = state.player_mut(who);
    p.pp_max = pp_max;
    p.pp = pp;
}

pub fn put_hand(db: &CardDb, state: &mut State, who: PlayerId, id: &str) -> u8 {
    let card = db.card(cid(id)).expect("card");
    let inst = CardInstance::from_card(card, state.alloc_id());
    if state.player(who).hand.len() >= 9 {
        // same path as engine overflow — ruling 2026-08-10
        state.player_mut(who).shadows += 1;
        state.player_mut(who).cemetery.push(inst);
        return state.player(who).hand.len() as u8;
    }
    let pos = state.player(who).hand.len() as u8;
    state.player_mut(who).hand.push(inst);
    pos
}

pub fn put_field(db: &CardDb, state: &mut State, who: PlayerId, id: &str) -> u8 {
    let card = db.card(cid(id)).expect("card");
    let mut inst = CardInstance::from_card(card, state.alloc_id());
    inst.flags.summoning_sick = false;
    let slot = state.player(who).first_empty_slot().expect("field slot");
    if inst.is_earth_sigil() {
        state.player_mut(who).earth_slot = Some(slot);
        if state.player(who).earth == 0 {
            state.player_mut(who).earth = 1;
        }
    }
    if inst.is_clue() {
        inst.clue_count = 1;
    }
    state.player_mut(who).field[slot as usize] = Some(inst);
    slot
}

pub fn play(db: &CardDb, state: &mut State, hand: u8) {
    apply(db, state, Action::Play { hand }).unwrap_or_else(|e| panic!("play {hand}: {e}"));
}

pub fn play_id(db: &CardDb, state: &mut State, who: PlayerId, id: &str) {
    let h = put_hand(db, state, who, id);
    play(db, state, h);
}

pub fn end_turn(db: &CardDb, state: &mut State) {
    apply(db, state, Action::EndTurn).expect("end turn");
}

pub fn choose(db: &CardDb, state: &mut State, i: u8) {
    apply(db, state, Action::Choose(i)).unwrap_or_else(|e| panic!("choose {i}: {e}"));
}

pub fn confirm(db: &CardDb, state: &mut State) {
    apply(db, state, Action::Confirm).expect("confirm");
}

pub fn hand_has(state: &State, who: PlayerId, id: &str) -> bool {
    let id = cid(id);
    state.player(who).hand.iter().any(|c| c.card == id)
}

pub fn field_has(state: &State, who: PlayerId, id: &str) -> bool {
    let id = cid(id);
    state
        .player(who)
        .field
        .iter()
        .flatten()
        .any(|c| c.card == id)
}

pub fn field_count(state: &State, who: PlayerId) -> usize {
    state.player(who).field_count()
}

pub fn clear_hand(state: &mut State, who: PlayerId) {
    state.player_mut(who).hand.clear();
}

/// Advance `turns` full turns for `who` (EndTurn twice per increment of their count).
pub fn skip_to_player_turn(db: &CardDb, state: &mut State, who: PlayerId, turns: u32) {
    while state.player(who).turns_taken < turns || state.active != who {
        let legal = legal_actions(db, state);
        if legal.is_empty() {
            break;
        }
        if legal.iter().any(|a| matches!(a, Action::EndTurn)) {
            end_turn(db, state);
        } else if matches!(state.phase, Phase::Choice { .. }) {
            choose(db, state, 0);
        } else {
            apply(db, state, legal[0].clone()).ok();
        }
    }
}

/// Named, fixed state-corpus stems. Exactly `POOLS.json`'s `real` (7) plus
/// `synthetic` (9) — the sixteen decks that existed before PR #64, which
/// is the set every pinned number in this suite was calibrated on.
///
/// Why this is pinned: `collect_states` used to `std::fs::read_dir` every
/// `oracle/decks/*.json`. PR #64 added 17 meta decks, so the 200 mid-game
/// states were drawn from a 33-deck pool instead of 16. That moved
/// `max_legal_pairs` 80 → 76 and broke a guard in
/// `h0_alloc::fair_mechanism_200_midgame` (`MIN_SHARE(24) × max_pairs > 2000`
/// flipped from true to false; the assertion then demanded
/// `fair pairs_skipped == 0` where it was 5). A test that never mentioned
/// decks was retargeted by a data-file addition. Do not "simplify" this
/// back to a directory glob. Adding, renaming, or removing a deck file
/// must not change which decks these tests use.
pub const PINNED_CORPUS_STEMS: &[&str] = &[
    "abyss-p8rfn",
    "abyss-pool",
    "afnm-minatodao",
    "basic-forest",
    "basic-portal",
    "basic-rune",
    "dragon-pool",
    "elf-neanisu2",
    "forest-pool",
    "portal-pool",
    "ramp-37772",
    "ramp-claywies",
    "royal-nattui",
    "rune-mach15",
    "rune-pool",
    "sword-pool",
];

/// Paths of the pinned corpus. Independent of directory contents: extra
/// `*.json` files are ignored. A missing named stem fails loudly so a
/// deletion is caught as a deletion rather than silently shrinking the
/// corpus.
pub fn pinned_corpus_paths() -> Vec<PathBuf> {
    let dir = repo_root().join("oracle/decks");
    let mut missing = Vec::new();
    let mut paths = Vec::with_capacity(PINNED_CORPUS_STEMS.len());
    for stem in PINNED_CORPUS_STEMS {
        let path = dir.join(format!("{stem}.json"));
        if path.is_file() {
            paths.push(path);
        } else {
            missing.push(*stem);
        }
    }
    assert!(
        missing.is_empty(),
        "pinned corpus stem(s) missing from oracle/decks/: {missing:?} \
         — a deletion must fail as a deletion, not silently shrink the corpus"
    );
    paths.sort();
    paths
}

/// Load the pinned sixteen decks. Each stem must exist and be a ready
/// 40-card deck; a hole fails as a hole, not as a smaller pool.
pub fn load_pinned_corpus_decks(db: &CardDb) -> Vec<Vec<CardId>> {
    let paths = pinned_corpus_paths();
    let mut decks = Vec::with_capacity(paths.len());
    let mut bad = Vec::new();
    for path in &paths {
        let d = load_deck_file(path);
        if deck_ready(db, &d) && d.len() == 40 {
            decks.push(d);
        } else {
            bad.push(
                path.file_stem()
                    .map(|s| s.to_string_lossy().into_owned())
                    .unwrap_or_else(|| path.display().to_string()),
            );
        }
    }
    assert!(
        bad.is_empty(),
        "pinned corpus stem(s) not a ready 40-card deck: {bad:?}"
    );
    assert_eq!(
        decks.len(),
        PINNED_CORPUS_STEMS.len(),
        "pinned corpus must stay the sixteen pre-#64 decks"
    );
    decks
}

/// Same decks as [`load_pinned_corpus_decks`], ordered by card-id sequence
/// — the sort `collect_states` applied after the old directory glob.
pub fn load_pinned_corpus_decks_sorted(db: &CardDb) -> Vec<Vec<CardId>> {
    let mut decks = load_pinned_corpus_decks(db);
    decks.sort_by_key(|d| d.iter().map(|c| c.0).collect::<Vec<_>>());
    decks
}

pub fn load_deck_file(path: impl AsRef<Path>) -> Vec<CardId> {
    let p = path.as_ref();
    let p = if p.is_absolute() {
        p.to_path_buf()
    } else {
        repo_root().join(p)
    };
    let text = std::fs::read_to_string(&p).unwrap_or_else(|_| "{}".into());
    let map: std::collections::BTreeMap<String, u32> =
        serde_json::from_str(&text).unwrap_or_default();
    let mut ids = Vec::new();
    for (k, n) in map {
        if let Some(id) = CardId::parse(&k) {
            for _ in 0..n {
                ids.push(id);
            }
        }
    }
    ids
}

pub fn deck_ready(db: &CardDb, ids: &[CardId]) -> bool {
    ids.iter().all(|c| db.has_card(*c))
}

pub fn leader_def(state: &State, who: PlayerId) -> i32 {
    state.player(who).leader_defense
}

pub fn set_round(st: &mut State, who: PlayerId, n: u32) {
    st.player_mut(who).turns_taken = n;
    st.turn = n;
    give_pp(st, who, n as i32, n as i32);
}

pub fn drain_choice(db: &CardDb, st: &mut State) {
    while matches!(st.phase, Phase::Choice { .. }) {
        choose(db, st, 0);
    }
}

pub fn field_def(state: &State, who: PlayerId, id: &str) -> Option<i32> {
    let id = cid(id);
    state
        .player(who)
        .field
        .iter()
        .flatten()
        .find(|c| c.card == id)
        .map(|c| c.defense)
}

pub fn field_atk(state: &State, who: PlayerId, id: &str) -> Option<i32> {
    let id = cid(id);
    state
        .player(who)
        .field
        .iter()
        .flatten()
        .find(|c| c.card == id)
        .map(|c| c.attack)
}

pub fn put_deck(db: &CardDb, st: &mut State, who: PlayerId, id: &str) {
    let card = db.card(cid(id)).expect("card");
    let inst_id = st.alloc_id();
    let inst = CardInstance::from_card(card, inst_id);
    st.player_mut(who).deck.push(inst);
}

pub fn put_crest(st: &mut State, who: PlayerId, id: &str) {
    let order = st.crest_order;
    st.crest_order += 1;
    st.player_mut(who)
        .crests
        .push(arena_engine::state::CrestInstance {
            id: id.into(),
            countdown: None,
            faith: false,
            once_used: vec![],
            granted_order: order,
            granted: vec![],
            choose_used: Default::default(),
            sequence_index: 0,
        });
}

pub fn put_crest_cd(st: &mut State, who: PlayerId, id: &str, cd: i32) {
    let order = st.crest_order;
    st.crest_order += 1;
    let faith = id.starts_with("faith:");
    st.player_mut(who)
        .crests
        .push(arena_engine::state::CrestInstance {
            id: id.into(),
            countdown: Some(cd),
            faith,
            once_used: vec![],
            granted_order: order,
            granted: vec![],
            choose_used: Default::default(),
            sequence_index: 0,
        });
}

pub fn put_faith_crest(st: &mut State, who: PlayerId, id: &str, faith_value: i32) {
    let order = st.crest_order;
    st.crest_order += 1;
    st.player_mut(who)
        .crests
        .push(arena_engine::state::CrestInstance {
            id: id.into(),
            countdown: None,
            faith: true,
            once_used: vec![],
            granted_order: order,
            granted: vec![],
            choose_used: Default::default(),
            sequence_index: 0,
        });
    st.player_mut(who).faith = faith_value;
}

pub fn crest_ids(st: &State, who: PlayerId) -> Vec<String> {
    st.player(who).crests.iter().map(|c| c.id.clone()).collect()
}

pub fn replay_capture_actions(
    db: &CardDb,
    cap: &serde_json::Value,
    st: &mut State,
    from: usize,
    to: usize,
) -> Result<(), (usize, arena_engine::Illegal)> {
    use arena_engine::{apply_neutral, NeutralAction};
    use serde_json::Value;

    let actions = cap["actions"].as_array().expect("actions");
    for (i, step) in actions.iter().enumerate().skip(from).take(to - from) {
        if step.get("reseed").is_some() {
            st.reseed(step["reseed"].as_u64().expect("reseed"));
            continue;
        }
        let mut body = serde_json::Map::new();
        for (k, v) in step.as_object().expect("action object") {
            if k == "value" || k == "bot_value" {
                continue;
            }
            body.insert(k.clone(), v.clone());
        }
        let neu: NeutralAction = serde_json::from_value(Value::Object(body)).expect("action");
        if let Err(e) = apply_neutral(db, st, &neu) {
            return Err((i, e));
        }
    }
    Ok(())
}

pub fn replay_capture_to_ply(
    db: &CardDb,
    cap: &serde_json::Value,
    n: usize,
) -> Result<State, (usize, arena_engine::Illegal)> {
    use std::collections::BTreeMap;

    fn deck_from_json(v: &serde_json::Value) -> Vec<CardId> {
        let map = v.as_object().expect("deck object");
        let mut sorted = BTreeMap::new();
        for (id, n) in map {
            sorted.insert(id.clone(), n.as_u64().unwrap_or(0) as usize);
        }
        let mut out = Vec::new();
        for (id, count) in sorted {
            let cid = CardId::parse(&id).unwrap_or_else(|| panic!("bad id {id}"));
            out.extend(std::iter::repeat_n(cid, count));
        }
        out
    }

    let seed = cap["seed"]
        .as_u64()
        .or_else(|| cap["seed"].as_str().and_then(|s| s.parse().ok()))
        .expect("seed");
    let deck_a = deck_from_json(&cap["deckA"]);
    let deck_b = deck_from_json(&cap["deckB"]);
    let first = match cap.get("first").and_then(|v| v.as_str()) {
        Some("b") | Some("B") => First::B,
        Some("a") | Some("A") => First::A,
        _ => First::Coin,
    };
    let mut st = new_game(
        db,
        GameConfig {
            seed,
            deck_a,
            deck_b,
            first,
            opening_hands: None,
        },
    )
    .expect("new_game");
    replay_capture_actions(db, cap, &mut st, 0, n)?;
    Ok(st)
}

pub fn play_fresh(db: &CardDb, st: &mut State, who: PlayerId, id: &str) {
    clear_hand(st, who);
    give_pp(st, who, 10, 10);
    play_id(db, st, who, id);
    drain_choice(db, st);
}

/// Play `id` without discarding the rest of the hand (handHas / discard / spellboost).
pub fn play_keeping_hand(db: &CardDb, st: &mut State, who: PlayerId, id: &str, pp: i32) {
    give_pp(st, who, pp, pp.max(1));
    play_id(db, st, who, id);
    drain_choice(db, st);
}

/// Same grouping as the engine look: plans that hash equal in worlds 0..=3 collapse
/// to the first; a carried member keeps its steps and the carried flag.
pub fn merge_equivalent_action_plans(
    h: &arena_engine::H0,
    db: &CardDb,
    origin: &State,
    me: PlayerId,
    plan_seed: u64,
    plans: &[(Vec<arena_engine::Action>, bool)],
) -> (Vec<(Vec<arena_engine::Action>, bool)>, u32) {
    if plans.len() < 2 {
        return (plans.to_vec(), 0);
    }
    let worlds: Vec<State> = (0..4)
        .map(|w| {
            arena_engine::deal_plan_world(h, origin, me, plan_seed, w, None, false, None, None)
        })
        .collect();
    let keys: Vec<[u64; 4]> = plans
        .iter()
        .map(|(actions, _)| {
            let mut hs = [0u64; 4];
            for (w, src) in worlds.iter().enumerate() {
                let mut pos = src.clone();
                arena_engine::apply_plan(db, &mut pos, actions, me, false);
                hs[w] = arena_engine::hash(&pos);
            }
            hs
        })
        .collect();
    let n = plans.len();
    let mut used = vec![false; n];
    let mut keep = Vec::new();
    let mut merged = 0u32;
    for i in 0..n {
        if used[i] {
            continue;
        }
        let mut survivor = plans[i].clone();
        for j in i + 1..n {
            if used[j] || keys[j] != keys[i] {
                continue;
            }
            used[j] = true;
            merged += 1;
            if plans[j].1 {
                survivor.1 = true;
                survivor.0 = plans[j].0.clone();
            }
        }
        used[i] = true;
        keep.push(survivor);
    }
    (keep, merged)
}

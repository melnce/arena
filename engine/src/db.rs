//! `CardDb::load(root)` — every `cards/**/*.json` except the catalog, plus
//! the catalog for facts. `from_json` is the same path on in-memory text.

use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;

use crate::fxhash::{FxMap, FxSet};
use std::fs;
use std::path::{Path, PathBuf};

use crate::card::{
    Ability, AbilityZone, Card, CardId, CardOrCrest, CatalogRecord, Crest, EventName,
};
use crate::error::LoadError;
use crate::policy::NeedsTable;
use crate::support;

/// Recording-time rule overrides (test-only toggles; not part of game snapshots).
#[derive(Debug, Clone, Default)]
pub struct AsRecorded {
    /// Pre–PR-#172 recordings: every play reaction flushed before the played body (E39).
    pub play_reactions_before_body: bool,
    /// Recordings before the crest turn-start PR: crest Countdowns advanced
    /// before crest start-of-turn triggers were queued (Slaus's crest fired
    /// twice). With this on, `queue_turn_boundary` matches today's `main`.
    pub crest_countdown_before_start_triggers: bool,
    /// Recordings before the turn-boundary death PR (E47): lethal damage and
    /// −X/−X at a turn boundary left the body on the field until after the
    /// turn passed (start-of-turn abilities, the draw). Default `false` is
    /// the rulebook: deaths settle after the wave and before step 7 / 8.
    pub turn_passes_before_boundary_deaths: bool,
    /// Every rule as it was before the rules review of 2026-12-24 (E48 to E54): reactions resolved
    /// between two ops of an ability, deaths settled late, Strike deaths after combat damage, Last
    /// Words of Countdown cards out of order at the turn start, turn-boundary conditions read when
    /// the ability resolved, "can attack 2 times" added up without limit, "Super-Evolve:" set off
    /// by abilities, keywords left after "remove all abilities", hand selections that ignored the
    /// card kind.
    pub rules_before_2026_12_24: bool,
    /// Recordings from before E55 (26 December 2026): a draw of an id always took the oldest
    /// copy in the deck. Default `false` is every copy equally likely.
    pub oldest_copy_drawn: bool,
    /// Recordings from before E56 (27 December 2026): evolving was not "given + attack or defense",
    /// and a played spell counted its own shadow for its own Necromancy. `rules_before_2026_12_24`
    /// includes it.
    pub rules_before_2026_12_27: bool,
}

#[derive(Debug, Clone)]
pub struct CardDb {
    pub cards: BTreeMap<CardId, Arc<Card>>,
    /// The same cards by id, for lookups (rebuilt with the other indexes after every load).
    card_index: FxMap<CardId, Arc<Card>>,
    /// Cards for which `support::card_unsupported` is `Some` (rebuilt with `card_index`).
    unsupported_cards: FxSet<CardId>,
    pub crests: BTreeMap<String, Crest>,
    pub catalog: BTreeMap<String, CatalogRecord>,
    pub paths: BTreeMap<String, PathBuf>,
    /// Printed `When` abilities, keyed by `(event, zone)` → card ids.
    when_cards: FxMap<(EventName, AbilityZone), FxSet<CardId>>,
    /// Printed `When` abilities on crests, keyed by `(event, zone)` → crest ids.
    when_crests: FxMap<(EventName, AbilityZone), FxSet<String>>,
    /// Cards that print a start/end-of-turn ability in a given zone.
    /// `true` = startOfTurn, `false` = endOfTurn.
    boundary_cards: FxMap<(AbilityZone, bool), FxSet<CardId>>,
    /// Printed `on: static` with a non-empty `suppress`. Granted abilities
    /// cannot be static (`grantAbility.ability` has no static variant), so
    /// this set is complete for the board walk.
    static_cards: FxSet<CardId>,
    static_crests: FxSet<String>,
    /// State-free resource needs (Pay / Rally / Spellboost / Last Words).
    needs: NeedsTable,
    /// Cards whose printed text (abilities / modes) reads Engage history
    /// (`engagedAmuletThisTurn` / `engagedClueAmuletThisTurn`). Rebuilt with
    /// the other indexes after every load.
    reads_engage_history: FxSet<CardId>,
    /// Cards whose printed text reads `leaderTakenDamageThisTurn`.
    reads_leader_damage_this_turn: FxSet<CardId>,
    #[doc(hidden)]
    pub as_recorded: AsRecorded,
}

impl CardDb {
    fn empty() -> Self {
        CardDb {
            cards: BTreeMap::new(),
            card_index: HashMap::default(),
            unsupported_cards: FxSet::default(),
            crests: BTreeMap::new(),
            catalog: BTreeMap::new(),
            paths: BTreeMap::new(),
            when_cards: FxMap::default(),
            when_crests: FxMap::default(),
            boundary_cards: FxMap::default(),
            static_cards: FxSet::default(),
            static_crests: FxSet::default(),
            needs: NeedsTable::default(),
            reads_engage_history: FxSet::default(),
            reads_leader_damage_this_turn: FxSet::default(),
            as_recorded: AsRecorded::default(),
        }
    }

    /// Load authored cards and the official catalog from `root` on disk.
    /// Thin wrapper over [`CardDb::from_json`].
    pub fn load(root: impl AsRef<Path>) -> Result<Self, LoadError> {
        let root = root.as_ref();
        let mut entries = Vec::new();
        let catalog_path = root.join("cards/official/catalog.json");
        if catalog_path.exists() {
            entries.push(read_entry(&catalog_path)?);
        }
        let cards_root = root.join("cards");
        if cards_root.exists() {
            walk_json(&cards_root, &mut |path| {
                if path.file_name().and_then(|s| s.to_str()) == Some("catalog.json") {
                    return Ok(());
                }
                entries.push(read_entry(path)?);
                Ok(())
            })?;
        }
        Self::from_json(&entries)
    }

    /// Parse in-memory `(path-or-id label, JSON text)` pairs with the same
    /// validation as [`CardDb::load`]. A label whose file name is
    /// `catalog.json` is loaded as catalog facts; every other entry is a
    /// card or crest.
    pub fn from_json(entries: &[(String, String)]) -> Result<Self, LoadError> {
        let mut db = Self::empty();
        for (label, text) in entries {
            if is_catalog_label(label) {
                db.load_catalog_text(label, text)?;
            } else {
                db.load_text(label, text, false)?;
            }
        }
        db.rebuild_card_index();
        db.rebuild_when_index();
        db.rebuild_boundary_index();
        db.rebuild_static_index();
        db.rebuild_needs_index();
        db.rebuild_engage_history_index();
        db.rebuild_leader_damage_index();
        Ok(db)
    }

    /// Load extra authored files (engine fixtures) without touching `cards/`.
    /// IDs already present from `cards/**` are skipped so stand-in fixtures do
    /// not collide once RD's card pool lands on the same tree.
    pub fn load_extra_dir(&mut self, dir: impl AsRef<Path>) -> Result<(), LoadError> {
        let dir = dir.as_ref();
        if !dir.exists() {
            return Ok(());
        }
        walk_json(dir, &mut |path| self.load_file(path, true))?;
        self.rebuild_card_index();
        self.rebuild_when_index();
        self.rebuild_boundary_index();
        self.rebuild_static_index();
        self.rebuild_needs_index();
        self.rebuild_engage_history_index();
        self.rebuild_leader_damage_index();
        Ok(())
    }

    /// Load authored files that **replace** ids already present from `cards/**`.
    /// Used by the oracle gate to replay traces against recording-time card data.
    pub fn load_replace_dir(&mut self, dir: impl AsRef<Path>) -> Result<(), LoadError> {
        let dir = dir.as_ref();
        if !dir.exists() {
            return Ok(());
        }
        walk_json(dir, &mut |path| self.load_file_replace(path))?;
        self.rebuild_after_load();
        Ok(())
    }

    /// Replace one authored file (same rebuild as [`load_replace_dir`]).
    pub fn load_replace_file(&mut self, path: impl AsRef<Path>) -> Result<(), LoadError> {
        self.load_file_replace(path.as_ref())?;
        self.rebuild_after_load();
        Ok(())
    }

    fn rebuild_after_load(&mut self) {
        self.rebuild_card_index();
        self.rebuild_when_index();
        self.rebuild_boundary_index();
        self.rebuild_static_index();
        self.rebuild_needs_index();
        self.rebuild_engage_history_index();
        self.rebuild_leader_damage_index();
    }

    fn load_file(&mut self, path: &Path, skip_existing: bool) -> Result<(), LoadError> {
        let (label, text) = read_entry(path)?;
        self.load_text(&label, &text, skip_existing)
    }

    fn load_file_replace(&mut self, path: &Path) -> Result<(), LoadError> {
        let (label, text) = read_entry(path)?;
        self.load_text_replace(&label, &text)
    }

    fn load_catalog_text(&mut self, label: &str, text: &str) -> Result<(), LoadError> {
        let raw: serde_json::Map<String, serde_json::Value> =
            serde_json::from_str(text).map_err(|source| LoadError::Catalog {
                path: label.to_string(),
                source,
            })?;
        for (k, v) in raw {
            if k.len() == 8 && k.bytes().all(|b| b.is_ascii_digit()) {
                let rec: CatalogRecord =
                    serde_json::from_value(v).map_err(|source| LoadError::Catalog {
                        path: format!("{label}#{k}"),
                        source,
                    })?;
                self.catalog.insert(k, rec);
            }
        }
        Ok(())
    }

    fn load_text(&mut self, label: &str, text: &str, skip_existing: bool) -> Result<(), LoadError> {
        let parsed: CardOrCrest =
            serde_json::from_str(text).map_err(|source| LoadError::Parse {
                path: label.to_string(),
                source,
            })?;
        match parsed {
            CardOrCrest::Card(card) => {
                let id = card.id();
                let key = id.as_str();
                if let Some(prev) = self.paths.get(&key) {
                    if skip_existing {
                        return Ok(());
                    }
                    return Err(LoadError::Duplicate {
                        id: key,
                        first: prev.display().to_string(),
                        second: label.to_string(),
                    });
                }
                if let Some(name) = card.unbound_refs().into_iter().next() {
                    return Err(LoadError::UnboundRef {
                        card: key.clone(),
                        name,
                    });
                }
                if let Some(detail) = card.invalid_side_usage() {
                    return Err(LoadError::InvalidSide {
                        card: key.clone(),
                        detail,
                    });
                }
                self.paths.insert(key, PathBuf::from(label));
                self.cards.insert(id, Arc::new(card));
            }
            CardOrCrest::Crest(crest) => {
                let key = crest.id.clone();
                if let Some(prev) = self.paths.get(&key) {
                    if skip_existing {
                        return Ok(());
                    }
                    return Err(LoadError::Duplicate {
                        id: key,
                        first: prev.display().to_string(),
                        second: label.to_string(),
                    });
                }
                if let Some(name) = crest.unbound_refs().into_iter().next() {
                    return Err(LoadError::UnboundRef {
                        card: key.clone(),
                        name,
                    });
                }
                if let Some(detail) = crest.invalid_side_usage() {
                    return Err(LoadError::InvalidSide {
                        card: key.clone(),
                        detail,
                    });
                }
                self.paths.insert(key.clone(), PathBuf::from(label));
                self.crests.insert(key, crest);
            }
        }
        Ok(())
    }

    fn load_text_replace(&mut self, label: &str, text: &str) -> Result<(), LoadError> {
        let parsed: CardOrCrest =
            serde_json::from_str(text).map_err(|source| LoadError::Parse {
                path: label.to_string(),
                source,
            })?;
        match parsed {
            CardOrCrest::Card(card) => {
                let id = card.id();
                let key = id.as_str();
                if let Some(name) = card.unbound_refs().into_iter().next() {
                    return Err(LoadError::UnboundRef {
                        card: key.clone(),
                        name,
                    });
                }
                if let Some(detail) = card.invalid_side_usage() {
                    return Err(LoadError::InvalidSide {
                        card: key.clone(),
                        detail,
                    });
                }
                self.paths.insert(key, PathBuf::from(label));
                self.cards.insert(id, Arc::new(card));
            }
            CardOrCrest::Crest(crest) => {
                let key = crest.id.clone();
                if let Some(name) = crest.unbound_refs().into_iter().next() {
                    return Err(LoadError::UnboundRef {
                        card: key.clone(),
                        name,
                    });
                }
                if let Some(detail) = crest.invalid_side_usage() {
                    return Err(LoadError::InvalidSide {
                        card: key.clone(),
                        detail,
                    });
                }
                self.paths.insert(key.clone(), PathBuf::from(label));
                self.crests.insert(key, crest);
            }
        }
        Ok(())
    }

    pub fn card(&self, id: CardId) -> Result<&Card, LoadError> {
        match self.card_index.get(&id) {
            Some(card) => Ok(card),
            None => self
                .cards
                .get(&id)
                .map(|c| &**c)
                .ok_or(LoadError::MissingCard(id)),
        }
    }

    pub fn crest(&self, id: &str) -> Result<&Crest, LoadError> {
        self.crests
            .get(id)
            .ok_or_else(|| LoadError::MissingCrest(id.to_string()))
    }

    pub fn require_supported(&self, id: CardId) -> Result<&Card, LoadError> {
        let card = self.card(id)?;
        if let Some(u) = support::card_unsupported(card) {
            return Err(LoadError::Unsupported(u));
        }
        Ok(card)
    }

    pub fn has_card(&self, id: CardId) -> bool {
        self.cards.contains_key(&id)
    }

    /// Card ids that print a `When` for `(event, zone)`.
    pub fn card_has_when(&self, id: CardId, event: EventName, zone: AbilityZone) -> bool {
        self.when_cards
            .get(&(event, zone))
            .is_some_and(|set| set.contains(&id))
    }

    /// Crest ids that print a `When` for `(event, zone)`.
    pub fn crest_has_when(&self, id: &str, event: EventName, zone: AbilityZone) -> bool {
        self.when_crests
            .get(&(event, zone))
            .is_some_and(|set| set.contains(id))
    }

    /// Any printed card `When` for this `(event, zone)` — used to skip hand/deck.
    pub fn zone_has_when(&self, event: EventName, zone: AbilityZone) -> bool {
        self.when_cards
            .get(&(event, zone))
            .is_some_and(|set| !set.is_empty())
    }

    /// Any printed start/end-of-turn ability in `zone`. Skip deck/hand scans
    /// when the index is empty (Sandalphon's deck `startOfTurn` is the first
    /// deck-boundary card; decks without it cost nothing).
    pub fn zone_has_boundary(&self, zone: AbilityZone, start: bool) -> bool {
        self.boundary_cards
            .get(&(zone, start))
            .is_some_and(|set| !set.is_empty())
    }

    /// Printed `on: static` with a non-empty `suppress` on this card.
    #[inline]
    pub fn card_has_static_suppress(&self, id: CardId) -> bool {
        self.static_cards.contains(&id)
    }

    /// Printed `on: static` with a non-empty `suppress` on this crest.
    #[inline]
    pub fn crest_has_static_suppress(&self, id: &str) -> bool {
        self.static_crests.contains(id)
    }

    /// Any printed static-suppress card or crest is in the database.
    #[inline]
    pub fn has_any_static_suppress(&self) -> bool {
        !self.static_cards.is_empty() || !self.static_crests.is_empty()
    }

    /// Per-card economy needs (Pay / Rally / Spellboost / Last Words).
    #[inline]
    pub fn needs(&self) -> &NeedsTable {
        &self.needs
    }

    fn rebuild_card_index(&mut self) {
        self.card_index = self
            .cards
            .iter()
            .map(|(id, card)| (*id, Arc::clone(card)))
            .collect();
        self.unsupported_cards = self
            .cards
            .iter()
            .filter(|(_, card)| support::card_unsupported(card).is_some())
            .map(|(id, _)| *id)
            .collect();
    }

    /// `support::card_unsupported(db.card(id)?).is_some()`, by table.
    #[inline]
    pub fn card_is_unsupported(&self, id: CardId) -> bool {
        self.unsupported_cards.contains(&id)
    }

    fn rebuild_when_index(&mut self) {
        let mut when_cards: FxMap<(EventName, AbilityZone), FxSet<CardId>> = FxMap::default();
        let mut when_crests: FxMap<(EventName, AbilityZone), FxSet<String>> = FxMap::default();
        for (id, card) in &self.cards {
            index_when_abilities(card.abilities(), |event, zone| {
                when_cards.entry((event, zone)).or_default().insert(*id);
            });
        }
        for (id, crest) in &self.crests {
            index_when_abilities(crest.abilities(), |event, zone| {
                when_crests
                    .entry((event, zone))
                    .or_default()
                    .insert(id.clone());
            });
        }
        self.when_cards = when_cards;
        self.when_crests = when_crests;
    }

    fn rebuild_boundary_index(&mut self) {
        let mut boundary_cards: FxMap<(AbilityZone, bool), FxSet<CardId>> = FxMap::default();
        for (id, card) in &self.cards {
            for a in card.abilities() {
                let start = match a {
                    Ability::StartOfTurn { .. } => Some(true),
                    Ability::EndOfTurn { .. } => Some(false),
                    _ => None,
                };
                if let Some(start) = start {
                    boundary_cards
                        .entry((a.zone(), start))
                        .or_default()
                        .insert(*id);
                }
            }
        }
        self.boundary_cards = boundary_cards;
    }

    fn rebuild_static_index(&mut self) {
        let mut static_cards = FxSet::default();
        let mut static_crests = FxSet::default();
        for (id, card) in &self.cards {
            if card.abilities().iter().any(ability_has_static_suppress) {
                static_cards.insert(*id);
            }
        }
        for (id, crest) in &self.crests {
            if crest.abilities().iter().any(ability_has_static_suppress) {
                static_crests.insert(id.clone());
            }
        }
        self.static_cards = static_cards;
        self.static_crests = static_crests;
    }

    fn rebuild_needs_index(&mut self) {
        self.needs = NeedsTable::build(self);
    }

    fn rebuild_engage_history_index(&mut self) {
        let mut reads = FxSet::default();
        for (id, card) in &self.cards {
            if support::card_reads_engage_history(card) {
                reads.insert(*id);
            }
        }
        self.reads_engage_history = reads;
    }

    /// True when this card's printed text reads Engage history conditions.
    #[inline]
    pub fn card_reads_engage_history(&self, id: CardId) -> bool {
        self.reads_engage_history.contains(&id)
    }

    fn rebuild_leader_damage_index(&mut self) {
        let mut reads = FxSet::default();
        for (id, card) in &self.cards {
            if support::card_reads_leader_damage_this_turn(card) {
                reads.insert(*id);
            }
        }
        self.reads_leader_damage_this_turn = reads;
    }

    /// True when this card's printed text reads `leaderTakenDamageThisTurn`.
    #[inline]
    pub fn card_reads_leader_damage_this_turn(&self, id: CardId) -> bool {
        self.reads_leader_damage_this_turn.contains(&id)
    }
}

fn read_entry(path: &Path) -> Result<(String, String), LoadError> {
    let text = fs::read_to_string(path).map_err(|source| LoadError::Io {
        path: path.display().to_string(),
        source,
    })?;
    Ok((path.display().to_string(), text))
}

fn is_catalog_label(label: &str) -> bool {
    Path::new(label).file_name().and_then(|s| s.to_str()) == Some("catalog.json")
}

fn walk_json(
    dir: &Path,
    f: &mut impl FnMut(&Path) -> Result<(), LoadError>,
) -> Result<(), LoadError> {
    let mut stack = vec![dir.to_path_buf()];
    while let Some(cur) = stack.pop() {
        let rd = fs::read_dir(&cur).map_err(|source| LoadError::Io {
            path: cur.display().to_string(),
            source,
        })?;
        let mut ents: Vec<PathBuf> = rd.filter_map(|e| e.ok().map(|e| e.path())).collect();
        ents.sort();
        for p in ents {
            if p.is_dir() {
                if p.file_name().and_then(|s| s.to_str()) == Some("official") {
                    continue;
                }
                stack.push(p);
            } else if p.extension().and_then(|s| s.to_str()) == Some("json") {
                f(&p)?;
            }
        }
    }
    Ok(())
}

fn index_when_abilities(abilities: &[Ability], mut on_when: impl FnMut(EventName, AbilityZone)) {
    for a in abilities {
        if let Ability::When { event, .. } = a {
            on_when(*event, a.zone());
        }
    }
}

fn ability_has_static_suppress(a: &Ability) -> bool {
    matches!(
        a,
        Ability::Static { modifier, .. } if !modifier.suppress.is_empty()
    )
}

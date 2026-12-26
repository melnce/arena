//! Set 11 Forestcraft — Winterfest Wonders. Assert against printed text and
//! the set-11 readings in `rules/rulebook.md`, never against engine accidents.

use arena_engine::{apply, Action, AttackTarget, Phase, PlayerId, Slot};

mod common;
use common::*;

const FASHIONISTA: &str = "11111110";
const TREANT: &str = "11111120";
const PATH: &str = "11111310";
const PATH_CREST: &str = "crest:11111310";
const LEAF: &str = "11112110";
const REINDEER: &str = "11112120";
const LESSONS: &str = "11112310";
const LILY: &str = "11113110";
const DECK_TREE: &str = "11113310";
const RAYNE: &str = "11114110";
const RAYNE_CREST: &str = "crest:11114110";
const PIERCYE: &str = "11114120";
const FAIRY: &str = "90011110";
const FROSTY: &str = "90001120";
const KNIGHT: &str = "90001130";
const WILD: &str = "90001140";
const EVIDENCE: &str = "90001210";
const TANK: &str = "89500001";
const VANILLA: &str = "88001110";

const SET11_FOREST: &[&str] = &[
    FASHIONISTA,
    TREANT,
    PATH,
    LEAF,
    REINDEER,
    LESSONS,
    LILY,
    DECK_TREE,
    RAYNE,
    PIERCYE,
];

fn play_pp(db: &arena_engine::CardDb, st: &mut arena_engine::State, id: &str, pp: i32) {
    give_pp(st, st.active, pp, pp.max(10));
    let h = put_hand(db, st, st.active, id);
    play(db, st, h);
    while matches!(st.phase, Phase::Choice { .. }) {
        choose(db, st, 0);
    }
}

fn evolve_slot(db: &arena_engine::CardDb, st: &mut arena_engine::State, slot: u8, supered: bool) {
    let me = st.active;
    if supered {
        if st.player(me).turns_taken < 7 {
            set_round(st, me, 7);
        }
        st.player_mut(me).sep = st.player(me).sep.max(1);
    } else {
        if st.player(me).turns_taken < 5 {
            set_round(st, me, 5);
        }
        st.player_mut(me).ep = st.player(me).ep.max(1);
    }
    apply(
        db,
        st,
        Action::Evolve {
            slot: Slot(slot),
            super_evolve: supered,
        },
    )
    .expect("evolve");
    drain_choice(db, st);
}

fn count_id(st: &arena_engine::State, who: PlayerId, id: &str) -> usize {
    st.player(who)
        .field
        .iter()
        .flatten()
        .filter(|c| c.card.as_str() == id)
        .count()
}

fn slot_of(st: &arena_engine::State, who: PlayerId, id: &str) -> u8 {
    st.player(who)
        .field
        .iter()
        .enumerate()
        .find_map(|(i, s)| {
            s.as_ref()
                .filter(|c| c.card.as_str() == id)
                .map(|_| i as u8)
        })
        .unwrap_or_else(|| panic!("{id} on field"))
}

fn crest_cd(st: &arena_engine::State, who: PlayerId, id: &str) -> Option<i32> {
    st.player(who)
        .crests
        .iter()
        .find(|c| c.id == id)
        .and_then(|c| c.countdown)
}

fn has_crest(st: &arena_engine::State, who: PlayerId, id: &str) -> bool {
    st.player(who).crests.iter().any(|c| c.id == id)
}

#[test]
fn set11_forest_require_supported() {
    let db = load_db();
    for id in SET11_FOREST {
        db.require_supported(cid(id))
            .unwrap_or_else(|e| panic!("{id}: {e}"));
    }
    for crest in [PATH_CREST, RAYNE_CREST] {
        db.crest(crest).unwrap_or_else(|e| panic!("{crest}: {e}"));
    }
}

#[test]
fn fashionista_evolve_x_counts_other_allied_cards_including_amulets() {
    let db = load_db();
    // Fairy + Evidence + Fashionista → X = 2 (self excluded). Evolve is +2/+2
    // then the script +X/+X → 5/5.
    let mut st = started(&db, 11_100);
    put_field(&db, &mut st, PlayerId::A, FAIRY);
    put_field(&db, &mut st, PlayerId::A, EVIDENCE);
    play_pp(&db, &mut st, FASHIONISTA, 2);
    let slot = slot_of(&st, PlayerId::A, FASHIONISTA);
    evolve_slot(&db, &mut st, slot, false);
    let f = st.field_inst(PlayerId::A, slot).expect("Fashionista");
    assert_eq!(
        (f.attack, f.defense),
        (5, 5),
        "Evolve +2/+2 then +X/+X; X is other allied cards (follower + amulet)"
    );

    // Negative: only herself on the field → X = 0, so only the +2/+2 evolve.
    let mut st = started(&db, 11_101);
    play_pp(&db, &mut st, FASHIONISTA, 2);
    let slot = slot_of(&st, PlayerId::A, FASHIONISTA);
    evolve_slot(&db, &mut st, slot, false);
    let f = st.field_inst(PlayerId::A, slot).expect("Fashionista");
    assert_eq!(
        (f.attack, f.defense),
        (3, 3),
        "negative: self is not 'other'; empty board is +2/+2 evolve only"
    );
}

#[test]
fn sparkling_treant_rush_last_words_six_to_enemy_leader() {
    let db = load_db();
    let mut st = started(&db, 11_110);
    let slot = put_field(&db, &mut st, PlayerId::A, TREANT);
    let t = st.field_inst(PlayerId::A, slot).expect("Treant");
    assert_eq!(t.traits.rush, Some(true), "printed Rush");
    let enemy0 = leader_def(&st, PlayerId::B);
    end_turn(&db, &mut st);
    let atk = put_field(&db, &mut st, PlayerId::B, TANK);
    if let Some(f) = st.field_inst_mut(PlayerId::B, atk) {
        f.flags.summoning_sick = false;
        f.attack = 12;
    }
    apply(
        &db,
        &mut st,
        Action::Attack {
            attacker: Slot(atk),
            target: AttackTarget::Slot(Slot(slot)),
        },
    )
    .expect("kill Treant");
    assert_eq!(
        leader_def(&st, PlayerId::B),
        enemy0 - 6,
        "Last Words: Deal 6 damage to the enemy leader"
    );

    // Negative: Treant still on the field does not ping the leader.
    let mut st = started(&db, 11_111);
    put_field(&db, &mut st, PlayerId::A, TREANT);
    let enemy0 = leader_def(&st, PlayerId::B);
    assert_eq!(
        leader_def(&st, PlayerId::B),
        enemy0,
        "negative: Last Words do not fire while Treant lives"
    );
}

#[test]
fn path_of_scales_crest_two_eot_minus_five_not_on_enemy_turn() {
    let db = load_db();
    let mut st = started(&db, 11_120);
    put_field(&db, &mut st, PlayerId::B, TANK);
    play_pp(&db, &mut st, PATH, 7);
    assert!(
        has_crest(&st, PlayerId::A, PATH_CREST),
        "Gain Crest: Path of Scales"
    );
    assert_eq!(
        crest_cd(&st, PlayerId::A, PATH_CREST),
        Some(2),
        "Countdown (2)"
    );
    let tank0 = field_def(&st, PlayerId::B, TANK).unwrap();
    assert_eq!(tank0, 10);

    end_turn(&db, &mut st); // A's end → first -0/-5
    assert_eq!(
        field_def(&st, PlayerId::B, TANK),
        Some(5),
        "end of your turn: -0/-5 (lowers defense and max defense)"
    );

    // Negative: B's end of turn does not fire the crest.
    end_turn(&db, &mut st); // B's end → A's start (CD 2→1)
    assert_eq!(
        field_def(&st, PlayerId::B, TANK),
        Some(5),
        "negative: enemy end of turn does not give -0/-5"
    );

    end_turn(&db, &mut st); // A's second end → second -0/-5, tank at 0 is destroyed
    assert!(
        !field_has(&st, PlayerId::B, TANK),
        "second activation: follower at 0 or less is destroyed"
    );
}

#[test]
fn midwinter_leaf_man_barrier_other_only() {
    let db = load_db();
    let mut st = started(&db, 11_130);
    put_field(&db, &mut st, PlayerId::A, VANILLA);
    play_pp(&db, &mut st, LEAF, 3);
    let v = st
        .player(PlayerId::A)
        .field
        .iter()
        .flatten()
        .find(|c| c.card.as_str() == VANILLA)
        .expect("vanilla");
    assert_eq!(
        v.traits.barrier,
        Some(true),
        "Fanfare: give another allied follower Barrier"
    );
    let leaf = st
        .player(PlayerId::A)
        .field
        .iter()
        .flatten()
        .find(|c| c.card.as_str() == LEAF)
        .expect("Leaf Man");
    assert_ne!(
        leaf.traits.barrier,
        Some(true),
        "negative: Barrier is 'another' — not self"
    );
}

#[test]
fn reindeer_candlebearer_enhance_2_summons_frosty() {
    let db = load_db();
    let mut st = started(&db, 11_140);
    play_pp(&db, &mut st, REINDEER, 2);
    assert_eq!(
        count_id(&st, PlayerId::A, FROSTY),
        1,
        "Enhance (2): Summon a Frosty Snowman"
    );

    let mut st = started(&db, 11_141);
    play_pp(&db, &mut st, REINDEER, 1);
    assert_eq!(
        count_id(&st, PlayerId::A, FROSTY),
        0,
        "negative: without Enhance (2) PP, no summon"
    );
}

#[test]
fn nomadic_lessons_deals_4_and_draws_a_spell() {
    let db = load_db();
    let mut st = started(&db, 11_150);
    put_field(&db, &mut st, PlayerId::B, TANK);
    st.player_mut(PlayerId::A).deck.clear();
    put_deck(&db, &mut st, PlayerId::A, PATH);
    let tank0 = field_def(&st, PlayerId::B, TANK).unwrap();
    play_pp(&db, &mut st, LESSONS, 3);
    assert_eq!(
        field_def(&st, PlayerId::B, TANK),
        Some(tank0 - 4),
        "deal it 4 damage"
    );
    assert!(hand_has(&st, PlayerId::A, PATH), "Draw a spell");

    // Negative: no spell in deck still deals 4; does not draw a follower.
    let mut st = started(&db, 11_151);
    put_field(&db, &mut st, PlayerId::B, TANK);
    st.player_mut(PlayerId::A).deck.clear();
    put_deck(&db, &mut st, PlayerId::A, VANILLA);
    let tank0 = field_def(&st, PlayerId::B, TANK).unwrap();
    clear_hand(&mut st, PlayerId::A);
    play_pp(&db, &mut st, LESSONS, 3);
    assert_eq!(
        field_def(&st, PlayerId::B, TANK),
        Some(tank0 - 4),
        "damage still 4 with no spell to draw"
    );
    assert!(
        !hand_has(&st, PlayerId::A, VANILLA),
        "negative: Draw a spell does not draw a follower"
    );
}

#[test]
fn lily_buffs_every_allied_snowman_enter_including_own_fanfare() {
    let db = load_db();
    let mut st = started(&db, 11_160);
    play_pp(&db, &mut st, LILY, 3);
    let frost = st
        .player(PlayerId::A)
        .field
        .iter()
        .flatten()
        .find(|c| c.card.as_str() == FROSTY)
        .expect("Fanfare Frosty");
    assert_eq!(
        (frost.attack, frost.defense),
        (2, 1),
        "own Fanfare Snowman also gets +1/+0"
    );
    assert_eq!(
        frost.traits.rush,
        Some(true),
        "own Fanfare Snowman also gets Rush"
    );

    // A later allied Snowman enter is also buffed (Reindeer Enhance summons one).
    play_pp(&db, &mut st, REINDEER, 2);
    let buffed = st
        .player(PlayerId::A)
        .field
        .iter()
        .flatten()
        .filter(|c| c.card.as_str() == FROSTY && c.traits.rush == Some(true) && c.attack == 2)
        .count();
    assert_eq!(
        buffed, 2,
        "later allied Snowman enter also gets +1/+0 and Rush"
    );

    // Negative: a non-Snowman enter is not buffed.
    let mut st = started(&db, 11_161);
    play_pp(&db, &mut st, LILY, 3);
    play_pp(&db, &mut st, VANILLA, 1);
    let v = st
        .player(PlayerId::A)
        .field
        .iter()
        .flatten()
        .find(|c| c.card.as_str() == VANILLA)
        .expect("vanilla");
    assert_eq!(
        (v.attack, v.defense),
        (2, 2),
        "negative: non-Snowman enter is not +1/+0"
    );
    assert_ne!(
        v.traits.rush,
        Some(true),
        "negative: non-Snowman gets no Rush"
    );
}

#[test]
fn lily_evolve_adds_wild_and_knight() {
    let db = load_db();
    let mut st = started(&db, 11_162);
    play_pp(&db, &mut st, LILY, 3);
    clear_hand(&mut st, PlayerId::A);
    let slot = slot_of(&st, PlayerId::A, LILY);
    evolve_slot(&db, &mut st, slot, false);
    assert!(
        hand_has(&st, PlayerId::A, WILD),
        "Evolve: Add a Wild Snowman"
    );
    assert!(
        hand_has(&st, PlayerId::A, KNIGHT),
        "Evolve: Add a Snow Knight"
    );
}

#[test]
fn deck_the_tree_returns_any_allied_card_combo_counts_this_spell() {
    let db = load_db();
    // Amulet counts as an allied card; Combo (3) includes this spell.
    let mut st = started(&db, 11_170);
    put_field(&db, &mut st, PlayerId::A, EVIDENCE);
    st.player_mut(PlayerId::A).deck.clear();
    put_deck(&db, &mut st, PlayerId::A, VANILLA);
    st.player_mut(PlayerId::A).combo = 2;
    clear_hand(&mut st, PlayerId::A);
    play_pp(&db, &mut st, DECK_TREE, 1);
    assert!(
        hand_has(&st, PlayerId::A, EVIDENCE),
        "Select an allied card (amulet too) and return it to hand"
    );
    assert!(
        hand_has(&st, PlayerId::A, VANILLA),
        "Combo (3) — this spell counts: draw a card"
    );

    // Negative: Combo < 3 still returns, does not draw.
    let mut st = started(&db, 11_171);
    put_field(&db, &mut st, PlayerId::A, FAIRY);
    st.player_mut(PlayerId::A).deck.clear();
    put_deck(&db, &mut st, PlayerId::A, VANILLA);
    st.player_mut(PlayerId::A).combo = 0;
    clear_hand(&mut st, PlayerId::A);
    play_pp(&db, &mut st, DECK_TREE, 1);
    assert!(
        hand_has(&st, PlayerId::A, FAIRY),
        "return still happens below Combo 3"
    );
    assert!(
        !hand_has(&st, PlayerId::A, VANILLA),
        "negative: Combo (3) does not draw when this spell is the first play"
    );
}

#[test]
fn rayne_super_evolve_destroys_crest_at_once_last_words_storm_frosty() {
    let db = load_db();
    let mut st = started(&db, 11_180);
    play_pp(&db, &mut st, RAYNE, 4);
    let fanfare_frost = st
        .player(PlayerId::A)
        .field
        .iter()
        .flatten()
        .find(|c| c.card.as_str() == FROSTY)
        .expect("Fanfare Frosty");
    assert!(fanfare_frost.evolved, "Fanfare: evolve the summoned Frosty");
    assert_ne!(
        fanfare_frost.traits.storm,
        Some(true),
        "Fanfare evolve is not the crest Last Words (no Storm)"
    );
    let slot = slot_of(&st, PlayerId::A, RAYNE);
    evolve_slot(&db, &mut st, slot, true);
    assert!(
        !has_crest(&st, PlayerId::A, RAYNE_CREST),
        "SE: Evolve line gains crest at 2, then advance 2 destroys it at once"
    );
    let storm_frost: Vec<_> = st
        .player(PlayerId::A)
        .field
        .iter()
        .flatten()
        .filter(|c| c.card.as_str() == FROSTY && c.traits.storm == Some(true))
        .collect();
    assert_eq!(
        storm_frost.len(),
        1,
        "Last Words: Summon a Frosty, evolve it, and give it Storm"
    );
    assert!(storm_frost[0].evolved, "Last Words Frosty is evolved");

    // Negative: ordinary Evolve keeps the crest (Countdown 2); no Storm Last Words yet.
    let mut st = started(&db, 11_181);
    play_pp(&db, &mut st, RAYNE, 4);
    let slot = slot_of(&st, PlayerId::A, RAYNE);
    evolve_slot(&db, &mut st, slot, false);
    assert_eq!(
        crest_cd(&st, PlayerId::A, RAYNE_CREST),
        Some(2),
        "negative: Evolve without Super-Evolve leaves Countdown 2"
    );
    assert_eq!(
        st.player(PlayerId::A)
            .field
            .iter()
            .flatten()
            .filter(|c| c.card.as_str() == FROSTY && c.traits.storm == Some(true))
            .count(),
        0,
        "negative: crest Last Words do not fire while the crest remains"
    );
}

#[test]
fn rayne_duplicate_crest_bounces_advance_hits_the_one_that_is_there() {
    let db = load_db();
    let mut st = started(&db, 11_182);
    play_pp(&db, &mut st, RAYNE, 4);
    let slot = slot_of(&st, PlayerId::A, RAYNE);
    evolve_slot(&db, &mut st, slot, false);
    assert_eq!(crest_cd(&st, PlayerId::A, RAYNE_CREST), Some(2));
    // One manual evolve per turn; a second Rayne on a later action still
    // needs the lock cleared. Crest stays at 2 — no turn has passed.
    st.player_mut(PlayerId::A).evolved_this_turn = false;
    // Second Rayne Super-Evolves: Evolve line bounces, advance hits the live crest.
    play_pp(&db, &mut st, RAYNE, 4);
    let slot2 = st
        .player(PlayerId::A)
        .field
        .iter()
        .enumerate()
        .rev()
        .find_map(|(i, s)| {
            s.as_ref()
                .filter(|c| c.card.as_str() == RAYNE)
                .map(|_| i as u8)
        })
        .expect("second Rayne");
    evolve_slot(&db, &mut st, slot2, true);
    assert!(
        !has_crest(&st, PlayerId::A, RAYNE_CREST),
        "duplicate crest bounces; advance 2 destroys the crest that is there"
    );
    assert_eq!(
        st.player(PlayerId::A).crests.len(),
        0,
        "negative: a second crest instance is not gained"
    );
}

#[test]
fn piercye_play_reaction_after_other_card_not_own_play() {
    let db = load_db();
    let mut st = started(&db, 11_190);
    put_field(&db, &mut st, PlayerId::B, TANK);
    let tank0 = field_def(&st, PlayerId::B, TANK).unwrap();
    play_pp(&db, &mut st, PIERCYE, 5);
    assert_eq!(
        field_def(&st, PlayerId::B, TANK),
        Some(tank0),
        "negative: her own play does not count as 'another card'"
    );
    play_pp(&db, &mut st, VANILLA, 1);
    assert_eq!(
        field_def(&st, PlayerId::B, TANK),
        Some(tank0 - 2),
        "Whenever you play another card (a follower), deal 2 to a random enemy follower"
    );
    play_pp(&db, &mut st, PATH, 7);
    assert_eq!(
        field_def(&st, PlayerId::B, TANK),
        Some(tank0 - 4),
        "another card includes spells; reaction resolves after that card's whole text"
    );
}

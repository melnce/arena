//! Followers killed by end-of-turn / start-of-turn damage or −X/−X die
//! after that wave and before the turn passes (rulebook Start-of-Turn and
//! End-of-Turn Sequences; official Q&A `90051140`).

use arena_engine::event::{Event, EventTarget};
use arena_engine::{
    apply, board_info, hash, legal_actions, search_key, Action, AttackTarget, CardDb, CardId,
    PlayerId, Slot, State,
};

mod common;
use common::*;

const HART: &str = "10714120";
const LIEUTENANT: &str = "10951120";
const GAMMA: &str = "90073130";
const ROTTING: &str = "90051140";
const SLAUS: &str = "10574110";
const VANILLA: &str = "88001110";
const SANDALPHON: &str = "10404110";
const LEAH: &str = "10001120";
const BABELON: &str = "10703210";
const COLONEL: &str = "10952110";
const SCRIPTURE: &str = "10662210";
const ONLOOKER: &str = "10601110";
const FEDIEL: &str = "10454110";
const SKELETON: &str = "90051110";
const CAPTURE: &str = "2238820986496347131-c9e8a9fb-g8os58mc4v.json";

#[derive(Debug, Clone, PartialEq, Eq)]
enum Ev {
    TurnEnd(PlayerId),
    Damage {
        who: PlayerId,
        slot: u8,
        amount: i32,
        lethal: bool,
    },
    Destroy(CardId),
    Summon(PlayerId, CardId),
    TurnStart(PlayerId),
    Draw(PlayerId),
    Restore(PlayerId, i32),
    Win(PlayerId),
}

fn notable(events: &[Event]) -> Vec<Ev> {
    events
        .iter()
        .filter_map(|e| match e {
            Event::TurnEnd { player } => Some(Ev::TurnEnd(*player)),
            Event::Damage {
                target: EventTarget::Slot(who, Slot(slot)),
                amount,
                lethal,
            } => Some(Ev::Damage {
                who: *who,
                slot: *slot,
                amount: *amount,
                lethal: *lethal,
            }),
            Event::Destroy { card, .. } => Some(Ev::Destroy(*card)),
            Event::Summon { player, card, .. } => Some(Ev::Summon(*player, *card)),
            Event::TurnStart { player, .. } => Some(Ev::TurnStart(*player)),
            Event::Draw { player, .. } => Some(Ev::Draw(*player)),
            Event::Restore {
                target: EventTarget::Leader(who),
                amount,
            } => Some(Ev::Restore(*who, *amount)),
            Event::Win { player } => Some(Ev::Win(*player)),
            _ => None,
        })
        .collect()
}

fn attacks(db: &CardDb, st: &State) -> Vec<(u8, Option<u8>)> {
    legal_actions(db, st)
        .into_iter()
        .filter_map(|a| match a {
            Action::Attack {
                attacker,
                target: AttackTarget::Leader,
            } => Some((attacker.0, None)),
            Action::Attack {
                attacker,
                target: AttackTarget::Slot(Slot(s)),
            } => Some((attacker.0, Some(s))),
            _ => None,
        })
        .collect()
}

fn clear_hands(st: &mut State) {
    clear_hand(st, PlayerId::A);
    clear_hand(st, PlayerId::B);
}

fn set_def(st: &mut State, who: PlayerId, slot: u8, def: i32) {
    let inst = st.player_mut(who).field[slot as usize]
        .as_mut()
        .expect("occupied slot");
    inst.defense = def;
    inst.max_defense = def;
}

fn setup_a_active(db: &CardDb, seed: u64) -> State {
    let mut st = started(db, seed);
    assert_eq!(st.active, PlayerId::A);
    clear_hands(&mut st);
    st
}

fn hart_vs(db: &CardDb, seed: u64, enemy: &str) -> State {
    let mut st = setup_a_active(db, seed);
    put_field(db, &mut st, PlayerId::A, HART);
    put_field(db, &mut st, PlayerId::B, enemy);
    st
}

fn follower(st: &State, who: PlayerId, slot: u8) -> &arena_engine::CardInstance {
    st.player(who).field[slot as usize]
        .as_ref()
        .expect("follower in slot")
}

fn end_turn_events(db: &CardDb, st: &mut State) -> Vec<Event> {
    apply(db, st, Action::EndTurn).expect("end turn")
}

/// Owner report 2026-12-24: Great Hart's end-of-turn damage kills Netherworld
/// Lieutenant; the Last Words copy is a 2/1 with Rush that can attack the
/// leader because it entered before the turn passed.
#[test]
fn hart_kills_lieutenant_the_copy_can_attack_the_leader() {
    let db = load_db();
    let mut st = hart_vs(&db, 1, LIEUTENANT);
    let evs = end_turn_events(&db, &mut st);
    assert_eq!(
        notable(&evs),
        vec![
            Ev::TurnEnd(PlayerId::A),
            Ev::Damage {
                who: PlayerId::B,
                slot: 0,
                amount: 5,
                lethal: true,
            },
            Ev::Destroy(cid(LIEUTENANT)),
            Ev::Summon(PlayerId::B, cid(LIEUTENANT)),
            Ev::TurnStart(PlayerId::B),
            Ev::Draw(PlayerId::B),
        ]
    );
    assert_eq!(st.active, PlayerId::B);
    assert_eq!(st.player(PlayerId::B).field_count(), 1);
    let copy = follower(&st, PlayerId::B, 0);
    assert_eq!(copy.card, cid(LIEUTENANT));
    assert_eq!(copy.attack, 2);
    assert_eq!(copy.defense, 1);
    assert_eq!(copy.traits.rush, Some(true));
    assert!(
        !copy.statics.printed_tags.contains("lastWords"),
        "Last Words removed from the copy"
    );
    assert!(!copy.flags.summoning_sick, "entered before the turn passed");
    assert_eq!(attacks(&db, &st), vec![(0, Some(0)), (0, None)]);
    let info = board_info(&db, &st, PlayerId::B);
    assert_eq!(info.len(), 1);
    assert!(info[0].can_attack_leader);
    assert!(!info[0].rush_only);
    assert!(!info[0].followers_only_this_turn);
    assert_eq!(info[0].cannot_attack_reason, None);

    let before = leader_def(&st, PlayerId::A);
    assert_eq!(before, 20);
    apply(
        &db,
        &mut st,
        Action::Attack {
            attacker: Slot(0),
            target: AttackTarget::Leader,
        },
    )
    .expect("attack leader");
    assert_eq!(leader_def(&st, PlayerId::A), 18);
}

/// Official Q&A `90051140`: both Ominous Artifact γ fire before Rotting
/// Zombie's Last Words. The replacement 2/2 is undamaged and, because the
/// body died before the turn passed, can attack the γs and the leader.
#[test]
fn official_qa_90051140_two_gammas() {
    let db = load_db();
    let mut st = setup_a_active(&db, 2);
    put_field(&db, &mut st, PlayerId::A, GAMMA);
    put_field(&db, &mut st, PlayerId::A, GAMMA);
    put_field(&db, &mut st, PlayerId::B, ROTTING);
    end_turn(&db, &mut st);
    assert_eq!(st.active, PlayerId::B);
    assert_eq!(st.player(PlayerId::B).field_count(), 1);
    let z = follower(&st, PlayerId::B, 0);
    assert_eq!(z.card, cid(ROTTING));
    assert_eq!(z.attack, 2);
    assert_eq!(z.defense, 2);
    assert!(
        !z.statics.printed_tags.contains("lastWords"),
        "Last Words removed from the copy"
    );
    assert!(!z.flags.summoning_sick);
    assert_eq!(
        attacks(&db, &st),
        vec![(0, Some(0)), (0, Some(1)), (0, None)]
    );
}

/// Slaus at 0 defense is destroyed before start-of-turn abilities queue, so
/// none of its three random options fire.
#[test]
fn dead_slaus_does_not_act_at_the_start_of_the_turn() {
    let db = load_db();
    for seed in 0..40u64 {
        let mut st = setup_a_active(&db, seed);
        put_field(&db, &mut st, PlayerId::A, HART);
        put_field(&db, &mut st, PlayerId::B, SLAUS);
        let tank = put_field(&db, &mut st, PlayerId::B, VANILLA);
        set_def(&mut st, PlayerId::B, tank, 9);
        st.player_mut(PlayerId::B).leader_defense = 10;
        put_hand(&db, &mut st, PlayerId::B, VANILLA);
        let hand_cost = st.player(PlayerId::B).hand[0].cost;
        end_turn(&db, &mut st);
        assert!(
            !field_has(&st, PlayerId::B, SLAUS),
            "seed {seed}: Slaus must leave"
        );
        assert_eq!(
            st.player(PlayerId::B).hand[0].cost,
            hand_cost,
            "seed {seed}: no cost change"
        );
        let tank = st
            .player(PlayerId::B)
            .field
            .iter()
            .flatten()
            .find(|c| c.card == cid(VANILLA))
            .expect("surviving follower");
        // Hart 5 split: Slaus (2 def) takes 2, leftover 3 on the tank (9 → 6).
        assert_eq!(tank.attack, 2, "seed {seed}: no +2/+2 atk");
        assert_eq!(
            tank.defense, 6,
            "seed {seed}: leftover damage only, no +2/+2"
        );
        assert_eq!(
            leader_def(&st, PlayerId::B),
            10,
            "seed {seed}: leader stays at 10"
        );
    }
}

/// A body at 0 defense frees its slot before start-of-turn Invoke looks at
/// the field (Sandalphon needs a free slot).
#[test]
fn dead_body_frees_its_slot_before_the_start_of_turn() {
    let db = load_db();
    let mut st = setup_a_active(&db, 4);
    put_field(&db, &mut st, PlayerId::A, HART);
    let oldest = put_field(&db, &mut st, PlayerId::B, VANILLA);
    set_def(&mut st, PlayerId::B, oldest, 1);
    for _ in 0..4 {
        let s = put_field(&db, &mut st, PlayerId::B, VANILLA);
        set_def(&mut st, PlayerId::B, s, 9);
    }
    assert_eq!(st.player(PlayerId::B).field_count(), 5);
    st.player_mut(PlayerId::B).evolves_used = 6;
    put_deck(&db, &mut st, PlayerId::B, SANDALPHON);
    end_turn(&db, &mut st);
    assert_eq!(st.active, PlayerId::B);
    assert!(
        crest_ids(&st, PlayerId::B)
            .iter()
            .any(|id| id == "crest:10404110"),
        "Sandalphon Invoked → crest"
    );
    assert!(
        hand_has(&st, PlayerId::B, SANDALPHON),
        "Sandalphon returned to hand"
    );
}

/// Leah's Last Words draw resolves before the turn-start rule draw.
#[test]
fn last_words_draw_comes_before_the_turn_draw() {
    let db = load_db();
    let mut st = hart_vs(&db, 5, LEAH);
    let evs = end_turn_events(&db, &mut st);
    assert_eq!(
        notable(&evs),
        vec![
            Ev::TurnEnd(PlayerId::A),
            Ev::Damage {
                who: PlayerId::B,
                slot: 0,
                amount: 5,
                lethal: true,
            },
            Ev::Destroy(cid(LEAH)),
            Ev::Draw(PlayerId::B),
            Ev::TurnStart(PlayerId::B),
            Ev::Draw(PlayerId::B),
        ]
    );
}

/// Last Words chained from end-of-turn damage finish before the turn passes
/// (City of Babelon → Void Colonel → Leah).
#[test]
fn last_words_chain_ends_before_the_turn_passes() {
    let db = load_db();
    let mut st = setup_a_active(&db, 6);
    put_field(&db, &mut st, PlayerId::A, BABELON);
    put_field(&db, &mut st, PlayerId::A, LEAH);
    let col = put_field(&db, &mut st, PlayerId::B, COLONEL);
    set_def(&mut st, PlayerId::B, col, 2);
    st.player_mut(PlayerId::B).leader_defense = 10;
    let evs = end_turn_events(&db, &mut st);
    assert_eq!(
        notable(&evs),
        vec![
            Ev::TurnEnd(PlayerId::A),
            Ev::Damage {
                who: PlayerId::B,
                slot: 0,
                amount: 2,
                lethal: true,
            },
            Ev::Destroy(cid(COLONEL)),
            Ev::Destroy(cid(LEAH)),
            Ev::Restore(PlayerId::B, 2),
            Ev::Draw(PlayerId::A),
            Ev::TurnStart(PlayerId::B),
            Ev::Draw(PlayerId::B),
        ]
    );
    assert_eq!(leader_def(&st, PlayerId::B), 12);
}

/// Scripture of Salvation's Last Words (countdown 1 at the start of the
/// turn) deal lethal damage. The deaths follow at once, their Last Words after
/// the rest of the Scripture and before the turn-start draw.
#[test]
fn start_of_turn_deaths_settle_before_the_draw() {
    let db = load_db();
    let mut st = setup_a_active(&db, 7);
    put_field(&db, &mut st, PlayerId::A, LEAH);
    put_field(&db, &mut st, PlayerId::A, LIEUTENANT);
    let amulet = put_field(&db, &mut st, PlayerId::B, SCRIPTURE);
    st.player_mut(PlayerId::B).field[amulet as usize]
        .as_mut()
        .expect("scripture")
        .countdown = Some(1);
    let evs = end_turn_events(&db, &mut st);
    assert_eq!(
        notable(&evs),
        vec![
            Ev::TurnEnd(PlayerId::A),
            Ev::TurnStart(PlayerId::B),
            Ev::Draw(PlayerId::B),
            Ev::Draw(PlayerId::B),
            Ev::Damage {
                who: PlayerId::A,
                slot: 0,
                amount: 2,
                lethal: true,
            },
            Ev::Damage {
                who: PlayerId::A,
                slot: 1,
                amount: 2,
                lethal: true,
            },
            Ev::Destroy(cid(LEAH)),
            Ev::Destroy(cid(LIEUTENANT)),
            Ev::Restore(PlayerId::B, 0),
            Ev::Draw(PlayerId::A),
            Ev::Summon(PlayerId::A, cid(LIEUTENANT)),
            Ev::Draw(PlayerId::B),
        ]
    );
}

/// Muddled Onlooker's Last Words can win the game before the turn passes,
/// including when the next player would deck out on the turn-start draw.
#[test]
fn last_words_can_win_before_the_turn_passes() {
    let db = load_db();
    let mut st = hart_vs(&db, 8, ONLOOKER);
    st.player_mut(PlayerId::A).leader_defense = 1;
    let evs = end_turn_events(&db, &mut st);
    assert_eq!(st.winner, Some(PlayerId::B));
    let n = notable(&evs);
    assert!(
        !n.iter()
            .any(|e| matches!(e, Ev::TurnStart(_) | Ev::Draw(_))),
        "no TurnStart and no Draw: {n:?}"
    );

    let mut st = hart_vs(&db, 8, ONLOOKER);
    st.player_mut(PlayerId::A).leader_defense = 1;
    st.player_mut(PlayerId::B).deck.clear();
    let evs = end_turn_events(&db, &mut st);
    assert_eq!(
        st.winner,
        Some(PlayerId::B),
        "empty deck: still B, not deck-out"
    );
    let n = notable(&evs);
    assert!(
        !n.iter()
            .any(|e| matches!(e, Ev::TurnStart(_) | Ev::Draw(_))),
        "empty deck: no TurnStart and no Draw: {n:?}"
    );
}

/// Fediel's end-of-turn −2/−2 is not a Damage event; the Lieutenant still
/// dies before the turn passes, same as test 1.
#[test]
fn minus_two_minus_two_at_end_of_turn() {
    let db = load_db();
    let mut st = setup_a_active(&db, 9);
    put_field(&db, &mut st, PlayerId::A, FEDIEL);
    put_field(&db, &mut st, PlayerId::B, LIEUTENANT);
    let evs = end_turn_events(&db, &mut st);
    assert_eq!(
        notable(&evs),
        vec![
            Ev::TurnEnd(PlayerId::A),
            Ev::Destroy(cid(LIEUTENANT)),
            Ev::Summon(PlayerId::B, cid(LIEUTENANT)),
            Ev::TurnStart(PlayerId::B),
            Ev::Draw(PlayerId::B),
        ]
    );
    let copy = follower(&st, PlayerId::B, 0);
    assert_eq!(copy.attack, 2);
    assert_eq!(copy.defense, 1);
    assert_eq!(copy.traits.rush, Some(true));
    assert!(!copy.statics.printed_tags.contains("lastWords"));
    assert!(!copy.flags.summoning_sick);
    assert_eq!(attacks(&db, &st), vec![(0, Some(0)), (0, None)]);
}

/// A Lieutenant that dies in its owner's own turn still summons a rush-only
/// 2/1 (summoning sickness is not cleared mid-turn). Green on main and here.
#[test]
fn own_turn_death_still_gives_rush_only() {
    let db = load_db();
    let mut st = setup_a_active(&db, 10);
    put_field(&db, &mut st, PlayerId::A, LIEUTENANT);
    let tank = put_field(&db, &mut st, PlayerId::B, VANILLA);
    set_def(&mut st, PlayerId::B, tank, 9);
    apply(
        &db,
        &mut st,
        Action::Attack {
            attacker: Slot(0),
            target: AttackTarget::Slot(Slot(0)),
        },
    )
    .expect("lieutenant attacks");
    assert_eq!(st.active, PlayerId::A);
    assert_eq!(st.player(PlayerId::A).field_count(), 1);
    let copy = follower(&st, PlayerId::A, 0);
    assert_eq!(copy.card, cid(LIEUTENANT));
    assert_eq!(copy.attack, 2);
    assert_eq!(copy.defense, 1);
    assert_eq!(copy.traits.rush, Some(true));
    assert!(copy.flags.summoning_sick);
    assert_eq!(attacks(&db, &st), vec![(0, Some(0))]);
    let info = board_info(&db, &st, PlayerId::A);
    assert_eq!(info.len(), 1);
    assert!(info[0].can_attack);
    assert!(!info[0].can_attack_leader);
    assert!(info[0].rush_only);
    assert!(info[0].followers_only_this_turn);
}

/// Owner capture `2238820986496347131-c9e8a9fb-g8os58mc4v.json` on the
/// `captures` branch (138 actions, engine `91d16537`, owner = seat a).
/// Action 55 (0-based) is seat a's `end_turn` with an 8/8 Great Hart.
/// Replay only through that action: later bot moves were chosen on the old
/// state. MD5 `3f61de075c9ffb88aba939da1ff93a50`.
#[test]
fn owner_capture_hart_lieutenant() {
    let db = load_db();
    let path = fixtures_dir().join("captures").join(CAPTURE);
    let text = std::fs::read_to_string(&path).expect("capture fixture");
    let cap: serde_json::Value = serde_json::from_str(&text).expect("json");
    let st = replay_capture_to_ply(&db, &cap, 56).expect("replay actions 0..=55");
    assert_eq!(st.active, PlayerId::B);
    let field: Vec<_> = st
        .player(PlayerId::B)
        .field
        .iter()
        .flatten()
        .map(|c| (c.card, c.attack, c.defense))
        .collect();
    assert_eq!(field, vec![(cid(SKELETON), 1, 1), (cid(LIEUTENANT), 2, 1),]);
    let atk = attacks(&db, &st);
    assert!(
        atk.contains(&(0, None)),
        "Skeleton must be able to attack the leader: {atk:?}"
    );
    assert!(
        atk.contains(&(1, None)),
        "Lieutenant must be able to attack the leader: {atk:?}"
    );
}

/// Recording switch restores today's (pre-fix) event order on the board of
/// test 1.
#[test]
fn as_recorded_switch_keeps_the_old_order() {
    let db = with_boundary_deaths_as_recorded(load_db());
    let mut st = hart_vs(&db, 1, LIEUTENANT);
    let evs = end_turn_events(&db, &mut st);
    assert_eq!(
        notable(&evs),
        vec![
            Ev::TurnEnd(PlayerId::A),
            Ev::Damage {
                who: PlayerId::B,
                slot: 0,
                amount: 5,
                lethal: true,
            },
            Ev::TurnStart(PlayerId::B),
            Ev::Draw(PlayerId::B),
            Ev::Destroy(cid(LIEUTENANT)),
            Ev::Summon(PlayerId::B, cid(LIEUTENANT)),
        ]
    );
}

/// When nobody is at 0 defense at a boundary, the switch is a no-op: same
/// `hash`, same `search_key` (no extra `bump_step`). Both sides use the rules
/// from before the review of 2026-12-24, which the E47 switch includes.
#[test]
fn quiet_boundary_keeps_hash_and_search_key() {
    let live = with_rules_before_2026_12_24(load_db());
    let recorded = with_boundary_deaths_as_recorded(load_db());
    let mut st_live = setup_a_active(&live, 11);
    let mut st_rec = setup_a_active(&recorded, 11);
    put_field(&live, &mut st_live, PlayerId::A, HART);
    put_field(&recorded, &mut st_rec, PlayerId::A, HART);
    let tank_l = put_field(&live, &mut st_live, PlayerId::B, VANILLA);
    let tank_r = put_field(&recorded, &mut st_rec, PlayerId::B, VANILLA);
    set_def(&mut st_live, PlayerId::B, tank_l, 9);
    set_def(&mut st_rec, PlayerId::B, tank_r, 9);
    end_turn(&live, &mut st_live);
    end_turn(&recorded, &mut st_rec);
    assert_eq!(hash(&st_live), hash(&st_rec));
    assert_eq!(search_key(&st_live), search_key(&st_rec));
    assert_eq!(follower(&st_live, PlayerId::B, 0).defense, 4);
}

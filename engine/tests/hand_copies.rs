//! E54: two copies of one card in the hand can differ (cost, Spellboosts, stats). The player chooses
//! the copy he taps. Equal copies stay one choice, and `{card}` in older logs is still the leftmost.

use arena_engine::{
    apply, from_neutral, legal_actions, legal_actions_neutral, to_neutral, Action, CardDb, Phase,
    PlayerId, State,
};

mod common;
use common::*;

const A: PlayerId = PlayerId::A;
/// "On Spellboost: Reduce the cost of this card by 1.", cost 10.
const BLAZE_DESTROYER: &str = "10032120";
/// "Select a card in your hand and discard it. Draw 2 cards."
const METAMORPHOSIS: &str = "10531310";

fn fresh(db: &CardDb) -> State {
    let mut st = started(db, 1);
    skip_to_player_turn(db, &mut st, A, 9);
    clear_hand(&mut st, A);
    give_pp(&mut st, A, 10, 10);
    st
}

/// Blaze Destroyers with these costs, left to right.
fn destroyers(db: &CardDb, st: &mut State, costs: &[i32]) {
    for &cost in costs {
        let pos = put_hand(db, st, A, BLAZE_DESTROYER);
        let c = &mut st.player_mut(A).hand[pos as usize];
        c.cost = cost;
        c.spellboost_count = 10 - cost;
    }
}

/// The spell itself makes each of them cheaper by 1.
fn costs(st: &State) -> Vec<i32> {
    let hand = st.player(A).hand.iter();
    hand.filter(|c| c.card == cid(BLAZE_DESTROYER))
        .map(|c| c.cost + 1)
        .collect()
}

fn play(db: &CardDb, st: &mut State, card: &str) {
    let hand = put_hand(db, st, A, card);
    apply(db, st, Action::Play { hand }).unwrap();
    assert!(matches!(st.phase, Phase::Choice { .. }));
}

fn offered(db: &CardDb, st: &State) -> Vec<String> {
    let all = legal_actions_neutral(db, st);
    all.iter()
        .map(|a| serde_json::to_value(a).unwrap()["choose"]["option"].to_string())
        .collect()
}

#[test]
fn the_expensive_copy_can_be_discarded() {
    let db = load_db();
    let mut st = fresh(&db);
    destroyers(&db, &mut st, &[2, 9]);
    play(&db, &mut st, METAMORPHOSIS);
    assert_eq!(
        offered(&db, &st),
        [
            r#"{"card":"10032120"}"#,
            r#"{"card":"10032120","hand_pos":1}"#
        ]
    );
    apply(&db, &mut st, Action::Choose(1)).unwrap();
    assert_eq!(costs(&st), [2], "the copy for 9 is gone");
}

#[test]
fn a_choice_survives_the_way_through_the_log() {
    let db = load_db();
    for (i, left) in [(0, [9, 5]), (1, [2, 5]), (2, [2, 9])] {
        let mut st = fresh(&db);
        destroyers(&db, &mut st, &[2, 9, 5]);
        play(&db, &mut st, METAMORPHOSIS);
        let json = serde_json::to_string(&to_neutral(&st, &Action::Choose(i))).unwrap();
        let back = from_neutral(&st, &serde_json::from_str(&json).unwrap()).unwrap();
        assert_eq!(back, Action::Choose(i), "{json}");
        apply(&db, &mut st, back).unwrap();
        assert_eq!(costs(&st), left);
    }
}

#[test]
fn equal_copies_are_one_choice() {
    let db = load_db();
    let mut st = fresh(&db);
    destroyers(&db, &mut st, &[2, 9, 9]);
    play(&db, &mut st, METAMORPHOSIS);
    assert_eq!(
        legal_actions(&db, &st),
        [Action::Choose(0), Action::Choose(1)]
    );
    // The third copy is the second one under another number.
    assert_eq!(
        to_neutral(&st, &Action::Choose(2)),
        to_neutral(&st, &Action::Choose(1))
    );
    apply(&db, &mut st, Action::Choose(1)).unwrap();
    assert_eq!(costs(&st), [2, 9]);
}

/// Sephie, "Fuse: Cards": the same for the partners. A picked copy is out of the choice, so the next
/// `{card}` is the leftmost of the others.
#[test]
fn fuse_partners_are_chosen_one_by_one() {
    let db = load_db();
    let mut st = fresh(&db);
    let host = put_hand(&db, &mut st, A, "10934110");
    destroyers(&db, &mut st, &[2, 9, 5]);
    apply(&db, &mut st, Action::Fuse { host }).unwrap();
    assert_eq!(offered(&db, &st).len(), 3);
    let second: serde_json::Value = serde_json::json!({"choose": {"player": "a",
        "option": {"card": BLAZE_DESTROYER, "hand_pos": 2}}});
    let act = from_neutral(&st, &serde_json::from_value(second).unwrap()).unwrap();
    apply(&db, &mut st, act).unwrap();
    assert_eq!(
        offered(&db, &st)[..2],
        [
            r#"{"card":"10032120"}"#,
            r#"{"card":"10032120","hand_pos":3}"#
        ]
    );
    apply(&db, &mut st, Action::Confirm).unwrap();
    let hand = st.player(A).hand.iter().skip(1);
    assert_eq!(hand.map(|c| c.cost).collect::<Vec<_>>(), [2, 5]);
}

/// Logs from before this rule, and the recording switch: `{card}` is the leftmost copy.
#[test]
fn older_logs_take_the_leftmost_copy() {
    let old: serde_json::Value =
        serde_json::json!({"choose": {"player": "a", "option": {"card": BLAZE_DESTROYER}}});
    for db in [load_db(), with_rules_before_2026_12_24(load_db())] {
        let mut st = fresh(&db);
        destroyers(&db, &mut st, &[2, 9]);
        play(&db, &mut st, METAMORPHOSIS);
        let act = from_neutral(&st, &serde_json::from_value(old.clone()).unwrap()).unwrap();
        apply(&db, &mut st, act).unwrap();
        assert_eq!(costs(&st), [9]);
    }
    let db = with_rules_before_2026_12_24(load_db());
    let mut st = fresh(&db);
    destroyers(&db, &mut st, &[2, 9]);
    play(&db, &mut st, METAMORPHOSIS);
    assert_eq!(offered(&db, &st), [r#"{"card":"10032120"}"#]);
}

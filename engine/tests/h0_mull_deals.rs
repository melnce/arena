//! `mulldeals`: quick bots play the best swaps of the opening hand on before one is chosen.

use arena_engine::{
    apply, legal_actions, new_game, policy_rng, rounds_look_world, Action, AnyPolicy, CardDb,
    First, GameConfig, OpeningHands, Policy, State,
};

mod common;
use common::decide::{job, parse_h0};
use common::{cid, load_db, load_deck_file, repo_root};

/// The served opening hand (`py/serve.py`), with a small search behind it. One thread.
const TODAY: &str = "h0:nodes=8,horizon=3,k=1,alloc=world,threads=1,deal=block,order=h0-order-v60,oorder=h0-order-v60,oopen=1,ocut=1,onext=0,net=h0-value-v112,mull=leaf,mulls=256,mullcards=h0-mullcards-v4,endpts=h0-endpts-v7,hand=h0-hand-v2,plans=2,planw=1,rounds=3,roundavg=4-4,roundw=1,roundbot=h0-quick-v9,rsync=1";

fn with(deals: u32) -> String {
    TODAY.replace(
        ",mullcards=h0-mullcards-v4",
        &format!(",mullcards=h0-mullcards-v4,mulldeals={deals}"),
    )
}

/// Elana Haven goes second against Tempo Forest and holds Zoe (5), Agent of the Testaments (3), Stealthy Snack
/// Break (2) and Blessing of the Fount (1).
fn four_to_choose_from(db: &CardDb) -> State {
    after_their_swap(db, [false; 4])
}

fn after_their_swap(db: &CardDb, theirs: [bool; 4]) -> State {
    let list = |stem: &str| load_deck_file(repo_root().join(format!("oracle/decks/{stem}.json")));
    let forest = list("s11-forest-tempo");
    let mut st = new_game(
        db,
        GameConfig {
            seed: 7,
            deck_a: list("s11-haven-elana"),
            deck_b: forest.clone(),
            first: First::B,
            opening_hands: Some(OpeningHands {
                a: ["10864120", "10962110", "11103310", "11161310"]
                    .map(cid)
                    .to_vec(),
                b: forest[..4].to_vec(),
            }),
        },
    )
    .expect("new_game");
    apply(db, &mut st, swap(theirs)).expect("the other side goes first");
    st
}

fn swap(swap: [bool; 4]) -> Action {
    Action::MulliganConfirm { swap }
}

fn choice(db: &CardDb, st: &State, spec: &str, seed: u64) -> usize {
    parse_h0(spec).choose(db, st, &legal_actions(db, st), &mut policy_rng(seed))
}

#[test]
fn mulldeals_parses() {
    let h = parse_h0(&with(64));
    assert_eq!(h.mulldeals, 64);
    let spec = AnyPolicy::H0(h).spec();
    assert!(
        spec.contains(",mullcards=h0-mullcards-v4,mulldeals=64,"),
        "{spec}"
    );
    assert_eq!(AnyPolicy::parse_spec(&spec).expect("again").spec(), spec);
    let without = AnyPolicy::parse_spec(TODAY).expect("today").spec();
    assert!(!without.contains("mulldeals"), "{without}");
    assert_ne!(spec, without);
    for bad in [
        "h0:mulldeals=8",
        "h0:net=h0-value-v112,mull=leaf,mulldeals=8",
        "h0:net=h0-value-v112,mull=leaf,mulldeals=no",
        &with(5000),
    ] {
        assert!(AnyPolicy::parse_spec(bad).is_err(), "{bad}");
    }
}

/// By the score of the network keeping all four, or all but the Snack Break, are the two best swaps. Played on, the
/// haven comes out 11 and 17 points behind the best there is: it lacks the time for four cards of this kind.
#[test]
#[cfg_attr(debug_assertions, ignore = "release: some thousand short games")]
fn what_the_cards_do_together_shows_when_they_are_played() {
    let db = load_db();
    let st = four_to_choose_from(&db);
    let legal = legal_actions(&db, &st);
    // Points in 1,024 deals: 3.4, 0.7, 0.2 and -0.7. The next one has -3.6.
    let good = [
        [false, true, false, true],
        [false, true, true, true],
        [false, true, false, false],
        [false, false, false, true],
    ];
    let spec = with(256).replace("threads=1", "threads=4");
    for seed in 0..2 {
        let played = &legal[choice(&db, &st, &spec, seed)];
        assert!(good.map(swap).contains(played), "seed {seed}: {played:?}");
    }
}

/// The workers of the browser and any number of threads come to the same swap.
#[test]
#[cfg_attr(debug_assertions, ignore = "release: some hundred short games")]
fn the_browser_and_every_number_of_threads_agree() {
    let db = load_db();
    let st = four_to_choose_from(&db);
    // From 32 deals on only the best four swaps go on after a quarter of them.
    for (deals, seed) in [(3, 1), (4, 2), (16, 3), (40, 4)] {
        let spec = with(deals);
        let one = choice(&db, &st, &spec, seed);
        let three = spec.replace("threads=1", "threads=3");
        assert_eq!(one, choice(&db, &st, &three, seed), "threads");
        assert_eq!((one, None), job(&db, &st, &spec, seed), "job");
    }
}

/// The page lets the bot think while the other side still chooses (`thinkSwapAhead` in `bot-client.ts`). The bot does
/// not see what is sent back, so it has to find the same swap.
#[test]
#[cfg_attr(debug_assertions, ignore = "release: some hundred short games")]
fn what_the_other_side_sends_back_changes_nothing() {
    let db = load_db();
    let spec = with(2);
    let mine = [swap([false, true, false, true])];
    let look = |st: &State| {
        let said = [0, 1]
            .map(|deal| rounds_look_world(&spec, &db, st, &mine, 9, deal).expect("played on"));
        (said, choice(&db, st, &spec, 5))
    };
    let kept = look(&four_to_choose_from(&db));
    assert_ne!(kept.0[0], kept.0[1], "two deals");
    for mask in 1..16 {
        let theirs = [0, 1, 2, 3].map(|card| mask >> card & 1 == 1);
        assert_eq!(look(&after_their_swap(&db, theirs)), kept, "{theirs:?}");
    }
}

//! `finbot`: in the games that the review plays on to the end (`rounds_look_world`, `END_WORLD`) a
//! thinking bot finishes the turn after the first draw or random result of a line.

use std::collections::BTreeMap;

use arena_engine::{
    apply, apply_neutral, from_neutral, new_game, rounds_look_world, unpack_end, Action, AnyPolicy,
    CardDb, First, GameConfig, NeutralAction, State, BUILTIN_FINISH_V1_NAME,
    BUILTIN_FINISH_V1_SPEC, END_WORLD,
};

mod common;
use common::decide::{expand_deck, native, parse_h0, replay};
use common::{fixtures_dir, load_db};

/// The judge of the review (`judgeSpec` in `ui/src/review-spec.ts`), one thread.
const JUDGE: &str = "h0:nodes=8000,horizon=3,k=4,tkill=10000,tkroll=8,hbcheck=2000,fuseguard=1,okill=15,hbk=16,alloc=world,threads=1,lostrank=4000,order=h0-order-v60,oorder=h0-order-v60,oopen=1,ocut=1,onext=0,deal=block,net=h0-value-v112,mull=leaf,mulls=256,mullcards=h0-mullcards-v4,osteps=12,xrules=thestae1+pp4+keep1+combo3,endpts=h0-endpts-v7,hand=h0-hand-v2,plans=24,planw=4,planin=30,planoopen=3,planhres=1600,rounds=3,roundavg=4-4,roundw=32,roundp=24,roundin=30,roundshare=0.9/0.9/0.9/0.9/0.9,roundn0=8,roundbot=h0-quick-v9,beam=12,depth=10,roundown=0.4,planfirst=1,planbonus=1,planvar=3,planvarof=2,planbot=h0-quick-v8,roundline=1,planvarp=24,planvarin=60,rounddrop=0.02,roundeps=0.05,roundgrow=1,planrace=1,planpol=8,okcheck=32,endw=4096,endp=12,endcost=0.0002,endpk=8,endabs=4,endscreen=16,endearly=3,lostrace=1,trim=1,rsync=1,vardraw=1,drawfirst=1,planadapt=2";
/// A small bot with lines and a race, for a decision at the table.
const TABLE: &str = "h0:nodes=800,horizon=3,k=2,alloc=world,threads=1,deal=block,order=h0-order-v60,oorder=h0-order-v60,oopen=1,ocut=1,onext=0,net=h0-value-v112,endpts=h0-endpts-v7,hand=h0-hand-v2,plans=8,planw=4,rounds=3,roundavg=4-4,roundw=16,roundbot=h0-quick-v9,roundown=0.4,endw=64";
const SEED: u64 = 5;

fn thinking() -> String {
    format!("{JUDGE},finbot={BUILTIN_FINISH_V1_NAME}")
}

/// His turn 6 of a match on 30 December 2026, and both lines of the review.
fn adahime(db: &CardDb) -> (State, Vec<Action>, Vec<Action>) {
    let raw = std::fs::read_to_string(fixtures_dir().join("review-adahime.json")).expect("fixture");
    let v: serde_json::Value = serde_json::from_str(&raw).expect("json");
    let deck = |k: &str| {
        let d: BTreeMap<String, u32> = serde_json::from_value(v[k].clone()).expect("deck");
        expand_deck(&d)
    };
    let list =
        |k: &str| -> Vec<NeutralAction> { serde_json::from_value(v[k].clone()).expect("actions") };
    let mut st = new_game(
        db,
        GameConfig {
            seed: v["seed"].as_str().expect("seed").parse().expect("u64"),
            deck_a: deck("deck_a"),
            deck_b: deck("deck_b"),
            first: match v["first"].as_str() {
                Some("a") => First::A,
                Some("b") => First::B,
                _ => First::Coin,
            },
            opening_hands: None,
        },
    )
    .expect("new_game");
    for a in list("actions") {
        apply_neutral(db, &mut st, &a).expect("legal");
    }
    let line = |k: &str| {
        let mut s = st.clone();
        list(k)
            .iter()
            .map(|a| {
                let x = from_neutral(&s, a).expect("move");
                apply(db, &mut s, x.clone()).expect("legal");
                x
            })
            .collect::<Vec<_>>()
    };
    let (his, bot) = (line("his"), line("bot"));
    (st, his, bot)
}

/// Results (60 won, -60 lost) of the games played on in these worlds.
fn results(db: &CardDb, spec: &str, st: &State, line: &[Action], worlds: &[u32]) -> Vec<f32> {
    worlds
        .iter()
        .map(|w| {
            let p = rounds_look_world(spec, db, st, line, SEED, END_WORLD + w).expect("world");
            unpack_end(p).1
        })
        .collect()
}

#[test]
fn finbot_parses() {
    let h = parse_h0(&thinking());
    assert_eq!(h.finbot_path.as_deref(), Some(BUILTIN_FINISH_V1_NAME));
    let spec = AnyPolicy::H0(h).spec();
    assert!(spec.contains(",finbot=h0-finish-v1"), "{spec}");
    assert_eq!(AnyPolicy::parse_spec(&spec).expect("again").spec(), spec);
    assert_ne!(AnyPolicy::parse_spec(JUDGE).expect("judge").spec(), spec);
    let named = parse_h0(BUILTIN_FINISH_V1_SPEC);
    assert_eq!((named.plans, named.roundw, named.endw), (12, 16, 0));
    for bad in [
        format!("{JUDGE},finbot="),
        format!("{JUDGE},finbot=no-such-bot"),
        "h0:nodes=10,finbot=h0-finish-v1".to_string(),
    ] {
        assert!(AnyPolicy::parse_spec(&bad).is_err(), "{bad}");
    }
}

/// Mean and spread of the results in the first `n` worlds.
fn judged(db: &CardDb, spec: &str, st: &State, line: &[Action], n: u32) -> (f32, f32) {
    let xs = results(db, spec, st, line, &(0..n).collect::<Vec<_>>());
    let mean = xs.iter().sum::<f32>() / xs.len() as f32;
    let square = xs.iter().map(|x| (x - mean).powi(2)).sum::<f32>() / xs.len() as f32;
    (mean, square.sqrt())
}

/// Without a draw or a random result in the line there is nothing to finish. It is worth the same, but a world says
/// more: sixteen games with luck of their own go into it.
#[test]
#[cfg_attr(debug_assertions, ignore = "release: games to the end")]
fn a_calm_line_is_worth_the_same() {
    let db = load_db();
    let (st, his, _) = adahime(&db);
    let (one, spread_of_one) = judged(&db, JUDGE, &st, &his, 480);
    let (many, spread_of_many) = judged(&db, &thinking(), &st, &his, 30);
    assert!(
        (one - many).abs() < 10.0,
        "one game a world {one:.1}, sixteen {many:.1}"
    );
    assert!(
        spread_of_many < 0.5 * spread_of_one,
        "{spread_of_one:.1} with one game, {spread_of_many:.1} with sixteen"
    );
}

/// Adahime summons two random followers. A quick finish of the turn makes too little of them.
#[test]
#[cfg_attr(debug_assertions, ignore = "release: a thinking bot finishes the turn")]
fn a_thinking_finish_sees_what_the_line_is_worth() {
    let db = load_db();
    let (st, _, bot) = adahime(&db);
    let (quick, _) = judged(&db, JUDGE, &st, &bot, 480);
    let (thought, _) = judged(&db, &thinking(), &st, &bot, 30);
    assert!(
        thought >= quick + 8.0,
        "quick finish {quick:.1}, thinking finish {thought:.1}"
    );
}

/// A world gives the same number whatever was asked before it, and in another worker.
#[test]
#[cfg_attr(debug_assertions, ignore = "release: a thinking bot finishes the turn")]
fn the_answer_does_not_depend_on_the_order() {
    let db = load_db();
    let (st, _, bot) = adahime(&db);
    let spec = thinking();
    let worlds: Vec<u32> = (0..6).collect();
    let here = results(&db, &spec, &st, &bot, &worlds);
    let back: Vec<u32> = worlds.iter().rev().copied().collect();
    let mut there = std::thread::scope(|s| {
        s.spawn(|| results(&db, &spec, &st, &bot, &back))
            .join()
            .expect("worker")
    });
    there.reverse();
    assert_eq!(here, there);
}

/// `finbot` is for the review only: the bot at the table decides as without it.
#[test]
#[cfg_attr(debug_assertions, ignore = "release: two decisions")]
fn the_bot_at_the_table_does_not_ask_it() {
    let db = load_db();
    let st = replay(&db, "draw-naptime.json");
    let with = format!("{TABLE},finbot={BUILTIN_FINISH_V1_NAME}");
    let one = native(&db, &st, TABLE, 0);
    assert!(one.3 > 0, "games to the end");
    assert_eq!(one, native(&db, &st, &with, 0));
}

//! The first own draw of the chosen line comes as early as it goes (`drawfirst`), and the changed
//! lines keep what the line does after a draw (`vardraw`).

use arena_engine::{
    apply, earlier_draw, legal_actions, local_plan_lines, to_neutral, Action, AnyPolicy,
    AttackTarget, CardDb, State,
};

mod common;
use common::decide::*;
use common::*;

/// Amethyst's Naptime draws a card.
const NAPTIME: &str = "10833310";

/// A small Full, one thread.
const BASE: &str = "h0:nodes=8000,horizon=3,k=4,tkill=10000,tkroll=8,hbcheck=2000,fuseguard=1,okill=15,hbk=16,alloc=world,threads=1,lostrank=4000,order=h0-order-v60,oorder=h0-order-v60,oopen=1,ocut=1,onext=0,deal=block,net=h0-value-v112,osteps=12,xrules=thestae1+pp4+keep1+combo3,endpts=h0-endpts-v7,hand=h0-hand-v2,plans=24,planw=4,planin=30,planoopen=3,planhres=1600,rounds=2,roundw=8,roundp=24,roundin=30,roundshare=0.9/0.9/0.9/0.9/0.9,roundn0=8,roundbot=h0-quick-v9,beam=12,depth=10,roundown=0.4,planfirst=1,planbonus=1,planvar=1,planvarof=1,planbot=h0-quick-v8,roundline=1,planvarp=24,planvarin=60,rounddrop=0.02,roundeps=0.05,roundgrow=1,planrace=1,planpol=4,okcheck=32,endw=64,endp=4,endcost=0.0003,endpk=4,lostrace=1,trim=1,rsync=1";

/// Place of the first action of the line (JSON) that holds `what`.
fn place(line: &str, what: &str) -> usize {
    let line: Vec<serde_json::Value> = serde_json::from_str(line).expect("line");
    line.iter()
        .position(|a| a.to_string().contains(what))
        .unwrap_or_else(|| panic!("{what} in {line:?}"))
}

/// Kinds and played cards of a line, without their order. Places on the board may change.
fn parts(line: &str) -> Vec<String> {
    let line: Vec<serde_json::Value> = serde_json::from_str(line).expect("line");
    let mut parts: Vec<String> = line
        .iter()
        .map(|a| {
            let (kind, v) = a.as_object().expect("action").iter().next().expect("kind");
            format!(
                "{kind} {}",
                v.get("card").unwrap_or(&serde_json::Value::Null)
            )
        })
        .collect();
    parts.sort();
    parts
}

/// Two attacks and then a card that draws; an amulet that draws when it is engaged, after an attack
/// and another card. Neither order is worth more by the judge, so the draw comes first.
#[test]
#[cfg_attr(debug_assertions, ignore = "release: small Full strength")]
fn the_draw_comes_as_early_as_it_goes() {
    let db = load_db();
    for (file, draw, early) in [
        ("draw-naptime.json", NAPTIME, 0),
        ("draw-amulet.json", "engage", 1),
    ] {
        let st = replay(&db, file);
        assert_eq!(st.turn, 3, "{file}");
        for seed in [0u64, 2, 3] {
            let (_, _, late, _) = native(&db, &st, BASE, seed);
            let (idx, v, line, _) = native(&db, &st, &format!("{BASE},drawfirst=1"), seed);
            assert!(place(&late, draw) > early, "{file} seed {seed}: {late}");
            assert_eq!(place(&line, draw), early, "{file} seed {seed}: {line}");
            assert_eq!(parts(&late), parts(&line), "{file} seed {seed}");

            // The browser plays the same line and keeps the same rest.
            let (jdx, w, rest) = job_line(&db, &st, &format!("{BASE},drawfirst=1"), seed);
            assert_eq!((idx, Some(v)), (jdx, w), "{file} seed {seed}: {line}");
            let whole: Vec<serde_json::Value> = serde_json::from_str(&line).expect("line");
            assert_eq!(rest.len() + 1, whole.len(), "{file} seed {seed}: {line}");
            let first = &legal_actions(&db, &st)[jdx];
            let kind = |a: &Action| match a {
                Action::Play { .. } => "play",
                Action::Attack { .. } => "attack",
                Action::Engage { .. } => "engage",
                Action::Evolve { .. } => "evolve",
                Action::EndTurn => "end_turn",
                _ => "other",
            };
            for (a, b) in std::iter::once(first).chain(&rest).zip(&whole) {
                assert!(
                    kind(a) == "other" || b.get(kind(a)).is_some(),
                    "{file} seed {seed}: {a:?} for {b} in {line}"
                );
            }
        }
    }
}

/// Actions of `line` in the position itself up to its first own draw, and what comes after it.
fn cut_at_draw(db: &CardDb, st: &State, line: &[Action]) -> (Vec<Action>, Vec<Action>) {
    let me = st.active;
    let mut x = st.clone();
    let deck = x.player(me).deck.len();
    for (i, a) in line.iter().enumerate() {
        apply(db, &mut x, a.clone()).expect("legal line");
        if x.active == me && x.player(me).deck.len() < deck {
            return (line[..=i].to_vec(), line[i + 1..].to_vec());
        }
    }
    (line.to_vec(), Vec::new())
}

/// `vardraw`: what the plan does after a draw stays, and an action can move behind the draw.
#[test]
fn changed_lines_go_on_after_a_draw() {
    let db = load_db();
    let mut st = replay(&db, "draw-naptime.json");
    st.reseed(1);
    let me = st.active;
    // The plan: attack, Amethyst's Naptime, attack, end of turn.
    let mut x = st.clone();
    let mut plan: Vec<Action> = Vec::new();
    for what in ["attack", NAPTIME, "attack", "end_turn"] {
        let a = legal_actions(&db, &x)
            .into_iter()
            .find(|a| {
                let json = serde_json::to_string(&to_neutral(&x, a)).expect("json");
                json.contains(what)
            })
            .unwrap_or_else(|| panic!("{what} is not legal"));
        apply(&db, &mut x, a.clone()).expect("apply");
        plan.push(a);
    }
    let off = local_plan_lines(&db, &st, me, &plan, false);
    let on = local_plan_lines(&db, &st, me, &plan, true);
    let after = |line: &[Action]| cut_at_draw(&db, &st, line).1;
    let attacks = |line: &[Action]| {
        line.iter()
            .filter(|a| matches!(a, Action::Attack { .. }))
            .count()
    };
    let draw = plan_draw(&db, &st);
    let both_after = |l: &Vec<Action>| l[0] == draw && attacks(&after(l)) == 2;
    assert!(!off.iter().any(both_after), "without the key: {off:?}");
    assert!(on.iter().any(both_after), "both attacks after it: {on:?}");
    assert!(
        on.iter().any(|l| {
            let leader = AttackTarget::Leader;
            matches!(&l[0], Action::Attack { target, .. } if *target == leader)
                && attacks(&after(l)) == 1
        }),
        "another first attack, the rest as planned: {on:?}"
    );
}

/// The play of Amethyst's Naptime at the start of the turn.
fn plan_draw(db: &CardDb, st: &State) -> Action {
    legal_actions(db, st)
        .into_iter()
        .find(|a| {
            serde_json::to_string(&to_neutral(st, a))
                .expect("json")
                .contains(NAPTIME)
        })
        .expect("Amethyst's Naptime is legal")
}

#[test]
fn the_keys_parse() {
    let spec = AnyPolicy::parse_spec(&format!("{BASE},vardraw=1,drawfirst=1"))
        .expect("spec")
        .spec();
    for part in ["vardraw=1", "drawfirst=1"] {
        assert!(
            spec.split([',', ':']).any(|p| p == part),
            "{part} in {spec}"
        );
    }
    let bare = AnyPolicy::parse_spec(&format!("{BASE},vardraw=0,drawfirst=0"))
        .expect("spec")
        .spec();
    for key in ["vardraw", "drawfirst"] {
        assert!(!bare.contains(key), "{key} in {bare}");
        assert!(
            AnyPolicy::parse_spec(&format!("h0:nodes=8000,{key}=1")).is_err(),
            "{key} needs whole-turn plans"
        );
        assert!(AnyPolicy::parse_spec(&format!("{BASE},{key}=2")).is_err());
    }
}

/// Turn 11 of a match on the site, 7 life left. Frozen Fae Owl draws and boosts the hand: before Flurrying Guidance it costs the Snow Knight, the only
/// Ward. The own side's word is the same in both orders, but the enemy wins at once (the race of
/// Full: 38 points against -38). The look sees his answer, so the Owl stays where it is.
#[test]
#[cfg_attr(debug_assertions, ignore = "release: looks at dealt worlds")]
fn the_draw_stays_where_the_other_order_costs_a_ward() {
    let db = load_db();
    let (st, lines) = replay_match(&db, "draw-ward.json");
    let line = &lines["late"];
    for seed in 0..6 {
        let got = earlier_draw(BASE, &db, &st, line, seed).expect("spec");
        assert!(got.is_none(), "seed {seed}: {got:?}");
    }
}

//! Games to the end for every raced line in the first turns (`endscreen`, `endabs`, `endearly`).

use std::collections::BTreeMap;

use arena_engine::{
    apply_neutral, decode_engine_action, legal_actions, new_game, plans_look_world, policy_rng,
    rounds_look_world, world, Action, AnyPolicy, CardId, First, GameConfig, GameRng, H0Job,
    JobStep, NeutralAction, OpeningHands, Pick, Policy, State, H0,
};

mod common;
use common::*;

const NORMAGDALA: &str = "10944120";
const FENNIE: &str = "11144110";

/// A small Full: the keys that matter here, one thread.
const BASE: &str = "h0:nodes=8000,horizon=3,k=4,tkill=10000,tkroll=8,hbcheck=2000,fuseguard=1,okill=15,hbk=16,alloc=world,threads=1,lostrank=4000,order=h0-order-v60,oorder=h0-order-v60,oopen=1,ocut=1,onext=0,deal=block,net=h0-value-v112,osteps=12,xrules=thestae1+pp4+keep1+combo3,endpts=h0-endpts-v7,hand=h0-hand-v2,plans=24,planw=4,planin=30,planoopen=3,planhres=1600,rounds=2,roundw=32,roundp=24,roundin=30,roundshare=0.9/0.9/0.9/0.9/0.9,roundn0=8,roundbot=h0-quick-v9,beam=12,depth=10,roundown=0.4,planfirst=1,planbonus=1,planvar=3,planvarof=2,planbot=h0-quick-v8,roundline=1,planvarp=24,planvarin=60,rounddrop=0.02,roundeps=0.05,roundgrow=1,planrace=1,planpol=8,okcheck=32,endw=4096,endp=12,endcost=0.0003,endpk=4,lostrace=1,trim=1,rsync=1";
const SCREEN: &str = ",endabs=4,endscreen=16,endearly=3";

fn parse_h0(spec: &str) -> H0 {
    match AnyPolicy::parse_spec(spec).unwrap_or_else(|e| panic!("{spec}: {e}")) {
        AnyPolicy::H0(h) => h,
        other => panic!("{spec} parsed as {other:?}"),
    }
}

fn expand_deck(counts: &BTreeMap<String, u32>) -> Vec<CardId> {
    counts
        .iter()
        .flat_map(|(k, &n)| {
            let id = CardId::parse(k).unwrap_or_else(|| panic!("id {k}"));
            std::iter::repeat_n(id, n as usize)
        })
        .collect()
}

fn replay(db: &arena_engine::CardDb, file: &str) -> State {
    let raw = std::fs::read_to_string(fixtures_dir().join(file)).expect(file);
    let v: serde_json::Value = serde_json::from_str(&raw).expect("json");
    let deck = |k: &str| -> Vec<CardId> {
        expand_deck(&serde_json::from_value(v[k].clone()).expect("deck"))
    };
    let hand = |k: &str| -> Vec<CardId> {
        let ids: Vec<String> = serde_json::from_value(v["opening_hands"][k].clone()).expect("hand");
        ids.iter().map(|s| cid(s)).collect()
    };
    let first = if v["first"].as_str() == Some("b") {
        First::B
    } else {
        First::A
    };
    let mut st = new_game(
        db,
        GameConfig {
            seed: 0,
            deck_a: deck("deck_a"),
            deck_b: deck("deck_b"),
            first,
            opening_hands: Some(OpeningHands {
                a: hand("a"),
                b: hand("b"),
            }),
        },
    )
    .expect("new_game");
    for (i, step) in v["steps"].as_array().expect("steps").iter().enumerate() {
        let neu: NeutralAction =
            serde_json::from_value(step[0].clone()).unwrap_or_else(|e| panic!("step {i}: {e}"));
        let picks: Vec<Pick> =
            serde_json::from_value(step[1].clone()).unwrap_or_else(|e| panic!("step {i}: {e}"));
        st.rng = GameRng::scripted(picks, 0);
        apply_neutral(db, &mut st, &neu).unwrap_or_else(|e| panic!("step {i} {neu:?}: {e:?}"));
    }
    st
}

/// Native decision: index, value, the chosen line as JSON, games to the end.
fn native(
    db: &arena_engine::CardDb,
    st: &State,
    spec: &str,
    seed: u64,
) -> (usize, f32, String, u32) {
    let legal = legal_actions(db, st);
    let mut h = parse_h0(spec);
    h.arm_explain();
    let idx = h.choose(db, st, &legal, &mut policy_rng(seed));
    let v = h.last_value().expect("value");
    let pe = h.take_explain().expect("explain").plans.expect("plans");
    let line = serde_json::to_string(&pe.candidates[pe.chosen].actions).expect("line");
    let games = pe
        .rounds
        .as_ref()
        .and_then(|r| r.end.as_ref())
        .map_or(0, |e| e.games);
    (idx, v, line, games)
}

fn job(db: &arena_engine::CardDb, st: &State, spec: &str, seed: u64) -> (usize, Option<f32>) {
    let (mut job, mut step) = H0Job::start(db, st, spec, seed).unwrap_or_else(|e| panic!("{e}"));
    loop {
        match step {
            JobStep::Done { index, value } => return (index as usize, value),
            JobStep::Kill { roll: true } => {
                let out = arena_engine::kill_roll(db, st, spec, seed).expect("kill_roll");
                step = job.provide_kill_roll(db, out).expect("provide_kill_roll");
            }
            JobStep::Kill { roll: false } => {
                let out = arena_engine::kill_det(db, st, spec, seed).expect("kill_det");
                step = job.provide_kill_det(db, out).expect("provide_kill_det");
            }
            JobStep::AwaitRoll => step = JobStep::Kill { roll: true },
            JobStep::Worlds { budgets } => {
                let outs: Vec<_> = budgets
                    .iter()
                    .enumerate()
                    .map(|(r, b)| world(db, st, spec, seed, r, *b).expect("world"))
                    .collect();
                step = job.finish(db, &outs).expect("finish");
            }
            JobStep::Tasks {
                plan_seed,
                plans,
                tasks,
                ..
            } => {
                let lines: Vec<Vec<Action>> = plans
                    .iter()
                    .map(|p| {
                        p.iter()
                            .map(|s| decode_engine_action(s).expect("action"))
                            .collect()
                    })
                    .collect();
                let values: Vec<f32> = tasks
                    .iter()
                    .map(|t| {
                        let line = &lines[t.plan as usize];
                        if t.stage >= 2 && t.stage % 2 == 0 {
                            rounds_look_world(spec, db, st, line, plan_seed, t.world).expect("race")
                        } else {
                            plans_look_world(spec, db, st, line, plan_seed, t.world).expect("look")
                        }
                    })
                    .collect();
                step = job
                    .provide_tasks(db, &values, false)
                    .expect("provide_tasks");
            }
        }
    }
}

/// A cheaper card pays off after the race's last half-turn. Without the screening the line loses
/// the race and never gets a game to the end.
#[test]
#[cfg_attr(debug_assertions, ignore = "release: screening Full strength")]
fn screening_finds_the_card_that_pays_later() {
    let db = load_db();
    for (file, card) in [
        ("gifts-normagdala.json", NORMAGDALA),
        ("gifts-fennie.json", FENNIE),
    ] {
        let st = replay(&db, file);
        assert_eq!(st.turn, 3, "{file}");
        for seed in [0u64, 1, 2] {
            let (_, _, line, games) = native(&db, &st, &format!("{BASE}{SCREEN}"), seed);
            assert!(
                line.contains(&format!("{{\"card\":\"{card}\"}}")),
                "{file} seed {seed}: {line}"
            );
            assert!(games >= 16 * 3, "{file} seed {seed}: {games} games");
            let (_, _, line, _) = native(&db, &st, BASE, seed);
            assert!(
                !line.contains(&format!("{{\"card\":\"{card}\"}}")),
                "{file} seed {seed}: the old Full: {line}"
            );
        }
    }
}

#[test]
#[cfg_attr(debug_assertions, ignore = "release: screening job matches native")]
fn screening_job_matches_native() {
    let db = load_db();
    for file in ["gifts-normagdala.json", "gifts-fennie.json"] {
        let st = replay(&db, file);
        for (keys, seed) in [
            (SCREEN, 0u64),
            (",endabs=4,endscreen=16", 1),
            (",endscreen=24,endscreenn=6", 2),
            (",endabs=6", 3),
        ] {
            let spec = format!("{BASE}{keys}");
            let (idx, v, line, _) = native(&db, &st, &spec, seed);
            let (jdx, w) = job(&db, &st, &spec, seed);
            assert_eq!(idx, jdx, "{file} {keys}: {line}");
            assert_eq!(Some(v), w, "{file} {keys}: {line}");
        }
    }
}

/// After the bot's turn `endearly` the keys change nothing.
#[test]
#[cfg_attr(debug_assertions, ignore = "release: endearly switches the keys off")]
fn endearly_switches_the_keys_off() {
    let db = load_db();
    let st = replay(&db, "gifts-fennie.json");
    for seed in [0u64, 1] {
        let off = native(&db, &st, BASE, seed);
        let late = native(
            &db,
            &st,
            &format!("{BASE},endabs=4,endscreen=16,endearly=2"),
            seed,
        );
        assert_eq!(off, late, "seed {seed}");
        let on = native(&db, &st, &format!("{BASE},endabs=4,endscreen=16"), seed);
        let early = native(&db, &st, &format!("{BASE}{SCREEN}"), seed);
        assert_eq!(on, early, "seed {seed}");
        assert_ne!(off.2, on.2, "seed {seed}");
    }
}

#[test]
fn screening_keys_parse() {
    let h = AnyPolicy::parse_spec(&format!(
        "{BASE},endabs=4,endscreen=16,endscreenn=24,endearly=3"
    ))
    .expect("spec");
    let spec = h.spec();
    for part in ["endabs=4", "endscreen=16", "endscreenn=24", "endearly=3"] {
        assert!(
            spec.split([',', ':']).any(|p| p == part),
            "{part} in {spec}"
        );
    }
    let bare = AnyPolicy::parse_spec(BASE).expect("spec").spec();
    for key in ["endabs", "endscreen", "endscreenn", "endearly"] {
        assert!(!bare.contains(key), "{key} in {bare}");
        assert!(
            AnyPolicy::parse_spec(&format!("h0:nodes=8000,{key}=4")).is_err(),
            "{key} needs a race"
        );
    }
    for bad in [
        "endabs=-1",
        "endabs=61",
        "endscreen=1025",
        "endscreenn=1",
        "endearly=41",
        "endscreen=x",
    ] {
        assert!(
            AnyPolicy::parse_spec(&format!("{BASE},{bad}")).is_err(),
            "{bad}"
        );
    }
}

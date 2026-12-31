//! One decision of Full strength at a recorded position, natively and as a browser job.

use std::collections::BTreeMap;

use arena_engine::{
    apply, apply_neutral, decode_engine_action, from_neutral, kill_det, kill_roll, legal_actions,
    new_game, plans_look_world, policy_rng, rounds_look_world, world, Action, AnyPolicy, CardDb,
    CardId, First, GameConfig, GameRng, H0Job, JobStep, NeutralAction, OpeningHands, Pick, Policy,
    State, H0,
};

use super::{cid, fixtures_dir};

pub fn parse_h0(spec: &str) -> H0 {
    match AnyPolicy::parse_spec(spec).unwrap_or_else(|e| panic!("{spec}: {e}")) {
        AnyPolicy::H0(h) => h,
        other => panic!("{spec} parsed as {other:?}"),
    }
}

pub fn expand_deck(counts: &BTreeMap<String, u32>) -> Vec<CardId> {
    counts
        .iter()
        .flat_map(|(k, &n)| {
            let id = CardId::parse(k).unwrap_or_else(|| panic!("id {k}"));
            std::iter::repeat_n(id, n as usize)
        })
        .collect()
}

/// A recorded match up to a turn (`tests/fixtures/*.json`: lists, opening hands, steps with their rolls).
pub fn replay(db: &CardDb, file: &str) -> State {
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

/// A match on the site up to a turn, from its seed and moves, and the lines that the fixture keeps for
/// that place.
pub fn replay_match(db: &CardDb, file: &str) -> (State, BTreeMap<String, Vec<Action>>) {
    let raw = std::fs::read_to_string(fixtures_dir().join(file)).expect(file);
    let v: serde_json::Value = serde_json::from_str(&raw).expect("json");
    let deck = |k: &str| expand_deck(&serde_json::from_value(v[k].clone()).expect("deck"));
    let mut st = new_game(
        db,
        GameConfig {
            seed: v["seed"].as_str().expect("seed").parse().expect("u64"),
            deck_a: deck("deck_a"),
            deck_b: deck("deck_b"),
            first: First::Coin,
            opening_hands: None,
        },
    )
    .expect("new_game");
    let moves: Vec<NeutralAction> = serde_json::from_value(v["actions"].clone()).expect("actions");
    for a in &moves {
        apply_neutral(db, &mut st, a).expect("legal");
    }
    let lines: BTreeMap<String, Vec<NeutralAction>> =
        serde_json::from_value(v["lines"].clone()).expect("lines");
    let read = |line: &[NeutralAction]| -> Vec<Action> {
        let mut s = st.clone();
        line.iter()
            .map(|a| {
                let x = from_neutral(&s, a).expect("move");
                apply(db, &mut s, x.clone()).expect("legal");
                x
            })
            .collect()
    };
    let lines = lines.iter().map(|(k, l)| (k.clone(), read(l))).collect();
    (st, lines)
}

/// Native decision: index, value, the chosen line as JSON, games to the end.
pub fn native(db: &CardDb, st: &State, spec: &str, seed: u64) -> (usize, f32, String, u32) {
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

/// The same decision through the job protocol of the browser: index and value.
pub fn job(db: &CardDb, st: &State, spec: &str, seed: u64) -> (usize, Option<f32>) {
    let (index, value, _) = job_line(db, st, spec, seed);
    (index, value)
}

/// Index, value and what the browser keeps as the rest of the line.
pub fn job_line(
    db: &CardDb,
    st: &State,
    spec: &str,
    seed: u64,
) -> (usize, Option<f32>, Vec<Action>) {
    let (mut job, mut step) = H0Job::start(db, st, spec, seed).unwrap_or_else(|e| panic!("{e}"));
    loop {
        match step {
            JobStep::Done { index, value } => {
                let rest = job.remaining_plan_steps();
                let rest = rest.into_iter().map(|(_, a)| a).collect();
                return (index as usize, value, rest);
            }
            JobStep::Kill { roll: true } => {
                let out = kill_roll(db, st, spec, seed).expect("kill_roll");
                step = job.provide_kill_roll(db, out).expect("provide_kill_roll");
            }
            JobStep::Kill { roll: false } => {
                let out = kill_det(db, st, spec, seed).expect("kill_det");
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

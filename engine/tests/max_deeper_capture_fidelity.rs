//! Native `H0::choose` (threads=1) vs stepped `H0Job` on tablet capture bot decisions.
//! Run: `cargo test --release -p arena-engine --test max_deeper_capture_fidelity -- --ignored --nocapture`

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use arena_engine::{
    apply_neutral, kill_det, kill_roll, legal_actions, new_game, policy_rng, world, AnyPolicy,
    CardDb, First, GameConfig, H0Job, JobStep, KillDetOutcome, KillRollOutcome, Phase, PlayerId,
    Policy, WorldOutcome, H0,
};
use serde_json::Value;

mod common;
use common::load_recorded_db;

/// Previous served Max (`oopen=2,hres=1200`) vs the adopted candidate (`oopen=3,hres=1600`), threads=1.
const SPECS: &[(&str, &str)] = &[
    (
        "max_today",
        "h0:nodes=64000,horizon=3,k=16,tkill=10000,tkroll=8,hbcheck=2000,fuseguard=1,okill=15,hbk=16,alloc=world,threads=1,lostrank=4000,order=h0-order-v59,oorder=h0-order-v59,oopen=2,onext=0,osteps=12,deal=block,net=h0-value-v106,mull=leaf,mulls=256,hres=1200",
    ),
    (
        "candidate",
        "h0:nodes=64000,horizon=3,k=16,tkill=10000,tkroll=8,hbcheck=2000,fuseguard=1,okill=15,hbk=16,alloc=world,threads=1,lostrank=4000,order=h0-order-v59,oorder=h0-order-v59,oopen=3,onext=0,osteps=12,deal=block,net=h0-value-v106,mull=leaf,mulls=256,hres=1600",
    ),
];

fn repo_root() -> PathBuf {
    let mut d = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    d.pop();
    d
}

fn parse_h0(spec: &str) -> H0 {
    match AnyPolicy::parse_spec(spec).unwrap_or_else(|e| panic!("{spec}: {e}")) {
        AnyPolicy::H0(h) => h,
        other => panic!("{spec} parsed as {other:?}"),
    }
}

fn deck_from_json(v: &Value) -> Vec<arena_engine::CardId> {
    let map = v.as_object().expect("deck object");
    let mut sorted = BTreeMap::new();
    for (id, n) in map {
        sorted.insert(id.clone(), n.as_u64().unwrap_or(0) as usize);
    }
    let mut out = Vec::new();
    for (id, count) in sorted {
        let cid = arena_engine::CardId::parse(&id).unwrap_or_else(|| panic!("bad id {id}"));
        out.extend(std::iter::repeat_n(cid, count));
    }
    out
}

fn replay_ok(db: &CardDb, cap: &Value) -> bool {
    let Ok(st) = replay_to(db, cap, usize::MAX) else {
        return false;
    };
    drop(st);
    true
}

fn replay_to(db: &CardDb, cap: &Value, n: usize) -> Result<arena_engine::State, String> {
    let seed = cap["seed"]
        .as_str()
        .and_then(|s| s.parse::<u64>().ok())
        .or_else(|| cap["seed"].as_u64())
        .ok_or("seed")?;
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
    .map_err(|e| e.to_string())?;
    let actions = cap["actions"].as_array().ok_or("actions")?;
    for step in actions.iter().take(n) {
        if step.get("reseed").is_some() {
            st.reseed(step["reseed"].as_u64().expect("reseed"));
            continue;
        }
        let mut body = serde_json::Map::new();
        for (k, v) in step.as_object().ok_or("action object")? {
            if k == "value" || k == "bot_value" {
                continue;
            }
            body.insert(k.clone(), v.clone());
        }
        let neu: arena_engine::NeutralAction =
            serde_json::from_value(Value::Object(body)).map_err(|e| e.to_string())?;
        apply_neutral(db, &mut st, &neu).map_err(|e| e.to_string())?;
    }
    Ok(st)
}

fn action_player(step: &Value) -> Option<PlayerId> {
    if step.get("reseed").is_some() {
        return None;
    }
    let obj = step.as_object()?;
    for key in [
        "mulligan", "play", "attack", "evolve", "engage", "fuse", "bonus_pp", "choose", "confirm",
        "end_turn",
    ] {
        if let Some(inner) = obj.get(key).and_then(|v| v.as_object()) {
            if let Some(p) = inner.get("player").and_then(|v| v.as_str()) {
                return match p {
                    "a" | "A" => Some(PlayerId::A),
                    "b" | "B" => Some(PlayerId::B),
                    _ => continue,
                };
            }
        }
    }
    None
}

fn bot_seed_at_ply(cap: &Value, human: PlayerId, ply: usize) -> u64 {
    let bot = human.opponent();
    let base = cap["seed"]
        .as_str()
        .and_then(|s| s.parse::<u64>().ok())
        .or_else(|| cap["seed"].as_u64())
        .expect("seed");
    let actions = cap["actions"].as_array().expect("actions");
    let mut bot_seq = 0u64;
    for step in actions.iter().take(ply) {
        if let Some(who) = action_player(step) {
            if who == bot {
                bot_seq += 1;
            }
        }
    }
    base + bot_seq
}

#[derive(Clone)]
struct Moment {
    game_id: String,
    turn: u32,
    ply: usize,
    seed: u64,
}

fn collect_moments(db: &CardDb, cap: &Value) -> Vec<Moment> {
    let Some(human_side) = cap.get("humanSide").and_then(|v| v.as_str()) else {
        return vec![];
    };
    let human = match human_side {
        "a" | "A" => PlayerId::A,
        "b" | "B" => PlayerId::B,
        _ => return vec![],
    };
    if !replay_ok(db, cap) {
        return vec![];
    }
    let bot = human.opponent();
    let actions = cap["actions"].as_array().expect("actions");
    let mut out = Vec::new();
    let mut turn_no = 0u32;
    let mut in_turn = false;

    for (ply, step) in actions.iter().enumerate() {
        let st = replay_to(db, cap, ply).expect("replay");
        if matches!(st.phase, Phase::Main) && st.active == bot && !in_turn {
            in_turn = true;
            turn_no += 1;
        }
        if matches!(st.phase, Phase::Main) && st.active == bot {
            out.push(Moment {
                game_id: cap
                    .get("game_id")
                    .and_then(|v| v.as_str())
                    .unwrap_or("?")
                    .to_string(),
                turn: turn_no.max(1),
                ply,
                seed: bot_seed_at_ply(cap, human, ply),
            });
        }
        if let Some(et) = step.get("end_turn") {
            if et.get("player").and_then(|v| v.as_str())
                == Some(if bot == PlayerId::A { "a" } else { "b" })
            {
                in_turn = false;
            }
        }
    }
    out
}

fn pick_moments(all: &mut [Moment], target: usize) -> Vec<Moment> {
    fn bucket(m: &Moment) -> usize {
        if m.turn <= 3 {
            0
        } else if m.turn <= 7 {
            1
        } else {
            2
        }
    }
    let mut pools: [Vec<usize>; 3] = [vec![], vec![], vec![]];
    for (i, m) in all.iter().enumerate() {
        pools[bucket(m)].push(i);
    }
    let per = target.div_ceil(3);
    let mut chosen = Vec::new();
    let mut seen_games = std::collections::HashSet::new();
    for pool in &mut pools {
        pool.sort_by_key(|&i| (all[i].turn, all[i].game_id.clone()));
        let mut n = 0usize;
        for &i in pool.iter() {
            if seen_games.contains(&all[i].game_id) {
                continue;
            }
            chosen.push(all[i].clone());
            seen_games.insert(all[i].game_id.clone());
            n += 1;
            if n >= per || chosen.len() >= target {
                break;
            }
        }
    }
    if chosen.len() < target {
        let mut rest = all.to_vec();
        rest.sort_by_key(|m| (m.turn, m.game_id.clone()));
        for m in rest {
            if chosen.len() >= target {
                break;
            }
            if !chosen
                .iter()
                .any(|c| c.ply == m.ply && c.game_id == m.game_id)
            {
                chosen.push(m);
            }
        }
    }
    chosen.truncate(target);
    chosen
}

fn serde_round<T: serde::Serialize + serde::de::DeserializeOwned>(v: &T) -> T {
    serde_json::from_str(&serde_json::to_string(v).unwrap()).unwrap()
}

fn drive_job(spec: &str, db: &CardDb, st: &arena_engine::State, seed: u64) -> (usize, Option<f32>) {
    let (mut job, mut step) = H0Job::start(db, st, spec, seed).unwrap_or_else(|e| panic!("{e}"));
    loop {
        match step {
            JobStep::Done { index, value } => return (index as usize, value),
            JobStep::Kill { roll } => {
                if roll {
                    let out: KillRollOutcome =
                        serde_round(&kill_roll(db, st, spec, seed).expect("kill_roll"));
                    step = job.provide_kill_roll(db, out).expect("provide_kill_roll");
                } else {
                    let out: KillDetOutcome =
                        serde_round(&kill_det(db, st, spec, seed).expect("kill_det"));
                    step = job.provide_kill_det(db, out).expect("provide_kill_det");
                }
            }
            JobStep::AwaitRoll => step = JobStep::Kill { roll: true },
            JobStep::Tasks { .. } => panic!("unexpected plans tasks step"),
            JobStep::Worlds { budgets } => {
                let mut outs = Vec::with_capacity(budgets.len());
                for (r, &budget) in budgets.iter().enumerate() {
                    let wo: WorldOutcome =
                        serde_round(&world(db, st, spec, seed, r, budget).expect("world"));
                    outs.push(wo);
                }
                step = job.finish(db, &outs).expect("finish");
            }
        }
    }
}

fn native_choose(
    spec: &str,
    db: &CardDb,
    st: &arena_engine::State,
    seed: u64,
) -> (usize, Option<f32>) {
    let legal = legal_actions(db, st);
    let mut h0 = parse_h0(spec);
    h0.threads = 1;
    let mut rng = policy_rng(seed);
    let idx = h0.choose(db, st, &legal, &mut rng);
    (idx, h0.last_value())
}

fn capture_paths(root: &Path) -> Vec<PathBuf> {
    let mut paths = Vec::new();
    let captures = root.join("captures");
    if captures.is_dir() {
        if let Ok(entries) = fs::read_dir(&captures) {
            for month in entries.flatten() {
                if month.path().is_dir() {
                    if let Ok(files) = fs::read_dir(month.path()) {
                        for f in files.flatten() {
                            let p = f.path();
                            if p.extension().is_some_and(|e| e == "json") {
                                paths.push(p);
                            }
                        }
                    }
                }
            }
        }
    }
    paths.sort();
    paths
}

#[test]
#[ignore = "measurement harness for max deeper reply brief"]
fn capture_choose_job_fidelity() {
    let db = load_recorded_db();
    let root = repo_root();
    let paths = capture_paths(&root);
    assert!(!paths.is_empty(), "no captures under {}", root.display());

    let mut all_moments = Vec::new();
    let mut skipped = 0usize;
    for path in &paths {
        let cap: Value =
            serde_json::from_str(&fs::read_to_string(path).expect("read")).expect("json");
        if cap.get("source").and_then(|v| v.as_str()) != Some("browser") {
            continue;
        }
        let moments = collect_moments(&db, &cap);
        if moments.is_empty() && cap.get("humanSide").is_some() {
            skipped += 1;
        }
        all_moments.extend(moments);
    }

    let picked = pick_moments(&mut all_moments, 30);
    let mut band = [0usize; 3];
    for m in &picked {
        band[if m.turn <= 3 {
            0
        } else if m.turn <= 7 {
            1
        } else {
            2
        }] += 1;
    }
    eprintln!(
        "captures={} browser_moments={} picked={} skipped_empty={} bands(early/mid/late)={}/{}/{}",
        paths.len(),
        all_moments.len(),
        picked.len(),
        skipped,
        band[0],
        band[1],
        band[2]
    );
    for m in &picked {
        eprintln!(
            "  moment game_id={} turn={} ply={} seed={}",
            m.game_id, m.turn, m.ply, m.seed
        );
    }
    for (label, spec) in SPECS {
        let h = parse_h0(spec);
        eprintln!(
            "parsed {label}: oopen={} hres={} nodes={} k={}",
            h.oopen, h.hres, h.node_cap, h.determinizations
        );
        assert!(h.oopen >= 2, "{label} oopen capped or dropped: {}", h.oopen);
    }
    let cand = parse_h0(SPECS[1].1);
    assert_eq!(cand.oopen, 3, "job/native parse must keep oopen=3");
    assert_eq!(cand.hres, 1600, "job/native parse must keep hres=1600");

    for (label, spec) in SPECS {
        let mut same = 0usize;
        let mut max_dv = 0.0f32;
        let mut mismatches = 0usize;
        let mut by_game: BTreeMap<String, Value> = BTreeMap::new();
        for p in &paths {
            let cap: Value =
                serde_json::from_str(&fs::read_to_string(p).expect("read")).expect("json");
            if let Some(gid) = cap.get("game_id").and_then(|v| v.as_str()) {
                by_game.entry(gid.to_string()).or_insert(cap);
            }
        }
        for m in &picked {
            let cap = by_game.get(&m.game_id).expect("cap for game_id");
            let st = replay_to(&db, cap, m.ply).expect("replay");
            let (ni, nv) = native_choose(spec, &db, &st, m.seed);
            let (ji, jv) = drive_job(spec, &db, &st, m.seed);
            if ni == ji {
                same += 1;
            } else {
                mismatches += 1;
            }
            if let (Some(a), Some(b)) = (nv, jv) {
                let d = (a - b).abs();
                if d > max_dv {
                    max_dv = d;
                }
            }
        }
        eprintln!(
            "Fidelity {label}: same_action {}/{} mismatches={} max_abs_value_delta={max_dv:.6}",
            same,
            picked.len(),
            mismatches
        );
    }
}

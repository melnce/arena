//! Representative Max / Full-strength world-search profile, identity dump, and timings.
//!
//! ```text
//! cargo test --release -p arena-engine --features h0-prof --test h0_engine_speed -- --ignored --nocapture
//! ```
//!
//! `ARENA_SPEED_MODE=profile|identity|time` (default `profile`).
//! `ARENA_SPEED_OUT=/tmp/engine-speed` writes JSON.
//! `ARENA_SPEED_N_FOREST` / `ARENA_SPEED_N_OTHER` cap the fixture slices.
//! `ARENA_SPEED_LIVE=1` also runs `H0::choose` (plan-step rollout spec and live Max).

use std::fs;
use std::path::PathBuf;
use std::time::Instant;

use serde_json::{json, Value};

mod common;
use common::{load_recorded_db, repo_root};

use arena_engine::{
    acting_player, apply_neutral, legal_actions, new_game, policy_rng, rollout_spec, world_skip,
    AnyPolicy, CardDb, First, GameConfig, H0Job, JobStep, Policy, H0,
};

const DEFAULT_MAX: &str = "h0:nodes=64000,horizon=3,k=16,tkill=10000,tkroll=8,hbcheck=2000,fuseguard=1,okill=15,hbk=16,alloc=world,threads=8,lostrank=4000,order=h0-order-v59,oorder=h0-order-v59,oopen=3,onext=0,osteps=12,deal=block,net=h0-value-v106,mull=leaf,mulls=256,hres=1600,bestof=2,xrules=thestae1";
const DEFAULT_STRONG: &str = "h0:nodes=64000,horizon=3,k=16,tkill=10000,tkroll=8,hbcheck=2000,fuseguard=1,okill=15,hbk=16,alloc=world,threads=8,lostrank=4000,order=h0-order-v59,oorder=h0-order-v59,oopen=1,onext=0,osteps=12,deal=block,net=h0-value-v106,mull=leaf,mulls=256,xrules=thestae1";

#[derive(Clone)]
struct Pos {
    bucket: &'static str,
    path: String,
    turn: u64,
    ply: usize,
    n_steps: u64,
    live: bool,
}

fn env_u(name: &str, default: usize) -> usize {
    std::env::var(name)
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(default)
}

fn out_dir() -> PathBuf {
    PathBuf::from(std::env::var("ARENA_SPEED_OUT").unwrap_or_else(|_| "/tmp/engine-speed".into()))
}

fn deck_from_json(v: &Value) -> Vec<arena_engine::CardId> {
    let map = v.as_object().expect("deck object");
    let mut ids = Vec::new();
    let mut keys: Vec<_> = map.keys().cloned().collect();
    keys.sort();
    for k in keys {
        let n = map[&k].as_u64().unwrap_or(0) as usize;
        let cid = arena_engine::CardId::parse(&k).unwrap_or_else(|| panic!("bad id {k}"));
        ids.extend(std::iter::repeat_n(cid, n));
    }
    ids
}

fn replay_to(db: &CardDb, cap: &Value, n: usize) -> arena_engine::State {
    let seed = cap["seed"]
        .as_str()
        .and_then(|s| s.parse::<u64>().ok())
        .or_else(|| cap["seed"].as_u64())
        .expect("seed");
    let mut st = new_game(
        db,
        GameConfig {
            seed,
            deck_a: deck_from_json(&cap["deckA"]),
            deck_b: deck_from_json(&cap["deckB"]),
            first: match cap.get("first").and_then(|v| v.as_str()) {
                Some("b") | Some("B") => First::B,
                Some("a") | Some("A") => First::A,
                _ => First::Coin,
            },
            opening_hands: None,
        },
    )
    .expect("new_game");
    for step in cap["actions"].as_array().expect("actions").iter().take(n) {
        if step.get("reseed").is_some() {
            continue;
        }
        let mut body = step.clone();
        if let Some(obj) = body.as_object_mut() {
            obj.remove("value");
            obj.remove("bot_value");
        }
        apply_neutral(db, &mut st, &serde_json::from_value(body).expect("neutral")).ok();
    }
    st
}

fn bot_seed_at_ply(cap: &Value, bot: &str, ply: usize) -> u64 {
    let base = cap["seed"]
        .as_str()
        .and_then(|s| s.parse::<u64>().ok())
        .or_else(|| cap["seed"].as_u64())
        .expect("seed");
    let mut seq = 0u64;
    let actions = cap["actions"].as_array().expect("actions");
    for step in actions.iter().take(ply) {
        if step.get("reseed").is_some() {
            continue;
        }
        let Some(obj) = step.as_object() else {
            continue;
        };
        if obj.values().any(|v| {
            v.get("player")
                .and_then(|p| p.as_str())
                .is_some_and(|p| p.eq_ignore_ascii_case(bot))
        }) {
            seq += 1;
        }
    }
    base.wrapping_add(seq)
}

fn load_positions() -> (Vec<Pos>, Vec<Pos>) {
    let root = repo_root();
    let list: Value = serde_json::from_str(
        &fs::read_to_string(root.join("ui/tests/fixtures/max-speed-turns.json")).expect("list"),
    )
    .expect("json");
    let n_forest = env_u("ARENA_SPEED_N_FOREST", 30);
    let n_other = env_u("ARENA_SPEED_N_OTHER", 10);
    let parse = |bucket: &'static str, arr: &Value, n: usize| -> Vec<Pos> {
        arr.as_array()
            .expect("arr")
            .iter()
            .take(n)
            .map(|t| {
                let policy = t["policy"].as_str().unwrap_or("");
                Pos {
                    bucket,
                    path: t["path"].as_str().expect("path").to_string(),
                    turn: t["turn"].as_u64().unwrap_or(0),
                    ply: t["start_ply"].as_u64().unwrap_or(0) as usize,
                    n_steps: t["n_steps"].as_u64().unwrap_or(0),
                    live: policy.contains("bestof=2") && policy.contains("oopen=3"),
                }
            })
            .collect()
    };
    (
        parse("forest", &list["forest"], n_forest),
        parse("other", &list["other"], n_other),
    )
}

fn load_cap(pos: &Pos) -> Option<Value> {
    let path = repo_root().join(&pos.path);
    if !path.exists() {
        eprintln!("skip missing {}", path.display());
        return None;
    }
    Some(serde_json::from_str(&fs::read_to_string(path).expect("cap")).expect("json"))
}

fn parse_h0(spec: &str) -> H0 {
    match AnyPolicy::parse_spec(spec).unwrap_or_else(|e| panic!("{spec}: {e}")) {
        AnyPolicy::H0(h) => h,
        other => panic!("{spec} parsed as {other:?}"),
    }
}

fn world_budget(db: &CardDb, spec: &str, st: &arena_engine::State, seed: u64) -> u32 {
    match H0Job::start(db, st, spec, seed) {
        Ok((_job, JobStep::Worlds { budgets })) => budgets.first().copied().unwrap_or(4_000),
        Ok(_) => 4_000,
        Err(_) => 4_000,
    }
}

fn spec_threads(spec: &str, threads: u32) -> String {
    if spec.contains("threads=") {
        spec.split(',')
            .map(|p| {
                if p.starts_with("threads=") {
                    format!("threads={threads}")
                } else {
                    p.to_string()
                }
            })
            .collect::<Vec<_>>()
            .join(",")
    } else {
        format!("{spec},threads={threads}")
    }
}

fn print_positions(forest: &[Pos], other: &[Pos]) {
    println!(
        "=== positions ({} forest, {} other) ===",
        forest.len(),
        other.len()
    );
    for (i, p) in forest.iter().chain(other.iter()).enumerate() {
        println!(
            "  {i:2} {:>6} t{:<2} ply={:<3} steps={:<2} {} {}",
            p.bucket,
            p.turn,
            p.ply,
            p.n_steps,
            if p.live { "live-max" } else { "plan/other" },
            p.path.rsplit('/').next().unwrap_or(&p.path)
        );
    }
}

#[test]
fn fixture_positions_cover_forest_and_other() {
    let (forest, other) = load_positions();
    assert!(forest.len() >= 30, "forest={}", forest.len());
    assert!(other.len() >= 10, "other={}", other.len());
    assert!(forest.iter().filter(|p| p.live).count() >= 6);
}

#[test]
#[ignore = "engine speed profile / identity / timing; long"]
fn engine_speed() {
    let mode = std::env::var("ARENA_SPEED_MODE").unwrap_or_else(|_| "profile".into());
    match mode.as_str() {
        "identity" => run_identity(),
        "time" => run_time(),
        _ => run_profile(),
    }
}

fn run_profile() {
    #[cfg(not(feature = "h0-prof"))]
    {
        panic!("profile mode needs --features h0-prof");
    }
    #[cfg(feature = "h0-prof")]
    {
        use arena_engine::{
            merge_decisions, plan_base_from_spec, reset_decision, take_decision, DecisionProf,
        };
        let db = load_recorded_db();
        let (forest, other) = load_positions();
        print_positions(&forest, &other);
        let out = out_dir();
        fs::create_dir_all(&out).ok();

        // world_skip refuses bestof>1; Max plan-step uses rollout_spec (bestof=1).
        // Full strength has no bestof. Both are the search kernel the browser worlds run.
        let jobs = [
            ("max-rollout", DEFAULT_MAX, true),
            ("strong", DEFAULT_STRONG, false),
        ];

        let mut report = Vec::new();
        for (label, spec0, rollout) in jobs {
            let spec = spec_threads(spec0, 1);
            let search_spec = if rollout {
                rollout_spec(&spec).expect("rollout")
            } else {
                spec.clone()
            };
            let mut rows: Vec<DecisionProf> = Vec::new();
            let mut n_forest = 0u32;
            let mut n_other = 0u32;
            for pos in forest.iter().chain(other.iter()) {
                let Some(cap) = load_cap(pos) else { continue };
                let st = replay_to(&db, &cap, pos.ply);
                if legal_actions(&db, &st).is_empty() {
                    continue;
                }
                let me = acting_player(&st);
                let bot = if me == arena_engine::PlayerId::A {
                    "a"
                } else {
                    "b"
                };
                let seed = bot_seed_at_ply(&cap, bot, pos.ply);
                let base = plan_base_from_spec(&search_spec, &st, me, seed).unwrap_or(st.clone());
                let budget = world_budget(&db, &search_spec, &base, seed);
                reset_decision();
                let t0 = Instant::now();
                match world_skip(&db, &base, &search_spec, seed, 0, budget, 0) {
                    Ok(_) => {
                        let prof = take_decision(t0.elapsed());
                        if pos.bucket == "forest" {
                            n_forest += 1;
                        } else {
                            n_other += 1;
                        }
                        rows.push(prof);
                    }
                    Err(e) => eprintln!("world_skip {label} {} t{}: {e}", pos.path, pos.turn),
                }
            }
            assert!(!rows.is_empty(), "{label}: no profiles");
            let merged = merge_decisions(&rows);
            println!(
                "\n=== {label} threads=1 world_skip r=0 ({} runs, forest={n_forest} other={n_other}) wall_ms={:.1} ===",
                rows.len(),
                merged.wall_ns as f64 / 1e6
            );
            println!(
                "{:<14} {:>8} {:>10} {:>10} {:>12}",
                "zone", "share", "calls", "ms", "ns/call"
            );
            for z in &merged.zones {
                if z.calls == 0 {
                    continue;
                }
                let ms = z.ns as f64 / 1e6;
                let per = z.ns.checked_div(z.calls).unwrap_or(0);
                println!(
                    "{:<14} {:>8.3} {:>10} {:>10.1} {:>12}",
                    z.name, z.share, z.calls, ms, per
                );
            }
            println!("dups:");
            for d in &merged.dups {
                if d.lookups == 0 {
                    continue;
                }
                println!(
                    "  {:<14} lookups={} repeats={} rate={:.3}",
                    d.name, d.lookups, d.repeats, d.repeat_rate
                );
            }
            report.push(json!({
                "label": label,
                "n": rows.len(),
                "n_forest": n_forest,
                "n_other": n_other,
                "wall_ns": merged.wall_ns,
                "zones": merged.zones.iter().map(|z| json!({
                    "name": z.name, "ns": z.ns, "calls": z.calls, "share": z.share
                })).collect::<Vec<_>>(),
                "dups": merged.dups.iter().map(|d| json!({
                    "name": d.name, "lookups": d.lookups, "repeats": d.repeats, "repeat_rate": d.repeat_rate
                })).collect::<Vec<_>>(),
            }));
        }
        let path = out.join("profile.json");
        fs::write(&path, serde_json::to_string_pretty(&json!(report)).unwrap()).unwrap();
        println!("wrote {}", path.display());
    }
}

fn run_identity() {
    let db = load_recorded_db();
    let (forest, other) = load_positions();
    print_positions(&forest, &other);
    let out = out_dir();
    fs::create_dir_all(&out).ok();
    let live = std::env::var("ARENA_SPEED_LIVE").ok().as_deref() == Some("1");
    let threads_list: Vec<u32> = std::env::var("ARENA_SPEED_THREADS")
        .unwrap_or_else(|_| "1".into())
        .split(',')
        .filter_map(|s| s.parse().ok())
        .collect();
    let threads_list = if threads_list.is_empty() {
        vec![1]
    } else {
        threads_list
    };

    let mut rows = Vec::new();
    for threads in &threads_list {
        for (spec_name, spec0, use_rollout) in [
            ("max", DEFAULT_MAX, true),
            ("strong", DEFAULT_STRONG, false),
        ] {
            let spec = spec_threads(spec0, *threads);
            let search_spec = if use_rollout {
                rollout_spec(&spec).expect("rollout")
            } else {
                spec.clone()
            };
            let kind = if use_rollout {
                "plan-step"
            } else {
                "live-world"
            };
            for pos in forest.iter().chain(other.iter()) {
                let Some(cap) = load_cap(pos) else { continue };
                let st = replay_to(&db, &cap, pos.ply);
                let legal = legal_actions(&db, &st);
                if legal.is_empty() {
                    continue;
                }
                let me = acting_player(&st);
                let bot = if me == arena_engine::PlayerId::A {
                    "a"
                } else {
                    "b"
                };
                let seed = bot_seed_at_ply(&cap, bot, pos.ply);
                let base = arena_engine::plan_base_from_spec(&search_spec, &st, me, seed)
                    .unwrap_or(st.clone());
                let budget = world_budget(&db, &search_spec, &base, seed);
                let t0 = Instant::now();
                let wr = world_skip(&db, &base, &search_spec, seed, 0, budget, 0);
                let ms = t0.elapsed().as_secs_f64() * 1e3;
                match wr {
                    Ok(o) => {
                        rows.push(json!({
                            "kind": kind,
                            "spec": spec_name,
                            "threads": threads,
                            "bucket": pos.bucket,
                            "path": pos.path,
                            "turn": pos.turn,
                            "ply": pos.ply,
                            "live_max": pos.live,
                            "ms": ms,
                            "r": o.r,
                            "acc_bits": o.acc_bits,
                            "n": o.n,
                            "worst_bits": o.worst_bits,
                            "best_bits": o.best_bits,
                            "nodes_spent": o.nodes_spent,
                            "attempted": o.attempted,
                            "stats_nodes": o.stats.nodes,
                            "opp_open_nodes": o.stats.opp_open_nodes,
                            "opp_open_lines": o.stats.opp_open_lines,
                        }));
                    }
                    Err(e) => {
                        rows.push(json!({
                            "kind": kind,
                            "spec": spec_name,
                            "threads": threads,
                            "bucket": pos.bucket,
                            "path": pos.path,
                            "turn": pos.turn,
                            "error": e,
                        }));
                    }
                }
            }
            if live {
                let choose_spec = spec_threads(spec0, *threads);
                let sample: Vec<&Pos> = if spec_name == "max" {
                    forest.iter().filter(|p| p.live).take(6).collect()
                } else {
                    forest.iter().chain(other.iter()).take(10).collect()
                };
                for pos in sample {
                    let Some(cap) = load_cap(pos) else { continue };
                    let st = replay_to(&db, &cap, pos.ply);
                    let legal = legal_actions(&db, &st);
                    if legal.is_empty() {
                        continue;
                    }
                    let me = acting_player(&st);
                    let bot = if me == arena_engine::PlayerId::A {
                        "a"
                    } else {
                        "b"
                    };
                    let seed = bot_seed_at_ply(&cap, bot, pos.ply);
                    let mut h = parse_h0(&choose_spec);
                    h.arm_explain();
                    let mut rng = policy_rng(seed);
                    let t0 = Instant::now();
                    let idx = h.choose(&db, &st, &legal, &mut rng);
                    let ms = t0.elapsed().as_secs_f64() * 1e3;
                    let explain = h.take_explain();
                    let cands: Vec<Value> = explain
                        .as_ref()
                        .map(|e| {
                            e.candidates
                                .iter()
                                .map(|c| {
                                    json!({
                                        "legal_index": c.legal_index,
                                        "root_agg_bits": c.root_agg.to_bits(),
                                        "worst_bits": c.worst.to_bits(),
                                        "n": c.n,
                                    })
                                })
                                .collect()
                        })
                        .unwrap_or_default();
                    rows.push(json!({
                        "kind": "choose",
                        "spec": spec_name,
                        "threads": threads,
                        "bucket": pos.bucket,
                        "path": pos.path,
                        "turn": pos.turn,
                        "ply": pos.ply,
                        "ms": ms,
                        "index": idx,
                        "value_bits": h.last_value.map(|v| v.to_bits()),
                        "path_code": h.last_path.map(|p| p.code()),
                        "stats_nodes": h.stats.nodes,
                        "candidates": cands,
                        "plan_values_bits": h.bestof_plan_values().iter().map(|v| v.to_bits()).collect::<Vec<_>>(),
                        "kept": h.bestof_kept_index(),
                    }));
                }
            }
        }
    }
    let path = out.join("identity.json");
    fs::write(
        &path,
        serde_json::to_string(&json!({
            "nproc": nproc(),
            "rows": rows,
        }))
        .unwrap(),
    )
    .unwrap();
    println!("wrote {} ({} rows)", path.display(), rows.len());
}

fn run_time() {
    let db = load_recorded_db();
    let (forest, other) = load_positions();
    print_positions(&forest, &other);
    let out = out_dir();
    fs::create_dir_all(&out).ok();
    let mut rows = Vec::new();
    for (spec_name, spec0, rollout) in [
        ("max", DEFAULT_MAX, true),
        ("strong", DEFAULT_STRONG, false),
    ] {
        let spec = spec_threads(spec0, 1);
        let search_spec = if rollout {
            rollout_spec(&spec).expect("rollout")
        } else {
            spec.clone()
        };
        for pos in forest.iter().chain(other.iter()) {
            let Some(cap) = load_cap(pos) else { continue };
            let st = replay_to(&db, &cap, pos.ply);
            if legal_actions(&db, &st).is_empty() {
                continue;
            }
            let me = acting_player(&st);
            let bot = if me == arena_engine::PlayerId::A {
                "a"
            } else {
                "b"
            };
            let seed = bot_seed_at_ply(&cap, bot, pos.ply);
            let base = arena_engine::plan_base_from_spec(&search_spec, &st, me, seed)
                .unwrap_or(st.clone());
            let budget = world_budget(&db, &search_spec, &base, seed);
            let t0 = Instant::now();
            let wr = world_skip(&db, &base, &search_spec, seed, 0, budget, 0);
            let ms = t0.elapsed().as_secs_f64() * 1e3;
            let ok = wr.is_ok();
            let nodes = wr.ok().map(|o| o.nodes_spent);
            rows.push(json!({
                "spec": spec_name,
                "kind": if rollout { "plan-step" } else { "live-world" },
                "bucket": pos.bucket,
                "path": pos.path,
                "turn": pos.turn,
                "ply": pos.ply,
                "ms": ms,
                "ok": ok,
                "nodes": nodes,
            }));
            println!("{spec_name} {} t{} {ms:.1}ms ok={ok}", pos.bucket, pos.turn);
        }
    }
    let path = out.join("time.json");
    fs::write(&path, serde_json::to_string_pretty(&json!(rows)).unwrap()).unwrap();
    println!("wrote {}", path.display());
}

fn nproc() -> usize {
    std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(1)
}

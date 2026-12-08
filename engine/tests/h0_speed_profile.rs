//! Wall-time table for fixed review + meta self-play decisions (`threads=1`).
//!
//! Run: `cargo test --release -p arena-engine --test h0_speed_profile -- --ignored --nocapture`

use std::fs;
use std::path::PathBuf;
use std::time::Instant;

use arena_engine::{
    apply, apply_neutral, legal_actions, new_game, policy_rng, AnyPolicy, CardDb, First,
    GameConfig, Phase, Policy, H0,
};
use serde_json::Value;

mod common;
use common::*;

const SWEEP: &str = "h0:nodes=32000,horizon=3,k=8,tkill=10000,tkroll=8,hbcheck=2000,fuseguard=1,okill=15,hbk=16,alloc=world,threads=1,lostrank=4000,order=h0-order-v59,oorder=h0-order-v53,oopen=1,onext=0,deal=block,net=h0-value-v87,mull=leaf,mulls=256";
const SERVED: &str = "h0:nodes=64000,horizon=3,k=16,tkill=10000,tkroll=8,hbcheck=2000,fuseguard=1,okill=15,hbk=16,alloc=world,threads=1,lostrank=4000,order=h0-order-v59,oorder=h0-order-v53,oopen=1,onext=0,deal=block,net=h0-value-v87,mull=leaf,mulls=256";
const QUARTER_K4: &str = "h0:nodes=8000,horizon=3,k=4,tkill=10000,tkroll=8,hbcheck=2000,fuseguard=1,okill=15,hbk=16,alloc=world,threads=1,lostrank=4000,order=h0-order-v59,oorder=h0-order-v53,oopen=1,onext=0,deal=block,net=h0-value-v87,mull=leaf,mulls=256";
const QUARTER_K8: &str = "h0:nodes=8000,horizon=3,k=8,tkill=10000,tkroll=8,hbcheck=2000,fuseguard=1,okill=15,hbk=16,alloc=world,threads=1,lostrank=4000,order=h0-order-v59,oorder=h0-order-v53,oopen=1,onext=0,deal=block,net=h0-value-v87,mull=leaf,mulls=256";
/// Owner sweep-124 baseline (`oorder=h0-order-v59`, `osteps=12`).
const BASELINE_M: &str = "h0:nodes=32000,horizon=3,k=8,tkill=10000,tkroll=8,hbcheck=2000,fuseguard=1,okill=15,hbk=16,alloc=world,threads=1,lostrank=4000,order=h0-order-v59,oorder=h0-order-v59,osteps=12,oopen=1,onext=0,deal=block,net=h0-value-v87,mull=leaf,mulls=256";

struct ReviewMoment {
    review: &'static str,
    game: &'static str,
    ply: usize,
}

const REVIEW_MOMENTS: [ReviewMoment; 12] = [
    ReviewMoment {
        review: "review13",
        game: "4984932781931433298-b4973563.json",
        ply: 27,
    },
    ReviewMoment {
        review: "review13",
        game: "4984932781931433298-b4973563.json",
        ply: 45,
    },
    ReviewMoment {
        review: "review14",
        game: "14600367900189587136-d90f8eb2.json",
        ply: 69,
    },
    ReviewMoment {
        review: "review14",
        game: "14600367900189587136-d90f8eb2.json",
        ply: 40,
    },
    ReviewMoment {
        review: "review14",
        game: "6598261483642061665-d90f8eb2.json",
        ply: 27,
    },
    ReviewMoment {
        review: "review14",
        game: "6598261483642061665-d90f8eb2.json",
        ply: 52,
    },
    ReviewMoment {
        review: "review14",
        game: "6598261483642061665-d90f8eb2.json",
        ply: 91,
    },
    ReviewMoment {
        review: "review14",
        game: "12644260486301391828-d90f8eb2.json",
        ply: 15,
    },
    ReviewMoment {
        review: "review14",
        game: "12644260486301391828-d90f8eb2.json",
        ply: 35,
    },
    ReviewMoment {
        review: "review14",
        game: "6598261483642061665-d90f8eb2.json",
        ply: 60,
    },
    ReviewMoment {
        review: "review14",
        game: "14600367900189587136-d90f8eb2.json",
        ply: 55,
    },
    ReviewMoment {
        review: "review13",
        game: "4984932781931433298-b4973563.json",
        ply: 60,
    },
];

fn review_fixture(review: &str, name: &str) -> PathBuf {
    repo_root()
        .join("py/tests/fixtures")
        .join(review)
        .join("games")
        .join(name)
}

fn replay_capture(db: &CardDb, cap: &Value, n: usize) -> arena_engine::State {
    let seed = cap["seed"].as_u64().expect("seed");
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
    .expect("new_game");
    for step in cap["actions"].as_array().expect("actions").iter().take(n) {
        if step.get("reseed").is_some() {
            st.reseed(step["reseed"].as_u64().expect("reseed"));
            continue;
        }
        let mut body = serde_json::Map::new();
        for (k, v) in step.as_object().expect("action object") {
            if k == "value" || k == "bot_value" {
                continue;
            }
            body.insert(k.clone(), v.clone());
        }
        let neu: arena_engine::NeutralAction =
            serde_json::from_value(Value::Object(body)).expect("action");
        apply_neutral(db, &mut st, &neu).expect("apply_neutral");
    }
    st
}

fn deck_from_json(v: &Value) -> Vec<arena_engine::CardId> {
    let map = v.as_object().expect("deck object");
    let mut sorted = std::collections::BTreeMap::new();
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

fn policy_seed(cap: &Value, ply: usize) -> u64 {
    let actions = cap["actions"].as_array().expect("actions");
    let bot_steps = actions
        .iter()
        .take(ply)
        .any(|s| s.get("mulligan").is_some() || s.get("bot_value").is_some());
    if bot_steps {
        let base = cap["seed"].as_u64().expect("seed");
        let mut n = 0u64;
        for step in actions.iter().take(ply) {
            if step.get("mulligan").is_some() || step.get("bot_value").is_some() {
                n += 1;
            }
        }
        base + n
    } else {
        cap["seed"].as_u64().expect("seed") + ply as u64
    }
}

struct Case {
    #[allow(dead_code)]
    label: String,
    state: arena_engine::State,
    seed: u64,
}

fn review_cases(db: &CardDb) -> Vec<Case> {
    let mut out = Vec::new();
    for m in REVIEW_MOMENTS {
        let raw = fs::read_to_string(review_fixture(m.review, m.game)).expect("review");
        let cap: Value = serde_json::from_str(&raw).expect("json");
        let st = replay_capture(db, &cap, m.ply);
        if st.turn < 4 {
            continue;
        }
        out.push(Case {
            label: format!("{}/{}@{}", m.review, m.game, m.ply),
            state: st,
            seed: policy_seed(&cap, m.ply),
        });
    }
    out
}

fn meta_selfplay_cases(db: &CardDb) -> Vec<Case> {
    let text = fs::read_to_string(repo_root().join("oracle/decks/POOLS.json")).expect("POOLS");
    let pools: Value = serde_json::from_str(&text).expect("json");
    let stems: Vec<String> = pools["meta"]
        .as_array()
        .expect("meta")
        .iter()
        .map(|v| v.as_str().expect("stem").to_string())
        .filter(|s| s != "meta-rune-test-subject")
        .collect();
    let mut out = Vec::new();
    for stem in stems {
        let deck = load_deck_file(repo_root().join(format!("oracle/decks/{stem}.json")));
        for g in 0u64..3 {
            let seed = 20261011u64
                .wrapping_add(g * 97)
                .wrapping_add(stem.len() as u64 * 131);
            let mut state = new_game(
                db,
                GameConfig {
                    seed,
                    deck_a: deck.clone(),
                    deck_b: deck.clone(),
                    first: First::A,
                    opening_hands: None,
                },
            )
            .expect("new_game");
            let mut pol = match AnyPolicy::parse_spec("h0").expect("h0") {
                AnyPolicy::H0(h) => h,
                _ => panic!("h0"),
            };
            let mut rng = policy_rng(seed);
            let mut nact = 0u32;
            while state.winner.is_none() && !matches!(state.phase, Phase::Terminal) {
                let legal = legal_actions(db, &state);
                if legal.is_empty() {
                    break;
                }
                if state.active == arena_engine::PlayerId::A
                    && state.turn >= 4
                    && matches!(state.phase, Phase::Main)
                {
                    let choose_seed = seed
                        .wrapping_add(u64::from(state.turn) * 97)
                        .wrapping_add(u64::from(nact) * 131);
                    out.push(Case {
                        label: format!("meta/{stem}/g{g}/t{}", state.turn),
                        state: state.clone(),
                        seed: choose_seed,
                    });
                    if out.len() >= 40 {
                        return out;
                    }
                }
                let idx = pol.choose(db, &state, &legal, &mut rng);
                if apply(db, &mut state, legal[idx].clone()).is_err() {
                    break;
                }
                nact += 1;
            }
        }
    }
    out
}

fn parse_h0(spec: &str) -> H0 {
    match AnyPolicy::parse_spec(spec).unwrap_or_else(|e| panic!("{spec}: {e}")) {
        AnyPolicy::H0(h) => h,
        other => panic!("{spec} parsed as {other:?}"),
    }
}

#[derive(serde::Serialize)]
struct Row {
    wall_ms_mean: f64,
    nodes_mean: f64,
    roots_mean: f64,
    opp_open_nodes_mean: f64,
    opp_lethal_nodes_mean: f64,
    hb_nodes_mean: f64,
    nodes_per_cap_hit: f64,
    n: usize,
}

fn choose_idx(db: &CardDb, spec: &str, case: &Case) -> usize {
    let legal = legal_actions(db, &case.state);
    let mut h0 = parse_h0(spec);
    h0.threads = 1;
    let mut rng = policy_rng(case.seed);
    h0.choose(db, &case.state, &legal, &mut rng)
}

fn agreement_count(db: &CardDb, base: &str, variant: &str, cases: &[Case]) -> usize {
    cases
        .iter()
        .filter(|c| choose_idx(db, base, c) == choose_idx(db, variant, c))
        .count()
}

/// Interleaved pass means over `passes` full case sweeps (alternating order each pass).
fn interleaved_ms_mean(
    db: &CardDb,
    a_spec: &str,
    b_spec: &str,
    cases: &[Case],
    passes: usize,
) -> (f64, f64) {
    let mut a_ms = Vec::new();
    let mut b_ms = Vec::new();
    for pass in 0..passes {
        let a_first = pass % 2 == 0;
        for (i, case) in cases.iter().enumerate() {
            let flip = i % 2 == 1;
            let run_a_first = if flip { !a_first } else { a_first };
            if run_a_first {
                a_ms.push(bench_case_ms(db, a_spec, case));
                b_ms.push(bench_case_ms(db, b_spec, case));
            } else {
                b_ms.push(bench_case_ms(db, b_spec, case));
                a_ms.push(bench_case_ms(db, a_spec, case));
            }
        }
    }
    let mean = |xs: &[f64]| xs.iter().sum::<f64>() / xs.len().max(1) as f64;
    (mean(&a_ms), mean(&b_ms))
}

fn sweep_suffix(extra: &str) -> String {
    if extra.is_empty() {
        SWEEP.to_string()
    } else {
        format!("{SWEEP},{extra}")
    }
}

fn bench_case_ms(db: &CardDb, spec: &str, case: &Case) -> f64 {
    let legal = legal_actions(db, &case.state);
    let mut h0 = parse_h0(spec);
    h0.threads = 1;
    let mut rng = policy_rng(case.seed);
    let t0 = Instant::now();
    let _ = h0.choose(db, &case.state, &legal, &mut rng);
    t0.elapsed().as_secs_f64() * 1000.0
}

fn bench_spec(db: &CardDb, spec: &str, cases: &[Case]) -> Row {
    let mut ms = Vec::with_capacity(cases.len());
    let mut nodes = Vec::with_capacity(cases.len());
    let mut roots = Vec::with_capacity(cases.len());
    let mut opp_open = Vec::with_capacity(cases.len());
    let mut opp_lethal = Vec::with_capacity(cases.len());
    let mut hb = Vec::with_capacity(cases.len());
    let mut cap_hits = 0u64;
    for case in cases {
        let legal = legal_actions(db, &case.state);
        let mut h0 = parse_h0(spec);
        h0.threads = 1;
        let mut rng = policy_rng(case.seed);
        let t0 = Instant::now();
        let _ = h0.choose(db, &case.state, &legal, &mut rng);
        ms.push(t0.elapsed().as_secs_f64() * 1000.0);
        let st = &h0.stats;
        nodes.push(st.nodes as f64);
        roots.push(st.roots as f64);
        opp_open.push(st.opp_open_nodes as f64);
        opp_lethal.push(st.opp_lethal_nodes as f64);
        hb.push(st.hb_nodes as f64 + st.hbk_nodes as f64);
        cap_hits += st.cap_hits;
    }
    let mean = |xs: &[f64]| xs.iter().sum::<f64>() / xs.len().max(1) as f64;
    Row {
        wall_ms_mean: mean(&ms),
        nodes_mean: mean(&nodes),
        roots_mean: mean(&roots),
        opp_open_nodes_mean: mean(&opp_open),
        opp_lethal_nodes_mean: mean(&opp_lethal),
        hb_nodes_mean: mean(&hb),
        nodes_per_cap_hit: cap_hits as f64 / cases.len() as f64,
        n: cases.len(),
    }
}

#[test]
#[ignore = "writes /opt/cursor/artifacts/h0_speed_timing.json"]
fn write_speed_timing_artifact() {
    let db = load_recorded_db();
    let mut cases = review_cases(&db);
    cases.extend(meta_selfplay_cases(&db));
    let report = serde_json::json!({
        "build": "release",
        "cases": cases.len(),
        "review_only": bench_spec(&db, SWEEP, &review_cases(&db)),
        "sweep": bench_spec(&db, SWEEP, &cases),
        "served": bench_spec(&db, SERVED, &cases),
        "quarter_k4": bench_spec(&db, QUARTER_K4, &cases),
        "quarter_k8": bench_spec(&db, QUARTER_K8, &cases),
        "machine": {
            "nproc": std::thread::available_parallelism().map(|n| n.get()).unwrap_or(0),
            "cpu": std::fs::read_to_string("/proc/cpuinfo")
                .ok()
                .and_then(|s| {
                    s.lines()
                        .find(|l| l.starts_with("model name"))
                        .map(|l| l.split_once(':').map(|(_, v)| v.trim()).unwrap_or(""))
                        .map(str::to_string)
                }),
        },
    });
    let path = std::path::Path::new("/opt/cursor/artifacts/h0_speed_timing.json");
    std::fs::create_dir_all(path.parent().unwrap()).ok();
    fs::write(path, serde_json::to_string_pretty(&report).unwrap()).expect("write");
    println!("{}", serde_json::to_string_pretty(&report).unwrap());
}

#[cfg(feature = "h0-prof")]
fn bench_spec_prof(db: &CardDb, spec: &str, cases: &[Case]) -> arena_engine::DecisionProf {
    use arena_engine::{merge_decisions, take_decision};
    let mut rows = Vec::with_capacity(cases.len());
    for case in cases {
        let legal = legal_actions(db, &case.state);
        let mut h0 = parse_h0(spec);
        h0.threads = 1;
        let mut rng = policy_rng(case.seed);
        let t0 = Instant::now();
        let _ = h0.choose(db, &case.state, &legal, &mut rng);
        rows.push(take_decision(t0.elapsed()));
    }
    merge_decisions(&rows)
}

#[test]
#[ignore = "writes /opt/cursor/artifacts/h0_prof_sweep_served.json"]
#[cfg(feature = "h0-prof")]
fn write_prof_artifact() {
    let db = load_recorded_db();
    let mut cases = review_cases(&db);
    cases.extend(meta_selfplay_cases(&db));
    let report = serde_json::json!({
        "cases": cases.len(),
        "sweep": bench_spec_prof(&db, SWEEP, &cases),
        "served": bench_spec_prof(&db, SERVED, &cases),
    });
    let path = std::path::Path::new("/opt/cursor/artifacts/h0_prof_sweep_served.json");
    std::fs::create_dir_all(path.parent().unwrap()).ok();
    fs::write(path, serde_json::to_string_pretty(&report).unwrap()).expect("write");
    println!("{}", serde_json::to_string_pretty(&report).unwrap());
}

fn quarter_selfplay_game_seconds(db: &CardDb, _spec: &str, k: u8) -> f64 {
    let spec = if k == 4 {
        QUARTER_K4.to_string()
    } else {
        QUARTER_K8.to_string()
    };
    let text = fs::read_to_string(repo_root().join("oracle/decks/POOLS.json")).expect("POOLS");
    let pools: Value = serde_json::from_str(&text).expect("json");
    let stem = pools["meta"]
        .as_array()
        .expect("meta")
        .iter()
        .find(|v| v.as_str() != Some("meta-rune-test-subject"))
        .and_then(|v| v.as_str())
        .expect("stem");
    let deck = load_deck_file(repo_root().join(format!("oracle/decks/{stem}.json")));
    let seed = 20261099u64;
    let mut state = new_game(
        db,
        GameConfig {
            seed,
            deck_a: deck.clone(),
            deck_b: deck,
            first: First::A,
            opening_hands: None,
        },
    )
    .expect("new_game");
    let mut pol = parse_h0(&spec);
    pol.threads = 1;
    let mut rng = policy_rng(seed);
    let t0 = Instant::now();
    while state.winner.is_none() && !matches!(state.phase, Phase::Terminal) {
        let legal = legal_actions(db, &state);
        if legal.is_empty() {
            break;
        }
        let idx = pol.choose(db, &state, &legal, &mut rng);
        if apply(db, &mut state, legal[idx].clone()).is_err() {
            break;
        }
    }
    t0.elapsed().as_secs_f64()
}

/// One decision wall ms on stdout (used by `tools/research/h0_interleaved_ab.sh`).
#[test]
#[ignore = "env: H0_SPEC, H0_CASE_IDX"]
fn bench_env_single_case() {
    let idx: usize = std::env::var("H0_CASE_IDX")
        .expect("H0_CASE_IDX")
        .parse()
        .expect("idx");
    let spec = std::env::var("H0_SPEC").expect("H0_SPEC");
    let db = load_recorded_db();
    let mut cases = review_cases(&db);
    cases.extend(meta_selfplay_cases(&db));
    let ms = bench_case_ms(&db, &spec, &cases[idx]);
    println!("{ms}");
}

#[test]
#[ignore = "writes /opt/cursor/artifacts/h0_interleaved_ab.json"]
fn write_interleaved_ab_timing() {
    let baseline_dir = std::env::var("H0_SPEED_BASELINE_DIR")
        .expect("set H0_SPEED_BASELINE_DIR (edde4b5 worktree)");
    let head_dir = std::env::var("H0_SPEED_HEAD_DIR")
        .unwrap_or_else(|_| repo_root().to_string_lossy().into_owned());
    let db = load_recorded_db();
    let mut cases = review_cases(&db);
    cases.extend(meta_selfplay_cases(&db));
    let run_one = |dir: &str, spec: &str, idx: usize| -> f64 {
        let out = std::process::Command::new("cargo")
            .current_dir(dir)
            .args([
                "test",
                "--release",
                "-p",
                "arena-engine",
                "--test",
                "h0_speed_profile",
                "bench_env_single_case",
                "--",
                "--ignored",
                "--exact",
                "--nocapture",
                "--quiet",
            ])
            .env("H0_SPEC", spec)
            .env("H0_CASE_IDX", idx.to_string())
            .output()
            .expect("run case");
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        std::str::from_utf8(&out.stdout)
            .expect("utf8")
            .lines()
            .find_map(|l| l.trim().parse::<f64>().ok())
            .expect("ms line")
    };
    for spec in [SWEEP, SERVED] {
        let spec_name = if spec.contains("nodes=32000") {
            "sweep"
        } else {
            "served"
        };
        let mut base_ms = Vec::with_capacity(cases.len());
        let mut head_ms = Vec::with_capacity(cases.len());
        for i in 0..cases.len() {
            if i % 2 == 0 {
                base_ms.push(run_one(&baseline_dir, spec, i));
                head_ms.push(run_one(&head_dir, spec, i));
            } else {
                head_ms.push(run_one(&head_dir, spec, i));
                base_ms.push(run_one(&baseline_dir, spec, i));
            }
        }
        let mean = |xs: &[f64]| xs.iter().sum::<f64>() / xs.len().max(1) as f64;
        let bmean = mean(&base_ms);
        let hmean = mean(&head_ms);
        let report = serde_json::json!({
            "spec": spec_name,
            "cases": cases.len(),
            "edde4b5_ms_mean": bmean,
            "head_ms_mean": hmean,
            "speedup_ratio": bmean / hmean,
            "pct_saved": (1.0 - hmean / bmean) * 100.0,
        });
        let path = std::path::Path::new("/opt/cursor/artifacts/h0_interleaved_ab.json");
        std::fs::create_dir_all(path.parent().unwrap()).ok();
        let mut all: serde_json::Map<String, serde_json::Value> = if path.exists() {
            serde_json::from_str(&fs::read_to_string(path).unwrap()).unwrap_or_default()
        } else {
            serde_json::Map::new()
        };
        let report_print = report.clone();
        all.insert(spec_name.to_string(), report);
        fs::write(path, serde_json::to_string_pretty(&all).unwrap()).expect("write");
        println!("{}", serde_json::to_string_pretty(&report_print).unwrap());
    }
}

fn scale_equal_time(k: u32, nodes: u32, time_ratio: f64) -> (u32, u32) {
    let scale = (1.0 / time_ratio).clamp(1.0, 2.5);
    let k2 = ((k as f64) * scale).round() as u32;
    let nodes2 = ((nodes as f64) * scale).round() as u32;
    (k2.max(k), nodes2.max(nodes))
}

fn with_k_nodes(base: &str, k: u32, nodes: u32) -> String {
    let mut s = base.to_string();
    if let Some(i) = s.find("k=") {
        let rest = &s[i + 2..];
        let end = rest.find(',').unwrap_or(rest.len());
        s.replace_range(i + 2..i + 2 + end, &k.to_string());
    }
    if let Some(i) = s.find("nodes=") {
        let rest = &s[i + 6..];
        let end = rest.find(',').unwrap_or(rest.len());
        s.replace_range(i + 6..i + 6 + end, &nodes.to_string());
    }
    s
}

#[test]
#[ignore = "writes /opt/cursor/artifacts/h0_equal_time.json"]
fn write_equal_time_artifact() {
    const PASSES: usize = 2;
    let db = load_recorded_db();
    let mut cases = review_cases(&db);
    cases.extend(meta_selfplay_cases(&db));
    let cheap: [(&str, f64); 4] = [
        ("obeam=2", 0.8564605449356645),
        ("okillskip=3", 0.9695012909178472),
        ("oevo=0", 0.9644376813833574),
        ("oopenmax=40", 0.8844752703307611),
    ];
    let (base_k, base_nodes) = (8u32, 32000u32);
    let mut rows = Vec::new();
    let (sweep_ms, _) = interleaved_ms_mean(&db, SWEEP, SWEEP, &cases, PASSES);
    for (suffix, ratio) in cheap {
        let (k2, nodes2) = scale_equal_time(base_k, base_nodes, ratio);
        let cheap_spec = sweep_suffix(suffix);
        let eq_spec = with_k_nodes(&cheap_spec, k2, nodes2);
        let (b_ms, eq_ms) = interleaved_ms_mean(&db, SWEEP, &eq_spec, &cases, PASSES);
        let agree = agreement_count(&db, SWEEP, &cheap_spec, &cases);
        rows.push(serde_json::json!({
            "cheap_suffix": suffix,
            "cheap_time_ratio": ratio,
            "cheap_agreement": agree,
            "equal_time_spec": eq_spec,
            "k": k2,
            "nodes": nodes2,
            "sweep_ms_mean": b_ms,
            "equal_ms_mean": eq_ms,
            "equal_time_ratio": eq_ms / b_ms,
        }));
    }
    let report = serde_json::json!({
        "baseline_sweep_ms_mean": sweep_ms,
        "cases": cases.len(),
        "passes": PASSES,
        "rows": rows,
    });
    let path = std::path::Path::new("/opt/cursor/artifacts/h0_equal_time.json");
    std::fs::create_dir_all(path.parent().unwrap()).ok();
    fs::write(path, serde_json::to_string_pretty(&report).unwrap()).expect("write");
    println!("{}", serde_json::to_string_pretty(&report).unwrap());
}

#[test]
#[ignore = "writes /opt/cursor/artifacts/h0_speed_levers.json"]
fn write_lever_ab_artifact() {
    const PASSES: usize = 2;
    let db = load_recorded_db();
    let mut cases = review_cases(&db);
    cases.extend(meta_selfplay_cases(&db));
    let n = cases.len();
    let variants: Vec<(&str, &str)> = vec![
        ("oopenmax=40", "oopenmax=40"),
        ("oopenmax=80", "oopenmax=80"),
        ("oopenmax=120", "oopenmax=120"),
        ("obeam=2", "obeam=2"),
        ("okillcap=80", "okillcap=80"),
        ("okillcap=120", "okillcap=120"),
        ("okillcap=200", "okillcap=200"),
        ("okillskip=1", "okillskip=1"),
        ("okillskip=2", "okillskip=2"),
        ("okillskip=3", "okillskip=3"),
        ("okill=7", "okill=7"),
        ("oevo=0", "oevo=0"),
        ("oppick=greedy", "oppick=greedy"),
        ("oppick=greedy,oopenmax=80", "oppick=greedy,oopenmax=80"),
        ("okillcap=120,okillskip=3", "okillcap=120,okillskip=3"),
        (
            "oppick=greedy,okillcap=120,oopenmax=80",
            "oppick=greedy,okillcap=120,oopenmax=80",
        ),
    ];
    let mut rows = Vec::new();
    let (base_ms_pass1, _) = interleaved_ms_mean(&db, SWEEP, SWEEP, &cases, 1);
    for (label, extra) in variants {
        let variant = sweep_suffix(extra);
        let (b_ms, v_ms) = interleaved_ms_mean(&db, SWEEP, &variant, &cases, PASSES);
        let agree = agreement_count(&db, SWEEP, &variant, &cases);
        rows.push(serde_json::json!({
            "label": label,
            "spec_suffix": extra,
            "baseline_ms_mean": b_ms,
            "variant_ms_mean": v_ms,
            "time_ratio": v_ms / b_ms,
            "agreement": agree,
            "cases": n,
        }));
    }
    let report = serde_json::json!({
        "spec": "sweep",
        "base_sweep_ms_mean": base_ms_pass1,
        "cases": n,
        "passes": PASSES,
        "rows": rows,
    });
    let path = std::path::Path::new("/opt/cursor/artifacts/h0_speed_levers.json");
    std::fs::create_dir_all(path.parent().unwrap()).ok();
    fs::write(path, serde_json::to_string_pretty(&report).unwrap()).expect("write");
    println!("{}", serde_json::to_string_pretty(&report).unwrap());
}

fn bench_case_pick_worlds(db: &CardDb, spec: &str, case: &Case, k_default: u32) -> (f64, usize, f64) {
    let legal = legal_actions(db, &case.state);
    let mut h0 = parse_h0(spec);
    h0.threads = 1;
    let mut rng = policy_rng(case.seed);
    let t0 = Instant::now();
    let pick = h0.choose(db, &case.state, &legal, &mut rng);
    let ms = t0.elapsed().as_secs_f64() * 1000.0;
    let worlds = if h0.stats.worlds_scored > 0 {
        h0.stats.worlds_scored as f64
    } else {
        f64::from(k_default)
    };
    (ms, pick, worlds)
}

#[derive(serde::Serialize)]
struct KstopRow {
    kstop: f32,
    time_ratio: f64,
    same_move: f64,
    mean_worlds: f64,
    equal_time_k: u32,
    equal_time_nodes: u32,
    equal_time_ratio: f64,
}

#[test]
#[ignore = "writes /opt/cursor/artifacts/h0_kstop_measure.json"]
fn write_kstop_measure() {
    let db = load_recorded_db();
    let mut cases = review_cases(&db);
    cases.extend(meta_selfplay_cases(&db));
  let k_base: u32 = 8;
    let mut baseline_picks = Vec::with_capacity(cases.len());
    let mut baseline_ms = Vec::with_capacity(cases.len());
    for case in &cases {
        let (ms, pick, _) = bench_case_pick_worlds(&db, SWEEP, case, k_base);
        baseline_ms.push(ms);
        baseline_picks.push(pick);
    }
    let base_mean_ms = baseline_ms.iter().sum::<f64>() / baseline_ms.len() as f64;
    let sweep_core = SWEEP.trim_start_matches("h0:");
    let mut rows: Vec<KstopRow> = Vec::new();
    for &z in &[0.5f32, 1.0, 2.0] {
        let spec = format!(
            "h0:{sweep_core},kstop={},kmin=4,kbatch=4",
            z
        );
        let mut ms_sum = 0.0;
        let mut agree = 0usize;
        let mut worlds_sum = 0.0;
        for (i, case) in cases.iter().enumerate() {
            let (ms, pick, worlds) = bench_case_pick_worlds(&db, &spec, case, k_base);
            ms_sum += ms;
            if pick == baseline_picks[i] {
                agree += 1;
            }
            worlds_sum += worlds;
            let (ms2, _, worlds2) =
                bench_case_pick_worlds(&db, &spec, &cases[cases.len() - 1 - i], k_base);
            ms_sum += ms2;
            worlds_sum += worlds2;
        }
        let n = (cases.len() * 2) as f64;
        let time_ratio = (ms_sum / n) / base_mean_ms;
        let mut equal_k = k_base;
        let mut equal_ratio = time_ratio;
        while equal_k <= 32 {
            let nodes = 4000 * equal_k;
            let eq_spec = format!(
                "h0:nodes={nodes},horizon=3,k={equal_k},tkill=10000,tkroll=8,hbcheck=2000,fuseguard=1,okill=15,hbk=16,alloc=world,threads=1,lostrank=4000,order=h0-order-v59,oorder=h0-order-v53,oopen=1,onext=0,deal=block,net=h0-value-v87,mull=leaf,mulls=256,kstop={z},kmin=4,kbatch=4"
            );
            let mut eq_ms = 0.0;
            for case in &cases {
                let (ms, _, _) = bench_case_pick_worlds(&db, &eq_spec, case, equal_k);
                eq_ms += ms;
            }
            equal_ratio = (eq_ms / cases.len() as f64) / base_mean_ms;
            if equal_ratio >= 0.95 && equal_ratio <= 1.03 {
                break;
            }
            if equal_ratio < 0.95 {
                equal_k += 1;
            } else {
                break;
            }
        }
        rows.push(KstopRow {
            kstop: z,
            time_ratio,
            same_move: agree as f64 / cases.len() as f64,
            mean_worlds: worlds_sum / n,
            equal_time_k: equal_k,
            equal_time_nodes: 4000 * equal_k,
            equal_time_ratio: equal_ratio,
        });
    }
    let report = serde_json::json!({
        "cases": cases.len(),
        "baseline_ms_mean": base_mean_ms,
        "baseline_spec": SWEEP,
        "at_budget": rows,
    });
    let path = std::path::Path::new("/opt/cursor/artifacts/h0_kstop_measure.json");
    std::fs::create_dir_all(path.parent().unwrap()).ok();
    fs::write(path, serde_json::to_string_pretty(&report).unwrap()).expect("write");
    println!("{}", serde_json::to_string_pretty(&report).unwrap());
}

#[derive(serde::Serialize)]
struct OwnkillRow {
    ownkill: f32,
    time_ratio: f64,
    same_move: f64,
    ownkill_checks_per_decision: f64,
    ownkill_found_per_decision: f64,
}

#[test]
#[ignore = "writes /opt/cursor/artifacts/h0_ownkill_measure.json and docs/research/h0-ownkill-2026-12.md"]
fn write_ownkill_measure() {
    let db = load_recorded_db();
    let mut cases = review_cases(&db);
    cases.extend(meta_selfplay_cases(&db));
    let mut baseline_picks = Vec::with_capacity(cases.len());
    let mut baseline_ms = Vec::with_capacity(cases.len());
    for case in &cases {
        baseline_ms.push(bench_case_ms(&db, SWEEP, case));
        let legal = legal_actions(&db, &case.state);
        let mut h0 = parse_h0(SWEEP);
        h0.threads = 1;
        let mut rng = policy_rng(case.seed);
        baseline_picks.push(h0.choose(&db, &case.state, &legal, &mut rng));
    }
    let base_mean_ms = baseline_ms.iter().sum::<f64>() / baseline_ms.len() as f64;
    let sweep_core = SWEEP.trim_start_matches("h0:");
    let mut rows: Vec<OwnkillRow> = Vec::new();
    for &floor in &[50.0f32, 80.0f32] {
        let spec = format!("h0:{sweep_core},ownkill={floor}");
        let mut ms_sum = 0.0;
        let mut agree = 0usize;
        let mut checks = 0u64;
        let mut found = 0u64;
        for (i, case) in cases.iter().enumerate() {
            let ms = bench_case_ms(&db, &spec, case);
            ms_sum += ms;
            let legal = legal_actions(&db, &case.state);
            let mut h0 = parse_h0(&spec);
            h0.threads = 1;
            let mut rng = policy_rng(case.seed);
            let pick = h0.choose(&db, &case.state, &legal, &mut rng);
            if pick == baseline_picks[i] {
                agree += 1;
            }
            checks += h0.stats.ownkill_checks;
            found += h0.stats.ownkill_found;
            let rev_i = cases.len() - 1 - i;
            ms_sum += bench_case_ms(&db, &spec, &cases[rev_i]);
        }
        let n_cases = cases.len() as f64;
        let n_time = n_cases * 2.0;
        rows.push(OwnkillRow {
            ownkill: floor,
            time_ratio: (ms_sum / n_time) / base_mean_ms,
            same_move: agree as f64 / n_cases,
            ownkill_checks_per_decision: checks as f64 / n_cases,
            ownkill_found_per_decision: found as f64 / n_cases,
        });
    }
    let md = format!(
        r"# H0 own-kill reply floor (`ownkill`) — December 2026

## Harness

52 review + meta self-play decisions (`engine/tests/h0_speed_profile.rs`, same method as
`docs/research/h0-speed-2026-11.md`). Two interleaved wall-time passes per spec. Baseline:

`{SWEEP}`

Reproduce: `cargo test --release -p arena-engine --test h0_speed_profile write_ownkill_measure -- --ignored --nocapture`

## At baseline budget

| `ownkill` | time ratio vs baseline | same-move agreement | checks / decision | kills found / decision |
|----------:|-----------------------:|--------------------:|--------------------:|-----------------------:|
| 50 | {r0_ratio:.3} | {r0_agree:.3} | {r0_chk:.2} | {r0_kill:.2} |
| 80 | {r1_ratio:.3} | {r1_agree:.3} | {r1_chk:.2} | {r1_kill:.2} |

Baseline mean wall: **{base_mean_ms:.1} ms/decision** (`nproc={nproc}`).
",
        SWEEP = SWEEP,
        r0_ratio = rows[0].time_ratio,
        r0_agree = rows[0].same_move,
        r0_chk = rows[0].ownkill_checks_per_decision,
        r0_kill = rows[0].ownkill_found_per_decision,
        r1_ratio = rows[1].time_ratio,
        r1_agree = rows[1].same_move,
        r1_chk = rows[1].ownkill_checks_per_decision,
        r1_kill = rows[1].ownkill_found_per_decision,
        base_mean_ms = base_mean_ms,
        nproc = std::thread::available_parallelism()
            .map(|n| n.get())
            .unwrap_or(0),
    );
    let report = serde_json::json!({
        "cases": cases.len(),
        "baseline_ms_mean": base_mean_ms,
        "baseline_spec": SWEEP,
        "rows": rows,
    });
    let art = std::path::Path::new("/opt/cursor/artifacts/h0_ownkill_measure.json");
    std::fs::create_dir_all(art.parent().unwrap()).ok();
    fs::write(art, serde_json::to_string_pretty(&report).unwrap()).expect("write artifact");
    let doc_path = repo_root().join("docs/research/h0-ownkill-2026-12.md");
    fs::write(&doc_path, &md).expect("write doc");
    println!("{md}");
}

#[derive(serde::Serialize)]
struct VsolveRow {
    vsolve: u32,
    time_ratio: f64,
    same_move: f64,
    solver_calls_per_decision: f64,
    kills_found_per_decision: f64,
    leader_switches_per_decision: f64,
    solver_applies_per_call: f64,
    snap_miss_per_decision: f64,
    replay_miss_per_decision: f64,
}

#[test]
#[ignore = "writes /opt/cursor/artifacts/h0_vsolve_measure.json and docs/research/h0-vsolve-2026-12.md"]
fn write_vsolve_measure() {
    let db = load_recorded_db();
    let mut cases = review_cases(&db);
    cases.extend(meta_selfplay_cases(&db));
    let mut baseline_picks = Vec::with_capacity(cases.len());
    let mut baseline_ms = Vec::with_capacity(cases.len());
    for case in &cases {
        baseline_ms.push(bench_case_ms(&db, BASELINE_M, case));
        let legal = legal_actions(&db, &case.state);
        let mut h0 = parse_h0(BASELINE_M);
        h0.threads = 1;
        let mut rng = policy_rng(case.seed);
        baseline_picks.push(h0.choose(&db, &case.state, &legal, &mut rng));
    }
    let base_mean_ms = baseline_ms.iter().sum::<f64>() / baseline_ms.len() as f64;
    let core = BASELINE_M.trim_start_matches("h0:");
    let mut rows: Vec<VsolveRow> = Vec::new();
    for &budget in &[1_000u32, 3_000] {
        let spec = format!("h0:{core},vsolve={budget},vsolvemax=3");
        let mut ms_sum = 0.0;
        let mut agree = 0usize;
        let mut calls = 0u64;
        let mut found = 0u64;
        let mut switches = 0u64;
        let mut nodes = 0u64;
        let mut snap_miss = 0u64;
        let mut replay_miss = 0u64;
        for (i, case) in cases.iter().enumerate() {
            let ms = bench_case_ms(&db, &spec, case);
            ms_sum += ms;
            let legal = legal_actions(&db, &case.state);
            let mut h0 = parse_h0(&spec);
            h0.threads = 1;
            let mut rng = policy_rng(case.seed);
            let pick = h0.choose(&db, &case.state, &legal, &mut rng);
            if pick == baseline_picks[i] {
                agree += 1;
            }
            calls += h0.stats.vsolve_calls;
            found += h0.stats.vsolve_found;
            switches += h0.stats.vsolve_leader_switches;
            nodes += h0.stats.vsolve_nodes;
            snap_miss += h0.stats.vsolve_snap_miss;
            replay_miss += h0.stats.vsolve_replay_miss;
            let rev_i = cases.len() - 1 - i;
            ms_sum += bench_case_ms(&db, &spec, &cases[rev_i]);
        }
        let n_cases = cases.len() as f64;
        let n_time = n_cases * 2.0;
        rows.push(VsolveRow {
            vsolve: budget,
            time_ratio: (ms_sum / n_time) / base_mean_ms,
            same_move: agree as f64 / n_cases,
            solver_calls_per_decision: calls as f64 / n_cases,
            kills_found_per_decision: found as f64 / n_cases,
            leader_switches_per_decision: switches as f64 / n_cases,
            solver_applies_per_call: if calls > 0 {
                nodes as f64 / calls as f64
            } else {
                0.0
            },
            snap_miss_per_decision: snap_miss as f64 / n_cases,
            replay_miss_per_decision: replay_miss as f64 / n_cases,
        });
    }
    let md = format!(
        r"# H0 root opponent solver (`vsolve`) — December 2026

## Harness

52 review + meta self-play decisions (`engine/tests/h0_speed_profile.rs`, same method as
`docs/research/h0-speed-2026-11.md`). Two interleaved wall-time passes per spec. Baseline M′:

`{BASELINE_M}`

Reproduce: `cargo test --release -p arena-engine --test h0_speed_profile write_vsolve_measure -- --ignored --nocapture`

## At baseline budget

| `vsolve` | `vsolvemax` | time ratio vs M′ | same-move agreement | solver calls / decision | kills found / decision | leader switches / decision | solver applies / call | snap miss / decision | replay miss / decision |
|---------:|------------:|-----------------:|--------------------:|------------------------:|-----------------------:|---------------------------:|----------------------:|---------------------:|-----------------------:|
| 1000 | 3 | {r0_ratio:.3} | {r0_agree:.3} | {r0_call:.2} | {r0_kill:.2} | {r0_sw:.2} | {r0_apply:.0} | {r0_snap:.2} | {r0_replay:.2} |
| 3000 | 3 | {r1_ratio:.3} | {r1_agree:.3} | {r1_call:.2} | {r1_kill:.2} | {r1_sw:.2} | {r1_apply:.0} | {r1_snap:.2} | {r1_replay:.2} |

Baseline mean wall: **{base_mean_ms:.1} ms/decision** (`nproc={nproc}`).
",
        BASELINE_M = BASELINE_M,
        r0_ratio = rows[0].time_ratio,
        r0_agree = rows[0].same_move,
        r0_call = rows[0].solver_calls_per_decision,
        r0_kill = rows[0].kills_found_per_decision,
        r0_sw = rows[0].leader_switches_per_decision,
        r0_apply = rows[0].solver_applies_per_call,
        r0_snap = rows[0].snap_miss_per_decision,
        r0_replay = rows[0].replay_miss_per_decision,
        r1_ratio = rows[1].time_ratio,
        r1_agree = rows[1].same_move,
        r1_call = rows[1].solver_calls_per_decision,
        r1_kill = rows[1].kills_found_per_decision,
        r1_sw = rows[1].leader_switches_per_decision,
        r1_apply = rows[1].solver_applies_per_call,
        r1_snap = rows[1].snap_miss_per_decision,
        r1_replay = rows[1].replay_miss_per_decision,
        base_mean_ms = base_mean_ms,
        nproc = std::thread::available_parallelism()
            .map(|n| n.get())
            .unwrap_or(0),
    );
    let report = serde_json::json!({
        "cases": cases.len(),
        "baseline_ms_mean": base_mean_ms,
        "baseline_spec": BASELINE_M,
        "rows": rows,
    });
    let art = std::path::Path::new("/opt/cursor/artifacts/h0_vsolve_measure.json");
    std::fs::create_dir_all(art.parent().unwrap()).ok();
    fs::write(art, serde_json::to_string_pretty(&report).unwrap()).expect("write artifact");
    let doc_path = repo_root().join("docs/research/h0-vsolve-2026-12.md");
    fs::write(&doc_path, &md).expect("write doc");
    println!("{md}");
}

#[test]
#[ignore = "quarter-scale self-play wall time"]
fn write_quarter_selfplay_timing() {
    let db = load_recorded_db();
    let report = serde_json::json!({
        "quarter_k4_game_s": quarter_selfplay_game_seconds(&db, QUARTER_K4, 4),
        "quarter_k8_game_s": quarter_selfplay_game_seconds(&db, QUARTER_K8, 8),
    });
    let path = std::path::Path::new("/opt/cursor/artifacts/h0_quarter_selfplay.json");
    std::fs::create_dir_all(path.parent().unwrap()).ok();
    fs::write(path, serde_json::to_string_pretty(&report).unwrap()).expect("write");
    println!("{}", serde_json::to_string_pretty(&report).unwrap());
}

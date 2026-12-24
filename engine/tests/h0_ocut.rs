//! `ocut=1`: stop a modelled opponent reply once it cannot beat the pair best.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Instant;

use arena_engine::policy::SearchStats;
use arena_engine::{
    acting_player, apply, apply_neutral, kill_det, kill_roll, legal_actions, new_game, policy_rng,
    world, AnyPolicy, CardDb, CardId, First, FirstLegal, GameConfig, H0Job, JobStep,
    KillDetOutcome, KillRollOutcome, Phase, PlayerId, Policy, WorldOutcome, H0, MAX_ACTIONS,
    MAX_TURNS,
};
use serde_json::Value;

mod common;
use common::*;

const SERVED_STRONG: &str = "h0:nodes=64000,horizon=3,k=16,tkill=10000,tkroll=8,hbcheck=2000,fuseguard=1,okill=15,hbk=16,alloc=world,threads=8,lostrank=4000,order=h0-order-v59,oorder=h0-order-v59,oopen=1,ocut=1,onext=0,osteps=12,deal=block,net=h0-value-v106,mull=leaf,mulls=256,mullcards=h0-mullcards-v1,endpts=h0-endpts-v1,xrules=thestae1+pp4+keep1+combo3";
const SERVED_MAX: &str = "h0:nodes=64000,horizon=3,k=16,tkill=10000,tkroll=8,hbcheck=2000,fuseguard=1,okill=15,hbk=16,alloc=world,threads=8,lostrank=4000,order=h0-order-v59,oorder=h0-order-v59,oopen=3,ocut=1,onext=0,osteps=12,deal=block,net=h0-value-v106,mull=leaf,mulls=256,mullcards=h0-mullcards-v1,endpts=h0-endpts-v1,hres=1600,bestof=2,xrules=thestae1+pp4+keep1+combo3";

// `alloc=root` so each pair can spend the 8e6 cap. `horizon=0` so a
// finished turn is always a modelled reply: with `horizon=3`, ocut=1
// spending fewer nodes changes which leaves take `horizon_score_leaf`,
// and the two sides diverge without either pair hitting its step limit.
const EXACT_OOPEN1: &str =
    "h0:depth=4,beam=2,nodes=8000000,k=3,oopen=1,alloc=root,threads=1,horizon=0";
const EXACT_OOPEN3: &str =
    "h0:depth=4,beam=2,nodes=8000000,k=3,oopen=3,alloc=root,threads=1,horizon=0";
const CHEAP: &str = "h0:nodes=400,k=1,oopen=1,tt=0,info=all,threads=1";

fn parse_h0(spec: &str) -> H0 {
    match AnyPolicy::parse_spec(spec).unwrap_or_else(|e| panic!("{spec}: {e}")) {
        AnyPolicy::H0(h) => h,
        other => panic!("{spec} parsed as {other:?}"),
    }
}

fn with_threads1(spec: &str) -> String {
    spec.split(',')
        .map(|p| {
            if p.starts_with("threads=") {
                "threads=1".to_string()
            } else {
                p.to_string()
            }
        })
        .collect::<Vec<_>>()
        .join(",")
}

fn set_key(spec: &str, key: &str, val: &str) -> String {
    let prefix = format!("{key}=");
    let mut found = false;
    let mut parts: Vec<String> = spec
        .split(',')
        .map(|p| {
            if p.starts_with(&prefix) {
                found = true;
                format!("{prefix}{val}")
            } else {
                p.to_string()
            }
        })
        .collect();
    if !found {
        parts.push(format!("{prefix}{val}"));
    }
    parts.join(",")
}

fn strip_bestof(spec: &str) -> String {
    spec.split(',')
        .filter(|p| {
            !p.starts_with("bestof=") && !p.starts_with("bestofk=") && !p.starts_with("bestofre=")
        })
        .collect::<Vec<_>>()
        .join(",")
}

fn strip_ocut(spec: &str) -> String {
    spec.split(',')
        .filter(|p| !p.starts_with("ocut="))
        .collect::<Vec<_>>()
        .join(",")
}

fn deck_from_json(v: &Value) -> Vec<CardId> {
    let map = v.as_object().expect("deck object");
    let mut sorted = BTreeMap::new();
    for (id, n) in map {
        sorted.insert(id.clone(), n.as_u64().unwrap_or(0) as usize);
    }
    let mut out = Vec::new();
    for (id, count) in sorted {
        let cid = CardId::parse(&id).unwrap_or_else(|| panic!("bad id {id}"));
        out.extend(std::iter::repeat_n(cid, count));
    }
    out
}

fn cap_seed(cap: &Value) -> u64 {
    cap["seed"]
        .as_u64()
        .or_else(|| cap["seed"].as_str().and_then(|s| s.parse().ok()))
        .expect("seed")
}

fn replay_capture(db: &CardDb, cap: &Value, n: usize) -> Option<arena_engine::State> {
    let seed = cap_seed(cap);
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
    .ok()?;
    let actions = cap["actions"].as_array()?;
    for step in actions.iter().take(n) {
        if step.get("reseed").is_some() {
            st.reseed(step["reseed"].as_u64()?);
            continue;
        }
        let mut body = serde_json::Map::new();
        for (k, v) in step.as_object()? {
            if k == "value" || k == "bot_value" {
                continue;
            }
            body.insert(k.clone(), v.clone());
        }
        let neu: arena_engine::NeutralAction = serde_json::from_value(Value::Object(body)).ok()?;
        apply_neutral(db, &mut st, &neu).ok()?;
    }
    Some(st)
}

fn policy_seed(cap: &Value, ply: usize) -> u64 {
    let actions = cap["actions"].as_array().expect("actions");
    let bot_steps = actions
        .iter()
        .take(ply)
        .any(|s| s.get("mulligan").is_some() || s.get("bot_value").is_some());
    let base = cap_seed(cap);
    if bot_steps {
        let mut n = 0u64;
        for step in actions.iter().take(ply) {
            if step.get("mulligan").is_some() || step.get("bot_value").is_some() {
                n += 1;
            }
        }
        base + n
    } else {
        base + ply as u64
    }
}

struct Case {
    label: String,
    state: arena_engine::State,
    seed: u64,
}

fn load_json(path: &Path) -> Value {
    serde_json::from_str(&fs::read_to_string(path).expect("read")).expect("json")
}

fn try_case(db: &CardDb, path: &Path, ply: usize, label: String) -> Option<Case> {
    let cap = load_json(path);
    let st = replay_capture(db, &cap, ply)?;
    if matches!(st.phase, Phase::Mulligan { .. } | Phase::Terminal) {
        return None;
    }
    if legal_actions(db, &st).len() < 2 {
        return None;
    }
    Some(Case {
        label,
        state: st,
        seed: policy_seed(&cap, ply),
    })
}

fn ply_from_name(name: &str) -> Option<usize> {
    let stem = Path::new(name).file_stem()?.to_str()?;
    if !stem.contains("-ply") {
        return None;
    }
    stem.rsplit("-ply").next()?.parse().ok()
}

fn collect_engine_fixtures(db: &CardDb, out: &mut Vec<Case>) {
    let root = fixtures_dir();
    for dir in ["tkill", "tkroll", "lethal", "hbcheck"] {
        let dirp = root.join(dir);
        let Ok(rd) = fs::read_dir(&dirp) else {
            continue;
        };
        let mut paths: Vec<PathBuf> = rd
            .filter_map(|e| e.ok().map(|e| e.path()))
            .filter(|p| p.extension().is_some_and(|e| e == "json"))
            .collect();
        paths.sort();
        for path in paths {
            let name = path.file_name().unwrap().to_string_lossy().into_owned();
            if dir == "hbcheck" && !(name.starts_with("pos-") || name.starts_with("neg-")) {
                continue;
            }
            let cap = load_json(&path);
            let ply = cap
                .get("ply")
                .and_then(|v| v.as_u64())
                .map(|p| p as usize)
                .or_else(|| ply_from_name(&name))
                .unwrap_or(0);
            if let Some(case) = try_case(db, &path, ply, format!("{dir}/{name}")) {
                if case.state.turn >= 2 {
                    out.push(case);
                }
            }
        }
    }
}

fn review_game(review: &str, name: &str) -> PathBuf {
    let root = repo_root().join("py/tests/fixtures").join(review);
    let nested = root.join("games").join(name);
    if nested.exists() {
        nested
    } else {
        root.join(name)
    }
}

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

const EXTRA_GAMES: &[(&str, &str)] = &[
    ("review11", "3505567890135518157-104cf827.json"),
    ("review11", "5120746196322041219-5ce21003.json"),
    ("review11", "5368404598479714909-104cf827.json"),
    ("review12", "4280399497766595080-104cf827.json"),
    ("review4", "14155189002142913913-5ce21003.json"),
    ("review5", "10436817046835498199-5ce21003.json"),
    ("review5", "15374915787985923294-5ce21003.json"),
    ("review5", "2790993798946146787-5ce21003.json"),
];

fn collect_review(db: &CardDb, out: &mut Vec<Case>, want: usize) {
    for m in REVIEW_MOMENTS {
        if out.len() >= want {
            return;
        }
        let path = review_game(m.review, m.game);
        if !path.exists() {
            continue;
        }
        if let Some(case) = try_case(
            db,
            &path,
            m.ply,
            format!("{}/{}@{}", m.review, m.game, m.ply),
        ) {
            if case.state.turn >= 2 {
                out.push(case);
            }
        }
    }
    for &(review, name) in EXTRA_GAMES {
        if out.len() >= want {
            return;
        }
        let path = review_game(review, name);
        if !path.exists() {
            continue;
        }
        let cap = load_json(&path);
        let n = cap["actions"].as_array().map(|a| a.len()).unwrap_or(0);
        let mut last_turn = 0u32;
        for ply in (10..n).step_by(9) {
            if out.len() >= want {
                return;
            }
            let Some(case) = try_case(db, &path, ply, format!("{review}/{name}@{ply}")) else {
                continue;
            };
            if case.state.turn < 2 || case.state.turn == last_turn {
                continue;
            }
            if !matches!(case.state.phase, Phase::Main) {
                continue;
            }
            last_turn = case.state.turn;
            out.push(case);
        }
    }
}

fn meta_stems() -> Vec<String> {
    let text = fs::read_to_string(repo_root().join("oracle/decks/POOLS.json")).expect("POOLS.json");
    let pools: Value = serde_json::from_str(&text).expect("pools json");
    pools["meta"]
        .as_array()
        .expect("meta pool")
        .iter()
        .map(|v| v.as_str().expect("stem").to_string())
        .collect()
}

fn load_meta(stem: &str) -> Vec<CardId> {
    let map: BTreeMap<String, u32> = serde_json::from_str(
        &fs::read_to_string(repo_root().join(format!("oracle/decks/{stem}.json"))).expect("deck"),
    )
    .expect("deck json");
    let mut ids = Vec::new();
    for (k, n) in map {
        let id = CardId::parse(&k).expect("card id");
        ids.extend(std::iter::repeat_n(id, n as usize));
    }
    ids
}

fn pad_selfplay(db: &CardDb, out: &mut Vec<Case>, want: usize) {
    let stems = meta_stems();
    let mut g = 0u64;
    while out.len() < want && g < 40 {
        let a = &stems[(g as usize) % stems.len()];
        let b = &stems[(g as usize + 5) % stems.len()];
        let seed = 20261220u64.wrapping_add(g * 97);
        let Ok(mut st) = new_game(
            db,
            GameConfig {
                seed,
                deck_a: load_meta(a),
                deck_b: load_meta(b),
                first: First::A,
                opening_hands: None,
            },
        ) else {
            g += 1;
            continue;
        };
        let mut pol = FirstLegal;
        let mut rng = policy_rng(seed);
        let mut nact = 0u32;
        let mut last_turn = 0u32;
        while st.winner.is_none()
            && !matches!(st.phase, Phase::Terminal)
            && nact < MAX_ACTIONS
            && st.turn <= MAX_TURNS
            && out.len() < want
        {
            let legal = legal_actions(db, &st);
            if legal.is_empty() {
                break;
            }
            let main = matches!(st.phase, Phase::Main) && legal.len() >= 2 && st.turn >= 2;
            if main && st.turn != last_turn {
                last_turn = st.turn;
                out.push(Case {
                    label: format!("selfplay/{a}-vs-{b}/g{g}/t{}", st.turn),
                    state: st.clone(),
                    seed: seed.wrapping_add(nact as u64),
                });
            }
            let i = pol.choose(db, &st, &legal, &mut rng);
            if apply(db, &mut st, legal[i].clone()).is_err() {
                break;
            }
            nact += 1;
        }
        g += 1;
    }
}

fn recorded_cases(db: &CardDb, want: usize) -> Vec<Case> {
    let mut out = Vec::new();
    collect_engine_fixtures(db, &mut out);
    collect_review(db, &mut out, want);
    if out.len() < want {
        pad_selfplay(db, &mut out, want);
    }
    out.truncate(want);
    out
}

fn no_mix_json() -> Value {
    let path = repo_root().join("engine/tests/fixtures/endpts-no-mix.json");
    serde_json::from_str(&fs::read_to_string(path).expect("no-mix")).expect("json")
}

fn write_mix_table(tag: &str, mix: Value) -> PathBuf {
    let mut tbl = no_mix_json();
    tbl["mix"] = mix;
    let path = std::env::temp_dir().join(format!("arena-ocut-{tag}-{}.json", std::process::id()));
    fs::write(&path, serde_json::to_vec(&tbl).expect("json")).expect("write");
    path
}

struct Decision {
    idx: usize,
    value_bits: Option<u32>,
    stats: SearchStats,
    worlds: Vec<Vec<(u32, u32)>>,
    hit_cap: bool,
}

fn decide(spec: &str, db: &CardDb, case: &Case, explain: bool) -> Decision {
    let legal = legal_actions(db, &case.state);
    let mut h = parse_h0(spec);
    h.threads = 1;
    if explain {
        h.arm_explain();
    }
    let mut rng = policy_rng(case.seed);
    let idx = h.choose(db, &case.state, &legal, &mut rng);
    let rec = h.take_explain();
    let mut worlds = Vec::new();
    let mut hit_cap = h.stats.cap_hits > 0 || h.stats.opp_cap_hits > 0;
    if let Some(rec) = &rec {
        for c in &rec.candidates {
            let mut row = Vec::new();
            for w in &c.worlds {
                hit_cap |= w.hit_cap;
                row.push((w.raw.to_bits(), w.clamped.to_bits()));
            }
            worlds.push(row);
        }
    }
    Decision {
        idx,
        value_bits: h.last_value().map(f32::to_bits),
        stats: h.stats.clone(),
        worlds,
        hit_cap,
    }
}

fn stats_eq(a: &SearchStats, b: &SearchStats) -> bool {
    format!("{a:?}") == format!("{b:?}")
}

fn serde_round<T: serde::Serialize + serde::de::DeserializeOwned>(v: &T) -> T {
    serde_json::from_str(&serde_json::to_string(v).unwrap()).unwrap()
}

fn drive_job(spec: &str, db: &CardDb, st: &arena_engine::State, seed: u64) -> Decision {
    let (mut job, mut step) = H0Job::start(db, st, spec, seed).unwrap_or_else(|e| panic!("{e}"));
    loop {
        match step {
            JobStep::Done { index, value } => {
                return Decision {
                    idx: index as usize,
                    value_bits: value.map(f32::to_bits),
                    stats: job.choose_stats(),
                    worlds: Vec::new(),
                    hit_cap: false,
                };
            }
            JobStep::Kill { roll } => {
                if roll {
                    let out: KillRollOutcome =
                        serde_round(&kill_roll(db, st, spec, seed).expect("kill_roll"));
                    step = job.provide_kill_roll(db, out).expect("roll");
                } else {
                    let out: KillDetOutcome =
                        serde_round(&kill_det(db, st, spec, seed).expect("kill_det"));
                    step = job.provide_kill_det(db, out).expect("det");
                }
            }
            JobStep::AwaitRoll => step = JobStep::Kill { roll: true },
            JobStep::Tasks { .. } => panic!("unexpected plans tasks step"),
            JobStep::Worlds { budgets } => {
                let mut outs = Vec::with_capacity(budgets.len());
                for (r, budget) in budgets.iter().enumerate() {
                    let wo: WorldOutcome =
                        serde_round(&world(db, st, spec, seed, r, *budget).expect("world"));
                    outs.push(wo);
                }
                step = job.finish(db, &outs).expect("finish");
            }
        }
    }
}

#[test]
fn ocut_parse_spec_eq_cache() {
    assert_eq!(AnyPolicy::parse_spec("h0").unwrap().spec(), "h0");
    assert_eq!(AnyPolicy::parse_spec("h0:ocut=0").unwrap().spec(), "h0");
    let on = AnyPolicy::parse_spec("h0:ocut=1").unwrap();
    assert_eq!(on.spec(), "h0:ocut=1");
    assert_eq!(AnyPolicy::parse_spec(&on.spec()).unwrap(), on);
    let AnyPolicy::H0(h) = AnyPolicy::parse_spec("h0:oopen=1,ocut=1").unwrap() else {
        panic!("h0");
    };
    assert!(h.ocut);
    assert_eq!(h.oopen, 1);
    assert!(AnyPolicy::parse_spec("h0:ocut=2").is_err());
    assert_ne!(
        AnyPolicy::parse_spec("h0:ocut=1").unwrap(),
        AnyPolicy::parse_spec("h0").unwrap()
    );
    let cached = AnyPolicy::parse_spec("h0:nodes=80,ocut=1").unwrap();
    assert_eq!(cached, AnyPolicy::parse_spec(&cached.spec()).unwrap());
}

fn assert_exact(off: &Decision, on: &Decision, ctx: &str) {
    assert!(!off.hit_cap && !on.hit_cap, "{ctx} hit a pair step limit");
    assert_eq!(
        off.stats.horizon_nodes, 0,
        "{ctx} ocut=0 spent horizon reserve"
    );
    assert_eq!(
        on.stats.horizon_nodes, 0,
        "{ctx} ocut=1 spent horizon reserve"
    );
    assert_eq!(off.idx, on.idx, "{ctx} move off={} on={}", off.idx, on.idx);
    assert_eq!(off.value_bits, on.value_bits, "{ctx} value");
    assert_eq!(off.worlds, on.worlds, "{ctx} first-move worlds");
}

fn run_exact(cases: &[Case], extra: &str, bases: &[&str]) {
    let db = load_recorded_db();
    for base in bases {
        // Default `tt=1`: the table is shared across first moves of a world.
        let off_spec = format!("{base}{extra}");
        let on_spec = format!("{off_spec},ocut=1");
        for case in cases {
            let off = decide(&off_spec, &db, case, true);
            let on = decide(&on_spec, &db, case, true);
            assert_exact(&off, &on, &format!("{extra} {base} {}", case.label));
        }
    }
}

#[test]
fn ocut_exact_small() {
    let db = load_recorded_db();
    let cases = recorded_cases(&db, 4);
    assert!(cases.len() >= 3, "recorded cases {}", cases.len());
    run_exact(&cases, ",endpts=h0-endpts-v1", &[EXACT_OOPEN1]);
}

#[cfg_attr(
    debug_assertions,
    ignore = "release: identity on the known hard fixture"
)]
#[test]
fn ocut_exact_tkroll_fa_play_174() {
    let db = load_recorded_db();
    let path = fixtures_dir().join("tkroll/fa-play-174-ply0086.json");
    let case = try_case(
        &db,
        &path,
        ply_from_name("fa-play-174-ply0086.json").unwrap_or(86),
        "tkroll/fa-play-174-ply0086.json".into(),
    )
    .expect("fa-play-174");
    run_exact(&[case], "", &[EXACT_OOPEN1]);
}

fn own_table() -> PathBuf {
    write_mix_table(
        "own",
        serde_json::json!({
            "value": [0.70, 0.55, 0.40, 0.25, 0.10],
            "static": [0.20, 0.35, 0.50, 0.65, 0.80],
            "own": [0.3, 0.3, 0.3, 0.3, 0.3],
            "own_net": "h0-value-v65"
        }),
    )
}

fn assert_sixty(cases: &[Case]) {
    assert!(
        cases.len() >= 60,
        "need 60 recorded positions, got {}",
        cases.len()
    );
    let turns: std::collections::BTreeSet<u32> = cases.iter().map(|c| c.state.turn).collect();
    assert!(turns.len() >= 4, "turns {turns:?}");
}

#[cfg_attr(debug_assertions, ignore = "release: 60 positions, endpts-v1")]
#[test]
fn ocut_exact_sixty_endpts() {
    let t0 = Instant::now();
    let db = load_recorded_db();
    let cases = recorded_cases(&db, 60);
    assert_sixty(&cases);
    run_exact(
        &cases,
        ",endpts=h0-endpts-v1",
        &[EXACT_OOPEN1, EXACT_OOPEN3],
    );
    eprintln!(
        "ocut_exact_sixty_endpts: {} in {:.3}s",
        cases.len(),
        t0.elapsed().as_secs_f64()
    );
}

#[cfg_attr(debug_assertions, ignore = "release: 60 positions, no endpts")]
#[test]
fn ocut_exact_sixty_no_endpts() {
    let t0 = Instant::now();
    let db = load_recorded_db();
    let cases = recorded_cases(&db, 60);
    assert_sixty(&cases);
    run_exact(&cases, "", &[EXACT_OOPEN1, EXACT_OOPEN3]);
    eprintln!(
        "ocut_exact_sixty_no_endpts: {} in {:.3}s",
        cases.len(),
        t0.elapsed().as_secs_f64()
    );
}

#[cfg_attr(debug_assertions, ignore = "release: 60 positions, own/own_net")]
#[test]
fn ocut_exact_sixty_own() {
    let t0 = Instant::now();
    let db = load_recorded_db();
    let cases = recorded_cases(&db, 60);
    assert_sixty(&cases);
    let own = own_table();
    run_exact(
        &cases,
        &format!(",endpts={}", own.display()),
        &[EXACT_OOPEN1, EXACT_OOPEN3],
    );
    eprintln!(
        "ocut_exact_sixty_own: {} in {:.3}s",
        cases.len(),
        t0.elapsed().as_secs_f64()
    );
}

#[cfg_attr(debug_assertions, ignore = "release: served strong identity")]
#[test]
fn ocut_off_equals_served_strong() {
    let db = load_recorded_db();
    let cases = recorded_cases(&db, 60);
    assert_sixty(&cases);
    // Served strong now includes `ocut=1`. Identity-off is the rest of that spec
    // without the key versus an explicit `ocut=0`.
    assert!(
        SERVED_STRONG.contains("oopen=1,ocut=1,onext=0"),
        "served pin must keep ocut=1 after oopen"
    );
    let spec = strip_ocut(&with_threads1(SERVED_STRONG));
    let spec0 = format!("{spec},ocut=0");
    let t0 = Instant::now();
    for case in &cases {
        let a = decide(&spec, &db, case, false);
        let b = decide(&spec0, &db, case, false);
        assert_eq!(a.idx, b.idx, "{} move", case.label);
        assert_eq!(a.value_bits, b.value_bits, "{} value", case.label);
        assert!(
            stats_eq(&a.stats, &b.stats),
            "{} stats\n{:?}\nvs\n{:?}",
            case.label,
            a.stats,
            b.stats
        );
    }
    eprintln!(
        "ocut_off_equals_served_strong: {} in {:.3}s",
        cases.len(),
        t0.elapsed().as_secs_f64()
    );
}

#[cfg_attr(debug_assertions, ignore = "release: native = job with ocut=1")]
#[test]
fn ocut_native_equals_job() {
    let db = load_recorded_db();
    let cases = recorded_cases(&db, 10);
    assert!(cases.len() >= 10, "need 10, got {}", cases.len());
    let strong = format!("{},ocut=1", with_threads1(SERVED_STRONG));
    let max = format!("{},ocut=1", with_threads1(&strip_bestof(SERVED_MAX)));
    let t0 = Instant::now();
    for spec in [strong.as_str(), max.as_str()] {
        for case in &cases {
            let native = decide(spec, &db, case, false);
            let job = drive_job(spec, &db, &case.state, case.seed);
            assert_eq!(native.idx, job.idx, "{} {} idx", spec, case.label);
            assert_eq!(
                native.value_bits, job.value_bits,
                "{} {} value",
                spec, case.label
            );
            assert!(
                stats_eq(&native.stats, &job.stats),
                "{} {} stats\n{:?}\nvs\n{:?}",
                spec,
                case.label,
                native.stats,
                job.stats
            );
        }
    }
    eprintln!(
        "ocut_native_equals_job: 10×2 specs in {:.3}s",
        t0.elapsed().as_secs_f64()
    );
}

fn sabotage_diverges(cases: &[Case], extra: &str, mut apply_flag: impl FnMut(&mut H0)) -> bool {
    let db = load_recorded_db();
    let on_spec = format!("{EXACT_OOPEN1}{extra},ocut=1");
    for case in cases {
        let honest = decide(&on_spec, &db, case, true);
        let legal = legal_actions(&db, &case.state);
        let mut h = parse_h0(&on_spec);
        h.threads = 1;
        apply_flag(&mut h);
        h.arm_explain();
        let mut rng = policy_rng(case.seed);
        let idx = h.choose(&db, &case.state, &legal, &mut rng);
        let rec = h.take_explain();
        let mut worlds = Vec::new();
        if let Some(rec) = &rec {
            for c in &rec.candidates {
                worlds.push(
                    c.worlds
                        .iter()
                        .map(|w| (w.raw.to_bits(), w.clamped.to_bits()))
                        .collect::<Vec<_>>(),
                );
            }
        }
        if idx != honest.idx
            || h.last_value().map(f32::to_bits) != honest.value_bits
            || worlds != honest.worlds
        {
            return true;
        }
    }
    false
}

#[cfg_attr(debug_assertions, ignore = "release: sabotage on unlimited tree")]
#[test]
fn ocut_sabotage_breaks_exact() {
    let db = load_recorded_db();
    let cases = recorded_cases(&db, 24);
    assert!(cases.len() >= 12, "cases {}", cases.len());
    let extra = ",endpts=h0-endpts-v1";
    assert!(
        sabotage_diverges(&cases, extra, |h| h.ocut_wrong_rest_sign = true),
        "wrong rest sign still matched exact"
    );
    assert!(
        sabotage_diverges(&cases, extra, |h| h.ocut_no_reset = true),
        "best not reset still matched exact"
    );
    assert!(
        sabotage_diverges(&cases, extra, |h| h.ocut_store_bounds = true),
        "stopped bound in TT still matched exact"
    );
}

#[test]
fn ocut_no_cut_when_disabled() {
    let db = load_recorded_db();
    let cases = recorded_cases(&db, 6);
    assert!(!cases.is_empty());
    let cut_tbl = write_mix_table(
        "cut",
        serde_json::json!({
            "value": [0.70, 0.55, 0.40, 0.25, 0.10],
            "static": [0.20, 0.35, 0.50, 0.65, 0.80],
            "cut": [10.0, 10.0, 10.0, 10.0, 10.0]
        }),
    );
    let specs = [
        format!("{CHEAP},endpts={}", cut_tbl.display()),
        format!("{CHEAP},onext=40"),
        format!("{CHEAP},odepth=1,obeam=1"),
    ];
    for spec in &specs {
        for case in &cases {
            let off = decide(spec, &db, case, true);
            let on = decide(&format!("{spec},ocut=1"), &db, case, true);
            assert_eq!(off.idx, on.idx, "{} {}", spec, case.label);
            assert_eq!(
                off.value_bits, on.value_bits,
                "{} {} value",
                spec, case.label
            );
            assert_eq!(off.worlds, on.worlds, "{} {} worlds", spec, case.label);
            assert_eq!(
                on.stats.opp_ocut_before + on.stats.opp_ocut_greedy + on.stats.opp_ocut_open,
                0,
                "{} {} cut despite disabled shape",
                spec,
                case.label
            );
        }
    }
    let case = &cases[0];
    let spec = format!("{CHEAP},endpts=h0-endpts-v1");
    let mut off = parse_h0(&spec);
    let mut on = parse_h0(&format!("{spec},ocut=1"));
    let legal = legal_actions(&db, &case.state);
    let _ = off.choose(&db, &case.state, &legal, &mut policy_rng(case.seed));
    let _ = on.choose(&db, &case.state, &legal, &mut policy_rng(case.seed));
    let me = acting_player(&case.state);
    if matches!(me, PlayerId::A | PlayerId::B) {
        let v0 = off.opponent_value(&db, &case.state, me);
        let v1 = on.opponent_value(&db, &case.state, me);
        assert_eq!(v0.to_bits(), v1.to_bits(), "opponent_value after search");
    }
}

#[cfg_attr(debug_assertions, ignore = "release: confirm cuts fire")]
#[test]
fn ocut_cuts_on_open_search() {
    let db = load_recorded_db();
    let cases = recorded_cases(&db, 16);
    let spec = format!("{EXACT_OOPEN3},endpts=h0-endpts-v1,ocut=1");
    let mut judged = 0u64;
    let mut stopped = 0u64;
    let mut open_lines = 0u64;
    for case in &cases {
        let d = decide(&spec, &db, case, false);
        judged += d.stats.opp_ocut_judged;
        stopped += d.stats.opp_ocut_before + d.stats.opp_ocut_greedy + d.stats.opp_ocut_open;
        open_lines += d.stats.opp_open_lines;
    }
    assert!(judged > 0, "no finished turns judged");
    assert!(
        stopped > 0,
        "ocut never stopped a reply (judged={judged} open_lines={open_lines})"
    );
}

#[ignore = "local bench table, not a gate; run with --ignored ocut_bench_sixty"]
#[test]
fn ocut_bench_sixty() {
    let db = load_recorded_db();
    let cases = recorded_cases(&db, 60);
    assert_sixty(&cases);
    let specs = [
        ("strong", with_threads1(SERVED_STRONG)),
        ("max", with_threads1(SERVED_MAX)),
        ("max-no-bestof", with_threads1(&strip_bestof(SERVED_MAX))),
    ];
    eprintln!("ocut bench: 60 decisions, one thread");
    eprintln!("spec\tsec/move ocut=0\tsec/move ocut=1\tequal");
    for (name, spec) in specs {
        let mut t0 = 0.0;
        let mut t1 = 0.0;
        let mut eq = 0usize;
        for case in &cases {
            let a0 = Instant::now();
            let off = decide(&spec, &db, case, false);
            t0 += a0.elapsed().as_secs_f64();
            let a1 = Instant::now();
            let on = decide(&format!("{spec},ocut=1"), &db, case, false);
            t1 += a1.elapsed().as_secs_f64();
            if off.idx == on.idx {
                eq += 1;
            }
        }
        let n = cases.len() as f64;
        eprintln!(
            "{name}\t{:.4}\t{:.4}\t{}/{}",
            t0 / n,
            t1 / n,
            eq,
            cases.len()
        );
    }
}

fn bench_ocut_ratio(name: &str, spec: &str, cases: &[Case], db: &CardDb) {
    let mut t0 = 0.0;
    let mut t1 = 0.0;
    let mut eq = 0usize;
    for case in cases {
        let a0 = Instant::now();
        let off = decide(spec, db, case, false);
        t0 += a0.elapsed().as_secs_f64();
        let a1 = Instant::now();
        let on = decide(&format!("{spec},ocut=1"), db, case, false);
        t1 += a1.elapsed().as_secs_f64();
        if off.idx == on.idx {
            eq += 1;
        }
    }
    let n = cases.len() as f64;
    eprintln!(
        "{name}\tn={}\tsec/move ocut=0={:.4}\tocut=1={:.4}\tx {:.3}\tequal {}/{}",
        cases.len(),
        t0 / n,
        t1 / n,
        t1 / t0,
        eq,
        cases.len()
    );
}

#[ignore = "local bench table, not a gate; run with --ignored ocut_bench_review"]
#[test]
fn ocut_bench_review() {
    let db = load_recorded_db();
    let strong_cases = recorded_cases(&db, 24);
    let open_cases = recorded_cases(&db, 10);
    assert!(
        strong_cases.len() >= 20,
        "strong cases {}",
        strong_cases.len()
    );
    assert!(open_cases.len() >= 10, "open cases {}", open_cases.len());
    let strong = with_threads1(SERVED_STRONG);
    let oopen3 = set_key(&set_key(&strong, "oopen", "3"), "hres", "1600");
    eprintln!("ocut bench review: one thread");
    bench_ocut_ratio("served strong", &strong, &strong_cases, &db);
    bench_ocut_ratio("strong oopen=3,hres=1600", &oopen3, &open_cases, &db);
}

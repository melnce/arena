//! `plans`: one search per own turn; distinct lines compared in fresh worlds.
#![allow(clippy::too_many_arguments)]

use std::collections::{BTreeMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Instant;

use arena_engine::policy::SearchStats;
use arena_engine::{
    acting_player, apply, apply_neutral, apply_plan, bot_plan_view_key, deal_plan_world,
    decode_engine_action, hash, kill_det, kill_roll, legal_actions, mix_seed, new_game, own_part,
    plan_end_value, plans_look_world, policy_rng, world, Action, AnyPolicy, AttackTarget, CardDb,
    CardId, First, FirstLegal, GameConfig, H0Job, JobStep, Phase, PlanPair, PlansHost,
    PlansHostOutcome, PlayerId, Policy, Slot, State, WorldOutcome, H0, MAX_ACTIONS, MAX_TURNS,
};
use serde_json::Value;

mod common;
use common::*;

const SERVED_STRONG: &str = "h0:nodes=64000,horizon=3,k=16,tkill=10000,tkroll=8,hbcheck=2000,fuseguard=1,okill=15,hbk=16,alloc=world,threads=8,lostrank=4000,order=h0-order-v59,oorder=h0-order-v59,oopen=1,onext=0,osteps=12,deal=block,net=h0-value-v106,mull=leaf,mulls=256,mullcards=h0-mullcards-v1,endpts=h0-endpts-v1,xrules=thestae1+pp4+keep1+combo3";
const SERVED_MAX: &str = "h0:nodes=64000,horizon=3,k=16,tkill=10000,tkroll=8,hbcheck=2000,fuseguard=1,okill=15,hbk=16,alloc=world,threads=8,lostrank=4000,order=h0-order-v59,oorder=h0-order-v59,oopen=3,onext=0,osteps=12,deal=block,net=h0-value-v106,mull=leaf,mulls=256,mullcards=h0-mullcards-v1,endpts=h0-endpts-v1,hres=1600,bestof=2,xrules=thestae1+pp4+keep1+combo3";

const LOOK_SPEC: &str =
    "h0:nodes=1200,k=4,alloc=world,threads=1,horizon=1,deal=block,tt=0,plans=8,planw=8,planin=12";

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

fn stats_eq(a: &SearchStats, b: &SearchStats) -> bool {
    format!("{a:?}") == format!("{b:?}")
}

#[test]
fn keys_parse_print_roundtrip_and_refuse() {
    let spec = "h0:nodes=100,alloc=world,plans=16,planw=24,planin=12,planoopen=3,planhres=1600";
    let h = parse_h0(spec);
    assert_eq!(h.plans, 16);
    assert_eq!(h.planw, 24);
    assert_eq!(h.planin, 12.0);
    assert_eq!(h.planoopen, Some(3));
    assert_eq!(h.planhres, Some(1600));
    let round = AnyPolicy::H0(h).spec();
    assert!(round.contains("plans=16"), "{round}");
    assert!(round.contains("planoopen=3"), "{round}");
    assert!(round.contains("planhres=1600"), "{round}");
    let h2 = parse_h0(&round);
    assert_eq!(h2.plans, 16);
    assert_eq!(h2.planoopen, Some(3));
    assert!(AnyPolicy::parse_spec("h0:plans=8,bestof=2,alloc=world").is_err());
    assert!(AnyPolicy::parse_spec("h0:plans=8").is_err());
    assert!(AnyPolicy::parse_spec("h0:plans=8,alloc=fair").is_err());
    assert!(AnyPolicy::parse_spec("h0:plans=8,alloc=root").is_err());
    let off = parse_h0("h0:nodes=100");
    assert_eq!(off.plans, 0);
    assert!(!AnyPolicy::H0(off).spec().contains("plans="));
}

struct Case {
    label: String,
    state: State,
    seed: u64,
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

fn replay_capture(db: &CardDb, cap: &Value, n: usize) -> Option<State> {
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

fn collect_review(db: &CardDb, out: &mut Vec<Case>, want: usize) {
    let moments: &[(&str, &str, usize)] = &[
        ("review13", "4984932781931433298-b4973563.json", 27),
        ("review13", "4984932781931433298-b4973563.json", 45),
        ("review14", "14600367900189587136-d90f8eb2.json", 69),
        ("review14", "14600367900189587136-d90f8eb2.json", 40),
        ("review14", "6598261483642061665-d90f8eb2.json", 27),
        ("review14", "6598261483642061665-d90f8eb2.json", 52),
        ("review14", "6598261483642061665-d90f8eb2.json", 91),
        ("review14", "12644260486301391828-d90f8eb2.json", 15),
        ("review14", "12644260486301391828-d90f8eb2.json", 35),
        ("review11", "3505567890135518157-104cf827.json", 20),
        ("review12", "4280399497766595080-104cf827.json", 20),
        ("review5", "10436817046835498199-5ce21003.json", 20),
    ];
    for &(review, name, ply) in moments {
        if out.len() >= want {
            return;
        }
        let path = review_game(review, name);
        if !path.exists() {
            continue;
        }
        if let Some(case) = try_case(db, &path, ply, format!("{review}/{name}@{ply}")) {
            if case.state.turn >= 2 {
                out.push(case);
            }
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

struct Decision {
    idx: usize,
    value_bits: Option<u32>,
    stats: SearchStats,
    plans_json: Option<String>,
}

fn decide(spec: &str, db: &CardDb, case: &Case, explain: bool, threads: u32) -> Decision {
    let legal = legal_actions(db, &case.state);
    let mut h = parse_h0(spec);
    h.threads = threads;
    if explain {
        h.arm_explain();
    }
    let mut rng = policy_rng(case.seed);
    let idx = h.choose(db, &case.state, &legal, &mut rng);
    let plans_json = h
        .take_explain()
        .and_then(|r| r.plans)
        .map(|p| serde_json::to_string(&p).expect("plans json"));
    Decision {
        idx,
        value_bits: h.last_value().map(f32::to_bits),
        stats: h.stats.clone(),
        plans_json,
    }
}

fn cheap_served(spec: &str) -> String {
    spec.replace("nodes=64000", "nodes=80")
        .replace("nodes=8000", "nodes=80")
        .replace("threads=8", "threads=1")
        .replace("tkill=10000", "tkill=0")
        .replace("tkroll=8", "tkroll=0")
        .replace("hbcheck=2000", "hbcheck=0")
        .replace("hbk=16", "hbk=0")
        .replace("okill=15", "okill=0")
        .replace("lostrank=4000", "lostrank=0")
}

#[test]
fn plans_zero_cheap_identity() {
    let db = load_recorded_db();
    let cases = recorded_cases(&db, 8);
    assert!(cases.len() >= 8, "need 8, got {}", cases.len());
    let spec = cheap_served(&with_threads1(SERVED_STRONG));
    let off = format!("{spec},plans=0");
    for case in &cases {
        let a = decide(&spec, &db, case, false, 1);
        let b = decide(&off, &db, case, false, 1);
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
}

#[ignore = "60×2 served strong/max identity; cargo test --release --test h0_plans -- --ignored --exact plans_zero_equals_parent_served"]
#[test]
fn plans_zero_equals_parent_served() {
    let db = load_recorded_db();
    let cases = recorded_cases(&db, 60);
    assert!(cases.len() >= 60, "need 60, got {}", cases.len());
    let specs = [with_threads1(SERVED_STRONG), with_threads1(SERVED_MAX)];
    let t0 = Instant::now();
    for spec in &specs {
        let off = format!("{spec},plans=0");
        for case in &cases {
            let a = decide(spec, &db, case, false, 1);
            let b = decide(&off, &db, case, false, 1);
            assert_eq!(a.idx, b.idx, "{} {} move", spec, case.label);
            assert_eq!(a.value_bits, b.value_bits, "{} {} value", spec, case.label);
            assert!(
                stats_eq(&a.stats, &b.stats),
                "{} {} stats\n{:?}\nvs\n{:?}",
                spec,
                case.label,
                a.stats,
                b.stats
            );
            assert_eq!(a.stats.plans_searches, 0);
            assert_eq!(a.stats.plans_looks, 0);
            assert_eq!(a.stats.plans_followed, 0);
        }
    }
    eprintln!(
        "plans_zero_equals_parent_served: {}×2 in {:.3}s",
        cases.len(),
        t0.elapsed().as_secs_f64()
    );
}

fn action_key(a: &arena_engine::Action) -> String {
    format!("{a:?}")
}

fn plan_multiset_key(actions: &[arena_engine::Action]) -> String {
    let mut keys: Vec<String> = actions.iter().map(action_key).collect();
    keys.sort();
    keys.join("\n")
}

fn mean_f32(xs: &[f32]) -> f32 {
    if xs.is_empty() {
        return 0.0;
    }
    xs.iter().sum::<f32>() / xs.len() as f32
}

fn sample_sd(xs: &[f32]) -> f32 {
    let n = xs.len();
    if n < 2 {
        return 0.0;
    }
    let m = mean_f32(xs);
    let v: f32 = xs
        .iter()
        .map(|x| {
            let d = x - m;
            d * d
        })
        .sum();
    (v / (n as f32 - 1.0)).sqrt()
}

#[derive(Clone)]
struct RefCand {
    score: f32,
    j: usize,
    r: u32,
    worlds: u32,
    actions: Vec<arena_engine::Action>,
    carried: bool,
}

fn ref_candidates(
    pairs: &[PlanPair],
    subset: &[arena_engine::Action],
    search_j: usize,
    search_v: f32,
    planin: f32,
    plans_cap: usize,
    carried: Option<&[arena_engine::Action]>,
    legal: &[arena_engine::Action],
) -> Vec<RefCand> {
    if search_v.abs() >= 70.0 {
        return Vec::new();
    }
    let mut by_j: Vec<Vec<&PlanPair>> = vec![Vec::new(); subset.len()];
    let mut agg = vec![f32::NEG_INFINITY; subset.len()];
    for p in pairs {
        if p.j >= subset.len() {
            continue;
        }
        by_j[p.j].push(p);
        agg[p.j] = p.root_agg;
    }
    let mut order: Vec<usize> = (0..subset.len()).filter(|&j| !by_j[j].is_empty()).collect();
    order.sort_by(|&a, &b| {
        agg[b]
            .partial_cmp(&agg[a])
            .unwrap_or(std::cmp::Ordering::Equal)
            .then(a.cmp(&b))
    });
    let mut seen = HashSet::new();
    let mut found = Vec::new();
    for j in order {
        if agg[j] < search_v - planin {
            break;
        }
        let mut worlds = by_j[j].clone();
        worlds.sort_by_key(|p| p.r);
        let mut cnt: BTreeMap<String, (u32, usize, u32, Vec<arena_engine::Action>)> =
            BTreeMap::new();
        for p in worlds {
            let Some(q) = own_part(&p.actions) else {
                continue;
            };
            if q.first() != subset.get(j) {
                continue;
            }
            let k = plan_multiset_key(&q);
            cnt.entry(k).or_insert_with(|| (0, p.j, p.r, q)).0 += 1;
        }
        for (k, (c, jj, r, q)) in cnt {
            let first = q.first().map(action_key).unwrap_or_default();
            let seen_key = format!("{first}\n{k}");
            if seen.contains(&seen_key) {
                continue;
            }
            seen.insert(seen_key);
            found.push(RefCand {
                score: agg[j] + 0.1 * c as f32,
                j: jj,
                r,
                worlds: c,
                actions: q,
                carried: false,
            });
        }
    }
    found.sort_by(|a, b| {
        b.score
            .partial_cmp(&a.score)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then(a.j.cmp(&b.j))
            .then(a.r.cmp(&b.r))
    });
    found.truncate(plans_cap);
    let _ = search_j;
    if let Some(plan) = carried {
        if let Some(first) = plan.first() {
            if legal.iter().any(|a| a == first) {
                found.push(RefCand {
                    score: 0.0,
                    j: usize::MAX,
                    r: u32::MAX,
                    worlds: 0,
                    actions: plan.to_vec(),
                    carried: true,
                });
            }
        }
    }
    found
}

fn ref_look(
    h: &H0,
    db: &CardDb,
    state: &State,
    me: PlayerId,
    cands: &[RefCand],
    plan_seed: u64,
) -> (usize, Vec<f32>, Vec<u32>) {
    let n = cands.len();
    let mut values: Vec<Vec<f32>> = vec![Vec::new(); n];
    let mut live: Vec<usize> = (0..n).collect();
    let planw = h.planw.max(1);
    let mut w = 0u32;
    while w < planw {
        let batch_end = (w + 4).min(planw);
        for world in w..batch_end {
            for &q in &live {
                let mut pos =
                    deal_plan_world(h, state, me, plan_seed, world, None, false, None, None);
                apply_plan(db, &mut pos, &cands[q].actions, me, false);
                values[q].push(plan_end_value(h, db, &pos, me, state));
            }
        }
        w = batch_end;
        if w < planw && w.is_multiple_of(4) {
            if live.len() <= 1 {
                break;
            }
            let means: Vec<(usize, f32)> =
                live.iter().map(|&q| (q, mean_f32(&values[q]))).collect();
            let top = means
                .iter()
                .max_by(|a, b| {
                    a.1.partial_cmp(&b.1)
                        .unwrap_or(std::cmp::Ordering::Equal)
                        .then(b.0.cmp(&a.0))
                })
                .map(|x| x.0)
                .unwrap_or(live[0]);
            let nn = values[top].len() as f32;
            let mut keep = Vec::new();
            for &q in &live {
                if q == top {
                    keep.push(q);
                    continue;
                }
                let d: Vec<f32> = values[top]
                    .iter()
                    .zip(values[q].iter())
                    .map(|(x, y)| x - y)
                    .collect();
                let md = mean_f32(&d);
                let sd = sample_sd(&d);
                let lim = 1.5 * (sd + 1.0) / nn.sqrt();
                if md <= lim {
                    keep.push(q);
                }
            }
            live = keep;
            if live.len() <= 1 {
                break;
            }
        }
    }
    let means: Vec<(usize, f32)> = live.iter().map(|&q| (q, mean_f32(&values[q]))).collect();
    let best = means
        .iter()
        .max_by(|a, b| {
            a.1.partial_cmp(&b.1)
                .unwrap_or(std::cmp::Ordering::Equal)
                .then(b.0.cmp(&a.0))
        })
        .map(|x| x.0)
        .unwrap_or(0);
    let best_m = mean_f32(&values[best]);
    let mut chosen = best;
    if let Some((own, _)) = cands.iter().enumerate().find(|(_, c)| c.carried) {
        if live.contains(&own) {
            let om = mean_f32(&values[own]);
            if om >= best_m - 1.0 {
                chosen = own;
            }
        }
    }
    let counts: Vec<u32> = values.iter().map(|v| v.len() as u32).collect();
    let ms: Vec<f32> = values.iter().map(|v| mean_f32(v)).collect();
    (chosen, ms, counts)
}

fn compare_search_step(
    spec_label: &str,
    h: &H0,
    db: &CardDb,
    state: &State,
    legal: &[arena_engine::Action],
    rec: &arena_engine::ExplainRecord,
    idx: usize,
    carried: Option<&[arena_engine::Action]>,
) -> Result<Vec<arena_engine::Action>, String> {
    let pe = rec
        .plans
        .as_ref()
        .ok_or_else(|| format!("missing plans explain at {spec_label}"))?;
    let pairs = h.last_plan_pairs().to_vec();
    let plan_seed = h.last_plan_seed();
    if pairs.is_empty() && pe.candidates.is_empty() {
        return Ok(Vec::new());
    }
    let subset: Vec<_> = rec
        .candidates
        .iter()
        .map(|c| legal[c.legal_index].clone())
        .collect();
    let search_action = h.last_search_action().cloned();
    let search_choice = search_action
        .as_ref()
        .and_then(|a| legal.iter().position(|x| x == a))
        .unwrap_or(rec.chosen_index);
    let search_j = subset
        .iter()
        .position(|a| legal.get(search_choice) == Some(a));
    let search_v = rec
        .candidates
        .iter()
        .find(|c| c.legal_index == search_choice)
        .map(|c| c.root_agg)
        .or_else(|| search_j.and_then(|j| pairs.iter().find(|p| p.j == j).map(|p| p.root_agg)))
        .unwrap_or(0.0);
    let built = ref_candidates(
        &pairs,
        &subset,
        search_j.unwrap_or(0),
        search_v,
        h.planin,
        h.plans.max(1) as usize,
        carried,
        legal,
    );
    let me = acting_player(state);
    let mapped: Vec<_> = built
        .iter()
        .map(|c| (c.actions.clone(), c.carried))
        .collect();
    let (kept, _merged) = merge_equivalent_action_plans(h, db, state, me, plan_seed, &mapped);
    let cands: Vec<RefCand> = kept
        .into_iter()
        .map(|(actions, carried_flag)| {
            let mut src = built
                .iter()
                .find(|c| c.actions == actions)
                .or_else(|| {
                    built
                        .iter()
                        .find(|c| c.carried == carried_flag && carried_flag)
                })
                .cloned()
                .unwrap_or_else(|| RefCand {
                    score: 0.0,
                    j: usize::MAX,
                    r: u32::MAX,
                    worlds: 0,
                    actions: actions.clone(),
                    carried: carried_flag,
                });
            src.actions = actions;
            src.carried = carried_flag;
            if carried_flag {
                src.worlds = 0;
            }
            src
        })
        .collect();
    if cands.len() != pe.candidates.len() {
        return Err(format!(
            "cand len {} vs {} at {spec_label}",
            cands.len(),
            pe.candidates.len()
        ));
    }
    for (i, (rc, pc)) in cands.iter().zip(pe.candidates.iter()).enumerate() {
        if rc.worlds != pc.worlds || rc.actions.len() as u32 != pc.n_actions {
            return Err(format!(
                "cand {i} worlds/n {}/{} vs {}/{} at {spec_label}",
                rc.worlds,
                rc.actions.len(),
                pc.worlds,
                pc.n_actions
            ));
        }
    }
    if cands.len() <= 1 {
        let ok = idx
            == legal
                .iter()
                .position(|a| Some(a) == cands.first().and_then(|c| c.actions.first()))
                .unwrap_or(idx);
        if !ok {
            return Err(format!("one-cand move at {spec_label}"));
        }
        return Ok(cands.first().map(|c| c.actions.clone()).unwrap_or_default());
    }
    let (chosen, means, counts) = ref_look(h, db, state, me, &cands, plan_seed);
    if chosen != pe.chosen {
        return Err(format!("chosen {chosen} vs {} at {spec_label}", pe.chosen));
    }
    for i in 0..cands.len() {
        if counts[i] != pe.candidates[i].count {
            return Err(format!(
                "count[{i}] {} vs {} at {spec_label}",
                counts[i], pe.candidates[i].count
            ));
        }
        match pe.candidates[i].mean {
            Some(m) => {
                if counts[i] > 0 && means[i].to_bits() != m.to_bits() {
                    return Err(format!("mean[{i}] {} vs {m} at {spec_label}", means[i]));
                }
            }
            None => {
                if counts[i] > 0 {
                    return Err(format!("mean[{i}] missing at {spec_label}"));
                }
            }
        }
    }
    Ok(cands
        .get(pe.chosen)
        .map(|c| c.actions.clone())
        .unwrap_or_default())
}

fn compare_to_ref(
    spec: &str,
    db: &CardDb,
    case: &Case,
    sabotage: impl FnOnce(&mut H0),
) -> Option<(bool, String)> {
    let mut st = case.state.clone();
    let mut h = parse_h0(spec);
    h.threads = 1;
    sabotage(&mut h);
    let me = acting_player(&st);
    if matches!(st.phase, Phase::Mulligan { .. }) {
        return None;
    }
    let turn = st.turn;
    let mut carried: Option<Vec<arena_engine::Action>> = None;
    let mut compared = 0u32;
    let mut n = 0u32;
    while acting_player(&st) == me
        && st.turn == turn
        && st.winner.is_none()
        && !matches!(st.phase, Phase::Terminal)
        && n < 24
    {
        let legal = legal_actions(db, &st);
        if legal.is_empty() {
            break;
        }
        h.arm_explain();
        let mut rng = policy_rng(case.seed.wrapping_add(u64::from(n)));
        let idx = h.choose(db, &st, &legal, &mut rng);
        let rec = h.take_explain().expect("explain");
        let followed = rec.plans.as_ref().is_some_and(|p| p.followed);
        if rec.path == arena_engine::ChoosePath::Search && !followed {
            let label = format!("{}#{n}", case.label);
            match compare_search_step(&label, &h, db, &st, &legal, &rec, idx, carried.as_deref()) {
                Ok(line) => {
                    compared += 1;
                    carried = if line.len() > 1 {
                        Some(line[1..].to_vec())
                    } else {
                        None
                    };
                }
                Err(msg) => return Some((false, msg)),
            }
        } else if followed {
            if let Some(rest) = carried.as_mut() {
                if let Some(played) = legal.get(idx) {
                    if let Some(i) = rest.iter().position(|a| a == played) {
                        rest.drain(..=i);
                    }
                }
                if rest.is_empty() {
                    carried = None;
                }
            }
        } else {
            carried = None;
        }
        if apply(db, &mut st, legal[idx].clone()).is_err() {
            break;
        }
        n += 1;
    }
    if compared == 0 {
        return None;
    }
    Some((true, format!("{} x{compared}", case.label)))
}

#[cfg_attr(debug_assertions, ignore = "release: 20 recorded looks vs reference")]
#[test]
fn plans_match_reference_look() {
    let db = load_recorded_db();
    let cases = recorded_cases(&db, 20);
    assert!(cases.len() >= 20, "need 20, got {}", cases.len());
    let spec = LOOK_SPEC;
    let mut compared = 0u32;
    for case in &cases {
        if let Some((ok, msg)) = compare_to_ref(spec, &db, case, |_| {}) {
            assert!(ok, "ref mismatch: {msg}");
            compared += 1;
        }
    }
    assert!(compared >= 8, "too few look comparisons: {compared}");
}

#[cfg_attr(debug_assertions, ignore = "release: threads 1/3/8 identity")]
#[test]
fn plans_threads_identity() {
    let db = load_recorded_db();
    let cases = recorded_cases(&db, 20);
    assert!(cases.len() >= 20, "need 20, got {}", cases.len());
    let spec = LOOK_SPEC;
    for case in &cases {
        let t1 = decide(spec, &db, case, true, 1);
        for th in [3u32, 8] {
            let got = decide(spec, &db, case, true, th);
            assert_eq!(got.idx, t1.idx, "{} threads={th} idx", case.label);
            assert_eq!(
                got.value_bits, t1.value_bits,
                "{} threads={th} value",
                case.label
            );
            assert_eq!(
                got.plans_json, t1.plans_json,
                "{} threads={th} explain",
                case.label
            );
        }
    }
}

fn cheap_plans() -> String {
    "h0:nodes=2000,k=2,alloc=world,threads=1,horizon=3,tt=0,plans=8,planw=4".into()
}

fn follow_setup(db: &CardDb, seed: u64) -> State {
    let mut st = started(db, seed);
    give_pp(&mut st, PlayerId::A, 7, 7);
    put_field(db, &mut st, PlayerId::A, "88001110");
    st
}

#[cfg_attr(
    debug_assertions,
    ignore = "release: follow / redraw / view-key sabotage"
)]
#[test]
fn follow_one_search_per_quiet_turn() {
    let db = load_recorded_db();
    let spec = cheap_plans();
    let mut quiet = 0u32;
    let cases = recorded_cases(&db, 24);
    for (i, case) in cases.iter().enumerate() {
        let mut st = case.state.clone();
        let seed = case.seed.wrapping_add(i as u64);
        let mut h = parse_h0(&spec);
        let me = acting_player(&st);
        if matches!(st.phase, Phase::Mulligan { .. }) {
            continue;
        }
        let mut searches = 0u64;
        let mut steps = 0u32;
        let turn = st.turn;
        let bot_seed = 8000u64.wrapping_add(seed.wrapping_mul(10));
        while acting_player(&st) == me
            && st.turn == turn
            && st.winner.is_none()
            && !matches!(st.phase, Phase::Terminal)
            && steps < 12
        {
            let legal = legal_actions(&db, &st);
            if legal.is_empty() {
                break;
            }
            let before = h.stats.plans_searches;
            let mut rng = policy_rng(bot_seed + u64::from(steps));
            let idx = h.choose(&db, &st, &legal, &mut rng);
            if h.stats.plans_searches > before {
                searches += 1;
            }
            if apply(&db, &mut st, legal[idx].clone()).is_err() {
                break;
            }
            steps += 1;
        }
        if searches == 1 && h.stats.plans_followed >= 1 {
            quiet += 1;
        }
    }
    assert!(
        quiet >= 1,
        "need a quiet own turn with one search and at least one follow, got {quiet}"
    );

    let mut redraw = 0u32;
    let mut mismatch = 0u32;
    for seed in 1u64..120 {
        let orig = follow_setup(&db, seed.wrapping_mul(41) + 9);
        let legal = legal_actions(&db, &orig);
        if legal.len() < 2 {
            continue;
        }
        let mut h = parse_h0(&spec);
        let mut rng = policy_rng(9200 + seed);
        let idx = h.choose(&db, &orig, &legal, &mut rng);
        if h.stats.plans_searches == 0 {
            continue;
        }
        let mut after = orig.clone();
        if apply(&db, &mut after, legal[idx].clone()).is_err() {
            continue;
        }
        if acting_player(&after) != PlayerId::A || matches!(after.phase, Phase::Terminal) {
            continue;
        }
        let legal2 = legal_actions(&db, &after);
        if legal2.len() < 2 {
            continue;
        }
        let followed0 = h.stats.plans_followed;
        let searches0 = h.stats.plans_searches;
        let mut rng = policy_rng(9300 + seed);
        let _ = h.choose(&db, &after, &legal2, &mut rng);
        if h.stats.plans_followed <= followed0 {
            continue;
        }
        assert_eq!(
            h.stats.plans_searches, searches0,
            "followed step must not search"
        );

        let mut drawn = after.clone();
        put_hand(&db, &mut drawn, PlayerId::A, "88001110");
        assert_ne!(
            bot_plan_view_key(&after, PlayerId::A),
            bot_plan_view_key(&drawn, PlayerId::A)
        );
        let legal_d = legal_actions(&db, &drawn);
        if legal_d.len() < 2 {
            continue;
        }

        let mut h_draw = parse_h0(&spec);
        let mut rng = policy_rng(9200 + seed);
        let idx = h_draw.choose(&db, &orig, &legal, &mut rng);
        apply(&db, &mut orig.clone(), legal[idx].clone()).ok();
        let mut after2 = orig.clone();
        apply(&db, &mut after2, legal[idx].clone()).ok();
        let s1 = h_draw.stats.plans_searches;
        let mut rng = policy_rng(9300 + seed);
        let _ = h_draw.choose(&db, &drawn, &legal_d, &mut rng);
        assert!(
            h_draw.stats.plans_searches > s1,
            "a draw that changes the view key must search again"
        );
        redraw += 1;

        let mut h_mis = parse_h0(&spec);
        let mut rng = policy_rng(9200 + seed);
        let idx = h_mis.choose(&db, &orig, &legal, &mut rng);
        let mut after3 = orig.clone();
        apply(&db, &mut after3, legal[idx].clone()).ok();
        let followed_before = h_mis.stats.plans_followed;
        let mut rng = policy_rng(9300 + seed);
        let _ = h_mis.choose(&db, &drawn, &legal_d, &mut rng);
        assert_eq!(
            h_mis.stats.plans_followed, followed_before,
            "must not follow when the view key differs"
        );
        mismatch += 1;

        let mut h_bad = parse_h0(&spec);
        h_bad.plans_sabotage_ignore_view_key = true;
        let mut rng = policy_rng(9200 + seed);
        let idx = h_bad.choose(&db, &orig, &legal, &mut rng);
        let mut after4 = orig.clone();
        apply(&db, &mut after4, legal[idx].clone()).ok();
        let followed0 = h_bad.stats.plans_followed;
        let mut rng = policy_rng(9300 + seed);
        let _ = h_bad.choose(&db, &drawn, &legal_d, &mut rng);
        assert!(
            h_bad.stats.plans_followed > followed0,
            "sabotage ignore-view-key must follow the mismatched key (so the honest test can fail it)"
        );
        break;
    }
    assert!(redraw >= 1, "draw / view-key change must search again");
    assert!(mismatch >= 1, "need a view-key mismatch case");
}

#[cfg_attr(
    debug_assertions,
    ignore = "release: carried plan after a mid-turn draw"
)]
#[test]
fn carried_plan_survives_draw() {
    let db = load_recorded_db();
    let spec = cheap_plans();
    let mut found = false;
    for seed in 1u64..200 {
        let orig = follow_setup(&db, seed.wrapping_mul(41) + 9);
        let legal = legal_actions(&db, &orig);
        if legal.len() < 2 {
            continue;
        }
        let mut h = parse_h0(&spec);
        h.arm_explain();
        let mut rng = policy_rng(9200 + seed);
        let idx = h.choose(&db, &orig, &legal, &mut rng);
        if h.stats.plans_searches == 0 {
            continue;
        }
        let rec = h.take_explain().expect("explain");
        let Some(pe) = rec.plans.as_ref() else {
            continue;
        };
        let n_rest = pe
            .candidates
            .get(pe.chosen)
            .map(|c| c.n_actions.saturating_sub(1))
            .unwrap_or(0);
        if n_rest == 0 {
            continue;
        }
        let mut after = orig.clone();
        if apply(&db, &mut after, legal[idx].clone()).is_err() {
            continue;
        }
        if acting_player(&after) != PlayerId::A || matches!(after.phase, Phase::Terminal) {
            continue;
        }
        let legal2 = legal_actions(&db, &after);
        if legal2.len() < 2 {
            continue;
        }
        let followed0 = h.stats.plans_followed;
        let mut rng = policy_rng(9300 + seed);
        let _ = h.choose(&db, &after, &legal2, &mut rng);
        if h.stats.plans_followed <= followed0 {
            continue;
        }

        let mut drawn = after.clone();
        put_hand(&db, &mut drawn, PlayerId::A, "88001110");
        if bot_plan_view_key(&after, PlayerId::A) == bot_plan_view_key(&drawn, PlayerId::A) {
            continue;
        }
        let legal_d = legal_actions(&db, &drawn);
        if legal_d.len() < 2 {
            continue;
        }

        let mut honest = parse_h0(&spec);
        honest.arm_explain();
        let mut rng = policy_rng(9200 + seed);
        let idx = honest.choose(&db, &orig, &legal, &mut rng);
        let mut after_h = orig.clone();
        if apply(&db, &mut after_h, legal[idx].clone()).is_err() {
            continue;
        }
        honest.arm_explain();
        let mut rng = policy_rng(9300 + seed);
        let _ = honest.choose(&db, &drawn, &legal_d, &mut rng);
        let rec = honest.take_explain().expect("explain");
        let Some(pe) = rec.plans.as_ref() else {
            continue;
        };
        if pe.followed {
            continue;
        }
        let carried = pe.candidates.iter().find(|c| c.worlds == 0);
        let Some(carried) = carried else {
            continue;
        };
        assert!(
            carried.mean.is_some() && carried.count > 0,
            "carried plan must be judged in the look (mean+count), seed={seed}"
        );
        assert!(
            carried.n_actions >= 1,
            "carried rest must be non-empty, seed={seed}"
        );

        let mut bad = parse_h0(&spec);
        bad.plans_sabotage_eat_unmatched = true;
        bad.arm_explain();
        let mut rng = policy_rng(9200 + seed);
        let idx = bad.choose(&db, &orig, &legal, &mut rng);
        let mut after_b = orig.clone();
        if apply(&db, &mut after_b, legal[idx].clone()).is_err() {
            continue;
        }
        bad.arm_explain();
        let mut rng = policy_rng(9300 + seed);
        let _ = bad.choose(&db, &drawn, &legal_d, &mut rng);
        let rec_bad = bad.take_explain().expect("explain");
        let pe_bad = rec_bad.plans.as_ref().expect("plans explain");
        assert!(
            pe_bad.candidates.iter().all(|c| c.worlds > 0),
            "eat-unmatched sabotage must drop the carried plan so this test can fail it, seed={seed}"
        );
        found = true;
        break;
    }
    assert!(
        found,
        "need a mid-turn draw whose next search keeps the rest of the plan as a carried candidate"
    );
}

fn sabotage_breaks_ref(flag: impl Fn(&mut H0) + Copy) -> bool {
    let db = load_recorded_db();
    let cases = recorded_cases(&db, 20);
    let spec = LOOK_SPEC;
    for case in &cases {
        let honest = compare_to_ref(spec, &db, case, |_| {});
        let bad = compare_to_ref(spec, &db, case, flag);
        match (honest, bad) {
            (Some((true, _)), Some((false, _))) => return true,
            (Some((true, _)), Some((true, _))) => continue,
            _ => continue,
        }
    }
    false
}

#[test]
fn sabotage_illegal_ends_skips_instead_of_stopping() {
    let db = load_db();
    let mut st = started(&db, 3);
    give_pp(&mut st, PlayerId::A, 7, 7);
    put_field(&db, &mut st, PlayerId::A, "88001110");
    put_field(&db, &mut st, PlayerId::B, "88001110");
    let legal = legal_actions(&db, &st);
    let attack = legal
        .iter()
        .find(|a| matches!(a, arena_engine::Action::Attack { .. }))
        .cloned()
        .expect("attack");
    let plan = vec![
        arena_engine::Action::Play { hand: 8 },
        attack.clone(),
        arena_engine::Action::EndTurn,
    ];
    let mut honest = st.clone();
    let applied_ok = apply_plan(&db, &mut honest, &plan, PlayerId::A, false);
    let mut bad = st.clone();
    let applied_bad = apply_plan(&db, &mut bad, &plan, PlayerId::A, true);
    assert!(
        applied_ok.iter().any(|(_, a)| a == &attack),
        "honest apply must skip the illegal play and still attack"
    );
    assert!(
        !applied_bad.iter().any(|(_, a)| a == &attack),
        "illegal-ends sabotage must stop before the later attack"
    );
}

#[cfg_attr(debug_assertions, ignore = "release: look sabotage vs reference")]
#[test]
fn sabotage_each_breaks_reference() {
    assert!(
        sabotage_breaks_ref(|h| h.plans_sabotage_search_worlds = true),
        "look worlds = search worlds must fail the reference"
    );
    assert!(
        sabotage_breaks_ref(|h| h.plans_sabotage_mix_plan = true),
        "mixing the plan index into seeds must fail the reference"
    );
    assert!(
        sabotage_breaks_ref(|h| h.plans_sabotage_same_hand = true),
        "same hand in all worlds must fail the reference"
    );
}

#[test]
fn mix_seed_plan_world_independent_of_threads() {
    let a = mix_seed(9, 1);
    let b = mix_seed(mix_seed(9, 1), 0);
    assert_ne!(a, b);
}

fn strip_bestof(spec: &str) -> String {
    spec.split(',')
        .filter(|p| {
            !p.starts_with("bestof=") && !p.starts_with("bestofk=") && !p.starts_with("bestofre=")
        })
        .collect::<Vec<_>>()
        .join(",")
}

fn with_hand(spec: &str) -> String {
    if spec.contains("hand=") {
        spec.to_string()
    } else {
        format!("{spec},hand=h0-hand-v1")
    }
}

fn play_own_turn(spec: &str, db: &CardDb, start: &State, seed: u64) -> f64 {
    let mut h = parse_h0(spec);
    h.threads = 1;
    let mut st = start.clone();
    let me = acting_player(&st);
    let turn = st.turn;
    let t0 = Instant::now();
    let mut n = 0u32;
    while acting_player(&st) == me
        && st.turn == turn
        && st.winner.is_none()
        && !matches!(st.phase, Phase::Terminal)
        && n < 24
    {
        let legal = legal_actions(db, &st);
        if legal.is_empty() {
            break;
        }
        let mut rng = policy_rng(seed.wrapping_add(u64::from(n)));
        let idx = h.choose(db, &st, &legal, &mut rng);
        if apply(db, &mut st, legal[idx].clone()).is_err() {
            break;
        }
        n += 1;
    }
    t0.elapsed().as_secs_f64()
}

#[ignore = "40-turn served timing table; cargo test --release --test h0_plans -- --ignored --exact plans_timing_table"]
#[test]
fn plans_timing_table() {
    let db = load_recorded_db();
    let cases = recorded_cases(&db, 40);
    assert!(cases.len() >= 40, "need 40, got {}", cases.len());
    let strong = with_hand(&with_threads1(SERVED_STRONG));
    let max = with_hand(&with_threads1(&strip_bestof(SERVED_MAX)));
    let plans = "plans=16,planw=24,planin=12";
    let judge = "planoopen=3,planhres=1600";
    let rows: &[(&str, String)] = &[
        ("strong", strong.clone()),
        ("strong+plans", format!("{strong},{plans}")),
        ("strong+plans+judge", format!("{strong},{plans},{judge}")),
        ("max-no-bestof", max.clone()),
        ("max+plans", format!("{max},{plans}")),
        ("max+plans+judge", format!("{max},{plans},{judge}")),
    ];
    eprintln!("plans_timing_table: 40 own turns, threads=1, hand=h0-hand-v1");
    for (name, spec) in rows {
        let _ = play_own_turn(spec, &db, &cases[0].state, cases[0].seed);
        let mut total = 0.0;
        for (i, case) in cases.iter().enumerate() {
            total += play_own_turn(spec, &db, &case.state, case.seed.wrapping_add(i as u64));
        }
        eprintln!(
            "  {name:20}  {total:.3}s total  {:.3}s/turn",
            total / cases.len() as f64
        );
    }
}

fn eval_look_tasks(
    spec: &str,
    db: &CardDb,
    st: &State,
    plan_seed: u64,
    decoded: &[Vec<arena_engine::Action>],
    tasks: &[arena_engine::PlanTask],
    workers: u32,
) -> Vec<f32> {
    let n = tasks.len();
    let mut values = vec![0.0f32; n];
    let mut order: Vec<usize> = (0..n).collect();
    if workers > 1 {
        order.sort_by_key(|&i| (i % workers as usize, usize::MAX - i));
    }
    for i in order {
        let t = &tasks[i];
        let plan = &decoded[t.plan as usize];
        values[i] = plans_look_world(spec, db, st, plan, plan_seed, t.world).expect("look");
    }
    values
}

fn drive_job_plans(
    spec: &str,
    db: &CardDb,
    st: &State,
    seed: u64,
    carried: Option<Vec<arena_engine::Action>>,
    workers: u32,
) -> (usize, Option<u32>, Vec<(u64, arena_engine::Action)>, f32) {
    let (mut job, mut step) =
        H0Job::start_skip_carried(db, st, spec, seed, 0, carried).unwrap_or_else(|e| panic!("{e}"));
    loop {
        match step {
            JobStep::Done { index, value } => {
                let rest = job.remaining_plan_steps();
                return (
                    index as usize,
                    value.map(f32::to_bits),
                    rest,
                    value.unwrap_or(0.0),
                );
            }
            JobStep::Kill { roll } => {
                if roll {
                    let out = kill_roll(db, st, spec, seed).expect("kill_roll");
                    step = job.provide_kill_roll(db, out).expect("provide_kill_roll");
                } else {
                    let out = kill_det(db, st, spec, seed).expect("kill_det");
                    step = job.provide_kill_det(db, out).expect("provide_kill_det");
                }
            }
            JobStep::AwaitRoll => step = JobStep::Kill { roll: true },
            JobStep::Worlds { budgets } => {
                let outs: Vec<_> = budgets
                    .iter()
                    .enumerate()
                    .map(|(r, b)| {
                        let wo = world(db, st, spec, seed, r, *b).expect("world");
                        let wo: WorldOutcome =
                            serde_json::from_str(&serde_json::to_string(&wo).expect("wo json"))
                                .expect("wo round");
                        wo
                    })
                    .collect();
                step = job.finish(db, &outs).expect("finish");
            }
            JobStep::Tasks {
                plan_seed,
                plans,
                tasks,
                ..
            } => {
                let decoded: Vec<Vec<_>> = plans
                    .iter()
                    .map(|p| {
                        p.iter()
                            .map(|s| decode_engine_action(s).expect("plan action"))
                            .collect()
                    })
                    .collect();
                let values = eval_look_tasks(spec, db, st, plan_seed, &decoded, &tasks, workers);
                step = job
                    .provide_tasks(db, &values, false)
                    .expect("provide_tasks");
            }
        }
    }
}

fn drive_job_with_host(
    host: &mut PlansHost,
    spec: &str,
    db: &CardDb,
    st: &State,
    seed: u64,
    workers: u32,
) -> (usize, Option<u32>) {
    let mut tmp = parse_h0(spec);
    tmp.threads = 1;
    let legal = legal_actions(db, st);
    match host.begin_decision(&mut tmp, db, st, &legal, false) {
        PlansHostOutcome::Off => {
            let (idx, bits, rest, judged) = drive_job_plans(spec, db, st, seed, None, workers);
            host.install_remaining(rest, judged);
            (idx, bits)
        }
        PlansHostOutcome::Follow { index } => (index, tmp.last_value().map(f32::to_bits)),
        PlansHostOutcome::Search { carried } => {
            let (idx, bits, rest, judged) = drive_job_plans(spec, db, st, seed, carried, workers);
            host.install_remaining(rest, judged);
            (idx, bits)
        }
    }
}

fn play_own_turn_indices(
    spec: &str,
    db: &CardDb,
    start: &State,
    seed: u64,
    job_workers: Option<u32>,
) -> Vec<usize> {
    let mut st = start.clone();
    let me = acting_player(&st);
    let turn = st.turn;
    let mut out = Vec::new();
    let mut h = parse_h0(spec);
    h.threads = 1;
    let mut host = PlansHost::from_spec(spec).expect("PlansHost");
    let mut n = 0u32;
    while acting_player(&st) == me
        && st.turn == turn
        && st.winner.is_none()
        && !matches!(st.phase, Phase::Terminal)
        && n < 24
    {
        let legal = legal_actions(db, &st);
        if legal.is_empty() {
            break;
        }
        let idx = if let Some(w) = job_workers {
            drive_job_with_host(&mut host, spec, db, &st, seed.wrapping_add(u64::from(n)), w).0
        } else {
            let mut rng = policy_rng(seed.wrapping_add(u64::from(n)));
            h.choose(db, &st, &legal, &mut rng)
        };
        out.push(idx);
        if apply(db, &mut st, legal[idx].clone()).is_err() {
            break;
        }
        n += 1;
    }
    out
}

#[cfg_attr(debug_assertions, ignore = "release: job protocol vs native")]
#[test]
fn plans_job_protocol_matches_native() {
    let db = load_recorded_db();
    let cases = recorded_cases(&db, 10);
    assert!(cases.len() >= 10, "need 10, got {}", cases.len());
    let spec = LOOK_SPEC;
    for case in &cases {
        let native = decide(spec, &db, case, false, 1);
        let (idx, value_bits, _, _) = drive_job_plans(spec, &db, &case.state, case.seed, None, 1);
        assert_eq!(idx, native.idx, "{} job idx", case.label);
        assert_eq!(value_bits, native.value_bits, "{} job value", case.label);
    }
}

#[cfg_attr(debug_assertions, ignore = "release: native = job workers 1/2/8")]
#[test]
fn plans_native_job_workers_match_on_turns() {
    let db = load_recorded_db();
    let cases = recorded_cases(&db, 10);
    assert!(cases.len() >= 10, "need 10, got {}", cases.len());
    let spec = LOOK_SPEC;
    let mut followed_turns = 0u32;
    for (i, case) in cases.iter().enumerate() {
        if matches!(case.state.phase, Phase::Mulligan { .. }) {
            continue;
        }
        let seed = case.seed.wrapping_add(i as u64);
        let native = play_own_turn_indices(spec, &db, &case.state, seed, None);
        assert!(!native.is_empty(), "{} empty native turn", case.label);
        if native.len() >= 2 {
            followed_turns += 1;
        }
        for w in [1u32, 2, 8] {
            let job = play_own_turn_indices(spec, &db, &case.state, seed, Some(w));
            assert_eq!(job, native, "{} workers={w} turn", case.label);
        }
    }
    assert!(
        followed_turns >= 1,
        "need a multi-step own turn to cover follow"
    );
}

#[cfg_attr(debug_assertions, ignore = "release: forest t6 native = job")]
#[test]
fn plans_job_matches_native_forest_t6() {
    let db = load_recorded_db();
    let deck = load_meta("basic-forest");
    let game_seed = 20261220u64 + 6 * 13;
    let mut st = new_game(
        &db,
        GameConfig {
            seed: game_seed,
            deck_a: deck.clone(),
            deck_b: deck,
            first: First::A,
            opening_hands: None,
        },
    )
    .expect("new game");
    let play = "h0:nodes=80";
    let mut n = 0u32;
    while st.turn < 6 && st.winner.is_none() && n < 500 {
        let legal = legal_actions(&db, &st);
        if legal.is_empty() {
            break;
        }
        let mut h = parse_h0(play);
        let mut rng = policy_rng(game_seed + u64::from(n));
        let idx = h.choose(&db, &st, &legal, &mut rng);
        apply(&db, &mut st, legal[idx].clone()).ok();
        n += 1;
    }
    let spec = "h0:nodes=400,k=2,alloc=world,threads=1,horizon=1,deal=block,tt=0,plans=8,planw=4,planin=12";
    let seed = game_seed + 999;
    let case = Case {
        label: "forest-t6".into(),
        state: st,
        seed,
    };
    let native = decide(spec, &db, &case, true, 1);
    let (idx, bits, _, _) = drive_job_plans(spec, &db, &case.state, seed, None, 1);
    assert_eq!(idx, native.idx, "idx native={} job={}", native.idx, idx);
    assert_eq!(bits, native.value_bits, "value");
}

fn two_attacker_position(db: &CardDb, seed: u64) -> (State, u8, u8) {
    let mut st = started(db, seed);
    st.player_mut(PlayerId::A).hand.clear();
    give_pp(&mut st, PlayerId::A, 0, 0);
    let a0 = put_field(db, &mut st, PlayerId::A, "88001110");
    let a1 = put_field(db, &mut st, PlayerId::A, "88001110");
    (st, a0, a1)
}

#[test]
fn equivalent_orders_merge_to_first_plan() {
    let db = load_db();
    let (st, a0, a1) = two_attacker_position(&db, 11);
    let a0 = Slot(a0);
    let a1 = Slot(a1);
    let p0 = vec![
        Action::Attack {
            attacker: a0,
            target: AttackTarget::Leader,
        },
        Action::Attack {
            attacker: a1,
            target: AttackTarget::Leader,
        },
        Action::EndTurn,
    ];
    let p1 = vec![
        Action::Attack {
            attacker: a1,
            target: AttackTarget::Leader,
        },
        Action::Attack {
            attacker: a0,
            target: AttackTarget::Leader,
        },
        Action::EndTurn,
    ];
    let mut end0 = st.clone();
    apply_plan(&db, &mut end0, &p0, PlayerId::A, false);
    let mut end1 = st.clone();
    apply_plan(&db, &mut end1, &p1, PlayerId::A, false);
    assert_eq!(hash(&end0), hash(&end1), "orders must hash equal");
    let spec = "h0:nodes=400,k=1,alloc=world,threads=1,horizon=1,tt=0,plans=8,planw=4,planin=12";
    let h = parse_h0(spec);
    let (kept, merged) = merge_equivalent_action_plans(
        &h,
        &db,
        &st,
        PlayerId::A,
        1,
        &[(p0.clone(), false), (p1, false)],
    );
    assert!(merged >= 1, "two orders must merge, got {merged}");
    assert_eq!(kept.len(), 1, "one plan left");
    assert_eq!(kept[0].0, p0, "the first one stays");
    let mut bot = parse_h0(spec);
    bot.arm_explain();
    let legal = legal_actions(&db, &st);
    let mut rng = policy_rng(11);
    let _ = bot.choose(&db, &st, &legal, &mut rng);
    let rec = bot.take_explain().expect("explain");
    let pe = rec.plans.as_ref().expect("plans");
    assert!(
        pe.merged >= 1,
        "engine merged={}, cands={}",
        pe.merged,
        pe.candidates.len()
    );
    let long = pe.candidates.iter().filter(|c| c.n_actions >= 3).count();
    assert_eq!(long, 1, "one surviving full-turn order, got {long}");
}

#[test]
fn carried_equal_candidate_stays_carried() {
    let db = load_db();
    let (st, a0, a1) = two_attacker_position(&db, 11);
    let a0 = Slot(a0);
    let a1 = Slot(a1);
    let search = vec![
        Action::Attack {
            attacker: a0,
            target: AttackTarget::Leader,
        },
        Action::Attack {
            attacker: a1,
            target: AttackTarget::Leader,
        },
        Action::EndTurn,
    ];
    let carried = vec![
        Action::Attack {
            attacker: a1,
            target: AttackTarget::Leader,
        },
        Action::Attack {
            attacker: a0,
            target: AttackTarget::Leader,
        },
        Action::EndTurn,
    ];
    let spec = "h0:nodes=400,k=1,alloc=world,threads=1,horizon=1,tt=0,plans=8,planw=4,planin=12";
    let h = parse_h0(spec);
    let (kept, merged) = merge_equivalent_action_plans(
        &h,
        &db,
        &st,
        PlayerId::A,
        1,
        &[(search, false), (carried.clone(), true)],
    );
    assert!(merged >= 1);
    assert_eq!(kept.len(), 1);
    assert!(kept[0].1, "survivor counts as carried");
    assert_eq!(kept[0].0, carried, "keeps the carried plan's own steps");

    let spec = cheap_plans();
    let (mut st, _, _) = two_attacker_position(&db, 19);
    let mut bot = parse_h0(&spec);
    bot.arm_explain();
    let legal = legal_actions(&db, &st);
    let mut rng = policy_rng(19);
    let idx = bot.choose(&db, &st, &legal, &mut rng);
    let rec = bot.take_explain().expect("explain");
    let pe = rec.plans.as_ref().expect("plans");
    if pe.followed || pe.candidates.is_empty() {
        return;
    }
    apply(&db, &mut st, legal[idx].clone()).ok();
    if acting_player(&st) != PlayerId::A || matches!(st.phase, Phase::Terminal) {
        return;
    }
    put_hand(&db, &mut st, PlayerId::A, "88001110");
    bot.arm_explain();
    let legal2 = legal_actions(&db, &st);
    let mut rng = policy_rng(20);
    let idx2 = bot.choose(&db, &st, &legal2, &mut rng);
    let rec2 = bot.take_explain().expect("explain");
    let pe2 = rec2.plans.as_ref().expect("plans");
    if pe2.followed {
        return;
    }
    if pe2.merged == 0 {
        return;
    }
    let first = legal2[idx2].clone();
    let carried_first = pe2
        .candidates
        .get(pe2.chosen)
        .map(|c| c.n_actions)
        .unwrap_or(0);
    assert!(
        carried_first >= 1,
        "carried-equal merge still chooses a plan, first={first:?}"
    );
}

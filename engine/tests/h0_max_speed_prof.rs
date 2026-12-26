//! Native zone profile of Max world tasks and `planJudge` on capture turns.
//!
//! ```text
//! cargo test --release -p arena-engine --features h0-prof --test h0_max_speed_prof -- --ignored --nocapture
//! ```

use std::fs;

use serde_json::Value;

mod common;
use common::repo_root;

#[cfg(feature = "h0-prof")]
use arena_engine::{
    acting_player, apply_neutral, legal_actions, new_game, CardDb, First, GameConfig,
};
#[cfg(feature = "h0-prof")]
use common::load_recorded_db;

#[cfg(feature = "h0-prof")]
const DEFAULT_MAX: &str = "h0:nodes=64000,horizon=3,k=4,tkill=10000,tkroll=8,hbcheck=2000,fuseguard=1,okill=15,hbk=16,alloc=world,threads=8,lostrank=4000,order=h0-order-v59,oorder=h0-order-v59,oopen=1,ocut=1,onext=0,deal=block,net=h0-value-v108,mull=leaf,mulls=256,mullcards=h0-mullcards-v3,osteps=12,xrules=thestae1+pp4+keep1+combo3,endpts=h0-endpts-v4,hand=h0-hand-v2,plans=24,planw=4,planin=40,planoopen=3,planhres=1600,rounds=2,roundw=32,roundp=32,roundin=40,roundshare=0.9/0.9/0.9/0.9/0.9,roundn0=8,roundbot=h0-quick-v5,beam=12,depth=10,roundown=0.4,planadapt=2,planfirst=1,planbonus=1,planvar=1,planbot=h0-quick-v5,roundline=1,planvarp=8,rounddrop=0.01,roundeps=0.02,roundgrow=1,planrace=1,planpol=8,endw=4096,endp=16,okcheck=32,endcost=0.0003,endpk=4";

#[cfg(feature = "h0-prof")]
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

#[cfg(feature = "h0-prof")]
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

#[test]
#[ignore = "Max native profile; enable h0-prof"]
#[cfg(feature = "h0-prof")]
fn max_world_and_judge_zones() {
    use std::time::Instant;

    use arena_engine::{
        judge_plan_end, merge_decisions, plan_base_from_spec, reset_decision, rollout_spec,
        take_decision, world_skip, DecisionProf, H0Job, JobStep,
    };
    let db = load_recorded_db();
    let root = repo_root();
    let list: Value = serde_json::from_str(
        &fs::read_to_string(root.join("ui/tests/fixtures/max-speed-turns.json")).expect("list"),
    )
    .expect("json");
    let turns = list["forest"].as_array().expect("forest");
    let spec = DEFAULT_MAX.replace("threads=8", "threads=1");
    let rspec = rollout_spec(&spec).expect("rollout");
    let mut world_rows: Vec<DecisionProf> = Vec::new();
    let mut judge_rows: Vec<DecisionProf> = Vec::new();
    for t in turns.iter().take(3) {
        let path = root.join(t["path"].as_str().expect("path"));
        if !path.exists() {
            eprintln!("skip missing {}", path.display());
            continue;
        }
        let cap: Value =
            serde_json::from_str(&fs::read_to_string(&path).expect("cap")).expect("cap");
        let ply = t["start_ply"].as_u64().unwrap_or(0) as usize;
        let st = replay_to(&db, &cap, ply);
        let me = acting_player(&st);
        let legal = legal_actions(&db, &st);
        if legal.is_empty() {
            continue;
        }
        let plan_seed = 1u64;
        let base = plan_base_from_spec(&spec, &st, me, plan_seed).expect("base");
        let budget = match H0Job::start(&db, &base, &rspec, plan_seed) {
            Ok((_job, JobStep::Worlds { budgets })) => budgets.first().copied().unwrap_or(4_000),
            Ok((_job, other)) => {
                eprintln!("first step {other:?}; profiling world_skip at 4000 nodes");
                4_000
            }
            Err(e) => {
                eprintln!("job start: {e}; profiling world_skip at 4000 nodes");
                4_000
            }
        };
        reset_decision();
        let t0 = Instant::now();
        match world_skip(&db, &base, &rspec, plan_seed, 0, budget, 0) {
            Ok(_) => world_rows.push(take_decision(t0.elapsed())),
            Err(e) => eprintln!("world_skip: {e}"),
        }
        reset_decision();
        let t1 = Instant::now();
        let _ = judge_plan_end(&spec, &db, &base, me, plan_seed, &st);
        judge_rows.push(take_decision(t1.elapsed()));
    }
    assert!(!world_rows.is_empty(), "need at least one world profile");
    let worlds = merge_decisions(&world_rows);
    let judges = merge_decisions(&judge_rows);
    println!(
        "=== world_skip ({} runs) wall_ns={} ===",
        world_rows.len(),
        worlds.wall_ns
    );
    for z in &worlds.zones {
        if z.calls > 0 {
            println!(
                "  {:<14} share={:.3} calls={} ms={:.1}",
                z.name,
                z.share,
                z.calls,
                z.ns as f64 / 1e6
            );
        }
    }
    println!(
        "=== planJudge ({} runs) wall_ns={} ===",
        judge_rows.len(),
        judges.wall_ns
    );
    for z in &judges.zones {
        if z.calls > 0 {
            println!(
                "  {:<14} share={:.3} calls={} ms={:.1}",
                z.name,
                z.share,
                z.calls,
                z.ns as f64 / 1e6
            );
        }
    }
}

#[test]
fn fixture_lists_forest_turns() {
    let path = repo_root().join("ui/tests/fixtures/max-speed-turns.json");
    let v: Value = serde_json::from_str(&fs::read_to_string(path).unwrap()).unwrap();
    assert!(v["forest"].as_array().unwrap().len() >= 20);
    assert!(v["other"].as_array().unwrap().len() >= 10);
}

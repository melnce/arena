//! Native `H0::choose` (persistent, threads=1) vs stepped `BestofHost` protocol.
//! Cheap spec runs in `cargo test`. Candidate Max is `#[ignore]`.
//! Run Max: `cargo test --release -p arena-engine --test h0_bestof_protocol -- --ignored --nocapture`

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Instant;

use arena_engine::{
    acting_player, apply, apply_neutral, bot_plan_view_key, bot_turn_still_active,
    decode_engine_action, encode_engine_action, judge_end_value_at, judge_plan_end,
    judge_plan_reduce, judge_plan_terminal, judge_plan_world, kill_det_skip, kill_roll_skip,
    legal_actions, new_game, own_turn_bot_decision, plan_base_from_spec,
    plan_seed_from_decision_seed, policy_rng, refuse_bestof, rollout_continues,
    rollout_decision_seed, rollout_spec, strip_bestof_keys, world_skip, Action, AnyPolicy,
    BestofCounters, BestofHost, BestofOutcome, CardDb, First, GameConfig, H0Job, JobStep,
    KillDetOutcome, KillRollOutcome, Phase, PlayerId, Policy, WorldOutcome, H0, MAX_ACTIONS,
};

use serde_json::Value;

mod common;
use common::{load_deck_file, load_recorded_db, repo_root};

/// `py/serve.py` `DEFAULT_STRONG`.
const DEFAULT_STRONG: &str = "h0:nodes=64000,horizon=3,k=16,tkill=10000,tkroll=8,hbcheck=2000,fuseguard=1,okill=15,hbk=16,alloc=world,threads=8,lostrank=4000,order=h0-order-v59,oorder=h0-order-v59,oopen=1,ocut=1,onext=0,osteps=12,deal=block,net=h0-value-v106,mull=leaf,mulls=256,mullcards=h0-mullcards-v1,endpts=h0-endpts-v1,xrules=thestae1+pp4+keep1+combo3";
/// `py/serve.py` `DEFAULT_MAX`.
const DEFAULT_MAX: &str = "h0:horizon=3,k=16,tkill=10000,tkroll=8,hbcheck=2000,fuseguard=1,okill=15,hbk=16,alloc=world,threads=8,lostrank=4000,order=h0-order-v59,oorder=h0-order-v59,oopen=1,ocut=1,onext=0,deal=block,net=h0-value-v107,mull=leaf,mulls=256,mullcards=h0-mullcards-v2,osteps=12,xrules=thestae1+pp4+keep1+combo3+cevo+shymmevo+corder+depths+depthsgo,endpts=h0-endpts-v3,hand=h0-hand-v1,beam=12,depth=10,nodes=1024000,plans=24,planw=32,planin=12,planoopen=3,planhres=1600,rounds=2,roundw=128,roundp=8,roundin=12,roundshare=0.65/0.85/0.45/0.75/0.7,roundn0=8,roundbot=h0-quick-v2";
/// Max as served with `bestof=2` (until plans/rounds). Ignored bestof protocol uses this.
const BESTOF_MAX: &str = "h0:nodes=64000,horizon=3,k=16,tkill=10000,tkroll=8,hbcheck=2000,fuseguard=1,okill=15,hbk=16,alloc=world,threads=8,lostrank=4000,order=h0-order-v59,oorder=h0-order-v59,oopen=3,ocut=1,onext=0,osteps=12,deal=block,net=h0-value-v106,mull=leaf,mulls=256,mullcards=h0-mullcards-v1,endpts=h0-endpts-v1,hres=1600,bestof=2,xrules=thestae1+pp4+keep1+combo3";

fn parse_h0(spec: &str) -> H0 {
    match AnyPolicy::parse_spec(spec).unwrap_or_else(|e| panic!("{spec}: {e}")) {
        AnyPolicy::H0(h) => h,
        other => panic!("{spec} parsed as {other:?}"),
    }
}

fn patch_h0_spec(spec: &str, patches: &[(&str, &str)]) -> String {
    let spec = spec.trim();
    assert!(spec.starts_with("h0:"), "{spec}");
    let mut parts: Vec<String> = spec[3..]
        .split(',')
        .map(|p| p.trim().to_string())
        .filter(|p| !p.is_empty())
        .collect();
    for &(key, val) in patches {
        let mut found = false;
        for p in &mut parts {
            if p.split('=').next() == Some(key) {
                *p = format!("{key}={val}");
                found = true;
                break;
            }
        }
        if !found {
            parts.push(format!("{key}={val}"));
        }
    }
    format!("h0:{}", parts.join(","))
}

fn cheap_spec() -> String {
    patch_h0_spec(
        DEFAULT_STRONG,
        &[
            ("nodes", "4000"),
            ("k", "4"),
            ("threads", "1"),
            ("bestof", "2"),
        ],
    )
}

fn candidate_max_spec() -> String {
    patch_h0_spec(BESTOF_MAX, &[("threads", "1")])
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
    replay_to(db, cap, usize::MAX).is_ok()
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

fn capture_seed(cap: &Value) -> u64 {
    cap["seed"]
        .as_str()
        .and_then(|s| s.parse::<u64>().ok())
        .or_else(|| cap["seed"].as_u64())
        .expect("seed")
}

fn human_side(cap: &Value) -> Option<PlayerId> {
    match cap.get("humanSide").and_then(|v| v.as_str()) {
        Some("a") | Some("A") => Some(PlayerId::A),
        Some("b") | Some("B") => Some(PlayerId::B),
        _ => None,
    }
}

#[derive(Clone)]
struct BotTurn {
    game_id: String,
    turn: u32,
    start_ply: usize,
    n_main_plies: usize,
    bot_seq_at_start: u64,
    seed: u64,
    human: PlayerId,
}

fn extract_bot_turns(db: &CardDb, cap: &Value) -> Vec<BotTurn> {
    let Some(human) = human_side(cap) else {
        return vec![];
    };
    if !replay_ok(db, cap) {
        return vec![];
    }
    let bot = human.opponent();
    let actions = cap["actions"].as_array().expect("actions");
    let game_id = cap
        .get("game_id")
        .and_then(|v| v.as_str())
        .unwrap_or("?")
        .to_string();
    let seed = capture_seed(cap);
    let mut slices = Vec::new();
    let mut current_plies: Vec<usize> = Vec::new();
    let mut turn_no = 0u32;
    let mut bot_seq = 0u64;
    let mut bot_seq_at_turn_start = 0u64;

    for (ply, step) in actions.iter().enumerate() {
        let st = replay_to(db, cap, ply).expect("replay");
        if matches!(st.phase, Phase::Main) && acting_player(&st) == bot {
            if current_plies.is_empty() {
                turn_no += 1;
                bot_seq_at_turn_start = bot_seq;
            }
            current_plies.push(ply);
        }
        if let Some(et) = step.get("end_turn") {
            if et.get("player").and_then(|v| v.as_str())
                == Some(if bot == PlayerId::A { "a" } else { "b" })
            {
                if let Some(&start_ply) = current_plies.first() {
                    slices.push(BotTurn {
                        game_id: game_id.clone(),
                        turn: turn_no,
                        start_ply,
                        n_main_plies: current_plies.len(),
                        bot_seq_at_start: bot_seq_at_turn_start,
                        seed,
                        human,
                    });
                }
                current_plies.clear();
            }
        }
        if action_player(step) == Some(bot) {
            bot_seq += 1;
        }
    }
    slices
}

fn bucket(turn: u32) -> usize {
    if turn <= 3 {
        0
    } else if turn <= 7 {
        1
    } else {
        2
    }
}

fn pick_turns(all: &[BotTurn], target: usize) -> Vec<BotTurn> {
    let mut pools: [Vec<usize>; 3] = [vec![], vec![], vec![]];
    for (i, t) in all.iter().enumerate() {
        pools[bucket(t.turn)].push(i);
    }
    let per = target.div_ceil(3);
    let mut chosen = Vec::new();
    let mut seen_games = std::collections::HashSet::new();
    for pool in &mut pools {
        pool.sort_by_key(|&i| (all[i].turn, all[i].game_id.clone(), all[i].start_ply));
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
        rest.sort_by_key(|t| (t.turn, t.game_id.clone(), t.start_ply));
        for t in rest {
            if chosen.len() >= target {
                break;
            }
            if !chosen
                .iter()
                .any(|c| c.start_ply == t.start_ply && c.game_id == t.game_id)
            {
                chosen.push(t);
            }
        }
    }
    chosen.truncate(target);
    chosen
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

fn serde_round<T: serde::Serialize + serde::de::DeserializeOwned>(v: &T) -> T {
    serde_json::from_str(&serde_json::to_string(v).unwrap()).unwrap()
}

fn drive_job(
    spec: &str,
    db: &CardDb,
    st: &arena_engine::State,
    seed: u64,
    skip: u32,
) -> (usize, Action) {
    let legal = legal_actions(db, st);
    let (mut job, mut step) =
        H0Job::start_skip(db, st, spec, seed, skip).unwrap_or_else(|e| panic!("{e}"));
    loop {
        match step {
            JobStep::Done { index, .. } => {
                let index = index as usize;
                return (index, legal[index].clone());
            }
            JobStep::Kill { roll } => {
                if roll {
                    let out: KillRollOutcome = serde_round(
                        &kill_roll_skip(db, st, spec, seed, skip).expect("kill_roll_skip"),
                    );
                    step = job.provide_kill_roll(db, out).expect("provide_kill_roll");
                } else {
                    let out: KillDetOutcome = serde_round(
                        &kill_det_skip(db, st, spec, seed, skip).expect("kill_det_skip"),
                    );
                    step = job.provide_kill_det(db, out).expect("provide_kill_det");
                }
            }
            JobStep::AwaitRoll => step = JobStep::Kill { roll: true },
            JobStep::Tasks { .. } => panic!("unexpected plans tasks step"),
            JobStep::Worlds { budgets } => {
                let mut outs = Vec::with_capacity(budgets.len());
                for (r, &budget) in budgets.iter().enumerate() {
                    let wo: WorldOutcome = serde_round(
                        &world_skip(db, st, spec, seed, r, budget, skip).expect("world_skip"),
                    );
                    outs.push(wo);
                }
                step = job.finish(db, &outs).expect("finish");
            }
        }
    }
}

fn build_candidates(
    spec: &str,
    db: &CardDb,
    state: &arena_engine::State,
    me: PlayerId,
    plan_seed: u64,
    n: u32,
) -> Vec<(Vec<(u64, Action)>, f32)> {
    let base = plan_base_from_spec(spec, state, me, plan_seed).expect("plan_base_from_spec");
    let rspec = rollout_spec(spec).expect("rollout_spec");
    let mut cands = Vec::with_capacity(n as usize);
    for i in 0..n {
        let mut pos = base.clone();
        let mut steps = Vec::new();
        let mut actions = 0u32;
        while rollout_continues(db, &pos, me, actions) {
            let view_key = bot_plan_view_key(&pos, me);
            let seed = rollout_decision_seed(plan_seed, i, actions);
            let (_idx, action) = drive_job(&rspec, db, &pos, seed, 0);
            steps.push((view_key, action.clone()));
            if apply(db, &mut pos, action).is_err() {
                break;
            }
            actions += 1;
        }
        let v = judge_plan_end(spec, db, &pos, me, plan_seed, state).expect("judge_plan_end");
        cands.push((steps, v));
    }
    cands
}

fn protocol_choose(
    host: &mut BestofHost,
    spec: &str,
    db: &CardDb,
    state: &arena_engine::State,
    legal: &[Action],
    seed_i: u64,
) -> usize {
    let mut rng = policy_rng(seed_i);
    let mut outcome = host.begin_decision(state, legal, &mut rng);
    loop {
        match outcome {
            BestofOutcome::Follow { index } => return index,
            BestofOutcome::NeedPlan { plan_seed } => {
                let me = acting_player(state);
                let cands = build_candidates(spec, db, state, me, plan_seed, host.bestof());
                host.install_candidates(&cands);
                outcome = host.resume(state, legal, &mut rng);
            }
            BestofOutcome::Search { rng_skips } => {
                let rspec = rollout_spec(spec).expect("rollout_spec");
                let (index, _) = drive_job(&rspec, db, state, seed_i, rng_skips);
                return index;
            }
        }
    }
}

fn native_counters(h: &H0) -> BestofCounters {
    BestofCounters {
        plans: h.stats.bestof_plans,
        steps_followed: h.stats.bestof_steps_followed,
        divergences: h.stats.bestof_divergences,
        replans: h.stats.bestof_replans,
        planning_closed: h.bestof_planning_closed(),
    }
}

fn turn_done(st: &arena_engine::State, bot: PlayerId) -> bool {
    st.winner.is_some() || matches!(st.phase, Phase::Terminal) || !bot_turn_still_active(st, bot)
}

fn drain_non_bot(db: &CardDb, st: &mut arena_engine::State, bot: PlayerId) {
    while !turn_done(st, bot) && acting_player(st) != bot {
        let legal = legal_actions(db, st);
        if legal.is_empty() {
            break;
        }
        if apply(db, st, legal[0].clone()).is_err() {
            break;
        }
    }
}

struct TurnRow {
    game_id: String,
    turn: u32,
    n_main_plies: usize,
    n_decisions: usize,
    same: usize,
    mismatches: usize,
    native: BestofCounters,
    proto: BestofCounters,
    mismatch_notes: Vec<String>,
}

fn run_turn(db: &CardDb, cap: &Value, turn: &BotTurn, spec: &str) -> TurnRow {
    let mut native_st = replay_to(db, cap, turn.start_ply).expect("replay");
    let mut proto_st = native_st.clone();
    let mut h = parse_h0(spec);
    h.threads = 1;
    let mut host = BestofHost::from_spec(spec).expect("BestofHost::from_spec");
    let bot = turn.human.opponent();
    let mut bot_seq = turn.bot_seq_at_start;
    let mut same = 0usize;
    let mut mismatches = 0usize;
    let mut n_decisions = 0usize;
    let mut mismatch_notes = Vec::new();

    loop {
        drain_non_bot(db, &mut native_st, bot);
        drain_non_bot(db, &mut proto_st, bot);
        if turn_done(&native_st, bot) || turn_done(&proto_st, bot) {
            if turn_done(&native_st, bot) != turn_done(&proto_st, bot) {
                mismatches += 1;
                mismatch_notes.push(format!(
                    "end-of-turn desync native_done={} proto_done={}",
                    turn_done(&native_st, bot),
                    turn_done(&proto_st, bot)
                ));
            }
            break;
        }

        let n_legal = legal_actions(db, &native_st);
        let p_legal = legal_actions(db, &proto_st);
        if n_legal.is_empty() || p_legal.is_empty() {
            if n_legal.is_empty() != p_legal.is_empty() {
                mismatches += 1;
                mismatch_notes.push("legal-empty desync".into());
            }
            break;
        }
        if !own_turn_bot_decision(&native_st, bot) {
            break;
        }

        let seed_i = turn.seed + bot_seq;
        if n_decisions == 0 {
            assert_eq!(
                seed_i,
                bot_seed_at_ply(cap, turn.human, turn.start_ply),
                "bot seed at first ply"
            );
        }

        let mut n_rng = policy_rng(seed_i);
        let ni = h.choose(db, &native_st, &n_legal, &mut n_rng);
        let ni = ni.min(n_legal.len().saturating_sub(1));
        let pi = protocol_choose(&mut host, spec, db, &proto_st, &p_legal, seed_i);
        let pi = pi.min(p_legal.len().saturating_sub(1));

        if ni == pi && n_legal[ni] == p_legal[pi] {
            same += 1;
        } else {
            mismatches += 1;
            mismatch_notes.push(format!(
                "dec#{n_decisions} seed={seed_i} native={ni:?} proto={pi:?}"
            ));
        }

        if apply(db, &mut native_st, n_legal[ni].clone()).is_err() {
            mismatch_notes.push(format!("native apply failed at dec#{n_decisions}"));
            mismatches += 1;
            break;
        }
        if apply(db, &mut proto_st, p_legal[pi].clone()).is_err() {
            mismatch_notes.push(format!("proto apply failed at dec#{n_decisions}"));
            mismatches += 1;
            break;
        }
        bot_seq += 1;
        n_decisions += 1;
        if n_decisions as u32 >= MAX_ACTIONS {
            mismatch_notes.push("hit MAX_ACTIONS".into());
            break;
        }
    }

    TurnRow {
        game_id: turn.game_id.clone(),
        turn: turn.turn,
        n_main_plies: turn.n_main_plies,
        n_decisions,
        same,
        mismatches,
        native: native_counters(&h),
        proto: host.counters().clone(),
        mismatch_notes,
    }
}

fn load_browser_turns(db: &CardDb) -> (Vec<PathBuf>, Vec<BotTurn>, BTreeMap<String, Value>) {
    let root = repo_root();
    let paths = capture_paths(&root);
    let mut all_turns = Vec::new();
    let mut by_game: BTreeMap<String, Value> = BTreeMap::new();
    for p in &paths {
        let cap: Value = serde_json::from_str(&fs::read_to_string(p).expect("read")).expect("json");
        if cap.get("source").and_then(|v| v.as_str()) != Some("browser") {
            continue;
        }
        if let Some(gid) = cap.get("game_id").and_then(|v| v.as_str()) {
            by_game
                .entry(gid.to_string())
                .or_insert_with(|| cap.clone());
        }
        all_turns.extend(extract_bot_turns(db, &cap));
    }
    (paths, all_turns, by_game)
}

fn print_table(label: &str, spec: &str, rows: &[TurnRow]) {
    let h = parse_h0(spec);
    eprintln!(
        "=== {label} spec nodes={} k={} threads={} bestof={} bestofre={} bestofk={} ===",
        h.node_cap, h.determinizations, h.threads, h.bestof, h.bestofre, h.bestofk
    );
    eprintln!(
        "{:<36} {:>4} {:>5} {:>5} {:>5} {:>5} | {:>5} {:>8} {:>6} {:>6} {:>6} | {:>5} {:>8} {:>6} {:>6} {:>6}",
        "game_id",
        "turn",
        "main",
        "decs",
        "same",
        "mis",
        "nPln",
        "nFollow",
        "nDiv",
        "nRepl",
        "nCls",
        "pPln",
        "pFollow",
        "pDiv",
        "pRepl",
        "pCls"
    );
    for r in rows {
        eprintln!(
            "{:<36} {:>4} {:>5} {:>5} {:>5} {:>5} | {:>5} {:>8} {:>6} {:>6} {:>6} | {:>5} {:>8} {:>6} {:>6} {:>6}",
            r.game_id,
            r.turn,
            r.n_main_plies,
            r.n_decisions,
            r.same,
            r.mismatches,
            r.native.plans,
            r.native.steps_followed,
            r.native.divergences,
            r.native.replans,
            u8::from(r.native.planning_closed),
            r.proto.plans,
            r.proto.steps_followed,
            r.proto.divergences,
            r.proto.replans,
            u8::from(r.proto.planning_closed),
        );
        for note in &r.mismatch_notes {
            eprintln!("    mismatch: {note}");
        }
        if r.native != r.proto {
            eprintln!("    counters native={:?} proto={:?}", r.native, r.proto);
        }
    }
    let tot_same: usize = rows.iter().map(|r| r.same).sum();
    let tot_mis: usize = rows.iter().map(|r| r.mismatches).sum();
    let tot_dec: usize = rows.iter().map(|r| r.n_decisions).sum();
    let tot_follow: u64 = rows.iter().map(|r| r.native.steps_followed).sum();
    eprintln!(
        "summary {label}: turns={} decisions={} same={} mismatches={} native_followed={}",
        rows.len(),
        tot_dec,
        tot_same,
        tot_mis,
        tot_follow
    );
}

fn run_fidelity(label: &str, spec: &str, min_turns: usize) {
    let db = load_recorded_db();
    let (paths, all_turns, by_game) = load_browser_turns(&db);
    if paths.is_empty() {
        eprintln!(
            "skip {label}: no captures under {}/captures (fetch origin/captures)",
            repo_root().display()
        );
        return;
    }
    let picked = pick_turns(&all_turns, min_turns);
    let mut band = [0usize; 3];
    for t in &picked {
        band[bucket(t.turn)] += 1;
    }
    let games: std::collections::HashSet<&str> =
        picked.iter().map(|t| t.game_id.as_str()).collect();
    eprintln!(
        "captures={} browser_turns={} picked={} unique_games={} bands(early/mid/late)={}/{}/{}",
        paths.len(),
        all_turns.len(),
        picked.len(),
        games.len(),
        band[0],
        band[1],
        band[2]
    );
    assert!(
        picked.len() >= min_turns,
        "need at least {min_turns} complete bot turns, got {}",
        picked.len()
    );

    let parsed = parse_h0(spec);
    assert_eq!(parsed.threads, 1, "{label} threads");
    assert!(parsed.bestof > 1, "{label} bestof");

    let mut rows = Vec::with_capacity(picked.len());
    for t in &picked {
        let cap = by_game.get(&t.game_id).expect("cap for game_id");
        rows.push(run_turn(&db, cap, t, spec));
    }
    print_table(label, spec, &rows);

    let tot_mis: usize = rows.iter().map(|r| r.mismatches).sum();
    let tot_follow: u64 = rows.iter().map(|r| r.native.steps_followed).sum();
    let counter_mis = rows.iter().filter(|r| r.native != r.proto).count();
    assert_eq!(
        tot_mis, 0,
        "{label}: {tot_mis} decision mismatches (see stderr table)"
    );
    assert_eq!(
        counter_mis, 0,
        "{label}: {counter_mis} turns with counter mismatch"
    );
    assert!(
        tot_follow > 0,
        "{label}: followed steps must be > 0 total, got 0"
    );
}

#[test]
fn browser_captures_yield_complete_bot_turns() {
    let db = load_recorded_db();
    let (paths, all_turns, _) = load_browser_turns(&db);
    if paths.is_empty() {
        eprintln!(
            "skip: no captures under {}/captures (fetch origin/captures)",
            repo_root().display()
        );
        return;
    }
    let picked30 = pick_turns(&all_turns, 30);
    let picked8 = pick_turns(&all_turns, 8);
    let mut band = [0usize; 3];
    for t in &picked30 {
        band[bucket(t.turn)] += 1;
    }
    let games: std::collections::HashSet<&str> =
        picked30.iter().map(|t| t.game_id.as_str()).collect();
    eprintln!(
        "captures={} browser_turns={} picked30={} unique_games={} bands(early/mid/late)={}/{}/{}",
        paths.len(),
        all_turns.len(),
        picked30.len(),
        games.len(),
        band[0],
        band[1],
        band[2]
    );
    assert!(
        picked30.len() >= 30,
        "need ≥30 complete bot turns, got {}",
        picked30.len()
    );
    assert!(
        picked8.len() >= 8,
        "need ≥8 complete bot turns for Max, got {}",
        picked8.len()
    );
    assert!(
        band.iter().all(|&n| n > 0),
        "need early/mid/late buckets in the cheap sample, got {band:?}"
    );
}

#[test]
fn protocol_helpers_roundtrip() {
    let seed = 0x5EED_u64;
    let mut rng = policy_rng(seed);
    assert_eq!(plan_seed_from_decision_seed(seed), rng.next_u64());

    assert!(
        DEFAULT_MAX.contains("plans=24"),
        "served DEFAULT_MAX must include plans=24"
    );
    assert!(
        DEFAULT_MAX.contains("rounds=2"),
        "served DEFAULT_MAX must include rounds=2"
    );
    assert!(
        DEFAULT_MAX.contains("roundbot=h0-quick-v2"),
        "served DEFAULT_MAX uses the built-in quick bot"
    );
    assert!(
        !DEFAULT_MAX.contains("bestof="),
        "served DEFAULT_MAX no longer uses bestof"
    );

    let stripped = strip_bestof_keys("h0:nodes=100,bestof=2,bestofk=8,bestofre=0,k=4");
    assert!(
        !stripped.split(',').any(|p| {
            let k = p.split('=').next().unwrap_or("");
            k == "bestof" || k == "bestofk" || k == "bestofre"
        }),
        "strip_bestof_keys left a bestof* key: {stripped}"
    );
    assert!(stripped.contains("nodes=100"));
    assert!(stripped.contains("k=4"));

    let rolled = rollout_spec("h0:nodes=100,bestof=2,bestofk=8").expect("rollout_spec");
    let h = parse_h0(&rolled);
    assert_eq!(
        h.bestof, 1,
        "rollout_spec must parse as bestof=1, got {rolled}"
    );

    let err = refuse_bestof("h0:bestof=2,nodes=100", "job").expect_err("refuse_bestof");
    assert!(
        err.contains("bestof"),
        "refuse_bestof error should name bestof, got {err}"
    );
    refuse_bestof("h0:nodes=100", "job").expect("bestof=1 ok");

    let play = Action::Play { hand: 3 };
    let play_json = encode_engine_action(&play).expect("encode Play");
    assert_eq!(decode_engine_action(&play_json).expect("decode Play"), play);

    let end = Action::EndTurn;
    let end_json = encode_engine_action(&end).expect("encode EndTurn");
    assert_eq!(
        decode_engine_action(&end_json).expect("decode EndTurn"),
        end
    );
}

/// First-legal plan end from `plan_base_from_spec`, same construction as the search.
const MIXED_ORIGIN_SPEC: &str =
    "h0:nodes=80,k=1,bestof=2,bestofk=8,tt=0,threads=1,deal=block,net=h0-value-v106,endpts=h0-endpts-v1";

/// Lists the mixed-origin search walks, in order. Opponent is `STEMS[(i + 3) % 8]`.
const MIXED_ORIGIN_STEMS: &[&str] = &[
    "meta-abyss-aggro",
    "meta-portal-cutthroat",
    "meta-sword-rally",
    "meta-haven-evo",
    "meta-forest-combo",
    "meta-rune-spell",
    "meta-dragon-aggro",
    "meta-haven-amulet",
];

/// First 12 mixed lost/not-lost plan ends from a release search of 8 lists × 96
/// seeds (2026-12-20, sixteen distinct judge hands). `decision` is the 1-based
/// Main own-turn index (`turn >= 6`) on that seed. Remake: `cargo test --release
/// -p arena-engine --test h0_bestof_protocol search_judge_plan_mixed_lost_worlds
/// -- --ignored --nocapture`
const MIXED_ORIGIN_PINS: &[MixedOriginPin] = &[
    MixedOriginPin {
        a: "meta-abyss-aggro",
        b: "meta-haven-evo",
        seed: 2,
        decision: 9,
    },
    MixedOriginPin {
        a: "meta-abyss-aggro",
        b: "meta-haven-evo",
        seed: 2,
        decision: 23,
    },
    MixedOriginPin {
        a: "meta-abyss-aggro",
        b: "meta-haven-evo",
        seed: 4,
        decision: 36,
    },
    MixedOriginPin {
        a: "meta-abyss-aggro",
        b: "meta-haven-evo",
        seed: 4,
        decision: 37,
    },
    MixedOriginPin {
        a: "meta-abyss-aggro",
        b: "meta-haven-evo",
        seed: 4,
        decision: 38,
    },
    MixedOriginPin {
        a: "meta-abyss-aggro",
        b: "meta-haven-evo",
        seed: 4,
        decision: 39,
    },
    MixedOriginPin {
        a: "meta-abyss-aggro",
        b: "meta-haven-evo",
        seed: 4,
        decision: 46,
    },
    MixedOriginPin {
        a: "meta-abyss-aggro",
        b: "meta-haven-evo",
        seed: 4,
        decision: 49,
    },
    MixedOriginPin {
        a: "meta-abyss-aggro",
        b: "meta-haven-evo",
        seed: 4,
        decision: 52,
    },
    MixedOriginPin {
        a: "meta-abyss-aggro",
        b: "meta-haven-evo",
        seed: 4,
        decision: 53,
    },
    MixedOriginPin {
        a: "meta-abyss-aggro",
        b: "meta-haven-evo",
        seed: 4,
        decision: 54,
    },
    MixedOriginPin {
        a: "meta-abyss-aggro",
        b: "meta-haven-evo",
        seed: 4,
        decision: 55,
    },
];

struct MixedOriginPin {
    a: &'static str,
    b: &'static str,
    seed: u64,
    decision: u32,
}

struct MixedOriginCtx<'a> {
    db: &'a CardDb,
    spec: &'a str,
    k: u32,
    lost_bits: u32,
}

impl MixedOriginPin {
    fn remake(&self) -> String {
        format!(
            "{} vs {} seed={} decision={} no longer has mixed lost and not-lost worlds. \
             Remake MIXED_ORIGIN_PINS: cargo test --release -p arena-engine \
             --test h0_bestof_protocol search_judge_plan_mixed_lost_worlds -- --ignored --nocapture",
            self.a, self.b, self.seed, self.decision
        )
    }
}

impl MixedOriginCtx<'_> {
    fn from_spec<'a>(db: &'a CardDb, spec: &'a str) -> MixedOriginCtx<'a> {
        let probe = parse_h0(spec);
        assert!(
            probe.endpts.is_some(),
            "built-in endpts table must load for {spec}"
        );
        MixedOriginCtx {
            db,
            spec,
            k: probe.bestofk,
            lost_bits: (-probe.wv).to_bits(),
        }
    }

    /// First-legal plan end at `origin`, or `None` if the deal/plan cannot be
    /// built or the end is already a terminal.
    fn plan_end(
        &self,
        origin: &arena_engine::State,
        me: PlayerId,
        plan_seed: u64,
    ) -> Option<arena_engine::State> {
        let base = plan_base_from_spec(self.spec, origin, me, plan_seed).ok()?;
        let mut pos = base;
        let mut actions = 0u32;
        while rollout_continues(self.db, &pos, me, actions) {
            let legal = legal_actions(self.db, &pos);
            if legal.is_empty() {
                break;
            }
            if apply(self.db, &mut pos, legal[0].clone()).is_err() {
                break;
            }
            actions += 1;
        }
        if judge_plan_terminal(self.spec, &pos, me).unwrap().is_some() {
            return None;
        }
        Some(pos)
    }

    fn worlds(
        &self,
        origin: &arena_engine::State,
        pos: &arena_engine::State,
        me: PlayerId,
        plan_seed: u64,
    ) -> (Vec<f32>, bool, bool) {
        let mut worlds = Vec::with_capacity(self.k as usize);
        let mut saw_lost = false;
        let mut saw_not_lost = false;
        for w in 0..self.k {
            let v = judge_plan_world(self.spec, self.db, pos, me, plan_seed, w, origin)
                .expect("judge_plan_world");
            if v.to_bits() == self.lost_bits {
                saw_lost = true;
            } else {
                saw_not_lost = true;
            }
            worlds.push(v);
        }
        (worlds, saw_lost, saw_not_lost)
    }

    fn assert_pin(&self, origin: &arena_engine::State, pin: &MixedOriginPin) {
        let me = origin.active;
        let plan_seed = pin.seed.wrapping_add(u64::from(origin.turn) << 32);
        let pos = self
            .plan_end(origin, me, plan_seed)
            .unwrap_or_else(|| panic!("{}", pin.remake()));
        let (worlds, saw_lost, saw_not_lost) = self.worlds(origin, &pos, me, plan_seed);
        assert!(saw_lost && saw_not_lost, "{}", pin.remake());
        let sequential = judge_plan_end(self.spec, self.db, &pos, me, plan_seed, origin)
            .expect("judge_plan_end");
        let reduced = judge_plan_reduce(&worlds);
        let mut native_h = parse_h0(self.spec);
        native_h.bestof = 1;
        let native = judge_end_value_at(&mut native_h, self.db, &pos, me, plan_seed, origin);
        assert_eq!(
            sequential.to_bits(),
            native.to_bits(),
            "{} vs {} seed={} turn={}: judge_plan_end={sequential} native={native} worlds={worlds:?}",
            pin.a,
            pin.b,
            pin.seed,
            origin.turn
        );
        assert_eq!(
            reduced.to_bits(),
            native.to_bits(),
            "{} vs {} seed={} turn={}: reduce={reduced} native={native} worlds={worlds:?}",
            pin.a,
            pin.b,
            pin.seed,
            origin.turn
        );
    }

    fn replay_game(&self, a: &str, b: &str, seed: u64, pins: &[&MixedOriginPin]) {
        let da = load_deck_file(repo_root().join(format!("oracle/decks/{a}.json")));
        let dbk = load_deck_file(repo_root().join(format!("oracle/decks/{b}.json")));
        let mut state = new_game(
            self.db,
            GameConfig {
                seed,
                deck_a: da,
                deck_b: dbk,
                first: First::A,
                opening_hands: None,
            },
        )
        .unwrap_or_else(|e| panic!("{a} vs {b} seed={seed}: new_game: {e}"));
        let mut rng = policy_rng(seed.wrapping_mul(0xD1B5_4A32_D192_ED03));
        let mut wanted: BTreeMap<u32, &MixedOriginPin> =
            pins.iter().map(|p| (p.decision, *p)).collect();
        let mut decision = 0u32;
        while state.winner.is_none() && !matches!(state.phase, Phase::Terminal) {
            if wanted.is_empty() {
                break;
            }
            if state.turn > 14 {
                break;
            }
            if matches!(state.phase, Phase::Main)
                && state.turn >= 6
                && own_turn_bot_decision(&state, state.active)
            {
                decision += 1;
                if let Some(pin) = wanted.remove(&decision) {
                    self.assert_pin(&state, pin);
                }
            }
            let legal = legal_actions(self.db, &state);
            if legal.is_empty() {
                break;
            }
            let idx = rng.gen_range(legal.len() as u32) as usize;
            if apply(self.db, &mut state, legal[idx].clone()).is_err() {
                break;
            }
        }
        assert!(
            wanted.is_empty(),
            "{a} vs {b} seed={seed}: never reached decisions {:?}. Remake MIXED_ORIGIN_PINS: \
             cargo test --release -p arena-engine --test h0_bestof_protocol \
             search_judge_plan_mixed_lost_worlds -- --ignored --nocapture",
            wanted.keys().copied().collect::<Vec<_>>()
        );
    }
}

/// Plan ends with mixed lost / non-lost judge worlds: `judge_plan_end` and
/// the mean of `judge_plan_world` match native `judge_end_value_at` to the bit.
/// Replays only the pinned games; remake the table with
/// `search_judge_plan_mixed_lost_worlds`.
#[test]
fn judge_plan_mixed_lost_worlds_match_native() {
    if cfg!(debug_assertions) {
        eprintln!("skip mixed origin judge in debug (run --release)");
        return;
    }
    let db = load_recorded_db();
    let ctx = MixedOriginCtx::from_spec(&db, MIXED_ORIGIN_SPEC);
    let mut groups: BTreeMap<(&str, &str, u64), Vec<&MixedOriginPin>> = BTreeMap::new();
    for pin in MIXED_ORIGIN_PINS {
        groups
            .entry((pin.a, pin.b, pin.seed))
            .or_default()
            .push(pin);
    }
    for ((a, b, seed), pins) in groups {
        ctx.replay_game(a, b, seed, &pins);
    }
}

/// Walk 8 lists × 96 seeds and print mixed lost/not-lost plan ends. Used to
/// remake `MIXED_ORIGIN_PINS`.
#[test]
#[ignore = "search mixed lost/not-lost plan ends; remake MIXED_ORIGIN_PINS"]
fn search_judge_plan_mixed_lost_worlds() {
    let db = load_recorded_db();
    let ctx = MixedOriginCtx::from_spec(&db, MIXED_ORIGIN_SPEC);
    let mut matched = 0usize;
    'search: for (list_i, stem) in MIXED_ORIGIN_STEMS.iter().enumerate() {
        let da = load_deck_file(repo_root().join(format!("oracle/decks/{stem}.json")));
        let dbk = load_deck_file(repo_root().join(format!(
            "oracle/decks/{}.json",
            MIXED_ORIGIN_STEMS[(list_i + 3) % MIXED_ORIGIN_STEMS.len()]
        )));
        for seed in 1u64..=96 {
            let Ok(mut state) = new_game(
                ctx.db,
                GameConfig {
                    seed,
                    deck_a: da.clone(),
                    deck_b: dbk.clone(),
                    first: First::A,
                    opening_hands: None,
                },
            ) else {
                continue;
            };
            let mut rng = policy_rng(seed.wrapping_mul(0xD1B5_4A32_D192_ED03));
            let mut decision = 0u32;
            while state.winner.is_none() && !matches!(state.phase, Phase::Terminal) {
                if state.turn > 14 {
                    break;
                }
                if matches!(state.phase, Phase::Main)
                    && state.turn >= 6
                    && own_turn_bot_decision(&state, state.active)
                {
                    decision += 1;
                    let me = state.active;
                    let plan_seed = seed.wrapping_add(u64::from(state.turn) << 32);
                    if let Some(pos) = ctx.plan_end(&state, me, plan_seed) {
                        let (_, saw_lost, saw_not_lost) = ctx.worlds(&state, &pos, me, plan_seed);
                        if saw_lost && saw_not_lost {
                            eprintln!(
                                "MIXED_MATCH n={} a={stem} b={} seed={seed} turn={} me={} dec={decision}",
                                matched + 1,
                                MIXED_ORIGIN_STEMS[(list_i + 3) % MIXED_ORIGIN_STEMS.len()],
                                state.turn,
                                if me == PlayerId::A { "a" } else { "b" },
                            );
                            let pin = MixedOriginPin {
                                a: stem,
                                b: MIXED_ORIGIN_STEMS[(list_i + 3) % MIXED_ORIGIN_STEMS.len()],
                                seed,
                                decision,
                            };
                            ctx.assert_pin(&state, &pin);
                            matched += 1;
                            if matched >= MIXED_ORIGIN_PINS.len() {
                                break 'search;
                            }
                        }
                    }
                }
                let legal = legal_actions(ctx.db, &state);
                if legal.is_empty() {
                    break;
                }
                let idx = rng.gen_range(legal.len() as u32) as usize;
                if apply(ctx.db, &mut state, legal[idx].clone()).is_err() {
                    break;
                }
            }
        }
    }
    assert!(
        matched >= MIXED_ORIGIN_PINS.len(),
        "need {} mixed lost/non-lost plan ends, got {matched}. Search printed MIXED_MATCH lines above.",
        MIXED_ORIGIN_PINS.len()
    );
}

#[test]
fn cheap_bestof_protocol_fidelity() {
    if cfg!(debug_assertions) && std::env::var("H0_BESTOF_PROTOCOL_TURNS").is_err() {
        eprintln!("skip cheap fidelity in debug (run --release, or set H0_BESTOF_PROTOCOL_TURNS)");
        return;
    }
    let n = std::env::var("H0_BESTOF_PROTOCOL_TURNS")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(30);
    run_fidelity("cheap", &cheap_spec(), n);
}

#[test]
#[ignore = "served Max bestof protocol; keep default cargo test fast"]
fn candidate_max_bestof_protocol_fidelity() {
    run_fidelity("candidate_max", &candidate_max_spec(), 8);
}

fn percentile(sorted: &[f64], p: f64) -> f64 {
    if sorted.is_empty() {
        return 0.0;
    }
    let ix = ((sorted.len() - 1) as f64 * p).round() as usize;
    sorted[ix.min(sorted.len() - 1)]
}

struct TimeRow {
    game_id: String,
    turn: u32,
    n_dec: u32,
    turn_s: f64,
    first_s: f64,
    plan_s: f64,
    plans: u64,
    replans: u64,
    followed: u64,
    divergences: u64,
    closed: bool,
}

fn time_turns(
    label: &str,
    spec: &str,
    turns: &[BotTurn],
    by_game: &BTreeMap<String, Value>,
) -> Vec<TimeRow> {
    let db = load_recorded_db();
    let parsed = parse_h0(spec);
    eprintln!(
        "=== time {label} nodes={} k={} threads={} bestof={} bestofre={} ===",
        parsed.node_cap, parsed.determinizations, parsed.threads, parsed.bestof, parsed.bestofre
    );
    eprintln!(
        "{:<36} {:>4} {:>5} {:>8} {:>8} {:>8} {:>5} {:>5} {:>5} {:>4} {:>5} {:>6}",
        "game_id",
        "turn",
        "decs",
        "turn_s",
        "first_s",
        "plan_s",
        "plans",
        "repl",
        "foll",
        "div",
        "cls",
        "share"
    );
    let mut rows = Vec::with_capacity(turns.len());
    for (i, t) in turns.iter().enumerate() {
        let cap = by_game.get(&t.game_id).expect("cap");
        let mut st = replay_to(&db, cap, t.start_ply).expect("replay");
        let mut h = parse_h0(spec);
        let bot = t.human.opponent();
        let mut bot_seq = t.bot_seq_at_start;
        let t0 = Instant::now();
        let mut n_dec = 0u32;
        let mut first_s = 0.0;
        let mut plan_s = 0.0;
        loop {
            drain_non_bot(&db, &mut st, bot);
            if turn_done(&st, bot) {
                break;
            }
            if !own_turn_bot_decision(&st, bot) {
                break;
            }
            let legal = legal_actions(&db, &st);
            if legal.is_empty() {
                break;
            }
            let seed_i = t.seed + bot_seq;
            let mut rng = policy_rng(seed_i);
            let plans_before = h.stats.bestof_plans;
            let d0 = Instant::now();
            let idx = h.choose(&db, &st, &legal, &mut rng);
            let dt = d0.elapsed().as_secs_f64();
            let idx = idx.min(legal.len().saturating_sub(1));
            if n_dec == 0 {
                first_s = dt;
            }
            if h.stats.bestof_plans > plans_before {
                plan_s += dt;
            }
            if apply(&db, &mut st, legal[idx].clone()).is_err() {
                break;
            }
            bot_seq += 1;
            n_dec += 1;
            if n_dec >= MAX_ACTIONS {
                break;
            }
        }
        let wall = t0.elapsed().as_secs_f64();
        let row = TimeRow {
            game_id: t.game_id.clone(),
            turn: t.turn,
            n_dec,
            turn_s: wall,
            first_s,
            plan_s,
            plans: h.stats.bestof_plans,
            replans: h.stats.bestof_replans,
            followed: h.stats.bestof_steps_followed,
            divergences: h.stats.bestof_divergences,
            closed: h.bestof_planning_closed(),
        };
        let share = if wall > 0.0 { row.plan_s / wall } else { 0.0 };
        eprintln!(
            "{:<36} {:>4} {:>5} {:>8.2} {:>8.2} {:>8.2} {:>5} {:>5} {:>5} {:>4} {:>5} {:>5.0}%  ({}/{})",
            row.game_id,
            row.turn,
            row.n_dec,
            row.turn_s,
            row.first_s,
            row.plan_s,
            row.plans,
            row.replans,
            row.followed,
            row.divergences,
            u8::from(row.closed),
            share * 100.0,
            i + 1,
            turns.len()
        );
        rows.push(row);
    }
    print_time_summary(label, &rows);
    rows
}

fn print_time_summary(label: &str, rows: &[TimeRow]) {
    let mut ts: Vec<f64> = rows.iter().map(|r| r.turn_s).collect();
    ts.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let mut fs: Vec<f64> = rows.iter().map(|r| r.first_s).collect();
    fs.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let tot_plan: f64 = rows.iter().map(|r| r.plan_s).sum();
    let tot_turn: f64 = rows.iter().map(|r| r.turn_s).sum();
    eprintln!(
        "{label} turn p50={:.2} p90={:.2} p95={:.2} max={:.2}  first p50={:.2} p90={:.2} p95={:.2} max={:.2}  plan_share={:.0}%  n={}",
        percentile(&ts, 0.50),
        percentile(&ts, 0.90),
        percentile(&ts, 0.95),
        ts.last().copied().unwrap_or(0.0),
        percentile(&fs, 0.50),
        percentile(&fs, 0.90),
        percentile(&fs, 0.95),
        fs.last().copied().unwrap_or(0.0),
        if tot_turn > 0.0 { 100.0 * tot_plan / tot_turn } else { 0.0 },
        ts.len()
    );
    let mut slow: Vec<&TimeRow> = rows.iter().collect();
    slow.sort_by(|a, b| b.turn_s.partial_cmp(&a.turn_s).unwrap());
    for r in slow.iter().take(3) {
        let share = if r.turn_s > 0.0 {
            r.plan_s / r.turn_s
        } else {
            0.0
        };
        eprintln!(
            "{label} slow {} t{} turn={:.2}s first={:.2}s plan={:.2}s ({:.0}%) decs={} plans={} repl={} foll={} div={} closed={}",
            r.game_id,
            r.turn,
            r.turn_s,
            r.first_s,
            r.plan_s,
            share * 100.0,
            r.n_dec,
            r.plans,
            r.replans,
            r.followed,
            r.divergences,
            r.closed
        );
    }
}

/// First `per` early / mid / late rows of `picked` (itself a banded 40).
fn first_of_each_band(picked: &[BotTurn], target: usize) -> Vec<BotTurn> {
    let per = target.div_ceil(3);
    let mut out = Vec::new();
    for b in 0..3 {
        let band: Vec<&BotTurn> = picked.iter().filter(|t| bucket(t.turn) == b).collect();
        for t in band.into_iter().take(per) {
            if out.len() >= target {
                break;
            }
            out.push(t.clone());
        }
    }
    out.truncate(target);
    out
}

#[test]
#[ignore = "wall-time sizing for DEFAULT_MAX + bestof=2"]
fn time_max_vs_candidate_turns() {
    let db = load_recorded_db();
    let (paths, all_turns, by_game) = load_browser_turns(&db);
    assert!(!paths.is_empty(), "need captures/");
    let n = std::env::var("H0_BESTOF_TIME_TURNS")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(40);
    let picked = pick_turns(&all_turns, n);
    let variant_n = std::env::var("H0_BESTOF_TIME_VARIANT_TURNS")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(20.min(picked.len()));
    let subset = first_of_each_band(&picked, variant_n);
    eprintln!(
        "timing turns={} unique_games={} variant_turns={}",
        picked.len(),
        picked
            .iter()
            .map(|t| t.game_id.as_str())
            .collect::<std::collections::HashSet<_>>()
            .len(),
        subset.len()
    );
    let skip = std::env::var("H0_BESTOF_TIME_SKIP").unwrap_or_default();
    let skip: std::collections::HashSet<&str> = skip.split(',').filter(|s| !s.is_empty()).collect();
    let today = patch_h0_spec(&strip_bestof_keys(BESTOF_MAX), &[("threads", "4")]);
    let cand = patch_h0_spec(BESTOF_MAX, &[("threads", "4")]);
    let a = patch_h0_spec(
        BESTOF_MAX,
        &[("threads", "4"), ("bestof", "2"), ("bestofre", "0")],
    );
    let b = patch_h0_spec(
        BESTOF_MAX,
        &[("threads", "4"), ("bestof", "2"), ("bestofre", "1")],
    );
    let c = patch_h0_spec(
        BESTOF_MAX,
        &[
            ("threads", "4"),
            ("k", "8"),
            ("nodes", "32000"),
            ("bestof", "2"),
        ],
    );
    if !skip.contains("today") {
        time_turns("today_max", &today, &picked, &by_game);
    }
    if !skip.contains("cand") {
        time_turns("candidate", &cand, &picked, &by_game);
    }
    if !skip.contains("a") {
        time_turns("bestofre0", &a, &subset, &by_game);
    }
    if !skip.contains("b") {
        time_turns("bestofre1", &b, &subset, &by_game);
    }
    if !skip.contains("c") {
        time_turns("halfworlds", &c, &subset, &by_game);
    }
}

fn named_bot_turn<'a>(all: &'a [BotTurn], game_id: &str, turn: u32) -> &'a BotTurn {
    all.iter()
        .find(|t| t.game_id == game_id && t.turn == turn)
        .unwrap_or_else(|| panic!("missing {game_id} t{turn}"))
}

/// Live vs `plan_deal_base` view keys at the first ply of a recorded bot turn.
fn step0_view_keys(db: &CardDb, cap: &Value, turn: &BotTurn, spec: &str) -> (u64, u64) {
    let st = replay_to(db, cap, turn.start_ply).expect("replay");
    let bot = turn.human.opponent();
    let seed = bot_seed_at_ply(cap, turn.human, turn.start_ply);
    let plan_seed = policy_rng(seed).next_u64();
    let base = plan_base_from_spec(spec, &st, bot, plan_seed).expect("plan_base");
    (bot_plan_view_key(&st, bot), bot_plan_view_key(&base, bot))
}

#[test]
fn step0_view_key_matches_plan_base_on_known_failing_turns() {
    let db = load_recorded_db();
    let (paths, all_turns, by_game) = load_browser_turns(&db);
    if paths.is_empty() {
        eprintln!(
            "skip: no captures under {}/captures (fetch origin/captures)",
            repo_root().display()
        );
        return;
    }
    let spec = patch_h0_spec(BESTOF_MAX, &[("threads", "1")]);
    for (gid, turn) in [
        ("12851261533648277891-104cf827", 8u32),
        ("14373333400693579238-0febb02c", 8),
        ("11620224619124479943-104cf827", 4),
    ] {
        let t = named_bot_turn(&all_turns, gid, turn);
        let cap = by_game.get(&t.game_id).expect("cap");
        let (live, base) = step0_view_keys(&db, cap, t, &spec);
        assert_eq!(
            live, base,
            "{gid} t{turn}: live view key {live:#x} != plan-base {base:#x}"
        );
    }
}

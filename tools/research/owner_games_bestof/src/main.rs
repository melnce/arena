//! Replay the owner's 7 Max+bestof=2 games: native H0 fidelity, then
//! reference-search value loss. Scripts only; served specs are untouched.

use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;
use std::time::Instant;

use arena_engine::{
    acting_player, apply_neutral, builtin_value_v106, encode_version, legal_actions, new_game,
    player_info, policy_rng, strip_bestof_keys, to_neutral, AnyPolicy, BestofCounters, CardDb,
    CardId, CardKind, ChoosePath, EncodingVersion, First, GameConfig, NeutralAction, Phase,
    PlayerId, Policy, State, H0,
};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

const GAME_FILES: &[&str] = &[
    "4204263428688884658-4e478c99-y8z8bzscqm.json",
    "16531221129505372705-4e478c99-guhpyscavc.json",
    "15554005320409987141-4e478c99-dcjp9ov16n.json",
    "3459090022743813117-4e478c99-qxixwyp2y9.json",
    "3459090022743813117-94eb9852-w629gi3mws.json",
    "10430981417785814311-94eb9852-smxmrwngfn.json",
    "4894859173151167773-94eb9852-ohuwvr4y0e.json",
];

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .parent()
        .unwrap()
        .parent()
        .unwrap()
        .to_path_buf()
}

fn crate_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn load_db() -> CardDb {
    let mut db = CardDb::load(repo_root()).expect("CardDb");
    db.load_extra_dir(repo_root().join("engine/tests/fixtures/cards"))
        .expect("fixtures");
    db
}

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

fn capture_seed(cap: &Value) -> u64 {
    cap["seed"]
        .as_str()
        .and_then(|s| s.parse::<u64>().ok())
        .or_else(|| cap["seed"].as_u64())
        .expect("seed")
}

fn human_side(cap: &Value) -> PlayerId {
    match cap.get("humanSide").and_then(|v| v.as_str()) {
        Some("b") | Some("B") => PlayerId::B,
        _ => PlayerId::A,
    }
}

fn strip_action_step(step: &Value) -> NeutralAction {
    let mut body = serde_json::Map::new();
    for (k, v) in step.as_object().expect("action object") {
        if k == "value" || k == "bot_value" {
            continue;
        }
        body.insert(k.clone(), v.clone());
    }
    serde_json::from_value(Value::Object(body)).expect("NeutralAction")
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

fn new_from_cap(db: &CardDb, cap: &Value) -> State {
    let seed = capture_seed(cap);
    let deck_a = deck_from_json(&cap["deckA"]);
    let deck_b = deck_from_json(&cap["deckB"]);
    let first = match cap.get("first").and_then(|v| v.as_str()) {
        Some("b") | Some("B") => First::B,
        Some("a") | Some("A") => First::A,
        _ => First::Coin,
    };
    new_game(
        db,
        GameConfig {
            seed,
            deck_a,
            deck_b,
            first,
            opening_hands: None,
        },
    )
    .expect("new_game")
}

fn apply_step(db: &CardDb, st: &mut State, step: &Value) {
    if step.get("reseed").is_some() {
        st.reseed(step["reseed"].as_u64().expect("reseed"));
        return;
    }
    apply_neutral(db, st, &strip_action_step(step)).expect("apply_neutral");
}

fn card_name(db: &CardDb, id: CardId) -> String {
    db.card(id)
        .map(|c| c.name().to_string())
        .unwrap_or_else(|_| id.as_str())
}

fn inst_name(db: &CardDb, inst: &arena_engine::CardInstance) -> String {
    card_name(db, inst.card)
}

fn phase_name(p: &Phase) -> &'static str {
    match p {
        Phase::Mulligan { .. } => "mulligan",
        Phase::Main | Phase::Combat => "main",
        Phase::Choice { .. } => "choice",
        Phase::End => "end",
        Phase::Terminal => "terminal",
    }
}

fn describe_action(db: &CardDb, st: &State, neu: &NeutralAction) -> String {
    let me = acting_player(st);
    let p = st.player(me);
    match neu {
        NeutralAction::Mulligan { swap, .. } => {
            let names: Vec<String> = p.hand.iter().map(|c| inst_name(db, c)).collect();
            let back: Vec<String> = names
                .iter()
                .zip(swap.iter())
                .filter(|(_, s)| **s)
                .map(|(n, _)| n.clone())
                .collect();
            format!("mulligan send-back [{}]", back.join(", "))
        }
        NeutralAction::Play {
            hand_pos, card, ..
        } => {
            let name = CardId::parse(card)
                .map(|id| card_name(db, id))
                .unwrap_or_else(|| card.clone());
            format!("play {name} (hand {hand_pos})")
        }
        NeutralAction::Attack {
            attacker_slot,
            target,
            ..
        } => {
            let atk = p.field
                .get(*attacker_slot as usize)
                .and_then(|s| s.as_ref())
                .map(|c| inst_name(db, c))
                .unwrap_or_else(|| format!("slot {attacker_slot}"));
            match target {
                arena_engine::trace::AttackTargetJson::Leader(_) => {
                    format!("attack leader with {atk}")
                }
                arena_engine::trace::AttackTargetJson::Slot { slot } => {
                    let opp = st.player(me.opponent());
                    let def = opp
                        .field
                        .get(*slot as usize)
                        .and_then(|s| s.as_ref())
                        .map(|c| inst_name(db, c))
                        .unwrap_or_else(|| format!("slot {slot}"));
                    format!("attack {def} (slot {slot}) with {atk}")
                }
            }
        }
        NeutralAction::Evolve {
            slot,
            super_evolve,
            ..
        } => {
            let name = p.field
                .get(*slot as usize)
                .and_then(|s| s.as_ref())
                .map(|c| inst_name(db, c))
                .unwrap_or_else(|| format!("slot {slot}"));
            if *super_evolve {
                format!("super-evolve {name}")
            } else {
                format!("evolve {name}")
            }
        }
        NeutralAction::Engage { slot, .. } => {
            let name = p.field
                .get(*slot as usize)
                .and_then(|s| s.as_ref())
                .map(|c| inst_name(db, c))
                .unwrap_or_else(|| format!("slot {slot}"));
            format!("engage {name}")
        }
        NeutralAction::Fuse { host_pos, .. } => {
            let name = p.hand
                .get(*host_pos as usize)
                .map(|c| inst_name(db, c))
                .unwrap_or_else(|| format!("hand {host_pos}"));
            format!("fuse {name}")
        }
        NeutralAction::BonusPp { .. } => "bonus PP".into(),
        NeutralAction::Choose { option, .. } => match option {
            arena_engine::trace::ChooseOptionJson::Card { card } => {
                let name = CardId::parse(card)
                    .map(|id| card_name(db, id))
                    .unwrap_or_else(|| card.clone());
                format!("choose card {name}")
            }
            arena_engine::trace::ChooseOptionJson::Slot { slot, player } => {
                format!("choose slot {slot} ({player:?})")
            }
            arena_engine::trace::ChooseOptionJson::Leader(_) => "choose leader".into(),
            arena_engine::trace::ChooseOptionJson::Mode { mode } => {
                format!("choose mode {mode}")
            }
        },
        NeutralAction::Confirm { .. } => "confirm".into(),
        NeutralAction::EndTurn { .. } => "end turn".into(),
    }
}

fn describe_engine(db: &CardDb, st: &State, action: &arena_engine::Action) -> String {
    describe_action(db, st, &to_neutral(st, action))
}

fn board_line(db: &CardDb, st: &State, who: PlayerId) -> String {
    let p = st.player(who);
    let mut slots = Vec::new();
    for (i, cell) in p.field.iter().enumerate() {
        if let Some(c) = cell {
            slots.push(format!("{i}:{}", inst_name(db, c)));
        }
    }
    if slots.is_empty() {
        "empty".into()
    } else {
        slots.join(", ")
    }
}

fn hand_line(db: &CardDb, st: &State, who: PlayerId) -> String {
    st.player(who)
        .hand
        .iter()
        .map(|c| inst_name(db, c))
        .collect::<Vec<_>>()
        .join(", ")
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

fn path_name(p: Option<ChoosePath>) -> String {
    match p {
        None => "none".into(),
        Some(x) => serde_json::to_value(x)
            .ok()
            .and_then(|v| v.as_str().map(|s| s.to_string()))
            .unwrap_or_else(|| format!("{x:?}")),
    }
}

fn classify(before: &BestofCounters, after: &BestofCounters, path: Option<ChoosePath>) -> String {
    if matches!(path, Some(ChoosePath::Mulligan)) {
        return "mulligan".into();
    }
    let d_plans = after.plans.saturating_sub(before.plans);
    let d_follow = after.steps_followed.saturating_sub(before.steps_followed);
    let d_div = after.divergences.saturating_sub(before.divergences);
    let d_re = after.replans.saturating_sub(before.replans);
    let closed = after.planning_closed && !before.planning_closed;
    if d_re > 0 && d_follow > 0 {
        return "replan_follow".into();
    }
    if d_plans > 0 && d_follow > 0 {
        return "plan_follow".into();
    }
    if d_follow > 0 {
        return "follow".into();
    }
    if closed {
        return "close_search".into();
    }
    if d_div > 0 {
        return "diverge_search".into();
    }
    if matches!(path, Some(ChoosePath::SingleLegal)) {
        return "single_legal".into();
    }
    "search".into()
}

fn load_games() -> Vec<(usize, PathBuf, Value)> {
    let dir = crate_dir().join("captures");
    GAME_FILES
        .iter()
        .enumerate()
        .map(|(i, name)| {
            let p = dir.join(name);
            let cap: Value = serde_json::from_str(&fs::read_to_string(&p).expect("read capture"))
                .expect("json");
            (i + 1, p, cap)
        })
        .collect()
}

fn parse_game_filter(arg: Option<&str>) -> Vec<usize> {
    match arg {
        None => (1..=GAME_FILES.len()).collect(),
        Some(s) => s
            .split(',')
            .map(|p| p.trim().parse::<usize>().expect("game number"))
            .collect(),
    }
}

fn arg_eq(args: &[String], key: &str) -> Option<String> {
    let mut i = 0;
    while i < args.len() {
        if args[i] == key {
            return args.get(i + 1).cloned();
        }
        if let Some(v) = args[i].strip_prefix(&format!("{key}=")) {
            return Some(v.to_string());
        }
        i += 1;
    }
    None
}

fn out_dir() -> PathBuf {
    let p = crate_dir().join("out");
    fs::create_dir_all(&p).ok();
    p
}

#[derive(Serialize, Deserialize, Clone)]
struct DecisionRow {
    game: usize,
    game_id: String,
    file: String,
    ply: usize,
    bot_n: u64,
    seed: u64,
    turn: u32,
    phase: String,
    n_legal: usize,
    kind: String,
    match_ok: bool,
    captured: String,
    native: String,
    captured_json: Value,
    native_json: Value,
    last_path: String,
    last_value: Option<f32>,
    bot_meta_ms: Option<f64>,
    bot_meta_backend: Option<String>,
    bot_meta_value: Option<f32>,
    plans: u64,
    follows: u64,
    replans: u64,
    divergences: u64,
    closed: bool,
}

#[derive(Serialize, Deserialize, Clone)]
struct GameFidelity {
    game: usize,
    file: String,
    game_id: String,
    winner: String,
    policy: String,
    spec_used: String,
    bot_decisions: usize,
    matches: usize,
    mismatches: usize,
    first_mismatch_ply: Option<usize>,
    first_mismatch: Option<Value>,
    counters: Value,
    decisions: Vec<DecisionRow>,
}

fn bot_meta_at(cap: &Value, ply: usize) -> Option<&Value> {
    cap.get("bot_meta")
        .and_then(|v| v.as_array())
        .and_then(|arr| arr.iter().find(|m| m.get("ply").and_then(|p| p.as_u64()) == Some(ply as u64)))
}

fn run_fidelity(games: &[usize], threads: u32) {
    let db = load_db();
    let all = load_games();
    let mut reports = Vec::new();
    for (g, path, cap) in all {
        if !games.contains(&g) {
            continue;
        }
        let policy = cap["policy"].as_str().expect("policy").to_string();
        let spec = patch_h0_spec(&policy, &[("threads", &threads.to_string())]);
        let human = human_side(&cap);
        let bot = human.opponent();
        let seed = capture_seed(&cap);
        let mut st = new_from_cap(&db, &cap);
        let mut h = parse_h0(&spec);
        h.threads = threads;
        let actions = cap["actions"].as_array().expect("actions");
        let mut bot_n = 0u64;
        let mut matches = 0usize;
        let mut mismatches = 0usize;
        let mut first_mismatch_ply = None;
        let mut first_mismatch = None;
        let mut rows = Vec::new();
        eprintln!(
            "=== fidelity G{g} {} seed={seed} spec threads={threads} actions={} ===",
            path.file_name().unwrap().to_string_lossy(),
            actions.len()
        );
        for (ply, step) in actions.iter().enumerate() {
            if action_player(step) != Some(bot) {
                apply_step(&db, &mut st, step);
                continue;
            }
            let legal = legal_actions(&db, &st);
            if legal.is_empty() {
                panic!("G{g} ply {ply}: no legal actions for bot");
            }
            let captured = strip_action_step(step);
            let before = native_counters(&h);
            let t0 = Instant::now();
            let mut rng = policy_rng(seed + bot_n);
            let idx = h.choose(&db, &st, &legal, &mut rng);
            let idx = idx.min(legal.len().saturating_sub(1));
            let ms = t0.elapsed().as_secs_f64() * 1000.0;
            let native_act = legal[idx].clone();
            let native_neu = to_neutral(&st, &native_act);
            let after = native_counters(&h);
            let path_c = h.last_path();
            let kind = classify(&before, &after, path_c);
            let ok = native_neu == captured;
            if ok {
                matches += 1;
            } else {
                mismatches += 1;
                if first_mismatch_ply.is_none() {
                    first_mismatch_ply = Some(ply);
                    let legal_desc: Vec<String> = legal
                        .iter()
                        .map(|a| describe_engine(&db, &st, a))
                        .collect();
                    first_mismatch = Some(json!({
                        "ply": ply,
                        "bot_n": bot_n,
                        "decision_seed": seed + bot_n,
                        "turn": st.turn,
                        "phase": phase_name(&st.phase),
                        "kind": kind,
                        "last_path": path_name(path_c),
                        "n_legal": legal.len(),
                        "legal": legal_desc,
                        "captured": describe_action(&db, &st, &captured),
                        "native": describe_engine(&db, &st, &native_act),
                        "captured_json": captured,
                        "native_json": native_neu,
                        "counters_before": {
                            "plans": before.plans,
                            "follows": before.steps_followed,
                            "replans": before.replans,
                            "divergences": before.divergences,
                            "closed": before.planning_closed,
                        },
                        "counters_after": {
                            "plans": after.plans,
                            "follows": after.steps_followed,
                            "replans": after.replans,
                            "divergences": after.divergences,
                            "closed": after.planning_closed,
                        },
                        "board_bot": board_line(&db, &st, bot),
                        "board_human": board_line(&db, &st, human),
                        "hand_bot": hand_line(&db, &st, bot),
                        "pp_bot": st.player(bot).pp,
                        "pp_human": st.player(human).pp,
                    }));
                    let dump = json!({
                        "game": g,
                        "file": path.file_name().unwrap().to_string_lossy(),
                        "game_id": cap.get("game_id"),
                        "ply": ply,
                        "bot_n": bot_n,
                        "seed": seed.to_string(),
                        "botSeed": (seed + bot_n).to_string(),
                        "policy": policy,
                        "spec_used": spec,
                        "deckA": cap["deckA"],
                        "deckB": cap["deckB"],
                        "first": cap["first"],
                        "actions": actions.iter().take(ply).cloned().collect::<Vec<_>>(),
                        "captured": captured,
                        "native": native_neu,
                        "kind": kind,
                        "phase": phase_name(&st.phase),
                        "n_legal": legal.len(),
                    });
                    let mp = out_dir().join(format!("mismatch-g{g}.json"));
                    fs::write(&mp, serde_json::to_string_pretty(&dump).unwrap()).ok();
                    eprintln!(
                        "  FIRST MISMATCH G{g} ply={ply} bot_n={bot_n} kind={kind} captured={} native={}",
                        describe_action(&db, &st, &captured),
                        describe_engine(&db, &st, &native_act)
                    );
                }
            }
            let meta = bot_meta_at(&cap, ply);
            let row = DecisionRow {
                game: g,
                game_id: cap
                    .get("game_id")
                    .and_then(|v| v.as_str())
                    .unwrap_or("?")
                    .to_string(),
                file: path.file_name().unwrap().to_string_lossy().into(),
                ply,
                bot_n,
                seed: seed + bot_n,
                turn: st.turn,
                phase: phase_name(&st.phase).into(),
                n_legal: legal.len(),
                kind: kind.clone(),
                match_ok: ok,
                captured: describe_action(&db, &st, &captured),
                native: describe_engine(&db, &st, &native_act),
                captured_json: serde_json::to_value(&captured).unwrap(),
                native_json: serde_json::to_value(&native_neu).unwrap(),
                last_path: path_name(path_c),
                last_value: h.last_value(),
                bot_meta_ms: meta.and_then(|m| m.get("ms")).and_then(|v| v.as_f64()),
                bot_meta_backend: meta
                    .and_then(|m| m.get("backend"))
                    .and_then(|v| v.as_str())
                    .map(|s| s.to_string()),
                bot_meta_value: meta
                    .and_then(|m| m.get("value"))
                    .and_then(|v| v.as_f64())
                    .map(|x| x as f32),
                plans: after.plans,
                follows: after.steps_followed,
                replans: after.replans,
                divergences: after.divergences,
                closed: after.planning_closed,
            };
            eprintln!(
                "  G{g} ply={ply:>3} n={bot_n:>3} turn={:>2} {:<12} legal={:>2} {} {} native_ms={:.0} cap_ms={:.0}",
                st.turn,
                kind,
                legal.len(),
                if ok { "OK" } else { "MIS" },
                row.captured,
                ms,
                row.bot_meta_ms.unwrap_or(0.0)
            );
            rows.push(row);
            apply_step(&db, &mut st, step);
            bot_n += 1;
        }
        let winner_engine = st
            .winner
            .map(|p| p.as_str().to_string())
            .unwrap_or_else(|| "none".into());
        let winner_cap = cap
            .get("winner")
            .and_then(|v| v.as_str())
            .unwrap_or("?")
            .to_string();
        eprintln!(
            "G{g} done bot_decisions={} matches={} mismatches={} winner engine={winner_engine} capture={winner_cap} counters plans={} follows={} replans={} div={} closed={}",
            rows.len(),
            matches,
            mismatches,
            h.stats.bestof_plans,
            h.stats.bestof_steps_followed,
            h.stats.bestof_replans,
            h.stats.bestof_divergences,
            h.bestof_planning_closed()
        );
        if winner_engine != winner_cap {
            eprintln!("  WARNING winner mismatch engine={winner_engine} capture={winner_cap}");
        }
        let report = GameFidelity {
            game: g,
            file: path.file_name().unwrap().to_string_lossy().into(),
            game_id: cap
                .get("game_id")
                .and_then(|v| v.as_str())
                .unwrap_or("?")
                .to_string(),
            winner: winner_cap,
            policy: policy.clone(),
            spec_used: spec,
            bot_decisions: rows.len(),
            matches,
            mismatches,
            first_mismatch_ply,
            first_mismatch,
            counters: json!({
                "plans": h.stats.bestof_plans,
                "follows": h.stats.bestof_steps_followed,
                "replans": h.stats.bestof_replans,
                "divergences": h.stats.bestof_divergences,
                "closed": h.bestof_planning_closed(),
                "first_actions_differ": h.stats.bestof_first_actions_differ,
                "kept_not_zero": h.stats.bestof_kept_not_zero,
            }),
            decisions: rows,
        };
        fs::write(
            out_dir().join(format!("fidelity-g{g}.json")),
            serde_json::to_string_pretty(&report).unwrap(),
        )
        .unwrap();
        reports.push(report);
    }
    fs::write(
        out_dir().join("fidelity.json"),
        serde_json::to_string_pretty(&reports).unwrap(),
    )
    .unwrap();
}

fn score_out_name(g: usize) -> String {
    if std::env::var("SCORE_PLIES").ok().filter(|s| !s.trim().is_empty()).is_some() {
        format!("score-plain-g{g}.json")
    } else {
        format!("score-g{g}.json")
    }
}

fn ply_wanted(g: usize, ply: usize) -> bool {
    match std::env::var("SCORE_PLIES") {
        Err(_) => true,
        Ok(s) if s.trim().is_empty() => true,
        Ok(s) => s.split(',').any(|p| {
            let mut it = p.trim().split(':');
            it.next().and_then(|a| a.parse().ok()) == Some(g)
                && it.next().and_then(|a| a.parse().ok()) == Some(ply)
        }),
    }
}

fn neu_eq_legal(st: &State, legal: &[arena_engine::Action], neu: &NeutralAction) -> Option<usize> {
    legal.iter().position(|a| to_neutral(st, a) == *neu)
}

fn run_score(games: &[usize], threads: u32, skip_plain: bool) {
    let fid_path = out_dir().join("fidelity.json");
    let reports: Vec<GameFidelity> = if fid_path.exists() {
        serde_json::from_str(&fs::read_to_string(&fid_path).unwrap()).unwrap()
    } else {
        Vec::new()
    };
    let kind_by_ply: BTreeMap<(usize, usize), String> = reports
        .iter()
        .flat_map(|r| {
            r.decisions
                .iter()
                .map(|d| ((d.game, d.ply), d.kind.clone()))
        })
        .collect();

    let db = load_db();
    let all = load_games();
    let mut losses: Vec<Value> = Vec::new();
    let mut per_game: Vec<Value> = Vec::new();

    for (g, path, cap) in all {
        if !games.contains(&g) {
            continue;
        }
        let policy = cap["policy"].as_str().expect("policy").to_string();
        let plain = patch_h0_spec(
            &strip_bestof_keys(&policy),
            &[("threads", &threads.to_string())],
        );
        let reference = patch_h0_spec(&plain, &[("k", "32"), ("nodes", "128000")]);
        let human = human_side(&cap);
        let bot = human.opponent();
        let seed = capture_seed(&cap);
        let mut st = new_from_cap(&db, &cap);
        let actions = cap["actions"].as_array().expect("actions");
        let mut bot_n = 0u64;
        let mut game_rows = Vec::new();
        eprintln!(
            "=== score G{g} {} ref={} ===",
            path.file_name().unwrap().to_string_lossy(),
            reference
        );
        for (ply, step) in actions.iter().enumerate() {
            if action_player(step) != Some(bot) {
                apply_step(&db, &mut st, step);
                continue;
            }
            let legal = legal_actions(&db, &st);
            let captured = strip_action_step(step);
            let turn = st.turn;
            let n_legal = legal.len();
            let phase = phase_name(&st.phase);
            let qualify = n_legal >= 3 && turn >= 3 && phase != "mulligan" && ply_wanted(g, ply);
            if qualify {
                let t0 = Instant::now();
                let mut href = parse_h0(&reference);
                href.threads = threads;
                href.arm_explain();
                let mut rng = policy_rng(seed + bot_n);
                let ref_idx = href.choose(&db, &st, &legal, &mut rng);
                let rec = href.take_explain();
                let ref_ms = t0.elapsed().as_secs_f64() * 1000.0;
                let mut val_by_legal: BTreeMap<usize, f32> = BTreeMap::new();
                if let Some(ex) = rec.as_ref() {
                    for c in &ex.candidates {
                        val_by_legal.insert(c.legal_index, c.root_agg);
                    }
                }
                let best_v = val_by_legal
                    .values()
                    .copied()
                    .fold(f32::NEG_INFINITY, f32::max);
                let cap_idx = neu_eq_legal(&st, &legal, &captured);
                let cap_v = cap_idx.and_then(|i| val_by_legal.get(&i).copied());
                let cap_loss = match (cap_v, best_v.is_finite()) {
                    (Some(v), true) => Some(best_v - v),
                    _ => None,
                };
                let best_idx = val_by_legal
                    .iter()
                    .filter(|(_, v)| **v == best_v)
                    .map(|(i, _)| *i)
                    .min();
                let (plain_idx, plain_ms) = if skip_plain {
                    (None, 0.0)
                } else {
                    let t1 = Instant::now();
                    let mut hplain = parse_h0(&plain);
                    hplain.threads = threads;
                    let mut rng2 = policy_rng(seed + bot_n);
                    let i = hplain
                        .choose(&db, &st, &legal, &mut rng2)
                        .min(legal.len().saturating_sub(1));
                    (Some(i), t1.elapsed().as_secs_f64() * 1000.0)
                };
                let plain_v = plain_idx.and_then(|i| val_by_legal.get(&i).copied());
                let plain_loss = match (plain_v, best_v.is_finite()) {
                    (Some(v), true) => Some(best_v - v),
                    _ => None,
                };
                let kind = kind_by_ply
                    .get(&(g, ply))
                    .cloned()
                    .unwrap_or_else(|| "?".into());
                let row = json!({
                    "game": g,
                    "ply": ply,
                    "bot_n": bot_n,
                    "seed": seed + bot_n,
                    "turn": turn,
                    "phase": phase,
                    "n_legal": n_legal,
                    "kind": kind,
                    "captured": describe_action(&db, &st, &captured),
                    "captured_json": captured,
                    "captured_value": cap_v,
                    "captured_loss": cap_loss,
                    "captured_scored": cap_v.is_some(),
                    "plain": plain_idx.map(|i| describe_engine(&db, &st, &legal[i])),
                    "plain_json": plain_idx.map(|i| to_neutral(&st, &legal[i])),
                    "plain_value": plain_v,
                    "plain_loss": plain_loss,
                    "reference_best": best_idx.map(|i| describe_engine(&db, &st, &legal[i])),
                    "reference_best_json": best_idx.map(|i| to_neutral(&st, &legal[i])),
                    "reference_best_value": if best_v.is_finite() { Some(best_v) } else { None },
                    "reference_chosen": describe_engine(&db, &st, &legal[ref_idx.min(legal.len()-1)]),
                    "n_scored": val_by_legal.len(),
                    "ref_ms": ref_ms,
                    "plain_ms": plain_ms,
                    "board_bot": board_line(&db, &st, bot),
                    "board_human": board_line(&db, &st, human),
                    "hand_bot": hand_line(&db, &st, bot),
                });
                eprintln!(
                    "  G{g} ply={ply} turn={turn} kind={kind} legal={n_legal} scored={} cap_loss={:?} plain_loss={:?} cap={} ref_best={} ref_ms={:.0}",
                    val_by_legal.len(),
                    cap_loss,
                    plain_loss,
                    describe_action(&db, &st, &captured),
                    best_idx.map(|i| describe_engine(&db, &st, &legal[i])).unwrap_or_default(),
                    ref_ms
                );
                if let Some(l) = cap_loss {
                    let mut item = row.clone();
                    item["loss"] = json!(l);
                    losses.push(item);
                }
                game_rows.push(row);
                fs::write(
                    out_dir().join(score_out_name(g)),
                    serde_json::to_string_pretty(&game_rows).unwrap(),
                )
                .unwrap();
            }
            apply_step(&db, &mut st, step);
            bot_n += 1;
        }
        fs::write(
            out_dir().join(score_out_name(g)),
            serde_json::to_string_pretty(&game_rows).unwrap(),
        )
        .unwrap();
        per_game.push(json!({"game": g, "n": game_rows.len()}));
    }
    losses.sort_by(|a, b| {
        b["loss"]
            .as_f64()
            .unwrap_or(0.0)
            .partial_cmp(&a["loss"].as_f64().unwrap_or(0.0))
            .unwrap()
    });
    fs::write(
        out_dir().join("score-losses.json"),
        serde_json::to_string_pretty(&losses).unwrap(),
    )
    .unwrap();
    fs::write(
        out_dir().join("score-summary.json"),
        serde_json::to_string_pretty(&json!({
            "games": per_game,
            "n_losses": losses.len(),
            "top10": losses.iter().take(10).cloned().collect::<Vec<_>>(),
        }))
        .unwrap(),
    )
    .unwrap();
}

fn run_probe(path: &str, threads: u32) {
    let db = load_db();
    let dump: Value = serde_json::from_str(&fs::read_to_string(path).expect("read")).expect("json");
    let policy = dump["policy"].as_str().expect("policy");
    let spec = patch_h0_spec(policy, &[("threads", &threads.to_string())]);
    let seed: u64 = dump["botSeed"]
        .as_str()
        .and_then(|s| s.parse().ok())
        .or_else(|| dump["botSeed"].as_u64())
        .or_else(|| {
            dump["seed"]
                .as_str()
                .and_then(|s| s.parse().ok())
                .map(|s: u64| s + dump["bot_n"].as_u64().unwrap_or(0))
        })
        .expect("botSeed");
    let mut st = new_from_cap(&db, &dump);
    if let Some(actions) = dump["actions"].as_array() {
        for step in actions {
            apply_step(&db, &mut st, step);
        }
    }
    let legal = legal_actions(&db, &st);
    eprintln!(
        "probe threads={threads} phase={} turn={} n_legal={} seed={seed}",
        phase_name(&st.phase),
        st.turn,
        legal.len(),
    );
    for (i, a) in legal.iter().enumerate() {
        eprintln!("  legal[{i}] {}", describe_engine(&db, &st, a));
    }
    let t0 = Instant::now();
    let mut h = parse_h0(&spec);
    h.threads = threads;
    let mut rng = policy_rng(seed);
    let idx = h.choose(&db, &st, &legal, &mut rng);
    let idx = idx.min(legal.len().saturating_sub(1));
    let ms = t0.elapsed().as_secs_f64() * 1000.0;
    let neu = to_neutral(&st, &legal[idx]);
    let c = native_counters(&h);
    println!(
        "{}",
        serde_json::to_string_pretty(&json!({
            "threads": threads,
            "ms": ms,
            "index": idx,
            "action": describe_engine(&db, &st, &legal[idx]),
            "action_json": neu,
            "last_path": path_name(h.last_path()),
            "last_value": h.last_value(),
            "plans": c.plans,
            "follows": c.steps_followed,
            "replans": c.replans,
            "divergences": c.divergences,
            "kept_not_zero": h.stats.bestof_kept_not_zero,
            "first_actions_differ": h.stats.bestof_first_actions_differ,
            "captured": dump.get("captured"),
            "native_from_fidelity": dump.get("native"),
        }))
        .unwrap()
    );
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let cmd = args.first().map(|s| s.as_str()).unwrap_or("fidelity");
    let threads = arg_eq(&args, "--threads")
        .and_then(|s| s.parse().ok())
        .unwrap_or(4u32);
    let games = parse_game_filter(arg_eq(&args, "--games").as_deref());
    match cmd {
        "fidelity" => run_fidelity(&games, threads),
        "score" => {
            let skip_plain = args.iter().any(|a| a == "--skip-plain");
            run_score(&games, threads, skip_plain);
        }
        "probe" => {
            let path = args.get(1).expect("probe <mismatch.json>");
            run_probe(path, threads);
        }
        "thestae" => {
            let no_search = args.iter().any(|a| a == "--no-search");
            run_thestae(&games, threads, no_search);
        }
        other => panic!("unknown command {other}; use fidelity|score|probe|thestae"),
    }
}

const THESTAE_ID: &str = "10714110";
const THESTAE_CREST: &str = "crest:10714110";

fn thestae_id() -> CardId {
    CardId::parse(THESTAE_ID).expect("Thestae id")
}

fn is_play_thestae(neu: &NeutralAction) -> bool {
    matches!(neu, NeutralAction::Play { card, .. } if card == THESTAE_ID)
}

fn is_evolve_thestae(db: &CardDb, st: &State, neu: &NeutralAction) -> bool {
    let NeutralAction::Evolve { slot, .. } = neu else {
        return false;
    };
    st.player(acting_player(st))
        .field
        .get(*slot as usize)
        .and_then(|c| c.as_ref())
        .is_some_and(|c| c.card == thestae_id() || card_name(db, c.card).starts_with("Thestae"))
}

fn leaf_value(db: &CardDb, st: &State, me: PlayerId) -> f32 {
    let obs = encode_version(st, me, EncodingVersion::V3, Some(db));
    builtin_value_v106().value_clipped(&obs, 5.0)
}

fn leaf_raw(db: &CardDb, st: &State, me: PlayerId) -> f32 {
    let obs = encode_version(st, me, EncodingVersion::V3, Some(db));
    builtin_value_v106().value(&obs)
}

fn encoding_thestae_channels(db: &CardDb, st: &State, me: PlayerId) -> Value {
    let obs = encode_version(st, me, EncodingVersion::V3, Some(db));
    let p = st.player(me);
    let combo_off = 41 + 9;
    let ncrest_off = 41 + 17;
    let cd0_off = 41 + 18;
    let deck_atk_le2 = arena_engine::encode::LEN_V1;
    let own_crest_ids: Vec<u32> = (0..5).map(|i| obs.ids[220 + i]).collect();
    let deck_followers = p
        .deck
        .iter()
        .filter(|c| c.kind == CardKind::Follower)
        .count();
    let deck_atk_bonus: i32 = p
        .deck
        .iter()
        .filter(|c| c.kind == CardKind::Follower)
        .map(|c| {
            let printed = db.card(c.card).map(|card| card.attack()).unwrap_or(c.attack);
            c.attack - printed
        })
        .sum();
    json!({
        "combo_feat": obs.features[combo_off],
        "combo_state": p.combo,
        "n_crests_feat": obs.features[ncrest_off],
        "n_crests_state": p.crests.len(),
        "crest0_countdown_feat": obs.features[cd0_off],
        "crest_ids": own_crest_ids,
        "has_thestae_crest_id": own_crest_ids.contains(&10714110),
        "deck_atk_bonus_le2": obs.features[deck_atk_le2],
        "deck_atk_bonus_3_4": obs.features[deck_atk_le2 + 1],
        "deck_atk_bonus_ge5": obs.features[deck_atk_le2 + 2],
        "deck_def_bonus_le2": obs.features[deck_atk_le2 + 4],
        "deck_def_bonus_3_4": obs.features[deck_atk_le2 + 5],
        "deck_def_bonus_ge5": obs.features[deck_atk_le2 + 6],
        "deck_followers": deck_followers,
        "deck_atk_bonus_sum": deck_atk_bonus,
        "crest_list": p.crests.iter().map(|c| json!({
            "id": c.id,
            "countdown": c.countdown,
        })).collect::<Vec<_>>(),
    })
}

fn strip_thestae_crest(st: &mut State, me: PlayerId) {
    st.player_mut(me)
        .crests
        .retain(|c| c.id != THESTAE_CREST);
}

fn apply_deck_follower_buff(st: &mut State, me: PlayerId, delta: i32) {
    for c in st.player_mut(me).deck.iter_mut() {
        if c.kind == CardKind::Follower {
            c.attack += delta;
            c.defense += delta;
            c.max_defense += delta;
        }
    }
}

fn reset_deck_followers_printed(db: &CardDb, st: &mut State, me: PlayerId) {
    for c in st.player_mut(me).deck.iter_mut() {
        if c.kind == CardKind::Follower {
            if let Ok(card) = db.card(c.card) {
                c.attack = card.attack();
                c.defense = card.defense();
                c.max_defense = card.defense();
            }
        }
    }
}

fn search_one(
    db: &CardDb,
    st: &State,
    spec: &str,
    seed: u64,
    bot_n: u64,
    threads: u32,
    explain: bool,
) -> Value {
    let legal = legal_actions(db, st);
    if legal.is_empty() {
        return json!({"error": "no legal"});
    }
    if legal.len() == 1 {
        let neu = to_neutral(st, &legal[0]);
        return json!({
            "action": describe_engine(db, st, &legal[0]),
            "action_json": neu,
            "n_legal": 1,
            "ms": 0.0,
            "skipped": "single_legal",
            "is_play_thestae": is_play_thestae(&neu),
            "is_evolve_thestae": is_evolve_thestae(db, st, &neu),
        });
    }
    let t0 = Instant::now();
    let mut h = parse_h0(spec);
    h.threads = threads;
    if explain {
        h.arm_explain();
    }
    let mut rng = policy_rng(seed + bot_n);
    let idx = h.choose(db, st, &legal, &mut rng).min(legal.len() - 1);
    let ms = t0.elapsed().as_secs_f64() * 1000.0;
    let neu = to_neutral(st, &legal[idx]);
    let mut best = describe_engine(db, st, &legal[idx]);
    let mut best_json = serde_json::to_value(&neu).unwrap();
    if explain {
        if let Some(ex) = h.take_explain() {
            let mut val_by: BTreeMap<usize, f32> = BTreeMap::new();
            for c in &ex.candidates {
                val_by.insert(c.legal_index, c.root_agg);
            }
            if let Some((i, _)) = val_by
                .iter()
                .max_by(|a, b| a.1.partial_cmp(b.1).unwrap_or(std::cmp::Ordering::Equal))
            {
                best = describe_engine(db, st, &legal[*i]);
                best_json = serde_json::to_value(to_neutral(st, &legal[*i])).unwrap();
            }
            let thestae_vals: Vec<Value> = legal
                .iter()
                .enumerate()
                .filter_map(|(i, a)| {
                    let n = to_neutral(st, a);
                    if is_play_thestae(&n) || is_evolve_thestae(db, st, &n) {
                        Some(json!({
                            "action": describe_engine(db, st, a),
                            "value": val_by.get(&i),
                        }))
                    } else {
                        None
                    }
                })
                .collect();
            let best_neu: NeutralAction =
                serde_json::from_value(best_json.clone()).unwrap_or(neu.clone());
            return json!({
                "action": best,
                "action_json": best_json,
                "n_legal": legal.len(),
                "ms": ms,
                "last_value": h.last_value(),
                "is_play_thestae": is_play_thestae(&best_neu),
                "is_evolve_thestae": is_evolve_thestae(db, st, &best_neu),
                "thestae_candidates": thestae_vals,
                "best_value": val_by.values().copied().fold(f32::NEG_INFINITY, f32::max),
            });
        }
    }
    json!({
        "action": describe_engine(db, st, &legal[idx]),
        "action_json": neu,
        "n_legal": legal.len(),
        "ms": ms,
        "last_value": h.last_value(),
        "is_play_thestae": is_play_thestae(&neu),
        "is_evolve_thestae": is_evolve_thestae(db, st, &neu),
    })
}

fn load_score_index() -> BTreeMap<(usize, usize), Value> {
    let mut m = BTreeMap::new();
    for g in 1..=7 {
        let p = out_dir().join(format!("score-g{g}.json"));
        if !p.exists() {
            continue;
        }
        let rows: Vec<Value> = serde_json::from_str(&fs::read_to_string(&p).unwrap()).unwrap_or_default();
        for r in rows {
            if let (Some(game), Some(ply)) = (r["game"].as_u64(), r["ply"].as_u64()) {
                m.insert((game as usize, ply as usize), r);
            }
        }
    }
    m
}

fn turn_snapshot(db: &CardDb, st: &State, bot: PlayerId, human: PlayerId) -> Value {
    let p = st.player(bot);
    let info = player_info(db, st, bot);
    let thestae = thestae_id();
    let in_hand: Vec<usize> = p
        .hand
        .iter()
        .enumerate()
        .filter(|(_, c)| c.card == thestae)
        .map(|(i, _)| i)
        .collect();
    let on_board: Vec<usize> = p
        .field
        .iter()
        .enumerate()
        .filter_map(|(i, c)| {
            c.as_ref()
                .filter(|x| x.card == thestae)
                .map(|_| i)
        })
        .collect();
    let legal = legal_actions(db, st);
    let play_legal = legal.iter().any(|a| is_play_thestae(&to_neutral(st, a)));
    let evo_legal = legal
        .iter()
        .any(|a| is_evolve_thestae(db, st, &to_neutral(st, a)));
    let super_legal = legal.iter().any(|a| {
        matches!(to_neutral(st, a), NeutralAction::Evolve { slot, super_evolve: true, .. }
            if p.field.get(slot as usize).and_then(|c| c.as_ref()).is_some_and(|c| c.card == thestae))
    });
    let crests: Vec<Value> = p
        .crests
        .iter()
        .map(|c| json!({"id": c.id, "countdown": c.countdown}))
        .collect();
    json!({
        "turn": st.turn,
        "phase": phase_name(&st.phase),
        "is_second": p.is_second,
        "turns_taken": p.turns_taken,
        "pp": p.pp,
        "pp_max": p.pp_max,
        "ep": p.ep,
        "sep": p.sep,
        "combo": p.combo,
        "evolve_unlocked": info.evolve_unlocked,
        "super_evolve_unlocked": info.super_evolve_unlocked,
        "evolve_unlock_in": info.evolve_unlock_in,
        "thestae_in_hand": in_hand.len(),
        "thestae_hand_pos": in_hand,
        "thestae_castable": play_legal,
        "thestae_on_board": on_board,
        "thestae_evolve_legal": evo_legal,
        "thestae_super_legal": super_legal,
        "n_legal": legal.len(),
        "hand": hand_line(db, st, bot),
        "board_bot": board_line(db, st, bot),
        "board_human": board_line(db, st, human),
        "crests": crests,
        "has_thestae_crest": p.crests.iter().any(|c| c.id == THESTAE_CREST),
    })
}

fn run_leaf_ablation(db: &CardDb, st: &State, me: PlayerId, label: &str) -> Value {
    let channels = encoding_thestae_channels(db, st, me);
    let v_as = leaf_value(db, st, me);
    let raw_as = leaf_raw(db, st, me);

    let mut no_crest = st.clone();
    strip_thestae_crest(&mut no_crest, me);
    let v_no_crest = leaf_value(db, &no_crest, me);
    let ch_no_crest = encoding_thestae_channels(db, &no_crest, me);

    let mut plus_buff = st.clone();
    apply_deck_follower_buff(&mut plus_buff, me, 1);
    let v_plus = leaf_value(db, &plus_buff, me);
    let ch_plus = encoding_thestae_channels(db, &plus_buff, me);

    let mut minus_buff = st.clone();
    reset_deck_followers_printed(db, &mut minus_buff, me);
    let v_printed = leaf_value(db, &minus_buff, me);
    let ch_printed = encoding_thestae_channels(db, &minus_buff, me);

    let mut no_crest_plus = no_crest.clone();
    apply_deck_follower_buff(&mut no_crest_plus, me, 1);
    let v_no_crest_plus = leaf_value(db, &no_crest_plus, me);

    let mut no_crest_printed = no_crest.clone();
    reset_deck_followers_printed(db, &mut no_crest_printed, me);
    let v_no_crest_printed = leaf_value(db, &no_crest_printed, me);

    json!({
        "label": label,
        "turn": st.turn,
        "phase": phase_name(&st.phase),
        "combo": st.player(me).combo,
        "leaf_clip": 5.0,
        "as_is": {"leaf": v_as, "raw": raw_as, "channels": channels},
        "no_crest": {"leaf": v_no_crest, "delta": v_no_crest - v_as, "channels": ch_no_crest},
        "deck_plus_1_1": {"leaf": v_plus, "delta": v_plus - v_as, "channels": ch_plus},
        "deck_printed": {"leaf": v_printed, "delta": v_printed - v_as, "channels": ch_printed},
        "no_crest_deck_plus_1_1": {"leaf": v_no_crest_plus, "delta": v_no_crest_plus - v_as},
        "no_crest_deck_printed": {"leaf": v_no_crest_printed, "delta": v_no_crest_printed - v_as},
        "crest_delta": v_as - v_no_crest,
        "buff_plus_delta": v_plus - v_as,
        "buff_vs_printed_delta": v_as - v_printed,
    })
}

fn run_thestae(games: &[usize], threads: u32, no_search: bool) {
    let db = load_db();
    let all = load_games();
    let score_idx = load_score_index();
    let mut reports = Vec::new();
    let want: Vec<usize> = if games.iter().any(|&g| (1..=4).contains(&g)) {
        games.iter().copied().filter(|g| (1..=4).contains(g)).collect()
    } else {
        vec![1, 2, 3, 4]
    };
    let mut leaf_done = false;

    for (g, path, cap) in all {
        if !want.contains(&g) {
            continue;
        }
        let policy = cap["policy"].as_str().expect("policy").to_string();
        let plain_spec = patch_h0_spec(
            &strip_bestof_keys(&policy),
            &[("threads", &threads.to_string())],
        );
        let reference = patch_h0_spec(&plain_spec, &[("k", "32"), ("nodes", "128000")]);
        let human = human_side(&cap);
        let bot = human.opponent();
        let seed = capture_seed(&cap);
        let mut st = new_from_cap(&db, &cap);
        let actions = cap["actions"].as_array().expect("actions");
        let mut bot_n = 0u64;
        let mut last_turn: Option<u32> = None;
        let mut turns: Vec<Value> = Vec::new();
        let mut cur: Option<(u32, Value, Vec<String>, usize, u64)> = None;
        eprintln!(
            "=== thestae G{g} {} first_player_second={} ===",
            path.file_name().unwrap().to_string_lossy(),
            new_from_cap(&db, &cap).player(bot).is_second
        );

        for (ply, step) in actions.iter().enumerate() {
            if action_player(step) != Some(bot) {
                apply_step(&db, &mut st, step);
                continue;
            }
            let turn = st.turn;
            let is_turn_start = last_turn != Some(turn) && !matches!(st.phase, Phase::Mulligan { .. });
            if is_turn_start {
                if let Some((t, snap, acts, start_ply, start_n)) = cur.take() {
                    let mut row = snap;
                    row["turn"] = json!(t);
                    row["start_ply"] = json!(start_ply);
                    row["bot_n"] = json!(start_n);
                    row["bot_did"] = json!(acts);
                    row["played_thestae"] = json!(acts.iter().any(|s| s.contains("play Thestae")));
                    row["evolved_thestae"] = json!(acts.iter().any(|s| s.contains("evolve Thestae") || s.contains("super-evolve Thestae")));
                    turns.push(row);
                }
                let snap = turn_snapshot(&db, &st, bot, human);
                eprintln!(
                    "  G{g} T{turn} ply={ply} hand={} castable={} evo_unlock={} ep={} sep={} combo={} board={}",
                    snap["thestae_in_hand"],
                    snap["thestae_castable"],
                    snap["evolve_unlocked"],
                    snap["ep"],
                    snap["sep"],
                    snap["combo"],
                    snap["board_bot"].as_str().unwrap_or("")
                );
                let mut search_plain = json!(null);
                let mut search_ref = json!(null);
                if !no_search && !matches!(st.phase, Phase::Mulligan { .. }) {
                    if let Some(prev) = score_idx.get(&(g, ply)) {
                        search_ref = json!({
                            "action": prev["reference_best"],
                            "action_json": prev["reference_best_json"],
                            "from": "score-gN",
                            "captured_loss": prev["captured_loss"],
                            "is_play_thestae": prev["reference_best"].as_str().map(|s| s.contains("play Thestae")).unwrap_or(false),
                            "is_evolve_thestae": prev["reference_best"].as_str().map(|s| s.contains("evolve Thestae")).unwrap_or(false),
                            "n_legal": prev["n_legal"],
                            "ms": prev["ref_ms"],
                        });
                    } else {
                        search_ref = search_one(&db, &st, &reference, seed, bot_n, threads, true);
                    }
                    if let Some(prev) = score_idx.get(&(g, ply)) {
                        if !prev["plain"].is_null() {
                            search_plain = json!({
                                "action": prev["plain"],
                                "action_json": prev["plain_json"],
                                "from": "score-plain",
                                "is_play_thestae": prev["plain"].as_str().map(|s| s.contains("play Thestae")).unwrap_or(false),
                                "is_evolve_thestae": prev["plain"].as_str().map(|s| s.contains("evolve Thestae")).unwrap_or(false),
                                "plain_loss": prev["plain_loss"],
                                "ms": prev["plain_ms"],
                            });
                        }
                    }
                    if search_plain.is_null() {
                        search_plain = search_one(&db, &st, &plain_spec, seed, bot_n, threads, false);
                    }
                    eprintln!(
                        "    cap={} ref={} plain={}",
                        describe_action(&db, &st, &strip_action_step(step)),
                        search_ref["action"],
                        search_plain["action"]
                    );
                }
                let mut snap = snap;
                snap["captured_open"] = json!(describe_action(&db, &st, &strip_action_step(step)));
                snap["reference"] = search_ref;
                snap["plain"] = search_plain;
                cur = Some((turn, snap, Vec::new(), ply, bot_n));
                last_turn = Some(turn);
            }
            if let Some((_, _, acts, _, _)) = cur.as_mut() {
                acts.push(describe_action(&db, &st, &strip_action_step(step)));
            }
            apply_step(&db, &mut st, step);
            if g == 1 && !leaf_done {
                let has_crest = st
                    .player(bot)
                    .crests
                    .iter()
                    .any(|c| c.id == THESTAE_CREST);
                if has_crest {
                    let abl = run_leaf_ablation(
                        &db,
                        &st,
                        bot,
                        &format!("G1 first crest after ply {ply} T{}", st.turn),
                    );
                    fs::write(
                        out_dir().join("thestae-leaf-g1.json"),
                        serde_json::to_string_pretty(&abl).unwrap(),
                    )
                    .unwrap();
                    eprintln!(
                        "  leaf G1 ply={ply} as_is={:.3} no_crest={:.3} (d={:.3}) deck+1/1={:.3} printed={:.3}",
                        abl["as_is"]["leaf"].as_f64().unwrap_or(0.0),
                        abl["no_crest"]["leaf"].as_f64().unwrap_or(0.0),
                        abl["crest_delta"].as_f64().unwrap_or(0.0),
                        abl["deck_plus_1_1"]["leaf"].as_f64().unwrap_or(0.0),
                        abl["deck_printed"]["leaf"].as_f64().unwrap_or(0.0)
                    );
                    leaf_done = true;
                }
            }
            bot_n += 1;
        }
        if let Some((t, snap, acts, start_ply, start_n)) = cur.take() {
            let mut row = snap;
            row["turn"] = json!(t);
            row["start_ply"] = json!(start_ply);
            row["bot_n"] = json!(start_n);
            row["bot_did"] = json!(acts);
            row["played_thestae"] = json!(acts.iter().any(|s| s.contains("play Thestae")));
            row["evolved_thestae"] = json!(acts
                .iter()
                .any(|s| s.contains("evolve Thestae") || s.contains("super-evolve Thestae")));
            turns.push(row);
        }
        let report = json!({
            "game": g,
            "file": path.file_name().unwrap().to_string_lossy(),
            "winner": cap.get("winner"),
            "bot_is_second": new_from_cap(&db, &cap).player(bot).is_second,
            "turns": turns,
        });
        fs::write(
            out_dir().join(format!("thestae-g{g}.json")),
            serde_json::to_string_pretty(&report).unwrap(),
        )
        .unwrap();
        reports.push(report);
    }
    fs::write(
        out_dir().join("thestae.json"),
        serde_json::to_string_pretty(&reports).unwrap(),
    )
    .unwrap();
}

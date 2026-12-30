//! Served quieter-race Full strength (brief X49): native = job (the wasm worker path).

use std::collections::BTreeSet;

use arena_engine::{
    apply, apply_neutral, builtin_order_v60, builtin_own_v6, builtin_policy_v3, builtin_value_v112,
    decode_engine_action, endpts_own_turn, from_neutral, kill_det, kill_roll, legal_actions,
    new_game, plans_look_world, play_game, policy_rng, rounds_look_world, world, AnyPolicy, CardId,
    First, GameConfig, GameRng, H0Job, JobStep, NeutralAction, OpeningHands, Phase, Pick, PickWhat,
    PlanCandExplain, PlayerId, Policy, WorldOutcome, BUILTIN_ENDPTS_V7_NAME, BUILTIN_HAND_V2_NAME,
    BUILTIN_MULLCARDS_V4_NAME, BUILTIN_ORDER_V60_NAME, BUILTIN_OWN_V6_NAME, BUILTIN_POLICY_V3_NAME,
    BUILTIN_QUICK_V8_NAME, BUILTIN_QUICK_V8_SPEC, BUILTIN_QUICK_V9_NAME, BUILTIN_QUICK_V9_SPEC,
    BUILTIN_VALUE_V112_NAME, H0,
};

mod common;
use common::decide::{native as decide_native, replay as replay_fixture};
use common::*;

const DEFAULT_STRONG: &str = "h0:nodes=8000,horizon=3,k=4,tkill=10000,tkroll=8,hbcheck=2000,fuseguard=1,okill=15,hbk=16,alloc=world,threads=8,lostrank=4000,order=h0-order-v60,oorder=h0-order-v60,oopen=1,ocut=1,onext=0,deal=block,net=h0-value-v112,mull=leaf,mulls=256,mullcards=h0-mullcards-v4,osteps=12,xrules=thestae1+pp4+keep1+combo3+cevo+shymmevo+corder+depths+depthsgo,endpts=h0-endpts-v7,hand=h0-hand-v2,plans=24,planw=4,planin=30,planoopen=3,planhres=1600,rounds=3,roundavg=4-4,roundw=32,roundp=24,roundin=30,roundshare=0.9/0.9/0.9/0.9/0.9,roundn0=8,roundbot=h0-quick-v9,beam=12,depth=10,roundown=0.4,planfirst=1,planbonus=1,planvar=3,planvarof=2,planbot=h0-quick-v8,roundline=1,planvarp=24,planvarin=60,rounddrop=0.02,roundeps=0.05,roundgrow=1,planrace=1,planpol=8,okcheck=32,endw=4096,endp=12,endcost=0.0002,endpk=8,endcap=5,endsd=27,endabs=4,endscreen=16,endearly=3,lostrace=1,trim=1,rsync=1,vardraw=1,drawfirst=1";
const DEFAULT_MAX: &str = "h0:nodes=8000,horizon=3,k=4,tkill=10000,tkroll=8,hbcheck=2000,fuseguard=1,okill=15,hbk=16,alloc=world,threads=8,lostrank=4000,order=h0-order-v60,oorder=h0-order-v60,oopen=1,ocut=1,onext=0,deal=block,net=h0-value-v112,mull=leaf,mulls=256,mullcards=h0-mullcards-v4,osteps=12,xrules=thestae1+pp4+keep1+combo3+cevo+shymmevo+corder+depths+depthsgo,endpts=h0-endpts-v7,hand=h0-hand-v2,plans=24,planw=4,planin=30,planoopen=3,planhres=1600,rounds=3,roundavg=4-4,roundw=96,roundp=24,roundin=30,roundshare=0.9/0.9/0.9/0.9/0.9,roundn0=8,roundbot=h0-quick-v9,beam=12,depth=10,roundown=0.4,planfirst=1,planbonus=1,planvar=3,planvarof=2,planbot=h0-quick-v8,roundline=1,planvarp=24,planvarin=60,rounddrop=0.02,roundeps=0.05,roundgrow=1,planrace=1,planpol=8,okcheck=32,endw=4096,endp=20,endcost=0.00005,endpk=8,endcap=5,endsd=27,endabs=4,endscreen=32,endearly=3,lostrace=1,trim=1,rsync=1,vardraw=1,drawfirst=1";
/// Fallback after dropping plan-follow keys (same string as `py/serve.py` `strip_bestof_keys`).
const STRIPPED_STRONG: &str = "h0:nodes=8000,horizon=3,k=4,tkill=10000,tkroll=8,hbcheck=2000,fuseguard=1,okill=15,hbk=16,alloc=world,threads=8,lostrank=4000,order=h0-order-v60,oorder=h0-order-v60,oopen=1,ocut=1,onext=0,deal=block,net=h0-value-v112,mull=leaf,mulls=256,mullcards=h0-mullcards-v4,osteps=12,xrules=thestae1+pp4+keep1+combo3+cevo+shymmevo+corder+depths+depthsgo,endpts=h0-endpts-v7,hand=h0-hand-v2,beam=12,depth=10,trim=1";
const DEFAULT_CHEAT: &str = "h0:nodes=64000,horizon=3,k=16,info=all,tkill=10000,tkroll=8,hbcheck=2000,fuseguard=1,okill=15,hbk=16,alloc=world,threads=8,lostrank=4000,order=h0-order-v60,oorder=h0-order-v60,oopen=1,ocut=1,onext=0,osteps=12,net=h0-value-v112";

fn parse_h0(spec: &str) -> H0 {
    match AnyPolicy::parse_spec(spec).unwrap_or_else(|e| panic!("{spec}: {e}")) {
        AnyPolicy::H0(h) => h,
        other => panic!("{spec} parsed as {other:?}"),
    }
}

fn round_trip(spec: &str) {
    let parsed = AnyPolicy::parse_spec(spec).unwrap_or_else(|e| panic!("{spec}: {e}"));
    let printed = parsed.spec();
    assert!(!printed.contains(".json"), "{spec} → {printed}");
    if spec.contains("roundown=") {
        assert!(printed.contains("roundown="), "{spec} → {printed}");
    } else {
        assert!(!printed.contains("roundown"), "{spec} → {printed}");
    }
    let again = AnyPolicy::parse_spec(&printed).unwrap_or_else(|e| panic!("{printed}: {e}"));
    assert_eq!(parsed, again, "{spec} → {printed}");
}

fn s11_stems() -> Vec<String> {
    let text =
        std::fs::read_to_string(repo_root().join("oracle/decks/POOLS.json")).expect("POOLS.json");
    let pools: serde_json::Value = serde_json::from_str(&text).expect("pools json");
    pools["s11"]
        .as_array()
        .expect("s11 pool")
        .iter()
        .map(|v| v.as_str().expect("stem").to_string())
        .collect()
}

fn patch_h0_keys(spec: &str, pairs: &[(&str, &str)]) -> String {
    let spec = spec.trim();
    assert!(spec.starts_with("h0:"), "{spec}");
    let mut parts: Vec<String> = spec[3..]
        .split(',')
        .map(|p| p.trim().to_string())
        .filter(|p| !p.is_empty())
        .collect();
    for &(key, val) in pairs {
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

fn spec_key<'a>(spec: &'a str, key: &str) -> &'a str {
    spec.split([',', ':'])
        .find(|p| p.starts_with(&format!("{key}=")))
        .map(|p| &p[key.len() + 1..])
        .unwrap_or_else(|| panic!("{key} in {spec}"))
}

fn cheap_served(spec: &str) -> String {
    patch_h0_keys(
        spec,
        &[
            ("nodes", "2000"),
            ("threads", "1"),
            ("roundw", "16"),
            ("plans", "8"),
            ("planw", "4"),
            ("planpol", "2"),
            ("endw", "16"),
            ("endp", "2"),
            ("endscreen", "4"),
            ("tkill", "0"),
            ("tkroll", "0"),
            ("hbcheck", "0"),
            ("hbk", "0"),
            ("okill", "0"),
            ("lostrank", "0"),
        ],
    )
}

fn expand_deck(counts: &std::collections::BTreeMap<String, u32>) -> Vec<CardId> {
    let mut ids = Vec::new();
    for (k, n) in counts {
        let id = CardId::parse(k).unwrap_or_else(|| panic!("id {k}"));
        for _ in 0..*n {
            ids.push(id);
        }
    }
    ids
}

fn replay_lost_but_won(db: &arena_engine::CardDb) -> arena_engine::State {
    let raw = std::fs::read_to_string(fixtures_dir().join("lost-but-won.json"))
        .expect("lost-but-won.json");
    let v: serde_json::Value = serde_json::from_str(&raw).expect("json");
    let first = if v["first"].as_str() == Some("b") {
        First::B
    } else {
        First::A
    };
    let deck_a: std::collections::BTreeMap<String, u32> =
        serde_json::from_value(v["deck_a"].clone()).expect("deck_a");
    let deck_b: std::collections::BTreeMap<String, u32> =
        serde_json::from_value(v["deck_b"].clone()).expect("deck_b");
    let hands_a: Vec<String> =
        serde_json::from_value(v["opening_hands"]["a"].clone()).expect("hand a");
    let hands_b: Vec<String> =
        serde_json::from_value(v["opening_hands"]["b"].clone()).expect("hand b");
    let mut st = new_game(
        db,
        GameConfig {
            seed: 0,
            deck_a: expand_deck(&deck_a),
            deck_b: expand_deck(&deck_b),
            first,
            opening_hands: Some(OpeningHands {
                a: hands_a.iter().map(|s| cid(s)).collect(),
                b: hands_b.iter().map(|s| cid(s)).collect(),
            }),
        },
    )
    .expect("new_game");
    let steps = v["steps"].as_array().expect("steps");
    for (i, step) in steps.iter().enumerate() {
        let arr = step.as_array().expect("step pair");
        let neu: NeutralAction =
            serde_json::from_value(arr[0].clone()).unwrap_or_else(|e| panic!("step {i}: {e}"));
        let picks: Vec<Pick> = serde_json::from_value(arr[1].clone())
            .unwrap_or_else(|e| panic!("step {i} picks: {e}"));
        st.rng = GameRng::scripted(picks, 0);
        apply_neutral(db, &mut st, &neu).unwrap_or_else(|e| panic!("step {i} apply: {e:?}"));
    }
    st
}

fn classify_lines(
    spec: &str,
    db: &arena_engine::CardDb,
    st: &arena_engine::State,
    seed: u64,
) -> (bool, bool, bool) {
    let legal = legal_actions(db, st);
    let mut h = parse_h0(spec);
    h.arm_explain();
    let _idx = h.choose(db, st, &legal, &mut policy_rng(seed));
    let lost = h.last_value().is_some_and(|v| v <= -70.0);
    let Some(rec) = h.take_explain() else {
        return (false, false, lost);
    };
    let Some(pe) = rec.plans else {
        return (false, false, lost);
    };
    let mut draws = false;
    let mut hits = false;
    for c in &pe.candidates {
        let mut x = st.clone();
        x.rng = GameRng::live(seed);
        for neu in &c.actions {
            let Some(a) = from_neutral(&x, neu) else {
                break;
            };
            x.picks.clear();
            if apply(db, &mut x, a).is_err() {
                break;
            }
            for p in &x.picks {
                match p.what {
                    PickWhat::Draw => draws = true,
                    PickWhat::RandomTarget
                    | PickWhat::RandomCard
                    | PickWhat::Coin
                    | PickWhat::RandomSplit
                    | PickWhat::RandomUnused
                    | PickWhat::Reanimate
                    | PickWhat::MultisetPick => hits = true,
                }
            }
        }
    }
    (draws, hits, lost)
}

fn cand_key(c: &PlanCandExplain) -> (Option<String>, Option<u32>, u32) {
    (c.src.clone(), c.round_mean.map(f32::to_bits), c.round_count)
}

fn drive_job_explain(
    spec: &str,
    db: &arena_engine::CardDb,
    st: &arena_engine::State,
    seed: u64,
    workers: u32,
) -> (usize, Option<f32>, Option<arena_engine::ExplainRecord>) {
    let (mut job, mut step) = H0Job::start(db, st, spec, seed).unwrap_or_else(|e| panic!("{e}"));
    job.arm_explain();
    loop {
        match step {
            JobStep::Done { index, value } => {
                let rec = job.take_explain();
                return (index as usize, value, rec);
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
                let mut outs: Vec<WorldOutcome> = Vec::with_capacity(budgets.len());
                let order: Vec<usize> = if workers > 1 {
                    let mut o: Vec<usize> = (0..budgets.len()).collect();
                    o.sort_by_key(|&i| (i % workers as usize, usize::MAX - i));
                    o
                } else {
                    (0..budgets.len()).collect()
                };
                let mut by_r = vec![None; budgets.len()];
                for r in order {
                    by_r[r] = Some(world(db, st, spec, seed, r, budgets[r]).expect("world"));
                }
                for slot in by_r {
                    outs.push(slot.expect("world r"));
                }
                step = job.finish(db, &outs).expect("finish");
            }
            JobStep::Tasks {
                plan_seed,
                plans,
                tasks,
                ..
            } => {
                let decoded: Vec<Vec<arena_engine::Action>> = plans
                    .iter()
                    .map(|p| {
                        p.iter()
                            .map(|s| decode_engine_action(s).expect("plan action"))
                            .collect()
                    })
                    .collect();
                let n = tasks.len();
                let mut values = vec![0.0f32; n];
                let mut order: Vec<usize> = (0..n).collect();
                if workers > 1 {
                    order.sort_by_key(|&i| (i % workers as usize, usize::MAX - i));
                }
                for i in order {
                    let t = &tasks[i];
                    let plan = &decoded[t.plan as usize];
                    values[i] = if t.stage >= 2 && t.stage % 2 == 0 {
                        rounds_look_world(spec, db, st, plan, plan_seed, t.world)
                            .expect("rounds look")
                    } else {
                        plans_look_world(spec, db, st, plan, plan_seed, t.world)
                            .expect("plans look")
                    };
                }
                step = job
                    .provide_tasks(db, &values, false)
                    .expect("provide_tasks");
            }
        }
    }
}

fn assert_native_equals_job(
    spec: &str,
    db: &arena_engine::CardDb,
    st: &arena_engine::State,
    seed: u64,
    label: &str,
) {
    let legal = legal_actions(db, st);
    let mut h = parse_h0(spec);
    h.arm_explain();
    let idx = h.choose(db, st, &legal, &mut policy_rng(seed));
    let v = h.last_value();
    let rec = h.take_explain().expect("native explain");
    let pe = rec.plans.expect("native plans");
    let (jidx, jv, jrec) = drive_job_explain(spec, db, st, seed, 1);
    assert_eq!(jidx, idx, "{label} action");
    assert_eq!(jv.map(f32::to_bits), v.map(f32::to_bits), "{label} value");
    let jpe = jrec.expect("job explain").plans.expect("job plans");
    if pe.candidates.len() != jpe.candidates.len() {
        panic!(
            "{label} n cands native={} {:?} job={} {:?}",
            pe.candidates.len(),
            pe.candidates.iter().map(cand_key).collect::<Vec<_>>(),
            jpe.candidates.len(),
            jpe.candidates.iter().map(cand_key).collect::<Vec<_>>(),
        );
    }
    for (i, (a, b)) in pe.candidates.iter().zip(jpe.candidates.iter()).enumerate() {
        assert_eq!(a.src, b.src, "{label} cand[{i}] src");
        assert_eq!(
            a.round_mean.map(f32::to_bits),
            b.round_mean.map(f32::to_bits),
            "{label} cand[{i}] round_mean"
        );
        assert_eq!(
            a.round_count, b.round_count,
            "{label} cand[{i}] round_count"
        );
        if a.end_mean.is_some() || b.end_mean.is_some() || a.end_count != 0 || b.end_count != 0 {
            assert_eq!(
                a.end_mean.map(f32::to_bits),
                b.end_mean.map(f32::to_bits),
                "{label} cand[{i}] end_mean"
            );
            assert_eq!(a.end_count, b.end_count, "{label} cand[{i}] end_count");
        }
    }
}

struct S11Pos {
    label: String,
    state: arena_engine::State,
    seed: u64,
    countdown_or_step: bool,
    fused_or_cost: bool,
}

fn board_countdown_or_step(st: &arena_engine::State) -> bool {
    for who in [PlayerId::A, PlayerId::B] {
        let p = st.player(who);
        if p.field
            .iter()
            .flatten()
            .any(|c| c.countdown.is_some() || c.sequence_index > 0)
        {
            return true;
        }
        if p.crests
            .iter()
            .any(|c| c.countdown.is_some() || c.sequence_index > 0)
        {
            return true;
        }
    }
    false
}

fn hand_fused_or_cost_changed(st: &arena_engine::State) -> bool {
    for who in [PlayerId::A, PlayerId::B] {
        if st
            .player(who)
            .hand
            .iter()
            .any(|c| c.card.0 != 0 && (c.flags.was_fused || c.cost != c.statics.printed_cost))
        {
            return true;
        }
    }
    false
}

fn collect_s11_positions(db: &arena_engine::CardDb, n: usize) -> Vec<S11Pos> {
    let stems = s11_stems();
    let decks: Vec<(String, Vec<CardId>)> = stems
        .iter()
        .map(|s| {
            (
                s.clone(),
                load_deck_file(repo_root().join(format!("oracle/decks/{s}.json"))),
            )
        })
        .collect();
    let mut out = Vec::new();
    let mut play = parse_h0("h0:nodes=40,threads=1,alloc=world");
    // Fusion / cost-changed hands show up later; cap per game so we see several pairings.
    let pairs = [
        (1usize, 4usize), // rune-spell vs dragon-fennie
        (8, 7),           // portal-fusion vs portal-puppet
        (2, 3),           // haven-elana vs abyss-vania
        (0, 7),
        (5, 8),
        (10, 13),
        (15, 18),
        (19, 21),
        (22, 6),
        (11, 16),
        (12, 17),
        (9, 14),
        (20, 23),
    ];
    for (pi, &(ia, ib)) in pairs.iter().enumerate() {
        if out.len() >= n {
            break;
        }
        let seed = 20_261_226 + pi as u64 * 97;
        let Ok(mut st) = new_game(
            db,
            GameConfig {
                seed,
                deck_a: decks[ia].1.clone(),
                deck_b: decks[ib].1.clone(),
                first: First::A,
                opening_hands: None,
            },
        ) else {
            continue;
        };
        let mut rng = policy_rng(seed);
        let mut steps = 0u32;
        let mut from_game = 0u32;
        while st.winner.is_none() && steps < 140 && out.len() < n {
            let legal = legal_actions(db, &st);
            if legal.is_empty() {
                break;
            }
            if !matches!(st.phase, Phase::Mulligan { .. }) && legal.len() >= 2 && from_game < 10 {
                let countdown_or_step = board_countdown_or_step(&st);
                let fused_or_cost = hand_fused_or_cost_changed(&st);
                if steps >= 24 || countdown_or_step || fused_or_cost {
                    out.push(S11Pos {
                        label: format!("{}-vs-{}@{}", decks[ia].0, decks[ib].0, steps),
                        state: st.clone(),
                        seed: seed.wrapping_add(u64::from(steps) * 17),
                        countdown_or_step,
                        fused_or_cost,
                    });
                    from_game += 1;
                }
            }
            let idx = play.choose(db, &st, &legal, &mut rng);
            if apply(db, &mut st, legal[idx].clone()).is_err() {
                break;
            }
            steps += 1;
        }
    }
    out
}

fn collect_early_s11_positions(db: &arena_engine::CardDb, n: usize) -> Vec<S11Pos> {
    let stems = s11_stems();
    let decks: Vec<(String, Vec<CardId>)> = stems
        .iter()
        .map(|s| {
            (
                s.clone(),
                load_deck_file(repo_root().join(format!("oracle/decks/{s}.json"))),
            )
        })
        .collect();
    let mut out = Vec::new();
    let mut play = parse_h0("h0:nodes=40,threads=1,alloc=world");
    let pairs = [(1usize, 4usize), (8, 7), (2, 3), (0, 7), (5, 8), (10, 13)];
    for (pi, &(ia, ib)) in pairs.iter().enumerate() {
        if out.len() >= n {
            break;
        }
        let seed = 20_261_228 + pi as u64 * 41;
        let Ok(mut st) = new_game(
            db,
            GameConfig {
                seed,
                deck_a: decks[ia].1.clone(),
                deck_b: decks[ib].1.clone(),
                first: First::A,
                opening_hands: None,
            },
        ) else {
            continue;
        };
        let mut rng = policy_rng(seed);
        let mut steps = 0u32;
        while st.winner.is_none() && steps < 80 && out.len() < n {
            let legal = legal_actions(db, &st);
            if legal.is_empty() {
                break;
            }
            let own = endpts_own_turn(&st, st.active);
            if !matches!(st.phase, Phase::Mulligan { .. })
                && legal.len() >= 2
                && (1..=3).contains(&own)
            {
                out.push(S11Pos {
                    label: format!("{}-vs-{}@t{}-{}", decks[ia].0, decks[ib].0, own, steps),
                    state: st.clone(),
                    seed: seed.wrapping_add(u64::from(steps) * 17),
                    countdown_or_step: board_countdown_or_step(&st),
                    fused_or_cost: hand_fused_or_cost_changed(&st),
                });
            }
            let idx = play.choose(db, &st, &legal, &mut rng);
            if apply(db, &mut st, legal[idx].clone()).is_err() {
                break;
            }
            steps += 1;
        }
    }
    out
}

fn lines_with_end_games(
    spec: &str,
    db: &arena_engine::CardDb,
    st: &arena_engine::State,
    seed: u64,
) -> u32 {
    let legal = legal_actions(db, st);
    let mut h = parse_h0(spec);
    h.arm_explain();
    let _ = h.choose(db, st, &legal, &mut policy_rng(seed));
    let pe = h.take_explain().expect("explain").plans.expect("plans");
    pe.candidates.iter().filter(|c| c.end_count > 0).count() as u32
}

#[test]
fn served_v113_strings_parse_builtins_only() {
    assert!(!DEFAULT_CHEAT.contains("roundown"));
    assert!(!DEFAULT_STRONG.contains("planadapt="));
    assert!(!DEFAULT_MAX.contains("planadapt="));
    assert!(DEFAULT_STRONG.contains("roundline=1"));
    assert!(DEFAULT_MAX.contains("roundline=1"));

    let strong = parse_h0(DEFAULT_STRONG);
    assert_eq!(strong.net_path.as_deref(), Some(BUILTIN_VALUE_V112_NAME));
    assert_eq!(strong.order_path.as_deref(), Some(BUILTIN_ORDER_V60_NAME));
    assert_eq!(
        strong.mullcards_path.as_deref(),
        Some(BUILTIN_MULLCARDS_V4_NAME)
    );
    assert_eq!(strong.endpts_path.as_deref(), Some(BUILTIN_ENDPTS_V7_NAME));
    assert_eq!(strong.hand_path.as_deref(), Some(BUILTIN_HAND_V2_NAME));
    assert_eq!(strong.roundbot_path.as_deref(), Some(BUILTIN_QUICK_V9_NAME));
    assert_eq!(strong.planbot_path.as_deref(), Some(BUILTIN_QUICK_V8_NAME));
    assert!(strong.lostrace);
    assert!(strong.trim);
    assert!(strong.rsync);
    assert_eq!(strong.determinizations, 4);
    assert_eq!(strong.node_cap, 8_000);
    assert_eq!(strong.plans, 24);
    assert_eq!(strong.planw, 4);
    assert_eq!(strong.planin, 30.0);
    assert_eq!(strong.rounds, 3);
    assert_eq!(strong.roundavg_from, 4);
    assert_eq!(strong.roundavg_to, 4);
    assert_eq!(strong.roundw, 32);
    assert_eq!(strong.endw, 4096);
    assert_eq!(strong.endp, 12);
    assert_eq!(strong.endpk, 8);
    assert_eq!(strong.endcap, 5);
    assert!((strong.endsd - 27.0).abs() < 1e-6);
    assert_eq!(
        strong.endabs,
        spec_key(DEFAULT_STRONG, "endabs").parse::<f32>().unwrap()
    );
    assert_eq!(
        strong.endscreen,
        spec_key(DEFAULT_STRONG, "endscreen")
            .parse::<u32>()
            .unwrap()
    );
    assert_eq!(
        strong.endearly,
        spec_key(DEFAULT_STRONG, "endearly").parse::<u32>().unwrap()
    );
    assert!((strong.endcost - 0.0002).abs() < 1e-6);
    assert_eq!(strong.roundp, 24);
    assert_eq!(strong.roundin, 30.0);
    assert!((strong.roundown - 0.4).abs() < 1e-6);
    assert_eq!(strong.beam, 12);
    assert_eq!(strong.depth, 10);
    assert!(!strong.planadapt);
    assert!(!strong.planadapt_chance);
    assert!(strong.roundline);
    assert!(strong.planfirst);
    assert!(strong.planbonus);
    assert_eq!(strong.planvar, 3);
    assert_eq!(strong.planvarof, 2);
    assert_eq!(strong.planvarp, 24);
    assert!((strong.planvarin - 60.0).abs() < 1e-6);
    assert!(strong.planrace);
    assert!(strong.vardraw);
    assert!(strong.drawfirst);
    assert_eq!(strong.planpol, 8);
    assert!((strong.rounddrop - 0.02).abs() < 1e-6);
    assert!((strong.roundeps - 0.05).abs() < 1e-6);
    assert!(strong.roundgrow);
    assert!(strong.endpts.is_some());
    assert!(strong.mullcards.is_some());
    assert!(strong.hand.is_some());
    let mut nested = strong.clone();
    let quick9 = nested.take_nested_roundbot().expect("roundbot");
    assert_eq!(quick9.node_cap, 1);
    assert_eq!(quick9.pnet_path.as_deref(), Some(BUILTIN_POLICY_V3_NAME));
    assert!(quick9.pnet.is_some());
    assert_eq!(quick9.tkill, 300);
    assert_eq!(quick9.tknear, 4);
    assert_eq!(quick9.psync, 2);
    let printed = AnyPolicy::H0(strong.clone()).spec();
    assert!(printed.contains(BUILTIN_VALUE_V112_NAME), "{printed}");
    assert!(printed.contains(BUILTIN_MULLCARDS_V4_NAME), "{printed}");
    assert!(printed.contains(BUILTIN_ENDPTS_V7_NAME), "{printed}");
    assert!(printed.contains(BUILTIN_HAND_V2_NAME), "{printed}");
    assert!(printed.contains(BUILTIN_QUICK_V9_NAME), "{printed}");
    assert!(printed.contains(BUILTIN_QUICK_V8_NAME), "{printed}");
    assert!(printed.contains("lostrace=1"), "{printed}");
    assert!(printed.contains("trim=1"), "{printed}");
    assert!(printed.contains("rsync=1"), "{printed}");
    assert!(printed.contains(BUILTIN_ORDER_V60_NAME), "{printed}");
    assert!(printed.contains("roundown=0.4"), "{printed}");
    assert!(printed.contains("roundline=1"), "{printed}");
    assert!(printed.contains("planrace=1"), "{printed}");
    assert!(printed.contains("vardraw=1"), "{printed}");
    assert!(printed.contains("drawfirst=1"), "{printed}");
    assert!(printed.contains("planpol=8"), "{printed}");
    assert!(printed.contains("okcheck=32"), "{printed}");
    assert!(printed.contains("planvar=3"), "{printed}");
    assert!(printed.contains("planvarof=2"), "{printed}");
    assert!(printed.contains("planvarin=60"), "{printed}");
    assert!(!printed.contains("planvarp="), "{printed}");
    assert!(printed.contains("endw=4096"), "{printed}");
    assert!(printed.contains("endcost=0.0002"), "{printed}");
    assert!(printed.contains("endpk=8"), "{printed}");
    assert!(printed.contains("roundavg=4-4"), "{printed}");
    assert!(printed.contains("endcap=5"), "{printed}");
    assert!(printed.contains("endsd=27"), "{printed}");
    assert!(printed.contains("rounds=3"), "{printed}");
    for key in ["endabs", "endscreen", "endearly"] {
        let part = format!("{key}={}", spec_key(DEFAULT_STRONG, key));
        assert!(printed.contains(&part), "{part} in {printed}");
    }
    assert!(!printed.contains("planadapt="), "{printed}");
    assert!(!printed.contains(".json"), "{printed}");
    assert_eq!(
        AnyPolicy::parse_spec(&printed).unwrap(),
        AnyPolicy::H0(strong)
    );

    let max = parse_h0(DEFAULT_MAX);
    assert_eq!(max.net_path.as_deref(), Some(BUILTIN_VALUE_V112_NAME));
    assert_eq!(max.hand_path.as_deref(), Some(BUILTIN_HAND_V2_NAME));
    assert_eq!(max.roundbot_path.as_deref(), Some(BUILTIN_QUICK_V9_NAME));
    assert_eq!(max.planbot_path.as_deref(), Some(BUILTIN_QUICK_V8_NAME));
    assert!(max.lostrace);
    assert!(max.trim);
    assert!(max.rsync);
    assert_eq!(max.determinizations, 4);
    assert_eq!(max.node_cap, 8_000);
    assert_eq!(max.rounds, 3);
    assert_eq!(max.roundavg_from, 4);
    assert_eq!(max.roundavg_to, 4);
    assert_eq!(max.roundw, 96);
    assert_eq!(max.roundp, 24);
    assert_eq!(max.plans, 24);
    assert_eq!(max.planin, 30.0);
    assert_eq!(max.roundin, 30.0);
    assert_eq!(max.beam, 12);
    assert_eq!(max.depth, 10);
    assert_eq!(max.endw, 4096);
    assert_eq!(max.endp, 20);
    assert_eq!(max.endpk, 8);
    assert_eq!(max.endcap, 5);
    assert_eq!(max.endscreen, 32);
    assert!((max.endsd - 27.0).abs() < 1e-6);
    assert_eq!(
        max.endabs,
        spec_key(DEFAULT_MAX, "endabs").parse::<f32>().unwrap()
    );
    assert_eq!(
        max.endscreen,
        spec_key(DEFAULT_MAX, "endscreen").parse::<u32>().unwrap()
    );
    assert_eq!(
        max.endearly,
        spec_key(DEFAULT_MAX, "endearly").parse::<u32>().unwrap()
    );
    assert!((max.endcost - 0.00005).abs() < 1e-8);
    assert_eq!(max.planpol, 8);
    assert!(max.planrace);
    assert!(max.vardraw);
    assert!(max.drawfirst);
    assert!((max.rounddrop - 0.02).abs() < 1e-6);
    assert!((max.roundeps - 0.05).abs() < 1e-6);
    assert!(max.roundgrow);
    assert!(!max.planadapt);
    assert!(!max.planadapt_chance);
    assert!(max.roundline);
    assert!(max.planfirst);
    assert_eq!(max.planvar, 3);
    assert_eq!(max.planvarof, 2);
    assert_eq!(max.planvarp, 24);
    assert!((max.planvarin - 60.0).abs() < 1e-6);
    let max_printed = AnyPolicy::H0(max.clone()).spec();
    assert!(max_printed.contains("roundline=1"), "{max_printed}");
    assert!(max_printed.contains(BUILTIN_QUICK_V9_NAME), "{max_printed}");
    assert!(max_printed.contains(BUILTIN_QUICK_V8_NAME), "{max_printed}");
    assert!(max_printed.contains("endw=4096"), "{max_printed}");
    assert!(max_printed.contains("endcost=0.00005"), "{max_printed}");
    assert!(max_printed.contains("roundavg=4-4"), "{max_printed}");
    assert!(max_printed.contains("endcap=5"), "{max_printed}");
    assert!(max_printed.contains("endsd=27"), "{max_printed}");
    assert!(max_printed.contains("roundw=96"), "{max_printed}");
    assert!(max_printed.contains("endscreen=32"), "{max_printed}");
    assert!(max_printed.contains("lostrace=1"), "{max_printed}");
    assert!(max_printed.contains("trim=1"), "{max_printed}");
    assert!(max_printed.contains("rsync=1"), "{max_printed}");
    assert!(max_printed.contains("vardraw=1"), "{max_printed}");
    assert!(max_printed.contains("drawfirst=1"), "{max_printed}");
    assert!(!max_printed.contains("planadapt="), "{max_printed}");
    assert!(max_printed.contains("endpk=8"), "{max_printed}");
    for key in ["endabs", "endscreen", "endearly"] {
        let part = format!("{key}={}", spec_key(DEFAULT_MAX, key));
        assert!(max_printed.contains(&part), "{part} in {max_printed}");
    }
    assert!(!max_printed.contains("roundk="), "{max_printed}");
    assert_eq!(
        AnyPolicy::parse_spec(&max_printed).unwrap(),
        AnyPolicy::H0(max)
    );

    let stripped = parse_h0(STRIPPED_STRONG);
    assert_eq!(stripped.plans, 0);
    assert!(!stripped.vardraw);
    assert!(!stripped.drawfirst);
    assert!(stripped.trim);
    assert_eq!(
        AnyPolicy::parse_spec(&AnyPolicy::H0(stripped.clone()).spec()).unwrap(),
        AnyPolicy::H0(stripped)
    );

    let cheat = parse_h0(DEFAULT_CHEAT);
    assert_eq!(cheat.net_path.as_deref(), Some(BUILTIN_VALUE_V112_NAME));
    assert_eq!(cheat.order_path.as_deref(), Some(BUILTIN_ORDER_V60_NAME));

    let quick8 = parse_h0(BUILTIN_QUICK_V8_SPEC);
    assert_eq!(quick8.net_path.as_deref(), Some(BUILTIN_VALUE_V112_NAME));
    assert_eq!(quick8.node_cap, 1);
    assert_eq!(quick8.beam, 2);
    assert_eq!(quick8.pnet_path.as_deref(), Some(BUILTIN_POLICY_V3_NAME));
    assert!(quick8.pnet.is_some());
    assert_eq!(quick8.tkill, 300);
    assert_eq!(quick8.tknear, 4);
    assert_eq!(quick8.hand_path.as_deref(), Some(BUILTIN_HAND_V2_NAME));
    let named8 = parse_h0(&format!(
        "h0:alloc=world,plans=16,rounds=2,roundbot={BUILTIN_QUICK_V8_NAME}"
    ));
    assert_eq!(named8.roundbot_path.as_deref(), Some(BUILTIN_QUICK_V8_NAME));
    let quick9 = parse_h0(BUILTIN_QUICK_V9_SPEC);
    assert_eq!(quick9.psync, 2);
    assert_eq!(quick9.pnet_path.as_deref(), Some(BUILTIN_POLICY_V3_NAME));
    let named9 = parse_h0(&format!(
        "h0:alloc=world,plans=16,rounds=2,roundbot={BUILTIN_QUICK_V9_NAME}"
    ));
    assert_eq!(named9.roundbot_path.as_deref(), Some(BUILTIN_QUICK_V9_NAME));

    let own = parse_h0(&format!("h0:net={BUILTIN_OWN_V6_NAME}"));
    assert_eq!(own.net_path.as_deref(), Some(BUILTIN_OWN_V6_NAME));

    for spec in [
        DEFAULT_STRONG,
        DEFAULT_MAX,
        DEFAULT_CHEAT,
        BUILTIN_QUICK_V8_SPEC,
        BUILTIN_QUICK_V9_SPEC,
        "h0:net=h0-value-v112",
        "h0:net=h0-own-v6",
        "h0:net=h0-value-v112,endpts=h0-endpts-v7",
        "h0:mull=leaf,mullcards=h0-mullcards-v4",
        "h0:hand=h0-hand-v2",
        "h0:order=h0-order-v60",
        "h0:k=1,pnet=h0-policy-v3,endpts=h0-endpts-quick-v6",
    ] {
        round_trip(spec);
    }
}

#[test]
fn s11_reachable_names_are_in_v112_nets() {
    let db = load_db();
    let stems = s11_stems();
    let mut ids = BTreeSet::new();
    for stem in &stems {
        let deck = load_deck_file(repo_root().join(format!("oracle/decks/{stem}.json")));
        for id in deck {
            ids.insert(id);
            for extra in arena_engine::support::named_reachable(&db, id) {
                ids.insert(extra);
            }
        }
    }
    assert!(!ids.is_empty(), "s11 decks must name cards");
    let value = builtin_value_v112();
    let own = builtin_own_v6();
    let policy = builtin_policy_v3();
    let order = builtin_order_v60();
    let nets = [
        ("h0-value-v112", value.vocab_ids()),
        ("h0-own-v6", own.vocab_ids()),
        ("h0-policy-v3", policy.vocab_ids()),
        ("h0-order-v60", order.vocab_ids()),
    ];
    let mut missing: Vec<String> = Vec::new();
    for (name, vocab) in nets {
        let set: BTreeSet<u32> = vocab.iter().copied().collect();
        for id in &ids {
            if !set.contains(&id.0) {
                missing.push(format!("{name} lacks {}", id.as_str()));
            }
        }
    }
    if !missing.is_empty() {
        missing.sort();
        panic!(
            "{} s11-reachable ids missing from set-11 nets:\n{}",
            missing.len(),
            missing.join("\n")
        );
    }
}

#[test]
#[cfg_attr(debug_assertions, ignore = "release: cheap Full native = job on s11")]
fn served_v113_native_job_agree() {
    let db = load_db();
    let mut cases = collect_s11_positions(&db, 80);
    cases.sort_by_key(|c| (!c.countdown_or_step, !c.fused_or_cost));
    assert!(
        cases.len() >= 10,
        "need 10 s11 positions, got {}",
        cases.len()
    );
    assert!(
        cases.iter().any(|c| c.state.turn > 3),
        "need a position after the third turn"
    );
    let spec = cheap_served(DEFAULT_STRONG);
    assert!(spec.contains("net=h0-value-v112"));
    assert!(spec.contains("roundbot=h0-quick-v9"));
    assert!(spec.contains("lostrace=1"));
    assert!(spec.contains("trim=1"));
    assert!(spec.contains("rsync=1"));
    assert!(spec.contains("threads=1"));
    assert_eq!(spec_key(&spec, "endscreen"), "4");
    assert_eq!(spec_key(&spec, "endw"), "16");
    let early = collect_early_s11_positions(&db, 8);
    assert!(
        early.len() >= 3,
        "need 3 early (turns 1–3) s11 positions, got {}",
        early.len()
    );
    let mut n_multi_end = 0u32;
    for case in early.iter().take(6) {
        let own = endpts_own_turn(&case.state, case.state.active);
        assert!((1..=3).contains(&own), "{} own_turn {own}", case.label);
        assert_native_equals_job(&spec, &db, &case.state, case.seed, &case.label);
        if lines_with_end_games(&spec, &db, &case.state, case.seed) > 2 {
            n_multi_end += 1;
        }
    }
    assert!(
        n_multi_end >= 1,
        "need a turn-1–3 position where more than two lines have games to the end"
    );
    let spec_off = spec.replace(",drawfirst=1", "");
    let mut n_drawfirst = 0u32;
    for (file, seed) in [("draw-naptime.json", 0u64), ("draw-amulet.json", 0)] {
        let st = replay_fixture(&db, file);
        assert_eq!(st.turn, 3, "{file}");
        let (_, _, late, _) = decide_native(&db, &st, &spec_off, seed);
        let (_, _, early, _) = decide_native(&db, &st, &spec, seed);
        if late != early {
            n_drawfirst += 1;
        }
        assert_native_equals_job(&spec, &db, &st, seed, file);
    }
    assert!(
        n_drawfirst >= 1,
        "need a position where drawfirst changes the line, got {n_drawfirst}"
    );
    let mut n_draw = 0u32;
    let mut n_hit = 0u32;
    let mut n_lost = 0u32;
    let mut used = 0usize;
    for case in cases.iter() {
        if used >= 10 && n_draw >= 3 && n_hit >= 2 && n_lost >= 1 {
            break;
        }
        if used >= 16 {
            break;
        }
        let (draws, hits, lost) = classify_lines(&spec, &db, &case.state, case.seed);
        if draws {
            n_draw += 1;
        }
        if hits {
            n_hit += 1;
        }
        if lost {
            n_lost += 1;
        }
        assert_native_equals_job(&spec, &db, &case.state, case.seed, &case.label);
        used += 1;
    }
    assert!(used >= 10, "need 10 positions, ran {used}");
    if n_lost == 0 {
        let lost = replay_lost_but_won(&db);
        assert_native_equals_job(&spec, &db, &lost, 0, "lost-but-won");
        n_lost = 1;
    }
    assert!(n_draw >= 3, "need 3 draw-card lines, got {n_draw}");
    assert!(n_hit >= 2, "need 2 random-hit lines, got {n_hit}");
    assert!(n_lost >= 1, "need 1 lost-search position, got {n_lost}");
}

fn play_served_game(a_stem: &str, b_stem: &str, seed: u64) {
    let db = load_db();
    let a_deck = load_deck_file(repo_root().join(format!("oracle/decks/{a_stem}.json")));
    let b_deck = load_deck_file(repo_root().join(format!("oracle/decks/{b_stem}.json")));
    let mut state = new_game(
        &db,
        GameConfig {
            seed,
            deck_a: a_deck,
            deck_b: b_deck,
            first: First::A,
            opening_hands: None,
        },
    )
    .expect("new_game");
    let spec = cheap_served(&DEFAULT_STRONG.replace("threads=8", "threads=1"));
    let mut a = parse_h0(&spec);
    let mut b = parse_h0(&spec);
    let _ = play_game(&db, &mut state, &mut a, &mut b, &mut policy_rng(seed));
}

/// Full served search on one s11 pairing. Ignored in the usual suites.
#[test]
#[ignore]
fn served_v113_s11_rune_dragon_threads_1() {
    play_served_game("s11-rune-spell", "s11-dragon-fennie", 12);
}

#[test]
#[ignore]
fn served_v113_s11_portal_sword_threads_1() {
    play_served_game("s11-portal-puppet", "s11-sword-enhance", 11);
}

#[test]
#[ignore]
fn served_v113_s11_haven_abyss_threads_1() {
    play_served_game("s11-haven-elana", "s11-abyss-vania", 13);
}

//! Served set-11 tables: nets parse by name; s11 lists in mullcards-v4.

use std::collections::BTreeSet;

use arena_engine::{
    apply, builtin_mullcards_v3, builtin_mullcards_v4, builtin_order_v60, builtin_own_v4,
    builtin_policy_v2, builtin_value_v110, deck_fingerprint_player, decode_engine_action, kill_det,
    kill_roll, legal_actions, new_game, plans_look_world, play_game, policy_rng, rounds_look_world,
    world, AnyPolicy, CardId, First, GameConfig, H0Job, JobStep, MullCardsTerms, Phase,
    PlanCandExplain, PlayerId, Policy, WorldOutcome, BUILTIN_ENDPTS_V5_NAME, BUILTIN_HAND_V2_NAME,
    BUILTIN_MULLCARDS_V4_NAME, BUILTIN_ORDER_V60_NAME, BUILTIN_OWN_V4_NAME, BUILTIN_POLICY_V2_NAME,
    BUILTIN_QUICK_V6_NAME, BUILTIN_QUICK_V6_SPEC, BUILTIN_VALUE_V110_NAME, H0,
};

mod common;
use common::*;

const DEFAULT_STRONG: &str = "h0:nodes=8000,horizon=3,k=4,tkill=10000,tkroll=8,hbcheck=2000,fuseguard=1,okill=15,hbk=16,alloc=world,threads=8,lostrank=4000,order=h0-order-v60,oorder=h0-order-v60,oopen=1,ocut=1,onext=0,deal=block,net=h0-value-v110,mull=leaf,mulls=256,mullcards=h0-mullcards-v4,osteps=12,xrules=thestae1+pp4+keep1+combo3,endpts=h0-endpts-v5,hand=h0-hand-v2,plans=24,planw=4,planin=30,planoopen=3,planhres=1600,rounds=2,roundw=32,roundp=24,roundin=30,roundshare=0.9/0.9/0.9/0.9/0.9,roundn0=8,roundbot=h0-quick-v6,beam=12,depth=10,roundown=0.4,planfirst=1,planbonus=1,planvar=1,planbot=h0-quick-v6,roundline=1,planvarp=8,rounddrop=0.02,roundeps=0.05,roundgrow=1,planrace=1,planpol=8,okcheck=32,endw=1024,endp=12,endcost=0.001,endpk=4";
const DEFAULT_MAX: &str = "h0:nodes=64000,horizon=3,k=4,tkill=10000,tkroll=8,hbcheck=2000,fuseguard=1,okill=15,hbk=16,alloc=world,threads=8,lostrank=4000,order=h0-order-v60,oorder=h0-order-v60,oopen=1,ocut=1,onext=0,deal=block,net=h0-value-v110,mull=leaf,mulls=256,mullcards=h0-mullcards-v4,osteps=12,xrules=thestae1+pp4+keep1+combo3,endpts=h0-endpts-v5,hand=h0-hand-v2,plans=24,planw=4,planin=40,planoopen=3,planhres=1600,rounds=2,roundw=32,roundp=32,roundin=40,roundshare=0.9/0.9/0.9/0.9/0.9,roundn0=8,roundbot=h0-quick-v6,beam=12,depth=10,roundown=0.4,planfirst=1,planbonus=1,planvar=1,planbot=h0-quick-v6,roundline=1,planvarp=8,rounddrop=0.01,roundeps=0.02,roundgrow=1,planrace=1,planpol=8,endw=1024,endp=16,okcheck=32,endcost=0.001,endpk=4";
const DEFAULT_CHEAT: &str = "h0:nodes=64000,horizon=3,k=16,info=all,tkill=10000,tkroll=8,hbcheck=2000,fuseguard=1,okill=15,hbk=16,alloc=world,threads=8,lostrank=4000,order=h0-order-v60,oorder=h0-order-v60,oopen=1,ocut=1,onext=0,osteps=12,net=h0-value-v110";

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

fn all_masks() -> Vec<[bool; 4]> {
    (0..16u8)
        .map(|u| {
            let mut m = [false; 4];
            for (i, bit) in m.iter_mut().enumerate() {
                *bit = (u & (1 << i)) != 0;
            }
            m
        })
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
            ("tkill", "0"),
            ("tkroll", "0"),
            ("hbcheck", "0"),
            ("hbk", "0"),
            ("okill", "0"),
            ("lostrank", "0"),
        ],
    )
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
    let pairs = [
        (0usize, 7usize),
        (1, 4),
        (2, 3),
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
        while st.winner.is_none() && steps < 80 && out.len() < n {
            let legal = legal_actions(db, &st);
            if legal.is_empty() {
                break;
            }
            if !matches!(st.phase, Phase::Mulligan { .. }) && legal.len() >= 2 {
                out.push(S11Pos {
                    label: format!("{}-vs-{}@{}", decks[ia].0, decks[ib].0, steps),
                    state: st.clone(),
                    seed: seed.wrapping_add(u64::from(steps) * 17),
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

#[test]
fn served_v110_strings_parse_builtins_only() {
    assert!(!DEFAULT_CHEAT.contains("roundown"));
    assert!(!DEFAULT_STRONG.contains("planadapt="));
    assert!(!DEFAULT_MAX.contains("planadapt="));
    assert!(DEFAULT_STRONG.contains("roundline=1"));
    assert!(DEFAULT_MAX.contains("roundline=1"));

    let strong = parse_h0(DEFAULT_STRONG);
    assert_eq!(strong.net_path.as_deref(), Some(BUILTIN_VALUE_V110_NAME));
    assert_eq!(strong.order_path.as_deref(), Some(BUILTIN_ORDER_V60_NAME));
    assert_eq!(
        strong.mullcards_path.as_deref(),
        Some(BUILTIN_MULLCARDS_V4_NAME)
    );
    assert_eq!(strong.endpts_path.as_deref(), Some(BUILTIN_ENDPTS_V5_NAME));
    assert_eq!(strong.hand_path.as_deref(), Some(BUILTIN_HAND_V2_NAME));
    assert_eq!(strong.roundbot_path.as_deref(), Some(BUILTIN_QUICK_V6_NAME));
    assert_eq!(strong.planbot_path.as_deref(), Some(BUILTIN_QUICK_V6_NAME));
    assert_eq!(strong.determinizations, 4);
    assert_eq!(strong.node_cap, 8_000);
    assert_eq!(strong.plans, 24);
    assert_eq!(strong.planw, 4);
    assert_eq!(strong.planin, 30.0);
    assert_eq!(strong.roundw, 32);
    assert_eq!(strong.endw, 1024);
    assert_eq!(strong.endp, 12);
    assert_eq!(strong.endpk, 4);
    assert!((strong.endcost - 0.001).abs() < 1e-6);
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
    assert_eq!(strong.planvar, 1);
    assert_eq!(strong.planvarp, 8);
    assert!(strong.planrace);
    assert_eq!(strong.planpol, 8);
    assert!((strong.rounddrop - 0.02).abs() < 1e-6);
    assert!((strong.roundeps - 0.05).abs() < 1e-6);
    assert!(strong.roundgrow);
    assert!(strong.endpts.is_some());
    assert!(strong.mullcards.is_some());
    assert!(strong.hand.is_some());
    let mut nested = strong.clone();
    let quick6 = nested.take_nested_roundbot().expect("roundbot");
    assert_eq!(quick6.node_cap, 1);
    assert_eq!(quick6.pnet_path.as_deref(), Some(BUILTIN_POLICY_V2_NAME));
    assert!(quick6.pnet.is_some());
    assert_eq!(quick6.tkill, 300);
    assert_eq!(quick6.tknear, 4);
    let printed = AnyPolicy::H0(strong.clone()).spec();
    assert!(printed.contains(BUILTIN_VALUE_V110_NAME), "{printed}");
    assert!(printed.contains(BUILTIN_MULLCARDS_V4_NAME), "{printed}");
    assert!(printed.contains(BUILTIN_ENDPTS_V5_NAME), "{printed}");
    assert!(printed.contains(BUILTIN_HAND_V2_NAME), "{printed}");
    assert!(printed.contains(BUILTIN_QUICK_V6_NAME), "{printed}");
    assert!(printed.contains(BUILTIN_ORDER_V60_NAME), "{printed}");
    assert!(printed.contains("roundown=0.4"), "{printed}");
    assert!(printed.contains("roundline=1"), "{printed}");
    assert!(printed.contains("planrace=1"), "{printed}");
    assert!(printed.contains("planpol=8"), "{printed}");
    assert!(printed.contains("okcheck=32"), "{printed}");
    assert!(printed.contains("endw=1024"), "{printed}");
    assert!(printed.contains("endcost=0.001"), "{printed}");
    assert!(printed.contains("endpk=4"), "{printed}");
    assert!(!printed.contains("planadapt="), "{printed}");
    assert!(!printed.contains(".json"), "{printed}");
    assert_eq!(
        AnyPolicy::parse_spec(&printed).unwrap(),
        AnyPolicy::H0(strong)
    );

    let max = parse_h0(DEFAULT_MAX);
    assert_eq!(max.net_path.as_deref(), Some(BUILTIN_VALUE_V110_NAME));
    assert_eq!(max.hand_path.as_deref(), Some(BUILTIN_HAND_V2_NAME));
    assert_eq!(max.roundbot_path.as_deref(), Some(BUILTIN_QUICK_V6_NAME));
    assert_eq!(max.planbot_path.as_deref(), Some(BUILTIN_QUICK_V6_NAME));
    assert_eq!(max.determinizations, 4);
    assert_eq!(max.node_cap, 64_000);
    assert_eq!(max.roundw, 32);
    assert_eq!(max.roundp, 32);
    assert_eq!(max.plans, 24);
    assert_eq!(max.planin, 40.0);
    assert_eq!(max.roundin, 40.0);
    assert_eq!(max.beam, 12);
    assert_eq!(max.depth, 10);
    assert_eq!(max.endw, 1024);
    assert_eq!(max.endp, 16);
    assert_eq!(max.endpk, 4);
    assert!((max.endcost - 0.001).abs() < 1e-6);
    assert_eq!(max.planpol, 8);
    assert!(max.planrace);
    assert!((max.rounddrop - 0.01).abs() < 1e-6);
    assert!((max.roundeps - 0.02).abs() < 1e-6);
    assert!(max.roundgrow);
    assert!(!max.planadapt);
    assert!(!max.planadapt_chance);
    assert!(max.roundline);
    assert!(max.planfirst);
    assert_eq!(max.planvar, 1);
    let max_printed = AnyPolicy::H0(max.clone()).spec();
    assert!(max_printed.contains("roundline=1"), "{max_printed}");
    assert!(max_printed.contains(BUILTIN_QUICK_V6_NAME), "{max_printed}");
    assert!(max_printed.contains("endw=1024"), "{max_printed}");
    assert!(max_printed.contains("endcost=0.001"), "{max_printed}");
    assert!(!max_printed.contains("planadapt="), "{max_printed}");
    assert!(max_printed.contains("endpk=4"), "{max_printed}");
    assert!(!max_printed.contains("roundk="), "{max_printed}");
    assert_eq!(
        AnyPolicy::parse_spec(&max_printed).unwrap(),
        AnyPolicy::H0(max)
    );

    let cheat = parse_h0(DEFAULT_CHEAT);
    assert_eq!(cheat.net_path.as_deref(), Some(BUILTIN_VALUE_V110_NAME));
    assert_eq!(cheat.order_path.as_deref(), Some(BUILTIN_ORDER_V60_NAME));

    let quick6 = parse_h0(BUILTIN_QUICK_V6_SPEC);
    assert_eq!(quick6.net_path.as_deref(), Some(BUILTIN_VALUE_V110_NAME));
    assert_eq!(quick6.node_cap, 1);
    assert_eq!(quick6.beam, 2);
    assert_eq!(quick6.pnet_path.as_deref(), Some(BUILTIN_POLICY_V2_NAME));
    assert!(quick6.pnet.is_some());
    assert_eq!(quick6.tkill, 300);
    assert_eq!(quick6.tknear, 4);
    assert_eq!(quick6.hand_path.as_deref(), Some(BUILTIN_HAND_V2_NAME));
    let named6 = parse_h0(&format!(
        "h0:alloc=world,plans=16,rounds=2,roundbot={BUILTIN_QUICK_V6_NAME}"
    ));
    assert_eq!(named6.roundbot_path.as_deref(), Some(BUILTIN_QUICK_V6_NAME));

    let own = parse_h0(&format!("h0:net={BUILTIN_OWN_V4_NAME}"));
    assert_eq!(own.net_path.as_deref(), Some(BUILTIN_OWN_V4_NAME));

    for spec in [
        DEFAULT_STRONG,
        DEFAULT_MAX,
        DEFAULT_CHEAT,
        BUILTIN_QUICK_V6_SPEC,
        "h0:net=h0-value-v110",
        "h0:net=h0-own-v4",
        "h0:net=h0-value-v110,endpts=h0-endpts-v5",
        "h0:mull=leaf,mullcards=h0-mullcards-v4",
        "h0:hand=h0-hand-v2",
        "h0:order=h0-order-v60",
        "h0:k=1,pnet=h0-policy-v2,endpts=h0-endpts-quick-v4",
    ] {
        round_trip(spec);
    }
}

#[test]
fn s11_lists_score_in_mullcards_v4_not_v3() {
    let db = load_db();
    let stems = s11_stems();
    assert_eq!(stems.len(), 24, "set 11 menu");
    let m3 = builtin_mullcards_v3();
    let m4 = builtin_mullcards_v4();
    let masks = all_masks();
    let opp = load_deck_file(repo_root().join("oracle/decks/s11-portal-puppet.json"));

    for (i, stem) in stems.iter().enumerate() {
        let a = load_deck_file(repo_root().join(format!("oracle/decks/{stem}.json")));
        let mut scored = false;
        for seed in 1u64..40 {
            let Ok(st) = new_game(
                &db,
                GameConfig {
                    seed: 4000 + i as u64 * 40 + seed,
                    deck_a: a.clone(),
                    deck_b: opp.clone(),
                    first: First::A,
                    opening_hands: None,
                },
            ) else {
                continue;
            };
            let me = st.player(PlayerId::A);
            let dealt: Vec<CardId> = me.hand.iter().take(4).map(|c| c.card).collect();
            if dealt.len() != 4 {
                continue;
            }
            let own_fp = deck_fingerprint_player(me);
            let opp_fp = deck_fingerprint_player(st.player(PlayerId::B));
            assert!(
                m3.score_masks(
                    &own_fp,
                    Some(&opp_fp),
                    true,
                    &dealt,
                    &masks,
                    MullCardsTerms::ALL,
                )
                .is_none(),
                "{stem} must be unknown to mullcards-v3"
            );
            assert!(
                m4.score_masks(
                    &own_fp,
                    Some(&opp_fp),
                    true,
                    &dealt,
                    &masks,
                    MullCardsTerms::ALL,
                )
                .is_some(),
                "{stem} must score in mullcards-v4"
            );
            scored = true;
            break;
        }
        assert!(scored, "{stem}: never dealt a 4-card opening");
    }
}

#[test]
fn s11_reachable_names_are_in_set11_nets() {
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
    let value = builtin_value_v110();
    let own = builtin_own_v4();
    let policy = builtin_policy_v2();
    let order = builtin_order_v60();
    let nets = [
        ("h0-value-v110", value.vocab_ids()),
        ("h0-own-v4", own.vocab_ids()),
        ("h0-policy-v2", policy.vocab_ids()),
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
fn served_strong_s11_native_job_agree() {
    let db = load_db();
    let cases = collect_s11_positions(&db, 10);
    assert!(
        cases.len() >= 10,
        "need 10 s11 positions, got {}",
        cases.len()
    );
    let spec = cheap_served(DEFAULT_STRONG);
    assert!(spec.contains("net=h0-value-v110"));
    assert!(spec.contains("roundbot=h0-quick-v6"));
    assert!(spec.contains("threads=1"));
    for case in cases.iter().take(10) {
        assert_native_equals_job(&spec, &db, &case.state, case.seed, &case.label);
    }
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
    let spec = DEFAULT_STRONG.replace("threads=8", "threads=1");
    let mut a = parse_h0(&spec);
    let mut b = parse_h0(&spec);
    let _ = play_game(&db, &mut state, &mut a, &mut b, &mut policy_rng(seed));
}

/// Full served search on one s11 pairing. Ignored in the usual suites.
#[test]
#[ignore]
fn served_strong_s11_sword_portal_threads_1() {
    play_served_game("s11-sword-enhance", "s11-portal-puppet", 11);
}

#[test]
#[ignore]
fn served_strong_s11_rune_dragon_threads_1() {
    play_served_game("s11-rune-spell", "s11-dragon-fennie", 12);
}

#[test]
#[ignore]
fn served_strong_s11_haven_abyss_threads_1() {
    play_served_game("s11-haven-elana", "s11-abyss-vania", 13);
}

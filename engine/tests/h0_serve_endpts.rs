//! Served `endpts=h0-endpts-v4`: built-in table with a mixture; name equals path.

use arena_engine::{
    apply, builtin_endpts_v4, legal_actions, new_game, policy_rng, AnyPolicy, CardId, First,
    GameConfig, H0Job, JobStep, KillDetOutcome, KillRollOutcome, Phase, Policy, WorldOutcome,
    BUILTIN_ENDPTS_V4_NAME, H0,
};

mod common;
use common::*;

const DEFAULT_STRONG: &str = "h0:nodes=8000,horizon=3,k=4,tkill=10000,tkroll=8,hbcheck=2000,fuseguard=1,okill=15,hbk=16,alloc=world,threads=8,lostrank=4000,order=h0-order-v59,oorder=h0-order-v59,oopen=1,ocut=1,onext=0,deal=block,net=h0-value-v108,mull=leaf,mulls=256,mullcards=h0-mullcards-v3,osteps=12,xrules=thestae1+pp4+keep1+combo3,endpts=h0-endpts-v4,hand=h0-hand-v2,plans=24,planw=4,planin=30,planoopen=3,planhres=1600,rounds=2,roundw=32,roundp=24,roundin=30,roundshare=0.9/0.9/0.9/0.9/0.9,roundn0=8,roundbot=h0-quick-v5,beam=12,depth=10,roundown=0.4,planadapt=2,planfirst=1,planbonus=1,planvar=1,planbot=h0-quick-v5,roundline=1,planvarp=8,rounddrop=0.02,roundeps=0.05,roundgrow=1,planrace=1,planpol=8,okcheck=32,endw=2048,endp=12,endcost=0.0005,endpk=4";
const DEFAULT_MAX: &str = "h0:nodes=64000,horizon=3,k=4,tkill=10000,tkroll=8,hbcheck=2000,fuseguard=1,okill=15,hbk=16,alloc=world,threads=8,lostrank=4000,order=h0-order-v59,oorder=h0-order-v59,oopen=1,ocut=1,onext=0,deal=block,net=h0-value-v108,mull=leaf,mulls=256,mullcards=h0-mullcards-v3,osteps=12,xrules=thestae1+pp4+keep1+combo3,endpts=h0-endpts-v4,hand=h0-hand-v2,plans=24,planw=4,planin=40,planoopen=3,planhres=1600,rounds=2,roundw=32,roundp=32,roundin=40,roundshare=0.9/0.9/0.9/0.9/0.9,roundn0=8,roundbot=h0-quick-v5,beam=12,depth=10,roundown=0.4,planadapt=2,planfirst=1,planbonus=1,planvar=1,planbot=h0-quick-v5,roundline=1,planvarp=8,rounddrop=0.01,roundeps=0.02,roundgrow=1,planrace=1,planpol=8,endw=4096,endp=16,okcheck=32,endcost=0.0003,endpk=4";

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

fn drop_follow_and_hand(spec: &str) -> String {
    let spec = spec.trim();
    assert!(spec.starts_with("h0:"), "{spec}");
    let parts: Vec<String> = spec[3..]
        .split(',')
        .map(|p| p.trim().to_string())
        .filter(|p| {
            let key = p.split('=').next().unwrap_or("");
            !key.starts_with("plan")
                && !key.starts_with("round")
                && !key.starts_with("bestof")
                && key != "okcheck"
                && key != "oknodes"
                && key != "oknear"
                && key != "hand"
                && key != "endw"
                && key != "endp"
                && key != "endcost"
                && key != "endsys"
                && key != "endsd"
                && key != "endnodes"
                && key != "endcap"
                && key != "endpk"
                && !p.is_empty()
        })
        .collect();
    format!("h0:{}", parts.join(","))
}

fn cheap(spec: &str) -> String {
    // Decisions only need the endpts table. Full strength now carries
    // plans/rounds/hand; those keys make a search, not an endpts check.
    patch_h0_spec(
        &drop_follow_and_hand(spec),
        &[
            ("nodes", "400"),
            ("k", "1"),
            ("threads", "1"),
            ("tkill", "0"),
            ("tkroll", "0"),
            ("hbcheck", "0"),
            ("hbk", "0"),
            ("lostrank", "0"),
        ],
    )
}

fn parse_h0(spec: &str) -> H0 {
    match AnyPolicy::parse_spec(spec).unwrap_or_else(|e| panic!("{spec}: {e}")) {
        AnyPolicy::H0(h) => h,
        other => panic!("{spec} parsed as {other:?}"),
    }
}

fn meta_stems() -> Vec<String> {
    let text =
        std::fs::read_to_string(repo_root().join("oracle/decks/POOLS.json")).expect("POOLS.json");
    let pools: serde_json::Value = serde_json::from_str(&text).expect("pools json");
    pools["meta"]
        .as_array()
        .expect("meta pool")
        .iter()
        .map(|v| v.as_str().expect("stem").to_string())
        .collect()
}

fn load_meta(stem: &str) -> Vec<CardId> {
    load_deck_file(repo_root().join(format!("oracle/decks/{stem}.json")))
}

fn skip_mulligan(db: &arena_engine::CardDb, state: &mut arena_engine::State) {
    let mut rng = policy_rng(1);
    let mut builtin = parse_h0("h0:mull=rule");
    while matches!(state.phase, Phase::Mulligan { .. }) {
        let legal = legal_actions(db, state);
        if legal.is_empty() {
            break;
        }
        let idx = builtin.choose(db, state, &legal, &mut rng);
        apply(db, state, legal[idx].clone()).expect("mull");
    }
}

fn drive_job(spec: &str, db: &arena_engine::CardDb, st: &arena_engine::State, seed: u64) -> usize {
    let (mut job, mut step) = H0Job::start(db, st, spec, seed).unwrap_or_else(|e| panic!("{e}"));
    loop {
        match step {
            JobStep::Done { index, .. } => return index as usize,
            JobStep::Kill { roll } => {
                if roll {
                    let out: KillRollOutcome =
                        arena_engine::kill_roll(db, st, spec, seed).expect("kill_roll");
                    step = job.provide_kill_roll(db, out).expect("provide_kill_roll");
                } else {
                    let out: KillDetOutcome =
                        arena_engine::kill_det(db, st, spec, seed).expect("kill_det");
                    step = job.provide_kill_det(db, out).expect("provide_kill_det");
                }
            }
            JobStep::AwaitRoll => step = JobStep::Kill { roll: true },
            JobStep::Tasks { .. } => panic!("unexpected plans tasks step"),
            JobStep::Worlds { budgets } => {
                let mut outs = Vec::with_capacity(budgets.len());
                for (r, &b) in budgets.iter().enumerate() {
                    let wo: WorldOutcome =
                        arena_engine::world(db, st, spec, seed, r, b).expect("world");
                    outs.push(wo);
                }
                step = job.finish(db, &outs).expect("finish");
            }
        }
    }
}

#[test]
fn served_strong_endpts_has_mix_and_matches_path() {
    let parsed = parse_h0(DEFAULT_STRONG);
    assert_eq!(parsed.plans, 24);
    assert_eq!(parsed.rounds, 2);
    assert_eq!(parsed.endpts_path.as_deref(), Some(BUILTIN_ENDPTS_V4_NAME));
    let table = parsed.endpts.as_ref().expect("served strong has endpts");
    assert!(table.has_mix(), "built-in table must have a mixture");
    assert!(builtin_endpts_v4().has_mix());

    let named = cheap(DEFAULT_STRONG);
    let path = repo_root()
        .join("engine/models/h0-endpts-v4.json")
        .display()
        .to_string();
    let via_path = patch_h0_spec(&named, &[("endpts", &path)]);
    assert!(via_path.contains("endpts=") && !via_path.contains("endpts=h0-endpts-v4"));

    let db = load_db();
    let stems = meta_stems();
    let mut n = 0u32;
    let mut si = 0usize;
    let mut seed = 11u64;
    while n < 20 {
        let a = load_meta(&stems[si % stems.len()]);
        let b = load_meta(&stems[(si + 5) % stems.len()]);
        si += 1;
        seed = seed.wrapping_add(17);
        let Ok(mut st) = new_game(
            &db,
            GameConfig {
                seed,
                deck_a: a,
                deck_b: b,
                first: First::A,
                opening_hands: None,
            },
        ) else {
            continue;
        };
        skip_mulligan(&db, &mut st);
        let mut nact = 0u32;
        while st.winner.is_none() && nact < 120 && n < 20 {
            let legal = legal_actions(&db, &st);
            if legal.is_empty() {
                break;
            }
            if matches!(st.phase, Phase::Main) && legal.len() > 1 {
                let bot_seed = seed ^ 0xC0FFEE ^ nact as u64;
                let mut by_name = parse_h0(&named);
                let name_idx = by_name.choose(&db, &st, &legal, &mut policy_rng(bot_seed));
                let mut by_path = parse_h0(&via_path);
                let path_idx = by_path.choose(&db, &st, &legal, &mut policy_rng(bot_seed));
                assert_eq!(
                    name_idx, path_idx,
                    "name vs path n={n} seed={seed} nact={nact}"
                );
                n += 1;
            }
            let mut rng = policy_rng(seed ^ nact as u64);
            let i = rng.gen_range(legal.len() as u32) as usize;
            if apply(&db, &mut st, legal[i].clone()).is_err() {
                break;
            }
            nact += 1;
        }
    }
    assert_eq!(n, 20, "only {n} decisions");
}

#[test]
fn served_max_endpts_job_matches_choose() {
    let parsed = parse_h0(DEFAULT_MAX);
    assert_eq!(parsed.bestof, 1);
    assert_eq!(parsed.plans, 24);
    assert_eq!(parsed.rounds, 2);
    assert_eq!(parsed.oopen, 1);
    assert_eq!(parsed.endpts_path.as_deref(), Some(BUILTIN_ENDPTS_V4_NAME));
    assert!(
        parsed
            .endpts
            .as_ref()
            .expect("served max has endpts")
            .has_mix(),
        "built-in table must have a mixture"
    );

    // Job path is search-only; cheapen and turn plans/rounds off so worker and
    // single-thread choose agree on one decision with the table.
    let spec = patch_h0_spec(&cheap(DEFAULT_MAX), &[("plans", "0"), ("rounds", "0")]);
    let h = parse_h0(&spec);
    assert_eq!(h.oopen, 1);
    assert_eq!(h.plans, 0);
    assert_eq!(h.rounds, 0);
    assert!(h.endpts.as_ref().unwrap().has_mix());

    let db = load_db();
    let a = load_meta("meta-forest-combo");
    let b = load_meta("meta-sword-rally");
    let mut st = new_game(
        &db,
        GameConfig {
            seed: 9,
            deck_a: a,
            deck_b: b,
            first: First::A,
            opening_hands: None,
        },
    )
    .expect("new_game");
    skip_mulligan(&db, &mut st);
    let mut nact = 0u32;
    loop {
        let legal = legal_actions(&db, &st);
        assert!(!legal.is_empty(), "no legal actions");
        if matches!(st.phase, Phase::Main) && legal.len() > 1 {
            let bot_seed = 9u64 ^ 0xA11CE;
            let mut native = parse_h0(&spec);
            native.arm_explain();
            let idx = native.choose(&db, &st, &legal, &mut policy_rng(bot_seed));
            let rec = native.take_explain().expect("explain");
            assert!(rec.endpts.is_some(), "max spec played without the table");
            let job_idx = drive_job(&spec, &db, &st, bot_seed);
            assert_eq!(idx, job_idx, "job vs choose");
            return;
        }
        let i = 0usize;
        apply(&db, &mut st, legal[i].clone()).expect("apply");
        nact += 1;
        assert!(nact < 80, "never reached a branching main");
    }
}

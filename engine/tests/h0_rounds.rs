//! `rounds`: play the look's surviving plans on with a quick bot.
#![allow(clippy::too_many_arguments)]

use std::collections::{BTreeMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Instant;

use arena_engine::policy::SearchStats;
use arena_engine::{
    acting_player, apply, apply_neutral, apply_plan, apply_plan_adapt, builtin_endpts_quick,
    builtin_endpts_v2, continuation_end_game, continuation_value, continuation_value_end,
    deal_plan_world, deal_round_world, decode_engine_action, endpts_phase, forced_lethal_det,
    from_neutral, hash, kill_det, kill_roll, legal_actions, load_endpts, mix_seed, new_game,
    own_part, own_word, pack_end, plan_end_value, plan_seed_from_decision_seed, planadapt_seed,
    planadapt_split, plans_look_world, play_quick_turn, policy_rng, random_policy_json,
    rounds_look_world, score_continuation, score_half_turn, take_count_look_adapted_calls,
    to_neutral, unpack_end, world, Action, AnyPolicy, AttackTarget, CardDb, CardId, EndptsTable,
    First, FirstLegal, GameConfig, H0Job, JobStep, LethalVerdict, NeutralAction, Phase, PlanPair,
    PlansExplain, PlansHost, PlansHostOutcome, PlayerId, Policy, Slot, State, WorldOutcome,
    BUILTIN_QUICK_NAME, BUILTIN_QUICK_SPEC, BUILTIN_QUICK_V3_NAME, END_DEEP, END_WORLD, H0,
    MAX_ACTIONS, MAX_TURNS, PLANADAPT_LOOK_SALT, ROUND_CLIP,
};
use serde_json::Value;

mod common;
use common::*;

const SERVED_STRONG: &str = "h0:nodes=64000,horizon=3,k=16,tkill=10000,tkroll=8,hbcheck=2000,fuseguard=1,okill=15,hbk=16,alloc=world,threads=8,lostrank=4000,order=h0-order-v59,oorder=h0-order-v59,oopen=1,onext=0,osteps=12,deal=block,net=h0-value-v106,mull=leaf,mulls=256,mullcards=h0-mullcards-v1,endpts=h0-endpts-v1,xrules=thestae1+pp4+keep1+combo3";
const SERVED_MAX: &str = "h0:nodes=64000,horizon=3,k=16,tkill=10000,tkroll=8,hbcheck=2000,fuseguard=1,okill=15,hbk=16,alloc=world,threads=8,lostrank=4000,order=h0-order-v59,oorder=h0-order-v59,oopen=3,onext=0,osteps=12,deal=block,net=h0-value-v106,mull=leaf,mulls=256,mullcards=h0-mullcards-v1,endpts=h0-endpts-v1,hres=1600,bestof=2,xrules=thestae1+pp4+keep1+combo3";

const SPEC4_KEYS: &str = "hand=h0-hand-v1,plans=16,planw=24,planin=12,planoopen=3,planhres=1600,rounds=2,roundw=64,roundbot=h0-quick-v1";

const LOOK_BASE: &str =
    "h0:nodes=800,k=2,alloc=world,threads=1,horizon=1,deal=block,tt=0,plans=8,planw=8,planin=12";

fn roundbot_path() -> String {
    crate_dir()
        .join("tests/fixtures/roundbot-quick.txt")
        .display()
        .to_string()
}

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

fn rounds_spec(base: &str, roundw: u32) -> String {
    format!(
        "{base},rounds=2,roundw={roundw},roundp=8,roundin=12,roundbot={}",
        roundbot_path()
    )
}

fn look_rounds_spec() -> String {
    rounds_spec(LOOK_BASE, 8)
}

fn stats_eq(a: &SearchStats, b: &SearchStats) -> bool {
    format!("{a:?}") == format!("{b:?}")
}

#[test]
fn keys_parse_print_roundtrip_and_refuse() {
    let bot = roundbot_path();
    let spec = format!(
        "h0:nodes=100,alloc=world,plans=16,planw=24,rounds=2,roundw=64,roundp=8,roundin=12,roundshare=0.65/0.85/0.45/0.75/0.7,roundn0=8,roundbot={bot}"
    );
    let h = parse_h0(&spec);
    assert_eq!(h.rounds, 2);
    assert_eq!(h.roundw, 64);
    assert_eq!(h.roundp, 8);
    assert_eq!(h.roundin, 12.0);
    assert_eq!(h.roundshare, [0.65, 0.85, 0.45, 0.75, 0.7]);
    assert_eq!(h.roundn0, 8.0);
    assert_eq!(h.roundk, 1.6);
    assert_eq!(h.roundbot_path.as_deref(), Some(bot.as_str()));
    let round = AnyPolicy::H0(h).spec();
    assert!(round.contains("roundbot="), "{round}");
    assert!(round.contains("rounds=2"), "{round}");
    assert!(round.contains("roundbot="), "{round}");
    let h2 = parse_h0(&round);
    assert_eq!(h2.rounds, 2);
    assert_eq!(h2.roundw, 64);
    let err = AnyPolicy::parse_spec("h0:rounds=2,alloc=world").unwrap_err();
    assert!(err.contains("plans") && err.contains("rounds"), "{err}");
    let err = AnyPolicy::parse_spec("h0:plans=8,alloc=world,rounds=2").unwrap_err();
    assert!(err.contains("roundbot"), "{err}");
    let err = AnyPolicy::parse_spec("h0:plans=8,alloc=world,planfirst=1").unwrap_err();
    assert!(err.contains("rounds") || err.contains("roundbot"), "{err}");
    let err = AnyPolicy::parse_spec("h0:plans=8,alloc=world,rounds=2,planbonus=1").unwrap_err();
    assert!(err.contains("roundbot"), "{err}");
    let err = AnyPolicy::parse_spec("h0:planvar=5").unwrap_err();
    assert!(err.contains("planvar"), "{err}");
    let err = AnyPolicy::parse_spec(
        "h0:nodes=80,alloc=world,plans=8,planw=8,rounds=2,roundbot=h0-quick-v1,planrace=1",
    )
    .unwrap_err();
    assert!(err.contains("planvar"), "{err}");
    let off = parse_h0("h0:nodes=100");
    assert_eq!(off.rounds, 0);
    assert_eq!(off.roundown, 0.0);
    let off_spec = AnyPolicy::H0(off).spec();
    assert!(!off_spec.contains("rounds="));
    assert!(!off_spec.contains("roundown="));
    assert!(!off_spec.contains("roundk="));
    let err = AnyPolicy::parse_spec("h0:roundk=2.2").unwrap_err();
    assert!(err.contains("rounds") && err.contains("roundk"), "{err}");
    let err = AnyPolicy::parse_spec("h0:roundk=0.4").unwrap_err();
    assert!(err.contains("roundk"), "{err}");
    let err = AnyPolicy::parse_spec("h0:roundk=6.1").unwrap_err();
    assert!(err.contains("roundk"), "{err}");
    let k16 = parse_h0(&format!(
        "h0:nodes=80,alloc=world,plans=4,planw=4,rounds=2,roundbot={BUILTIN_QUICK_NAME},roundk=1.6"
    ));
    assert_eq!(k16.roundk, 1.6);
    assert!(!AnyPolicy::H0(k16).spec().contains("roundk="));
    let k22 = parse_h0(&format!(
        "h0:nodes=80,alloc=world,plans=4,planw=4,rounds=2,roundbot={BUILTIN_QUICK_NAME},roundk=2.2"
    ));
    assert_eq!(k22.roundk, 2.2);
    let printed_k = AnyPolicy::H0(k22).spec();
    assert!(printed_k.contains("roundk=2.2"), "{printed_k}");
    let again_k = parse_h0(&printed_k);
    assert_eq!(again_k.roundk, 2.2);
    let named = parse_h0(&format!(
        "h0:nodes=80,alloc=world,plans=4,planw=4,rounds=2,roundbot={BUILTIN_QUICK_NAME}"
    ));
    assert_eq!(named.roundbot_path.as_deref(), Some(BUILTIN_QUICK_NAME));
    let inline = parse_h0(BUILTIN_QUICK_SPEC);
    assert_eq!(inline.endpts_path.as_deref(), Some("h0-endpts-quick-v1"));
    let with_own = parse_h0(&format!(
        "h0:nodes=80,alloc=world,plans=4,planw=4,rounds=2,roundbot={BUILTIN_QUICK_NAME},endpts=h0-endpts-v3,roundown=0.4"
    ));
    assert_eq!(with_own.roundown, 0.4);
    let printed = AnyPolicy::H0(with_own).spec();
    assert!(printed.contains("roundown=0.4"), "{printed}");
    let zero = parse_h0(&format!(
        "h0:nodes=80,alloc=world,plans=4,planw=4,rounds=2,roundbot={BUILTIN_QUICK_NAME},endpts=h0-endpts-v3,roundown=0"
    ));
    assert_eq!(zero.roundown, 0.0);
    assert!(!AnyPolicy::H0(zero).spec().contains("roundown="));
    assert!(!off_spec.contains("roundline="));
    let err = AnyPolicy::parse_spec("h0:roundeps=0.3").unwrap_err();
    assert!(err.contains("rounds") || err.contains("plans"), "{err}");
    let err = AnyPolicy::parse_spec("h0:alloc=world,plans=4,planw=4,roundeps=0.3").unwrap_err();
    assert!(err.contains("rounds") || err.contains("roundbot"), "{err}");
    let err = AnyPolicy::parse_spec("h0:roundeps=11").unwrap_err();
    assert!(err.contains("roundeps"), "{err}");
    let err = AnyPolicy::parse_spec("h0:rounddrop=11").unwrap_err();
    assert!(err.contains("rounddrop"), "{err}");
    let err = AnyPolicy::parse_spec("h0:rounddrop=0.1").unwrap_err();
    assert!(err.contains("rounds") || err.contains("plans"), "{err}");
    let err = AnyPolicy::parse_spec("h0:roundsd=61").unwrap_err();
    assert!(err.contains("roundsd"), "{err}");
    let err = AnyPolicy::parse_spec("h0:roundsd=0").unwrap_err();
    assert!(err.contains("roundsd"), "{err}");
    let err = AnyPolicy::parse_spec("h0:roundgrow=2").unwrap_err();
    assert!(err.contains("roundgrow"), "{err}");
    let err = AnyPolicy::parse_spec("h0:roundgrow=1").unwrap_err();
    assert!(err.contains("rounds") || err.contains("plans"), "{err}");
    let on = parse_h0(&format!(
        "h0:nodes=80,alloc=world,plans=4,planw=4,rounds=2,roundbot={BUILTIN_QUICK_NAME},rounddrop=0.1,roundeps=0.3,roundsd=6,roundgrow=1"
    ));
    assert_eq!(on.rounddrop, 0.1);
    assert_eq!(on.roundeps, 0.3);
    assert_eq!(on.roundsd, 6.0);
    assert!(on.roundgrow);
    let printed = AnyPolicy::H0(on).spec();
    assert!(printed.contains("rounddrop=0.1"), "{printed}");
    assert!(printed.contains("roundeps=0.3"), "{printed}");
    assert!(printed.contains("roundsd=6"), "{printed}");
    assert!(printed.contains("roundgrow=1"), "{printed}");
    assert_eq!(parse_h0(&printed).roundeps, 0.3);
    assert_eq!(parse_h0(&printed).rounddrop, 0.1);
    let def = parse_h0(&format!(
        "h0:nodes=80,alloc=world,plans=4,planw=4,rounds=2,roundbot={BUILTIN_QUICK_NAME},rounddrop=0,roundeps=0,roundsd=18,roundgrow=0"
    ));
    let def_spec = AnyPolicy::H0(def).spec();
    assert!(!def_spec.contains("rounddrop="), "{def_spec}");
    assert!(!def_spec.contains("roundeps="), "{def_spec}");
    assert!(!def_spec.contains("roundsd="), "{def_spec}");
    assert!(!def_spec.contains("roundgrow="), "{def_spec}");
    let err = AnyPolicy::parse_spec("h0:roundavg=3-4").unwrap_err();
    assert!(err.contains("rounds") || err.contains("plans"), "{err}");
    let err = AnyPolicy::parse_spec("h0:endw=64").unwrap_err();
    assert!(err.contains("rounds") || err.contains("plans"), "{err}");
    let err = AnyPolicy::parse_spec("h0:roundavg=0-3").unwrap_err();
    assert!(err.contains("roundavg"), "{err}");
    let err = AnyPolicy::parse_spec("h0:roundavg=4-3").unwrap_err();
    assert!(err.contains("roundavg"), "{err}");
    let err = AnyPolicy::parse_spec("h0:roundavg=1-13").unwrap_err();
    assert!(err.contains("roundavg"), "{err}");
    let err = AnyPolicy::parse_spec("h0:endw=4097").unwrap_err();
    assert!(err.contains("endw"), "{err}");
    let err = AnyPolicy::parse_spec("h0:endp=1").unwrap_err();
    assert!(err.contains("endp"), "{err}");
    let err = AnyPolicy::parse_spec("h0:endcost=1.1").unwrap_err();
    assert!(err.contains("endcost"), "{err}");
    let err = AnyPolicy::parse_spec("h0:endsys=2.1").unwrap_err();
    assert!(err.contains("endsys"), "{err}");
    let err = AnyPolicy::parse_spec("h0:endsd=0").unwrap_err();
    assert!(err.contains("endsd"), "{err}");
    let err = AnyPolicy::parse_spec("h0:endnodes=100001").unwrap_err();
    assert!(err.contains("endnodes"), "{err}");
    let err = AnyPolicy::parse_spec("h0:endcap=2").unwrap_err();
    assert!(err.contains("endcap"), "{err}");
    let on_end = parse_h0(&format!(
        "h0:nodes=80,alloc=world,plans=4,planw=4,rounds=2,roundbot={BUILTIN_QUICK_NAME},roundavg=3-4,endw=64,endp=4,endcost=0.002,endsys=0.3,endsd=40,endnodes=100,endcap=12"
    ));
    assert_eq!(on_end.roundavg_from, 3);
    assert_eq!(on_end.roundavg_to, 4);
    assert_eq!(on_end.endw, 64);
    assert_eq!(on_end.endp, 4);
    assert!((on_end.endcost - 0.002).abs() < 1e-6);
    assert!((on_end.endsys - 0.3).abs() < 1e-6);
    assert!((on_end.endsd - 40.0).abs() < 1e-6);
    assert_eq!(on_end.endnodes, 100);
    assert_eq!(on_end.endcap, 12);
    let printed_end = AnyPolicy::H0(on_end).spec();
    assert!(printed_end.contains("roundavg=3-4"), "{printed_end}");
    assert!(printed_end.contains("endw=64"), "{printed_end}");
    assert!(printed_end.contains("endp=4"), "{printed_end}");
    assert!(printed_end.contains("endcost=0.002"), "{printed_end}");
    assert!(printed_end.contains("endsys=0.3"), "{printed_end}");
    assert!(printed_end.contains("endsd=40"), "{printed_end}");
    assert!(printed_end.contains("endnodes=100"), "{printed_end}");
    assert!(printed_end.contains("endcap=12"), "{printed_end}");
    let again_end = parse_h0(&printed_end);
    assert_eq!(again_end.endw, 64);
    assert_eq!(again_end.roundavg_from, 3);
    let def_end = parse_h0(&format!(
        "h0:nodes=80,alloc=world,plans=4,planw=4,rounds=2,roundbot={BUILTIN_QUICK_NAME},endw=0,endp=8,endcost=0.003,endsys=0.2,endsd=50,endnodes=0,endcap=40"
    ));
    let def_end_spec = AnyPolicy::H0(def_end).spec();
    assert!(!def_end_spec.contains("roundavg="), "{def_end_spec}");
    assert!(!def_end_spec.contains("endw="), "{def_end_spec}");
    assert!(!def_end_spec.contains("endp="), "{def_end_spec}");
    assert!(!def_end_spec.contains("endcost="), "{def_end_spec}");
    assert!(!def_end_spec.contains("endsys="), "{def_end_spec}");
    assert!(!def_end_spec.contains("endsd="), "{def_end_spec}");
    assert!(!def_end_spec.contains("endnodes="), "{def_end_spec}");
    assert!(!def_end_spec.contains("endcap="), "{def_end_spec}");
    let err = AnyPolicy::parse_spec("h0:okcheck=32").unwrap_err();
    assert!(err.contains("rounds") || err.contains("plans"), "{err}");
    let err = AnyPolicy::parse_spec(&format!(
        "h0:nodes=80,alloc=world,plans=4,planw=4,rounds=2,roundbot={BUILTIN_QUICK_NAME},okcheck=32"
    ))
    .unwrap_err();
    assert!(err.contains("okcheck needs a roundbot with pnet="), "{err}");
    let err = AnyPolicy::parse_spec("h0:okcheck=4097").unwrap_err();
    assert!(err.contains("okcheck"), "{err}");
    let err = AnyPolicy::parse_spec("h0:oknodes=0").unwrap_err();
    assert!(err.contains("oknodes"), "{err}");
    let err = AnyPolicy::parse_spec("h0:oknear=41").unwrap_err();
    assert!(err.contains("oknear"), "{err}");
    let on_ok = parse_h0(
        "h0:nodes=80,alloc=world,plans=4,planw=4,rounds=2,roundbot=h0-quick-v5,okcheck=32,oknodes=2000,oknear=6",
    );
    assert_eq!(on_ok.okcheck, 32);
    assert_eq!(on_ok.oknodes, 2000);
    assert_eq!(on_ok.oknear, 6);
    let printed_ok = AnyPolicy::H0(on_ok).spec();
    assert!(printed_ok.contains("okcheck=32"), "{printed_ok}");
    assert!(printed_ok.contains("oknodes=2000"), "{printed_ok}");
    assert!(printed_ok.contains("oknear=6"), "{printed_ok}");
    let def_ok = parse_h0(
        "h0:nodes=80,alloc=world,plans=4,planw=4,rounds=2,roundbot=h0-quick-v5,okcheck=0,oknodes=10000,oknear=9",
    );
    let def_ok_spec = AnyPolicy::H0(def_ok).spec();
    assert!(!def_ok_spec.contains("okcheck="), "{def_ok_spec}");
    assert!(!def_ok_spec.contains("oknodes="), "{def_ok_spec}");
    assert!(!def_ok_spec.contains("oknear="), "{def_ok_spec}");
    let err = AnyPolicy::parse_spec("h0:endpk=4").unwrap_err();
    assert!(
        err.contains("rounds") || err.contains("plans") || err.contains("roundbot"),
        "{err}"
    );
    let err = AnyPolicy::parse_spec(&format!(
        "h0:nodes=80,alloc=world,plans=4,planw=4,rounds=2,roundbot={BUILTIN_QUICK_NAME},endpk=4"
    ))
    .unwrap_err();
    assert!(err.contains("endpk needs a roundbot with pnet="), "{err}");
    let err = AnyPolicy::parse_spec("h0:endpk=257").unwrap_err();
    assert!(err.contains("endpk"), "{err}");
    let on_pk =
        parse_h0("h0:nodes=80,alloc=world,plans=4,planw=4,rounds=2,roundbot=h0-quick-v5,endpk=4");
    assert_eq!(on_pk.endpk, 4);
    let printed_pk = AnyPolicy::H0(on_pk).spec();
    assert!(printed_pk.contains("endpk=4"), "{printed_pk}");
    let def_pk =
        parse_h0("h0:nodes=80,alloc=world,plans=4,planw=4,rounds=2,roundbot=h0-quick-v5,endpk=0");
    assert!(!AnyPolicy::H0(def_pk).spec().contains("endpk="));
    let adapt2 = parse_h0(
        "h0:nodes=80,alloc=world,plans=4,planw=4,rounds=2,roundbot=h0-quick-v5,planadapt=2",
    );
    assert!(adapt2.planadapt);
    assert!(adapt2.planadapt_chance);
    let printed_a2 = AnyPolicy::H0(adapt2).spec();
    assert!(printed_a2.contains("planadapt=2"), "{printed_a2}");
    let adapt1 = parse_h0(
        "h0:nodes=80,alloc=world,plans=4,planw=4,rounds=2,roundbot=h0-quick-v5,planadapt=1",
    );
    assert!(adapt1.planadapt);
    assert!(!adapt1.planadapt_chance);
    assert!(AnyPolicy::H0(adapt1).spec().contains("planadapt=1"));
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

fn strip_follow_keys(spec: &str) -> String {
    spec.split(',')
        .filter(|p| {
            let key = p.split('=').next().unwrap_or("");
            !key.starts_with("plan")
                && !key.starts_with("round")
                && !key.starts_with("bestof")
                && key != "okcheck"
                && key != "oknodes"
                && key != "oknear"
                && key != "endpk"
                && key != "endcost"
        })
        .collect::<Vec<_>>()
        .join(",")
}

fn cheap_served(spec: &str) -> String {
    strip_follow_keys(spec)
        .replace("nodes=64000", "nodes=80")
        .replace("nodes=8000", "nodes=80")
        .replace("k=16", "k=1")
        .replace("threads=8", "threads=1")
        .replace("tkill=10000", "tkill=0")
        .replace("tkroll=8", "tkroll=0")
        .replace("hbcheck=2000", "hbcheck=0")
        .replace("hbk=16", "hbk=0")
        .replace("okill=15", "okill=0")
        .replace("lostrank=4000", "lostrank=0")
}

#[test]
fn rounds_zero_cheap_identity() {
    let db = load_recorded_db();
    // Eight recorded turns is enough to prove rounds=0 is a no-op on a cheap
    // search. The release `rounds_zero_equals_parent_served` still uses 40
    // at served nodes. Forty cheap cases took ~2 min of debug `cargo test`.
    let cases = recorded_cases(&db, 8);
    assert!(cases.len() >= 8, "need 8, got {}", cases.len());
    let specs = [
        cheap_served(&with_threads1(SERVED_STRONG)),
        cheap_served(&with_threads1(SERVED_MAX)),
    ];
    for spec in &specs {
        let off = format!("{spec},rounds=0");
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
            assert_eq!(a.stats.rounds_continuations, 0);
            assert_eq!(a.stats.rounds_searches, 0);
        }
    }
}

fn with_hand(spec: &str) -> String {
    format!("{spec},hand=h0-hand-v1")
}

fn timing_roundbot_path() -> String {
    BUILTIN_QUICK_NAME.to_string()
}

fn write_timing_roundbot() {}

fn play_own_turn(spec: &str, db: &CardDb, start: &State, seed: u64) -> (f64, u64, u64) {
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
    (
        t0.elapsed().as_secs_f64(),
        h.stats.rounds_continuations,
        h.stats.rounds_searches,
    )
}

#[ignore = "40-turn served timing table; cargo test --release --test h0_rounds -- --ignored --exact rounds_timing_table"]
#[test]
fn rounds_timing_table() {
    write_timing_roundbot();
    let db = load_recorded_db();
    let cases = recorded_cases(&db, 40);
    assert!(cases.len() >= 40, "need 40, got {}", cases.len());
    let strong = with_hand(&with_threads1(SERVED_STRONG));
    let plans = "endpts=h0-endpts-v2,plans=16,planw=24,planin=12,planoopen=3,planhres=1600";
    let bot = timing_roundbot_path();
    let rows: Vec<(&str, String)> = vec![
        ("no-rounds", format!("{strong},{plans}")),
        (
            "rounds=2,w=32",
            format!("{strong},{plans},rounds=2,roundw=32,roundbot={bot}"),
        ),
        (
            "rounds=2,w=64",
            format!("{strong},{plans},rounds=2,roundw=64,roundbot={bot}"),
        ),
        (
            "rounds=2,w=128",
            format!("{strong},{plans},rounds=2,roundw=128,roundbot={bot}"),
        ),
        (
            "rounds=2,w=256",
            format!("{strong},{plans},rounds=2,roundw=256,roundbot={bot}"),
        ),
    ];
    eprintln!("rounds_timing_table: 40 own turns, threads=1, hand=h0-hand-v1, plans=16,planw=24,planin=12,planoopen=3,planhres=1600");
    for (name, spec) in &rows {
        let _ = play_own_turn(spec, &db, &cases[0].state, cases[0].seed);
        let mut total = 0.0;
        let mut cont = 0u64;
        for (i, case) in cases.iter().enumerate() {
            let (t, c, _) = play_own_turn(spec, &db, &case.state, case.seed.wrapping_add(i as u64));
            total += t;
            cont += c;
        }
        let n = cases.len() as f64;
        let per = total / n;
        let c_turn = cont as f64 / n;
        let per_c = if cont > 0 { total / cont as f64 } else { 0.0 };
        eprintln!(
            "  {name:16}  {total:.3}s total  {per:.3}s/turn  {c_turn:.1} cont/turn  {per_c:.4}s/cont"
        );
    }
}

#[cfg_attr(debug_assertions, ignore = "release: served strong rounds=0 identity")]
#[test]
fn rounds_zero_equals_parent_served() {
    let db = load_recorded_db();
    let cases = recorded_cases(&db, 40);
    assert!(cases.len() >= 40, "need 40, got {}", cases.len());
    let spec = format!("{},plans=16,planw=24", with_threads1(SERVED_STRONG));
    let off = format!("{spec},rounds=0");
    for case in &cases {
        let a = decide(&spec, &db, case, true, 1);
        let b = decide(&off, &db, case, true, 1);
        assert_eq!(a.idx, b.idx, "{} move", case.label);
        assert_eq!(a.value_bits, b.value_bits, "{} value", case.label);
        assert_eq!(a.plans_json, b.plans_json, "{} explain", case.label);
        assert!(
            stats_eq(&a.stats, &b.stats),
            "{} stats\n{:?}\nvs\n{:?}",
            case.label,
            a.stats,
            b.stats
        );
        assert_eq!(a.stats.rounds_continuations, 0);
    }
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

fn action_key(a: &Action) -> String {
    format!("{a:?}")
}

fn plan_multiset_key(actions: &[Action]) -> String {
    let mut keys: Vec<String> = actions.iter().map(action_key).collect();
    keys.sort();
    keys.join("\n")
}

#[derive(Clone)]
struct RefCand {
    score: f32,
    j: usize,
    r: u32,
    #[allow(dead_code)]
    worlds: u32,
    actions: Vec<Action>,
    carried: bool,
}

fn ref_candidates(
    pairs: &[PlanPair],
    subset: &[Action],
    search_v: f32,
    planin: f32,
    plans_cap: usize,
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
        let mut cnt: BTreeMap<String, (u32, usize, u32, Vec<Action>)> = BTreeMap::new();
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
        for (_k, (c, jj, r, q)) in cnt {
            let first = q.first().map(action_key).unwrap_or_default();
            let seen_key = format!("{first}\n{}", plan_multiset_key(&q));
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
    found
}

struct LookOut {
    #[allow(dead_code)]
    chosen: usize,
    means: Vec<f32>,
    counts: Vec<u32>,
    live: Vec<usize>,
}

fn ref_look(
    h: &H0,
    db: &CardDb,
    state: &State,
    me: PlayerId,
    cands: &[RefCand],
    plan_seed: u64,
    extra: f32,
) -> LookOut {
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
                let lim = extra + 1.5 * (sd + 1.0) / nn.sqrt();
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
    LookOut {
        chosen: best,
        means: values.iter().map(|v| mean_f32(v)).collect(),
        counts: values.iter().map(|v| v.len() as u32).collect(),
        live,
    }
}

fn is_terminal(pos: &State) -> bool {
    pos.winner.is_some() || matches!(pos.phase, Phase::Terminal)
}

fn end_value(h: &H0, pos: &State, me: PlayerId) -> Option<f32> {
    if let Some(w) = pos.winner {
        return Some(if w == me { h.wv } else { -h.wv });
    }
    if matches!(pos.phase, Phase::Terminal) {
        return Some(0.0);
    }
    None
}

fn hand_ids(pos: &State, who: PlayerId) -> Vec<u32> {
    pos.player(who).hand.iter().map(|c| c.id).collect()
}

fn gained_a_card(old: &[u32], pos: &State, who: PlayerId) -> bool {
    pos.player(who).hand.iter().any(|c| !old.contains(&c.id))
}

/// Independent quick turn from the brief (search once, follow own-part).
fn ref_play_turn(db: &CardDb, pos: &mut State, bot: &mut H0, seed: u64) -> u32 {
    if is_terminal(pos) {
        return 0;
    }
    let who = acting_player(pos);
    let turn = pos.turn;
    let mut n = 0u32;
    let mut searches = 0u32;
    let mut plan: Vec<Action> = Vec::new();
    while !is_terminal(pos) && acting_player(pos) == who && pos.turn == turn && n < 100 {
        let legal = legal_actions(db, pos);
        if legal.is_empty() {
            break;
        }
        let a = if legal.len() == 1 {
            let a = legal[0].clone();
            if plan.first() == Some(&a) {
                plan.remove(0);
            }
            a
        } else if let Some(ix) = plan.first().and_then(|p| legal.iter().position(|x| x == p)) {
            plan.remove(0);
            legal[ix].clone()
        } else {
            bot.capture_line = true;
            bot.last_line = None;
            bot.last_value = None;
            bot.explain = None;
            bot.explain_armed = false;
            let mut rng = policy_rng(mix_seed(seed, u64::from(n)));
            searches += 1;
            let idx = bot.choose(db, pos, &legal, &mut rng);
            let a = legal.get(idx).cloned().unwrap_or_else(|| legal[0].clone());
            plan.clear();
            if let Some(line) = bot.last_captured_line().and_then(own_part) {
                if line.first() == Some(&a) && line.len() > 1 {
                    plan = line[1..].to_vec();
                }
            }
            a
        };
        let old = if plan.is_empty() {
            None
        } else {
            Some(hand_ids(pos, who))
        };
        if apply(db, pos, a).is_err() {
            break;
        }
        n += 1;
        if let Some(old) = old {
            if !is_terminal(pos) && acting_player(pos) == who && gained_a_card(&old, pos, who) {
                plan.clear();
            }
        }
    }
    searches
}

fn ref_continuation(
    judge: &H0,
    quick: &mut H0,
    db: &CardDb,
    origin: &State,
    me: PlayerId,
    plan: &[Action],
    plan_seed: u64,
    world: u32,
) -> f32 {
    let mut pos = deal_round_world(judge, origin, me, plan_seed, world, None);
    apply_plan(db, &mut pos, plan, me, false);
    if let Some(v) = end_value(judge, &pos, me) {
        return v;
    }
    let cont_seed = mix_seed(plan_seed, 0x4000u64.wrapping_add(u64::from(world)));
    let mut turn_ix = 0u64;
    let rounds = judge.rounds.max(1);
    for k in 0..rounds {
        if !is_terminal(&pos) && acting_player(&pos) != me {
            ref_play_turn(db, &mut pos, quick, mix_seed(cont_seed, turn_ix));
            turn_ix += 1;
        }
        if let Some(v) = end_value(judge, &pos, me) {
            return v;
        }
        if k + 1 < rounds {
            if !is_terminal(&pos) && acting_player(&pos) == me {
                ref_play_turn(db, &mut pos, quick, mix_seed(cont_seed, turn_ix));
                turn_ix += 1;
            }
            if let Some(v) = end_value(judge, &pos, me) {
                return v;
            }
        }
    }
    judge.evaluate(db, &pos, me).clamp(-80.0, 80.0)
}

struct RoundOut {
    chosen: usize,
    means: Vec<Option<f32>>,
    counts: Vec<u32>,
    scores: Vec<Option<f32>>,
}

fn ref_rounds(
    h: &H0,
    db: &CardDb,
    origin: &State,
    me: PlayerId,
    cands: &[RefCand],
    plan_seed: u64,
    look: &LookOut,
) -> Option<RoundOut> {
    if look.live.len() < 2 {
        return None;
    }
    let best_l = look
        .live
        .iter()
        .map(|&q| look.means[q])
        .fold(f32::NEG_INFINITY, f32::max);
    if !best_l.is_finite() || best_l.abs() >= 70.0 {
        return None;
    }
    let mut eligible: Vec<usize> = look
        .live
        .iter()
        .copied()
        .filter(|&q| look.means[q] >= best_l - h.roundin)
        .collect();
    eligible.sort_by(|&a, &b| {
        look.means[b]
            .partial_cmp(&look.means[a])
            .unwrap_or(std::cmp::Ordering::Equal)
            .then(a.cmp(&b))
    });
    eligible.truncate(h.roundp.max(1) as usize);
    if let Some((own, _)) = cands.iter().enumerate().find(|(_, c)| c.carried) {
        if look.counts.get(own).copied().unwrap_or(0) > 0
            && look.means.get(own).copied().unwrap_or(f32::NEG_INFINITY) >= best_l - h.roundin
            && !eligible.contains(&own)
        {
            eligible.push(own);
        }
    }
    if eligible.len() < 2 {
        return None;
    }
    let mut quick = parse_h0(&fs::read_to_string(roundbot_path()).expect("roundbot"));
    quick.capture_line = true;
    quick.threads = 1;
    let phase = endpts_phase(origin, me) as usize;
    let share = h.roundshare.get(phase).copied().unwrap_or(0.0);
    let n0 = h.roundn0;
    let roundw = h.roundw.max(1);
    let n_cands = cands.len();
    let mut cont: Vec<Vec<f32>> = vec![Vec::new(); n_cands];
    let mut live = eligible;
    let mut w = 0u32;
    let mut batch_ix = 0u32;
    while w < roundw {
        let batch = if batch_ix == 0 { 8 } else { 4 };
        let batch_end = (w + batch).min(roundw);
        for world in w..batch_end {
            for &q in &live {
                let v = ref_continuation(
                    h,
                    &mut quick,
                    db,
                    origin,
                    me,
                    &cands[q].actions,
                    plan_seed,
                    world,
                );
                cont[q].push(v);
            }
        }
        w = batch_end;
        batch_ix += 1;
        if w >= roundw || live.len() <= 1 {
            break;
        }
        let n = cont[live[0]].len() as f32;
        let c = share * n / (n + n0);
        let mut scores = vec![None; n_cands];
        for &q in &live {
            scores[q] = Some((1.0 - c) * look.means[q] + c * mean_f32(&cont[q]));
        }
        let top = live
            .iter()
            .copied()
            .max_by(|&a, &b| {
                scores[a]
                    .unwrap_or(f32::NEG_INFINITY)
                    .partial_cmp(&scores[b].unwrap_or(f32::NEG_INFINITY))
                    .unwrap_or(std::cmp::Ordering::Equal)
                    .then(b.cmp(&a))
            })
            .unwrap_or(live[0]);
        let mut keep = Vec::new();
        for &q in &live {
            if q == top {
                keep.push(q);
                continue;
            }
            let d: Vec<f32> = cont[top]
                .iter()
                .zip(cont[q].iter())
                .map(|(x, y)| x - y)
                .collect();
            let sd = sample_sd(&d);
            let lim = 1.6 * c * (sd + 5.0) / n.sqrt();
            let gap = scores[top].unwrap_or(0.0) - scores[q].unwrap_or(0.0);
            if gap <= lim {
                keep.push(q);
            }
        }
        live = keep;
        if live.len() <= 1 {
            break;
        }
    }
    if live.is_empty() {
        return None;
    }
    let mut scores = vec![None; n_cands];
    let mut means = vec![None; n_cands];
    let mut counts = vec![0u32; n_cands];
    for q in 0..n_cands {
        if cont[q].is_empty() {
            continue;
        }
        counts[q] = cont[q].len() as u32;
        means[q] = Some(mean_f32(&cont[q]));
        let cq = share * counts[q] as f32 / (counts[q] as f32 + n0);
        scores[q] = Some((1.0 - cq) * look.means[q] + cq * means[q].unwrap());
    }
    if live.iter().any(|&q| scores[q].is_none()) {
        return None;
    }
    let best = live
        .iter()
        .copied()
        .max_by(|&a, &b| {
            scores[a]
                .unwrap_or(f32::NEG_INFINITY)
                .partial_cmp(&scores[b].unwrap_or(f32::NEG_INFINITY))
                .unwrap_or(std::cmp::Ordering::Equal)
                .then(b.cmp(&a))
        })
        .unwrap_or(live[0]);
    let best_s = scores[best].unwrap_or(0.0);
    let mut chosen = best;
    if let Some((own, _)) = cands.iter().enumerate().find(|(_, c)| c.carried) {
        if live.contains(&own) {
            if let Some(os) = scores[own] {
                if os >= best_s - 2.0 {
                    chosen = own;
                }
            }
        }
    }
    Some(RoundOut {
        chosen,
        means,
        counts,
        scores,
    })
}

fn compare_to_ref(
    spec: &str,
    db: &CardDb,
    case: &Case,
    sabotage: impl FnOnce(&mut H0),
) -> Option<(bool, String)> {
    let legal = legal_actions(db, &case.state);
    let mut h = parse_h0(spec);
    h.threads = 1;
    sabotage(&mut h);
    let mut href = parse_h0(spec);
    href.threads = 1;
    h.arm_explain();
    let mut rng = policy_rng(case.seed);
    let idx = h.choose(db, &case.state, &legal, &mut rng);
    let rec = h.take_explain().expect("explain");
    let pe = rec.plans.as_ref()?;
    if pe.followed || rec.path != arena_engine::ChoosePath::Search {
        return None;
    }
    let pairs = h.last_plan_pairs().to_vec();
    let plan_seed = h.last_plan_seed();
    if pairs.is_empty() && pe.candidates.is_empty() {
        return Some((true, "no-cand".into()));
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
    let built = ref_candidates(&pairs, &subset, search_v, h.planin, h.plans.max(1) as usize);
    let me = acting_player(&case.state);
    let mapped: Vec<_> = built.iter().map(|c| (c.actions.clone(), false)).collect();
    let (kept, _merged) =
        merge_equivalent_action_plans(&h, db, &case.state, me, plan_seed, &mapped);
    let cands: Vec<RefCand> = kept
        .into_iter()
        .map(|(actions, _)| {
            let mut src = built
                .iter()
                .find(|c| c.actions == actions)
                .cloned()
                .unwrap_or(RefCand {
                    score: 0.0,
                    j: usize::MAX,
                    r: u32::MAX,
                    worlds: 0,
                    actions: actions.clone(),
                    carried: false,
                });
            src.actions = actions;
            src
        })
        .collect();
    if cands.len() != pe.candidates.len() {
        return Some((
            false,
            format!(
                "cand len {} vs {} at {}",
                cands.len(),
                pe.candidates.len(),
                case.label
            ),
        ));
    }
    if cands.len() <= 1 {
        let _ = idx;
        return Some((true, format!("one-cand {}", case.label)));
    }
    let extra = if href.rounds > 0 { href.roundin } else { 0.0 };
    let look = ref_look(&href, db, &case.state, me, &cands, plan_seed, extra);
    for i in 0..cands.len() {
        if look.counts[i] != pe.candidates[i].count {
            return Some((
                false,
                format!(
                    "look count[{i}] {} vs {} at {}",
                    look.counts[i], pe.candidates[i].count, case.label
                ),
            ));
        }
        match pe.candidates[i].mean {
            Some(m) => {
                if look.counts[i] > 0 && look.means[i].to_bits() != m.to_bits() {
                    return Some((
                        false,
                        format!("look mean[{i}] {} vs {m} at {}", look.means[i], case.label),
                    ));
                }
            }
            None => {
                if look.counts[i] > 0 {
                    return Some((false, format!("look mean[{i}] missing at {}", case.label)));
                }
            }
        }
    }
    let rr = ref_rounds(&href, db, &case.state, me, &cands, plan_seed, &look);
    match (rr, pe.rounds.as_ref()) {
        (None, None) => Some((true, case.label.clone())),
        (Some(_), None) => Some((
            false,
            format!("ref ran rounds, native skipped {}", case.label),
        )),
        (None, Some(_)) => Some((
            false,
            format!("native ran rounds, ref skipped {}", case.label),
        )),
        (Some(rr), Some(_)) => {
            if rr.chosen != pe.chosen {
                return Some((
                    false,
                    format!("chosen {} vs {} at {}", rr.chosen, pe.chosen, case.label),
                ));
            }
            for i in 0..cands.len() {
                if rr.counts[i] != pe.candidates[i].round_count {
                    return Some((
                        false,
                        format!(
                            "round count[{i}] {} vs {} at {}",
                            rr.counts[i], pe.candidates[i].round_count, case.label
                        ),
                    ));
                }
                match (rr.means[i], pe.candidates[i].round_mean) {
                    (Some(a), Some(b)) if a.to_bits() != b.to_bits() => {
                        return Some((
                            false,
                            format!("round mean[{i}] {a} vs {b} at {}", case.label),
                        ));
                    }
                    (Some(_), None) | (None, Some(_)) => {
                        return Some((
                            false,
                            format!("round mean[{i}] mismatch at {}", case.label),
                        ));
                    }
                    _ => {}
                }
                match (rr.scores[i], pe.candidates[i].score) {
                    (Some(a), Some(b)) if a.to_bits() != b.to_bits() => {
                        return Some((false, format!("score[{i}] {a} vs {b} at {}", case.label)));
                    }
                    (Some(_), None) | (None, Some(_)) => {
                        return Some((false, format!("score[{i}] mismatch at {}", case.label)));
                    }
                    _ => {}
                }
            }
            Some((true, case.label.clone()))
        }
    }
}

#[cfg_attr(debug_assertions, ignore = "release: rounds vs independent reference")]
#[test]
fn rounds_match_reference() {
    let db = load_recorded_db();
    let cases = recorded_cases(&db, 12);
    assert!(cases.len() >= 12, "need 12, got {}", cases.len());
    let spec = look_rounds_spec();
    let mut compared = 0u32;
    let mut ran_rounds = 0u32;
    for case in &cases {
        if let Some((ok, msg)) = compare_to_ref(&spec, &db, case, |_| {}) {
            assert!(ok, "ref mismatch: {msg}");
            compared += 1;
            if msg.contains("one-cand") || msg == "no-cand" {
                continue;
            }
            let d = decide(&spec, &db, case, true, 1);
            if d.plans_json
                .as_deref()
                .is_some_and(|s| s.contains("\"continuations\""))
            {
                ran_rounds += 1;
            }
        }
    }
    assert!(compared >= 8, "too few look comparisons: {compared}");
    assert!(
        ran_rounds >= 1,
        "need at least one position where rounds ran, got {ran_rounds}"
    );
}

#[cfg_attr(debug_assertions, ignore = "release: threads identity")]
#[test]
fn rounds_threads_identity() {
    let db = load_recorded_db();
    let cases = recorded_cases(&db, 12);
    assert!(cases.len() >= 12, "need 12, got {}", cases.len());
    let spec = look_rounds_spec();
    for case in &cases {
        let t1 = decide(&spec, &db, case, true, 1);
        for th in [3u32, 8] {
            let got = decide(&spec, &db, case, true, th);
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

fn first_plan_from(
    db: &CardDb,
    spec: &str,
    case: &Case,
) -> Option<(H0, Vec<Action>, u64, PlayerId)> {
    let legal = legal_actions(db, &case.state);
    let mut h = parse_h0(spec);
    h.threads = 1;
    h.arm_explain();
    let mut rng = policy_rng(case.seed);
    let _ = h.choose(db, &case.state, &legal, &mut rng);
    let rec = h.take_explain()?;
    let pe = rec.plans.as_ref()?;
    if pe.candidates.is_empty() {
        return None;
    }
    let pairs = h.last_plan_pairs();
    let plan = pairs.iter().find_map(|p| own_part(&p.actions))?;
    let me = acting_player(&case.state);
    let seed = h.last_plan_seed();
    Some((h, plan, seed, me))
}

#[cfg_attr(debug_assertions, ignore = "release: isolated continuation")]
#[test]
fn continuation_isolated_from_prior_work() {
    let db = load_recorded_db();
    let cases = recorded_cases(&db, 12);
    let spec = look_rounds_spec();
    let mut checked = 0u32;
    for case in &cases {
        let Some((judge, plan, plan_seed, me)) = first_plan_from(&db, &spec, case) else {
            continue;
        };
        let mut quick = parse_h0(&fs::read_to_string(roundbot_path()).expect("roundbot"));
        quick.threads = 1;
        let (alone, _) = continuation_value(
            &judge,
            &mut quick,
            &db,
            &case.state,
            me,
            &plan,
            plan_seed,
            0,
            None,
        );
        for w in 1..21u32 {
            let _ = continuation_value(
                &judge,
                &mut quick,
                &db,
                &case.state,
                me,
                &plan,
                plan_seed,
                w,
                None,
            );
        }
        let (after, _) = continuation_value(
            &judge,
            &mut quick,
            &db,
            &case.state,
            me,
            &plan,
            plan_seed,
            0,
            None,
        );
        assert_eq!(
            alone.to_bits(),
            after.to_bits(),
            "continuation (plan,0) changed after 20 others at {}",
            case.label
        );
        checked += 1;
        if checked >= 3 {
            break;
        }
    }
    assert!(checked >= 1, "need an isolated continuation");
}

#[cfg_attr(debug_assertions, ignore = "release: hidden cards")]
#[test]
fn quick_side_never_sees_hidden_cards() {
    let db = load_recorded_db();
    let cases = recorded_cases(&db, 12);
    let spec = look_rounds_spec();
    let mut checked = 0u32;
    for case in &cases {
        let Some((judge, plan, plan_seed, me)) = first_plan_from(&db, &spec, case) else {
            continue;
        };
        let mut pos = deal_round_world(&judge, &case.state, me, plan_seed, 0, None);
        apply_plan(&db, &mut pos, &plan, me, false);
        if is_terminal(&pos) {
            continue;
        }
        let who = acting_player(&pos);
        let other = who.opponent();
        let n_hidden = pos.player(other).hand.len();
        if n_hidden == 0 {
            continue;
        }
        let seed = mix_seed(mix_seed(plan_seed, 0x4000), 0);
        let mut quick = parse_h0(&fs::read_to_string(roundbot_path()).expect("roundbot"));
        quick.threads = 1;
        let mut a = pos.clone();
        let (_, moves_a) = play_quick_turn(&db, &mut a, &mut quick, seed);
        let mut b = pos.clone();
        {
            let p = b.player_mut(other);
            if p.deck.len() < n_hidden {
                continue;
            }
            let mut hand = std::mem::take(&mut *p.hand);
            let mut deck = std::mem::take(&mut *p.deck);
            let take: Vec<_> = deck.drain(0..n_hidden).collect();
            deck.append(&mut hand);
            *p.hand = take;
            *p.deck = deck;
        }
        if b.player(other).hand.len() != n_hidden {
            continue;
        }
        let mut quick2 = parse_h0(&fs::read_to_string(roundbot_path()).expect("roundbot"));
        quick2.threads = 1;
        let (_, moves_b) = play_quick_turn(&db, &mut b, &mut quick2, seed);
        assert_eq!(
            moves_a, moves_b,
            "quick moves saw hidden cards at {}",
            case.label
        );
        checked += 1;
        if checked >= 3 {
            break;
        }
    }
    assert!(checked >= 1, "need a hidden-card check");
}

fn sabotage_breaks_ref(flag: impl Fn(&mut H0) + Copy) -> bool {
    let db = load_recorded_db();
    let cases = recorded_cases(&db, 12);
    let spec = look_rounds_spec();
    for case in &cases {
        let honest = compare_to_ref(&spec, &db, case, |_| {});
        let Some((true, _)) = honest else {
            continue;
        };
        if let Some((ok, _)) = compare_to_ref(&spec, &db, case, |h| flag(h)) {
            if !ok {
                return true;
            }
        }
    }
    false
}

#[cfg_attr(debug_assertions, ignore = "release: sabotage vs reference")]
#[test]
fn rounds_sabotage_breaks_reference() {
    assert!(
        sabotage_breaks_ref(|h| h.rounds_sabotage_mix_plan = true),
        "plan index in seeds must fail (b)"
    );
    assert!(
        sabotage_breaks_ref(|h| h.rounds_sabotage_look_worlds = true),
        "look worlds reused must fail (b)"
    );
    assert!(
        sabotage_breaks_ref(|h| h.rounds_sabotage_search_value = true),
        "search value instead of net must fail (b)"
    );
}

#[test]
fn terminal_continuation_is_plus_or_minus_eighty() {
    let db = load_recorded_db();
    let mut st = started(&db, 7);
    give_pp(&mut st, PlayerId::A, 7, 7);
    let slot = put_field(&db, &mut st, PlayerId::A, "88001110");
    st.player_mut(PlayerId::B).leader_defense = 1;
    let plan = vec![
        Action::Attack {
            attacker: Slot(slot),
            target: AttackTarget::Leader,
        },
        Action::EndTurn,
    ];
    let judge = parse_h0(&look_rounds_spec());
    let mut quick = parse_h0(&fs::read_to_string(roundbot_path()).expect("roundbot"));
    let me = PlayerId::A;
    let (v, searches) = continuation_value(&judge, &mut quick, &db, &st, me, &plan, 99, 0, None);
    assert_eq!(searches, 0, "plan already ended the game");
    assert_eq!(v, judge.wv);
    assert_eq!(v, 80.0);
}

#[cfg_attr(debug_assertions, ignore = "release: continuation timing")]
#[test]
fn continuation_time_before_after() {
    let db = load_recorded_db();
    let cases = recorded_cases(&db, 8);
    let spec = look_rounds_spec();
    let mut n = 0u32;
    let mut before_s = 0.0;
    let mut after_s = 0.0;
    let mut searches = 0u32;
    for case in &cases {
        let Some((judge, plan, plan_seed, me)) = first_plan_from(&db, &spec, case) else {
            continue;
        };
        let line = fs::read_to_string(roundbot_path()).expect("roundbot");
        let t0 = Instant::now();
        for w in 0..4u32 {
            let mut quick = parse_h0(&line);
            quick.arm_explain();
            let _ = continuation_value(
                &judge,
                &mut quick,
                &db,
                &case.state,
                me,
                &plan,
                plan_seed,
                w,
                None,
            );
        }
        before_s += t0.elapsed().as_secs_f64();
        let mut quick = parse_h0(&line);
        quick.capture_line = true;
        quick.threads = 1;
        let t1 = Instant::now();
        for w in 0..4u32 {
            let (_, s) = continuation_value(
                &judge,
                &mut quick,
                &db,
                &case.state,
                me,
                &plan,
                plan_seed,
                w,
                None,
            );
            searches += s;
        }
        after_s += t1.elapsed().as_secs_f64();
        n += 4;
        if n >= 12 {
            break;
        }
    }
    assert!(n >= 4, "need continuations to time");
    eprintln!(
        "continuation_time: {n} cont, before (parse+explain)/cont={:.4}s, after (reuse+capture_line)/cont={:.4}s, searches/cont={:.2}",
        before_s / f64::from(n),
        after_s / f64::from(n),
        f64::from(searches) / f64::from(n)
    );
}

fn fixtures_dir() -> PathBuf {
    crate_dir().join("tests/fixtures")
}

#[allow(dead_code)]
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
            let cap = load_json(&path);
            let ply = cap
                .get("ply")
                .and_then(|v| v.as_u64())
                .map(|p| p as usize)
                .unwrap_or(0);
            if let Some(case) = try_case(db, &path, ply, format!("{dir}/{name}")) {
                if case.state.turn >= 2 {
                    out.push(case);
                }
            }
        }
    }
}

fn spec4_cheap() -> String {
    let mut s = cheap_served(&with_threads1(SERVED_STRONG));
    s = s.replace("endpts=h0-endpts-v1", "endpts=h0-endpts-v2");
    format!("{s},{SPEC4_KEYS}")
}

fn light_rounds_spec() -> String {
    format!("{LOOK_BASE},rounds=2,roundw=8,roundp=8,roundin=12,roundbot={BUILTIN_QUICK_NAME}")
}

fn roundk_light(k: Option<f32>) -> String {
    let base =
        format!("{LOOK_BASE},rounds=2,roundw=16,roundp=8,roundin=12,roundbot={BUILTIN_QUICK_NAME}");
    match k {
        Some(v) => format!("{base},roundk={v}"),
        None => base,
    }
}

fn eval_stage_tasks(
    spec: &str,
    db: &CardDb,
    st: &State,
    plan_seed: u64,
    decoded: &[Vec<Action>],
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
        values[i] = if t.stage >= 2 && t.stage.is_multiple_of(2) {
            rounds_look_world(spec, db, st, plan, plan_seed, t.world).expect("rounds look")
        } else {
            plans_look_world(spec, db, st, plan, plan_seed, t.world).expect("plans look")
        };
    }
    values
}

fn drive_job_rounds(
    spec: &str,
    db: &CardDb,
    st: &State,
    seed: u64,
    carried: Option<Vec<Action>>,
    workers: u32,
) -> (usize, Option<u32>, Vec<(u64, Action)>, f32) {
    drive_job_rounds_sabotage(spec, db, st, seed, carried, workers, false).0
}

type JobPick = (usize, Option<u32>, Vec<(u64, Action)>, f32);

fn drive_job_rounds_sabotage(
    spec: &str,
    db: &CardDb,
    st: &State,
    seed: u64,
    carried: Option<Vec<Action>>,
    workers: u32,
    sabotage_eps: bool,
) -> (JobPick, u64) {
    let (mut job, mut step) =
        H0Job::start_skip_carried(db, st, spec, seed, 0, carried).unwrap_or_else(|e| panic!("{e}"));
    if sabotage_eps {
        job.set_roundeps_sabotage_ignore(true);
    }
    loop {
        match step {
            JobStep::Done { index, value } => {
                let rest = job.remaining_plan_steps();
                let run = job.choose_stats().rounds_continuations_run;
                return (
                    (
                        index as usize,
                        value.map(f32::to_bits),
                        rest,
                        value.unwrap_or(0.0),
                    ),
                    run,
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
                let values = eval_stage_tasks(spec, db, st, plan_seed, &decoded, &tasks, workers);
                step = job
                    .provide_tasks(db, &values, false)
                    .expect("provide_tasks");
            }
        }
    }
}

/// Count H0 job protocol steps. `dummy_tasks` skips look/rounds eval so a
/// large `roundw` still finishes in a second (the browser driver loops once
/// per step; 256 used to abort).
fn count_job_steps(spec: &str, db: &CardDb, st: &State, seed: u64, dummy_tasks: bool) -> usize {
    let (mut job, mut step) = H0Job::start(db, st, spec, seed).unwrap_or_else(|e| panic!("{e}"));
    let mut n = 0usize;
    loop {
        n += 1;
        assert!(
            n <= 4096,
            "plans job still running after 4096 steps (n={n})"
        );
        match step {
            JobStep::Done { .. } => return n,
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
                let values = if dummy_tasks {
                    vec![0.0f32; tasks.len()]
                } else {
                    let decoded: Vec<Vec<_>> = plans
                        .iter()
                        .map(|p| {
                            p.iter()
                                .map(|s| decode_engine_action(s).expect("plan action"))
                                .collect()
                        })
                        .collect();
                    eval_stage_tasks(spec, db, st, plan_seed, &decoded, &tasks, 1)
                };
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
            let (idx, bits, rest, judged) = drive_job_rounds(spec, db, st, seed, None, workers);
            host.install_remaining(rest, judged);
            (idx, bits)
        }
        PlansHostOutcome::Follow { index } => (index, tmp.last_value().map(f32::to_bits)),
        PlansHostOutcome::Search { carried } => {
            let (idx, bits, rest, judged) = drive_job_rounds(spec, db, st, seed, carried, workers);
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

#[test]
fn builtin_endpts_tables_match_files() {
    let db = load_recorded_db();
    let cases = recorded_cases(&db, 20);
    assert!(cases.len() >= 20, "need 20, got {}", cases.len());
    let models = crate_dir().join("models");
    let own_path = models.join("h0-own-v1.json");
    assert!(own_path.is_file(), "{}", own_path.display());
    let rows = [
        ("h0-endpts-v2", models.join("h0-endpts-v2.json")),
        ("h0-endpts-quick-v1", models.join("h0-endpts-quick-v1.json")),
    ];
    let _ = (builtin_endpts_v2(), builtin_endpts_quick());
    for (name, file) in &rows {
        let named = load_endpts(name).expect(name);
        let from_file =
            EndptsTable::load(file).unwrap_or_else(|e| panic!("{}: {e}", file.display()));
        let mut raw: Value =
            serde_json::from_str(&fs::read_to_string(file).expect("json")).expect("parse");
        raw["mix"]["own_net"] = Value::String(own_path.display().to_string());
        let tmp = std::env::temp_dir().join(format!("arena-{name}-own-path.json"));
        fs::write(&tmp, serde_json::to_string(&raw).expect("dump")).expect("write tmp");
        let via_path = EndptsTable::load(&tmp).unwrap_or_else(|e| panic!("path table: {e}"));
        let ha = parse_h0(&format!("h0:endpts={name}"));
        let hb = parse_h0(&format!("h0:endpts={}", file.display()));
        let hc = parse_h0(&format!("h0:endpts={}", tmp.display()));
        for case in &cases {
            if matches!(case.state.phase, Phase::Mulligan { .. } | Phase::Terminal) {
                continue;
            }
            let me = acting_player(&case.state);
            let pa = named.points(&db, &case.state, me);
            let pb = from_file.points(&db, &case.state, me);
            let pc = via_path.points(&db, &case.state, me);
            assert_eq!(pa, pb, "{name} {} points name vs file", case.label);
            assert_eq!(pa, pc, "{name} {} points name vs path-own_net", case.label);
            let ua = ha.endpts_own(&db, &case.state, me);
            let ub = hb.endpts_own(&db, &case.state, me);
            let uc = hc.endpts_own(&db, &case.state, me);
            assert_eq!(ua, ub, "{name} {} own name vs file", case.label);
            assert_eq!(ua, uc, "{name} {} own name vs path-own_net", case.label);
        }
        let _ = fs::remove_file(&tmp);
    }
}

#[cfg_attr(debug_assertions, ignore = "release: native = job workers 1/2/8")]
#[test]
fn rounds_native_job_workers_match_on_turns() {
    let db = load_recorded_db();
    let cases = recorded_cases(&db, 10);
    assert!(cases.len() >= 10, "need 10, got {}", cases.len());
    let light = light_rounds_spec();
    let full = spec4_cheap();
    let mut followed_turns = 0u32;
    let mut full_n = 0u32;
    for (i, case) in cases.iter().enumerate() {
        if matches!(case.state.phase, Phase::Mulligan { .. }) {
            continue;
        }
        let spec = if full_n < 4 {
            full_n += 1;
            &full
        } else {
            &light
        };
        let seed = case.seed.wrapping_add(i as u64);
        let native = play_own_turn_indices(spec, &db, &case.state, seed, None);
        assert!(!native.is_empty(), "{} empty native turn", case.label);
        if native.len() >= 2 {
            followed_turns += 1;
        }
        for w in [1u32, 2, 8] {
            let job = play_own_turn_indices(spec, &db, &case.state, seed, Some(w));
            assert_eq!(job, native, "{} workers={w} turn spec={}", case.label, spec);
        }
    }
    assert!(full_n >= 4, "need 4 complete-spec positions, got {full_n}");
    assert!(
        followed_turns >= 1,
        "need a multi-step own turn to cover follow"
    );
}

#[cfg_attr(debug_assertions, ignore = "release: absent roundk = roundk=1.6")]
#[test]
fn roundk_absent_matches_explicit_default_on_recorded() {
    let db = load_recorded_db();
    let cases = recorded_cases(&db, 6);
    let omitted = roundk_light(None);
    let explicit = roundk_light(Some(1.6));
    let ho = parse_h0(&omitted);
    let hx = parse_h0(&explicit);
    assert_eq!(ho.roundk, 1.6);
    assert_eq!(hx.roundk, 1.6);
    assert!(!AnyPolicy::H0(ho.clone()).spec().contains("roundk="));
    assert!(!AnyPolicy::H0(hx.clone()).spec().contains("roundk="));
    assert_eq!(AnyPolicy::H0(ho), AnyPolicy::H0(hx));
    let mut n = 0usize;
    for case in &cases {
        if matches!(case.state.phase, Phase::Mulligan { .. }) {
            continue;
        }
        n += 1;
        let a = decide(&omitted, &db, case, false, 1);
        let b = decide(&explicit, &db, case, false, 1);
        assert_eq!(a.idx, b.idx, "{} move", case.label);
        assert_eq!(a.value_bits, b.value_bits, "{} value", case.label);
        assert!(
            stats_eq(&a.stats, &b.stats),
            "{} stats\n{:?}\nvs\n{:?}",
            case.label,
            a.stats,
            b.stats
        );
        if n >= 4 {
            break;
        }
    }
    assert!(n >= 4, "need 4 non-mulligan positions, got {n}");
}

#[cfg_attr(
    debug_assertions,
    ignore = "release: larger roundk never fewer continuations"
)]
#[test]
fn larger_roundk_never_fewer_continuations_on_recorded() {
    let db = load_recorded_db();
    let cases = recorded_cases(&db, 6);
    let tight = roundk_light(Some(1.6));
    let loose = roundk_light(Some(2.2));
    let mut n = 0usize;
    for case in &cases {
        if matches!(case.state.phase, Phase::Mulligan { .. }) {
            continue;
        }
        n += 1;
        let a = decide(&tight, &db, case, false, 1);
        let b = decide(&loose, &db, case, false, 1);
        assert!(
            b.stats.rounds_continuations >= a.stats.rounds_continuations,
            "{} k=2.2 cont {} < k=1.6 {}",
            case.label,
            b.stats.rounds_continuations,
            a.stats.rounds_continuations
        );
        if n >= 4 {
            break;
        }
    }
    assert!(n >= 4, "need 4 non-mulligan positions, got {n}");
}

#[cfg_attr(debug_assertions, ignore = "release: native = job roundk=2.2")]
#[test]
fn roundk_native_equals_job() {
    let db = load_recorded_db();
    let cases = recorded_cases(&db, 6);
    let spec = roundk_light(Some(2.2));
    let h = parse_h0(&spec);
    assert_eq!(h.roundk, 2.2);
    assert_eq!(h.node_cap, 800);
    let mut n = 0usize;
    for (i, case) in cases.iter().enumerate() {
        if matches!(case.state.phase, Phase::Mulligan { .. }) {
            continue;
        }
        n += 1;
        let seed = case.seed.wrapping_add(i as u64);
        let native = play_own_turn_indices(&spec, &db, &case.state, seed, None);
        assert!(!native.is_empty(), "{} empty native turn", case.label);
        for w in [1u32, 8] {
            let job = play_own_turn_indices(&spec, &db, &case.state, seed, Some(w));
            assert_eq!(job, native, "{} job workers={w}", case.label);
        }
        if n >= 3 {
            break;
        }
    }
    assert!(n >= 3, "need 3 non-mulligan positions, got {n}");
}

/// `py/serve.py` `DEFAULT_STRONG` (v110 / endpts-v5 / hand-v2 / set 11).
/// Also used by tests that only `slow.yml` runs; before changing a served string, run by hand:
/// `cargo test --release --test h0_rounds served_strong -- --ignored`,
/// `cargo test --release --test h0_plan_lines -- --ignored`,
/// `cargo test --release --test h0_serve_v108 -- --ignored`.
/// Slow job of the owner position: `okcheck_owner_position_job_agrees` (ignored in CI).
const SERVED_STRONG_NOW: &str = "h0:nodes=8000,horizon=3,k=4,tkill=10000,tkroll=8,hbcheck=2000,fuseguard=1,okill=15,hbk=16,alloc=world,threads=8,lostrank=4000,order=h0-order-v60,oorder=h0-order-v60,oopen=1,ocut=1,onext=0,deal=block,net=h0-value-v112,mull=leaf,mulls=256,mullcards=h0-mullcards-v4,mulldeals=256,osteps=12,xrules=thestae1+pp4+keep1+combo3,endpts=h0-endpts-v7,hand=h0-hand-v2,plans=24,planw=4,planin=30,planoopen=3,planhres=1600,rounds=3,roundavg=4-4,roundw=32,roundp=24,roundin=30,roundshare=0.9/0.9/0.9/0.9/0.9,roundn0=8,roundbot=h0-quick-v9,beam=12,depth=10,roundown=0.4,planfirst=1,planbonus=1,planvar=3,planvarof=2,planbot=h0-quick-v8,roundline=1,planvarp=24,planvarin=60,rounddrop=0.02,roundeps=0.05,roundgrow=1,planrace=1,planpol=8,okcheck=32,endw=4096,endp=12,endcost=0.0002,endpk=8,endcap=5,endsd=27,endabs=4,endscreen=16,endearly=3,lostrace=1,trim=1,rsync=1";
/// `py/serve.py` `DEFAULT_MAX` (same slow-test hand-run note as `SERVED_STRONG_NOW` above).
const SERVED_MAX_NOW: &str = "h0:nodes=8000,horizon=3,k=4,tkill=10000,tkroll=8,hbcheck=2000,fuseguard=1,okill=15,hbk=16,alloc=world,threads=8,lostrank=4000,order=h0-order-v60,oorder=h0-order-v60,oopen=1,ocut=1,onext=0,deal=block,net=h0-value-v112,mull=leaf,mulls=256,mullcards=h0-mullcards-v4,mulldeals=512,osteps=12,xrules=thestae1+pp4+keep1+combo3,endpts=h0-endpts-v7,hand=h0-hand-v2,plans=24,planw=4,planin=30,planoopen=3,planhres=1600,rounds=3,roundavg=4-4,roundw=96,roundp=24,roundin=30,roundshare=0.9/0.9/0.9/0.9/0.9,roundn0=8,roundbot=h0-quick-v9,beam=12,depth=10,roundown=0.4,planfirst=1,planbonus=1,planvar=3,planvarof=2,planbot=h0-quick-v8,roundline=1,planvarp=24,planvarin=60,rounddrop=0.02,roundeps=0.05,roundgrow=1,planrace=1,planpol=8,okcheck=32,endw=4096,endp=20,endcost=0.00005,endpk=8,endcap=5,endsd=27,endabs=4,endscreen=32,endearly=3,lostrace=1,trim=1,rsync=1";
/// Full strength as served in PR #273 (kill check, no games to the end).
const FORMER_SERVED_STRONG_OKCHECK: &str = "h0:nodes=32000,horizon=3,k=4,tkill=10000,tkroll=8,hbcheck=2000,fuseguard=1,okill=15,hbk=16,alloc=world,threads=8,lostrank=4000,order=h0-order-v59,oorder=h0-order-v59,oopen=1,ocut=1,onext=0,deal=block,net=h0-value-v108,mull=leaf,mulls=256,mullcards=h0-mullcards-v3,osteps=12,xrules=thestae1+pp4+keep1+combo3,endpts=h0-endpts-v4,hand=h0-hand-v2,plans=24,planw=16,planin=30,planoopen=3,planhres=1600,rounds=2,roundw=256,roundp=24,roundin=30,roundshare=0.9/0.9/0.9/0.9/0.9,roundn0=8,roundbot=h0-quick-v5,beam=12,depth=10,roundown=0.4,planfirst=1,planbonus=1,planvar=1,planbot=h0-quick-v5,roundline=1,planvarp=8,rounddrop=0.02,roundeps=0.05,roundgrow=1,planrace=1,planpol=8,okcheck=32";
/// Max as served in PR #273.
const FORMER_SERVED_MAX_OKCHECK: &str = "h0:nodes=256000,horizon=3,k=4,tkill=10000,tkroll=8,hbcheck=2000,fuseguard=1,okill=15,hbk=16,alloc=world,threads=8,lostrank=4000,order=h0-order-v59,oorder=h0-order-v59,oopen=1,ocut=1,onext=0,deal=block,net=h0-value-v108,mull=leaf,mulls=256,mullcards=h0-mullcards-v3,osteps=12,xrules=thestae1+pp4+keep1+combo3,endpts=h0-endpts-v4,hand=h0-hand-v2,plans=24,planw=16,planin=40,planoopen=3,planhres=1600,rounds=2,roundw=1024,roundp=32,roundin=40,roundshare=0.9/0.9/0.9/0.9/0.9,roundn0=8,roundbot=h0-quick-v5,beam=12,depth=10,roundown=0.4,planfirst=1,planbonus=1,planvar=1,planbot=h0-quick-v5,roundline=1,planvarp=8,rounddrop=0.01,roundeps=0.02,roundgrow=1,planrace=1,planpol=8,endw=512,endp=8,okcheck=32";
/// Full strength as served in PR #267 (policy-network race, no kill check).
const FORMER_SERVED_STRONG_RACE: &str = "h0:nodes=32000,horizon=3,k=4,tkill=10000,tkroll=8,hbcheck=2000,fuseguard=1,okill=15,hbk=16,alloc=world,threads=8,lostrank=4000,order=h0-order-v59,oorder=h0-order-v59,oopen=1,ocut=1,onext=0,deal=block,net=h0-value-v108,mull=leaf,mulls=256,mullcards=h0-mullcards-v3,osteps=12,xrules=thestae1+pp4+keep1+combo3,endpts=h0-endpts-v4,hand=h0-hand-v2,plans=24,planw=16,planin=30,planoopen=3,planhres=1600,rounds=2,roundw=256,roundp=24,roundin=30,roundshare=0.9/0.9/0.9/0.9/0.9,roundn0=8,roundbot=h0-quick-v5,beam=12,depth=10,roundown=0.4,planfirst=1,planbonus=1,planvar=1,planbot=h0-quick-v5,roundline=1,planvarp=8,rounddrop=0.02,roundeps=0.05,roundgrow=1,planrace=1,planpol=8";
/// Full strength as served until brief X41 (fewer practice games, v108 nets).
const FORMER_SERVED_STRONG_FEWER: &str = "h0:nodes=8000,horizon=3,k=4,tkill=10000,tkroll=8,hbcheck=2000,fuseguard=1,okill=15,hbk=16,alloc=world,threads=8,lostrank=4000,order=h0-order-v59,oorder=h0-order-v59,oopen=1,ocut=1,onext=0,deal=block,net=h0-value-v108,mull=leaf,mulls=256,mullcards=h0-mullcards-v3,osteps=12,xrules=thestae1+pp4+keep1+combo3,endpts=h0-endpts-v4,hand=h0-hand-v2,plans=24,planw=4,planin=30,planoopen=3,planhres=1600,rounds=2,roundw=32,roundp=24,roundin=30,roundshare=0.9/0.9/0.9/0.9/0.9,roundn0=8,roundbot=h0-quick-v5,beam=12,depth=10,roundown=0.4,planfirst=1,planbonus=1,planvar=1,planbot=h0-quick-v5,roundline=1,planvarp=8,rounddrop=0.02,roundeps=0.05,roundgrow=1,planrace=1,planpol=8,okcheck=32,endw=1024,endp=12,endcost=0.001,endpk=4";
/// Max as served until brief X41 (fewer practice games, v108 nets).
const FORMER_SERVED_MAX_FEWER: &str = "h0:nodes=64000,horizon=3,k=4,tkill=10000,tkroll=8,hbcheck=2000,fuseguard=1,okill=15,hbk=16,alloc=world,threads=8,lostrank=4000,order=h0-order-v59,oorder=h0-order-v59,oopen=1,ocut=1,onext=0,deal=block,net=h0-value-v108,mull=leaf,mulls=256,mullcards=h0-mullcards-v3,osteps=12,xrules=thestae1+pp4+keep1+combo3,endpts=h0-endpts-v4,hand=h0-hand-v2,plans=24,planw=4,planin=40,planoopen=3,planhres=1600,rounds=2,roundw=32,roundp=32,roundin=40,roundshare=0.9/0.9/0.9/0.9/0.9,roundn0=8,roundbot=h0-quick-v5,beam=12,depth=10,roundown=0.4,planfirst=1,planbonus=1,planvar=1,planbot=h0-quick-v5,roundline=1,planvarp=8,rounddrop=0.01,roundeps=0.02,roundgrow=1,planrace=1,planpol=8,endw=1024,endp=16,okcheck=32,endcost=0.001,endpk=4";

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

fn drop_h0_key(spec: &str, key: &str) -> String {
    let spec = spec.trim();
    assert!(spec.starts_with("h0:"), "{spec}");
    let parts: Vec<String> = spec[3..]
        .split(',')
        .map(|p| p.trim().to_string())
        .filter(|p| !p.is_empty() && p.split('=').next() != Some(key))
        .collect();
    format!("h0:{}", parts.join(","))
}

/// Served string plus `planadapt=2` immediately before `planfirst=1`.
fn with_planadapt2(spec: &str) -> String {
    assert!(
        spec.contains("planfirst=1"),
        "with_planadapt2 needs planfirst=1: {spec}"
    );
    assert!(
        !spec.contains("planadapt="),
        "with_planadapt2 on a spec that already has planadapt: {spec}"
    );
    spec.replace("planfirst=1", "planadapt=2,planfirst=1")
}

fn cheap_served_rounds() -> String {
    // Roundown / planadapt identity stays on the pre-X28d plan list.
    let mut s = cheap_served_now(SERVED_STRONG_NOW);
    for key in [
        "planfirst",
        "planbonus",
        "planvar",
        "planvarof",
        "planvarp",
        "planvarin",
        "planbot",
        "roundline",
        "planpol",
        "planrace",
        "rounddrop",
        "roundeps",
        "roundgrow",
        "endw",
        "endp",
        "endcost",
        "endpk",
        "planadapt",
    ] {
        s = drop_h0_key(&s, key);
    }
    s
}

fn cheap_served_now(spec: &str) -> String {
    patch_h0_keys(
        spec,
        &[
            ("nodes", "80"),
            ("k", "1"),
            ("threads", "1"),
            ("tkill", "0"),
            ("tkroll", "0"),
            ("hbcheck", "0"),
            ("hbk", "0"),
            ("okill", "0"),
            ("lostrank", "0"),
            ("plans", "8"),
            ("planw", "4"),
            ("planin", "4"),
            ("roundw", "8"),
            ("roundp", "8"),
            ("roundin", "4"),
            ("beam", "1"),
            ("depth", "1"),
            ("planpol", "2"),
            ("endw", "8"),
            ("endp", "2"),
            ("endscreen", "4"),
        ],
    )
}

fn roundown_light() -> String {
    format!(
        "{LOOK_BASE},endpts=h0-endpts-v3,rounds=2,roundw=8,roundp=8,roundin=12,roundbot={BUILTIN_QUICK_NAME},roundown=0.4"
    )
}

fn expected_roundown_value(judge: &H0, db: &CardDb, pos: &State, me: PlayerId) -> f32 {
    if let Some(w) = pos.winner {
        return if w == me { judge.wv } else { -judge.wv };
    }
    if matches!(pos.phase, Phase::Terminal) {
        return 0.0;
    }
    let clip = judge.evaluate(db, pos, me).clamp(-ROUND_CLIP, ROUND_CLIP);
    if judge.roundown == 0.0 || acting_player(pos) != me {
        return clip;
    }
    let u = judge.endpts_own(db, pos, me.opponent()).unwrap_or(0.0) as f32;
    let own = (-u).clamp(-ROUND_CLIP, ROUND_CLIP);
    (1.0 - judge.roundown) * clip + judge.roundown * own
}

/// (a) Without the key, and with `roundown=0`: identical action, score, counters.
#[cfg_attr(debug_assertions, ignore = "release: 40 roundown=0 identity")]
#[test]
fn roundown_zero_equals_parent() {
    let db = load_recorded_db();
    let cases = recorded_cases(&db, 40);
    assert!(cases.len() >= 40, "need 40, got {}", cases.len());
    let spec = cheap_served_rounds().replace(",roundown=0.4", "");
    let zero = format!("{spec},roundown=0");
    for case in &cases {
        let a = decide(&spec, &db, case, false, 1);
        let b = decide(&zero, &db, case, false, 1);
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

/// (b) `roundown=0.4`: continuation value matches evaluate / endpts_own on the end.
#[cfg_attr(debug_assertions, ignore = "release: roundown continuation formula")]
#[test]
fn roundown_continuation_matches_formula() {
    let db = load_recorded_db();
    let cases = recorded_cases(&db, 16);
    let spec = roundown_light();
    let mut checked = 0u32;
    let mut mixed = 0u32;
    for case in &cases {
        let Some((judge, plan, plan_seed, me)) = first_plan_from(&db, &spec, case) else {
            continue;
        };
        assert!((judge.roundown - 0.4).abs() < 1e-6);
        let mut quick = parse_h0(&fs::read_to_string(roundbot_path()).expect("roundbot"));
        quick.threads = 1;
        for w in 0..4u32 {
            let (v, _, end) = continuation_value_end(
                &judge,
                &mut quick,
                &db,
                &case.state,
                me,
                &plan,
                plan_seed,
                w,
                None,
            );
            let want = expected_roundown_value(&judge, &db, &end, me);
            assert_eq!(
                v.to_bits(),
                want.to_bits(),
                "formula {} world {w}: {v} vs {want}",
                case.label
            );
            if !is_terminal(&end) && acting_player(&end) == me {
                mixed += 1;
            }
            checked += 1;
        }
        if checked >= 40 {
            break;
        }
    }
    assert!(checked >= 40, "need 10 positions × 4 worlds, got {checked}");
    assert!(mixed >= 1, "need a non-terminal mix leaf, got {mixed}");
}

/// (c) `roundown=0.4` without endpts / own_net / rounds, and `roundown=1.2`.
#[test]
fn roundown_parse_errors() {
    let bot = BUILTIN_QUICK_NAME;
    let err = AnyPolicy::parse_spec("h0:roundown=0.4").unwrap_err();
    assert!(err.contains("rounds") && err.contains("roundown"), "{err}");
    let err = AnyPolicy::parse_spec(&format!(
        "h0:alloc=world,plans=4,planw=4,rounds=2,roundbot={bot},roundown=0.4"
    ))
    .unwrap_err();
    assert!(err.contains("endpts") && err.contains("roundown"), "{err}");
    let err = AnyPolicy::parse_spec(&format!(
        "h0:alloc=world,plans=4,planw=4,rounds=2,roundbot={bot},endpts=h0-endpts-v1,roundown=0.4"
    ))
    .unwrap_err();
    assert!(err.contains("own_net") && err.contains("roundown"), "{err}");
    let err = AnyPolicy::parse_spec("h0:roundown=1.2").unwrap_err();
    assert!(err.contains("roundown") && err.contains("range"), "{err}");
}

/// (d) `roundown=0.4`: threads 1/3/8, job mode, and the look-world pool agree.
#[cfg_attr(debug_assertions, ignore = "release: roundown threads/job/pool")]
#[test]
fn roundown_threads_job_pool_agree() {
    let db = load_recorded_db();
    let cases = recorded_cases(&db, 10);
    assert!(cases.len() >= 10, "need 10, got {}", cases.len());
    let spec = roundown_light();
    for (i, case) in cases.iter().enumerate() {
        if matches!(case.state.phase, Phase::Mulligan { .. }) {
            continue;
        }
        let t1 = decide(&spec, &db, case, true, 1);
        for th in [3u32, 8] {
            let got = decide(&spec, &db, case, true, th);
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
        let seed = case.seed.wrapping_add(i as u64);
        let native = play_own_turn_indices(&spec, &db, &case.state, seed, None);
        assert!(!native.is_empty(), "{} empty native turn", case.label);
        for w in [1u32, 8] {
            let job = play_own_turn_indices(&spec, &db, &case.state, seed, Some(w));
            assert_eq!(job, native, "{} job workers={w}", case.label);
        }
    }
}

/// (e) Explain `actions` of every plan with `round_count>0`.
#[cfg_attr(debug_assertions, ignore = "release: roundown explain actions")]
#[test]
fn roundown_explain_plan_actions() {
    let db = load_recorded_db();
    let cases = recorded_cases(&db, 16);
    let spec = roundown_light();
    let mut n = 0u32;
    for case in &cases {
        let legal = legal_actions(&db, &case.state);
        let mut h = parse_h0(&spec);
        h.threads = 1;
        h.arm_explain();
        let mut rng = policy_rng(case.seed);
        let idx = h.choose(&db, &case.state, &legal, &mut rng);
        let rec = h.take_explain().expect("explain");
        let Some(pe) = rec.plans.as_ref() else {
            continue;
        };
        let me = acting_player(&case.state);
        let plan_seed = h.last_plan_seed();
        let mut any = false;
        for (ci, c) in pe.candidates.iter().enumerate() {
            if c.round_count == 0 {
                continue;
            }
            any = true;
            assert!(
                !c.actions.is_empty(),
                "{} cand {ci} missing actions",
                case.label
            );
            assert_eq!(
                c.actions.first(),
                Some(&c.action),
                "{} cand {ci} first != action",
                case.label
            );
            if c.round_count >= 2 {
                assert!(
                    c.round_sd.is_some(),
                    "{} cand {ci} missing round_sd",
                    case.label
                );
            } else {
                assert!(
                    c.round_sd.is_none(),
                    "{} cand {ci} unexpected round_sd",
                    case.label
                );
            }
            let mut pos =
                deal_plan_world(&h, &case.state, me, plan_seed, 0, None, false, None, None);
            let turn = pos.turn;
            for (si, neu) in c.actions.iter().enumerate() {
                let step_legal = legal_actions(&db, &pos);
                let act = from_neutral(&pos, neu)
                    .unwrap_or_else(|| panic!("{} cand {ci} step {si} from_neutral", case.label));
                assert!(
                    step_legal.iter().any(|a| a == &act),
                    "{} cand {ci} step {si} not legal",
                    case.label
                );
                apply(&db, &mut pos, act)
                    .unwrap_or_else(|_| panic!("{} cand {ci} step {si} apply", case.label));
            }
            let ended = is_terminal(&pos)
                || acting_player(&pos) != me
                || pos.turn != turn
                || matches!(c.actions.last(), Some(NeutralAction::EndTurn { .. }));
            assert!(ended, "{} cand {ci} did not end the turn", case.label);
            assert!(
                matches!(c.actions.last(), Some(NeutralAction::EndTurn { .. })),
                "{} cand {ci} last is not end_turn",
                case.label
            );
        }
        if !any {
            continue;
        }
        let chosen = &pe.candidates[pe.chosen];
        assert_eq!(
            chosen.action,
            to_neutral(&case.state, &legal[idx]),
            "{} chosen first != bot action",
            case.label
        );
        n += 1;
        if n >= 10 {
            break;
        }
    }
    assert!(n >= 10, "need 10 positions with round_count>0, got {n}");
}

/// (f) Sabotage: own view, sign of `u`, mix on won games — each must fail.
#[cfg_attr(debug_assertions, ignore = "release: roundown sabotage")]
#[test]
fn roundown_sabotage() {
    let db = load_recorded_db();
    let cases = recorded_cases(&db, 16);
    let spec = roundown_light();
    let mut view_broke = false;
    let mut sign_broke = false;
    for case in &cases {
        let Some((mut judge, plan, plan_seed, me)) = first_plan_from(&db, &spec, case) else {
            continue;
        };
        let mut quick = parse_h0(&fs::read_to_string(roundbot_path()).expect("roundbot"));
        quick.threads = 1;
        for w in 0..4u32 {
            let (honest, _, end) = continuation_value_end(
                &judge,
                &mut quick,
                &db,
                &case.state,
                me,
                &plan,
                plan_seed,
                w,
                None,
            );
            if is_terminal(&end) || acting_player(&end) != me {
                continue;
            }
            let u_me = judge.endpts_own(&db, &end, me);
            let u_opp = judge.endpts_own(&db, &end, me.opponent());
            if u_me != u_opp {
                judge.rounds_sabotage_own_view = true;
                let (got, _) = continuation_value(
                    &judge,
                    &mut quick,
                    &db,
                    &case.state,
                    me,
                    &plan,
                    plan_seed,
                    w,
                    None,
                );
                judge.rounds_sabotage_own_view = false;
                if got.to_bits() != honest.to_bits() {
                    view_broke = true;
                }
            }
            if u_opp.unwrap_or(0.0) != 0.0 {
                judge.rounds_sabotage_own_sign = true;
                let (got, _) = continuation_value(
                    &judge,
                    &mut quick,
                    &db,
                    &case.state,
                    me,
                    &plan,
                    plan_seed,
                    w,
                    None,
                );
                judge.rounds_sabotage_own_sign = false;
                if got.to_bits() != honest.to_bits() {
                    sign_broke = true;
                }
            }
        }
        if view_broke && sign_broke {
            break;
        }
    }
    assert!(view_broke, "u from the bot's own view must fail");
    assert!(sign_broke, "the sign of u must fail");

    let mut st = started(&db, 7);
    give_pp(&mut st, PlayerId::A, 7, 7);
    let slot = put_field(&db, &mut st, PlayerId::A, "88001110");
    st.player_mut(PlayerId::B).leader_defense = 1;
    let plan = vec![
        Action::Attack {
            attacker: Slot(slot),
            target: AttackTarget::Leader,
        },
        Action::EndTurn,
    ];
    let mut judge = parse_h0(&roundown_light());
    let mut quick = parse_h0(&fs::read_to_string(roundbot_path()).expect("roundbot"));
    let me = PlayerId::A;
    let (honest, _) = continuation_value(&judge, &mut quick, &db, &st, me, &plan, 99, 0, None);
    assert_eq!(honest, judge.wv);
    judge.rounds_sabotage_mix_won = true;
    let (got, _) = continuation_value(&judge, &mut quick, &db, &st, me, &plan, 99, 0, None);
    assert_ne!(
        got.to_bits(),
        honest.to_bits(),
        "mix applied to a won game must fail"
    );
}

#[cfg_attr(debug_assertions, ignore = "release: roundown timing 20 positions")]
#[test]
fn roundown_timing_twenty() {
    let db = load_recorded_db();
    let cases = recorded_cases(&db, 20);
    assert!(cases.len() >= 20, "need 20, got {}", cases.len());
    let off = cheap_served_rounds().replace(",roundown=0.4", "");
    let on = format!("{off},roundown=0.4");
    let mut off_s = 0.0;
    let mut on_s = 0.0;
    for case in &cases {
        let t0 = Instant::now();
        let _ = decide(&off, &db, case, false, 1);
        off_s += t0.elapsed().as_secs_f64();
        let t1 = Instant::now();
        let _ = decide(&on, &db, case, false, 1);
        on_s += t1.elapsed().as_secs_f64();
    }
    let n = cases.len() as f64;
    eprintln!(
        "roundown_timing_twenty: {n} positions, threads=1, off={:.4}s/dec, roundown=0.4={:.4}s/dec",
        off_s / n,
        on_s / n
    );
}

fn planadapt_light() -> String {
    format!(
        "{LOOK_BASE},rounds=2,roundw=8,roundp=8,roundin=12,roundbot={BUILTIN_QUICK_NAME},planadapt=1"
    )
}

fn own_plans_from(h: &H0) -> Vec<Vec<Action>> {
    let mut out = Vec::new();
    let mut seen = HashSet::new();
    for p in h.last_plan_pairs() {
        let Some(q) = own_part(&p.actions) else {
            continue;
        };
        let k = format!("{q:?}");
        if seen.insert(k) {
            out.push(q);
        }
    }
    out
}

fn find_drawing_plan(
    db: &CardDb,
    spec: &str,
    cases: &[Case],
) -> Option<(Case, H0, Vec<Action>, u64, PlayerId)> {
    for case in cases {
        let legal = legal_actions(db, &case.state);
        if legal.len() < 2 || matches!(case.state.phase, Phase::Mulligan { .. }) {
            continue;
        }
        let mut h = parse_h0(spec);
        h.threads = 1;
        h.arm_explain();
        let mut rng = policy_rng(case.seed);
        let _ = h.choose(db, &case.state, &legal, &mut rng);
        let me = acting_player(&case.state);
        let plan_seed = h.last_plan_seed();
        if plan_seed == 0 {
            continue;
        }
        for plan in own_plans_from(&h) {
            for w in 0..8u32 {
                let mut pos =
                    deal_plan_world(&h, &case.state, me, plan_seed, w, None, false, None, None);
                if planadapt_split(db, &mut pos, &plan, me, false, false).is_some() {
                    return Some((
                        Case {
                            label: case.label.clone(),
                            state: case.state.clone(),
                            seed: case.seed,
                        },
                        h,
                        plan,
                        plan_seed,
                        me,
                    ));
                }
            }
        }
    }
    None
}

/// (a) Without the key, and with `planadapt=0`: identical action, score, counters.
#[cfg_attr(debug_assertions, ignore = "release: 40 planadapt=0 identity")]
#[test]
fn planadapt_zero_equals_parent() {
    let db = load_recorded_db();
    let cases = recorded_cases(&db, 40);
    assert!(cases.len() >= 40, "need 40, got {}", cases.len());
    let spec = cheap_served_rounds();
    let zero = format!("{spec},planadapt=0");
    for case in &cases {
        let a = decide(&spec, &db, case, false, 1);
        let b = decide(&zero, &db, case, false, 1);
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

/// (b) A drawing plan's look values in worlds 0..=7 match (a)/(b) and the rule.
#[cfg_attr(debug_assertions, ignore = "release: planadapt look formula")]
#[test]
fn planadapt_look_matches_formula() {
    let db = load_recorded_db();
    let cases = recorded_cases(&db, 24);
    let spec = planadapt_light();
    let Some((case, judge, plan, plan_seed, me)) = find_drawing_plan(&db, &spec, &cases) else {
        panic!("need a plan that draws with play left");
    };
    assert!(judge.planadapt);
    let rec = {
        let legal = legal_actions(&db, &case.state);
        let mut h = parse_h0(&spec);
        h.threads = 1;
        h.arm_explain();
        let mut rng = policy_rng(case.seed);
        let _ = h.choose(&db, &case.state, &legal, &mut rng);
        h.take_explain()
    };
    let mut adapted = 0u32;
    let mut drew = 0u32;
    for w in 0..8u32 {
        let mut pos = deal_plan_world(
            &judge,
            &case.state,
            me,
            plan_seed,
            w,
            None,
            false,
            None,
            None,
        );
        let mut split = pos.clone();
        let Some(rest) = planadapt_split(&db, &mut split, &plan, me, false, false) else {
            let mut got = pos.clone();
            let took = apply_plan_adapt(
                &judge,
                &db,
                &mut got,
                &plan,
                me,
                planadapt_seed(plan_seed, w, PLANADAPT_LOOK_SALT),
            );
            assert!(!took, "{} world {w} adapted without a split", case.label);
            let want = {
                let mut a = pos;
                apply_plan(&db, &mut a, &plan, me, false);
                plan_end_value(&judge, &db, &a, me, &case.state)
            };
            let got_v = plan_end_value(&judge, &db, &got, me, &case.state);
            assert_eq!(
                got_v.to_bits(),
                want.to_bits(),
                "{} world {w} no-split",
                case.label
            );
            continue;
        };
        drew += 1;
        let mut a_pos = split.clone();
        let mut b_pos = split;
        apply_plan(&db, &mut a_pos, rest, me, false);
        let mut quick = parse_h0(BUILTIN_QUICK_SPEC);
        quick.threads = 1;
        play_quick_turn(
            &db,
            &mut b_pos,
            &mut quick,
            planadapt_seed(plan_seed, w, PLANADAPT_LOOK_SALT),
        );
        let wa = own_word(&judge, &db, &a_pos, me);
        let wb = own_word(&judge, &db, &b_pos, me);
        let take_b = wb > wa + 1.0e-3;
        if take_b {
            adapted += 1;
        }
        let end = if take_b { b_pos } else { a_pos };
        let want = plan_end_value(&judge, &db, &end, me, &case.state);
        let took = apply_plan_adapt(
            &judge,
            &db,
            &mut pos,
            &plan,
            me,
            planadapt_seed(plan_seed, w, PLANADAPT_LOOK_SALT),
        );
        assert_eq!(took, take_b, "{} world {w} adapted flag", case.label);
        let got = plan_end_value(&judge, &db, &pos, me, &case.state);
        assert_eq!(
            got.to_bits(),
            want.to_bits(),
            "{} world {w}: {got} vs {want}",
            case.label
        );
        assert_eq!(hash(&pos), hash(&end), "{} world {w} end hash", case.label);
    }
    assert!(drew >= 1, "need a drawing world, got {drew}");
    if let Some(pe) = rec.as_ref().and_then(|r| r.plans.as_ref()) {
        let n = pe.candidates.iter().map(|c| c.adapted).sum::<u32>();
        if n > 0 {
            assert!(
                adapted > 0,
                "{} explain adapted={n} but formula adapted=0",
                case.label
            );
        }
    }
}

/// (c) Two plans with the same prefix up to the draw: (b) ends in the same position.
#[cfg_attr(debug_assertions, ignore = "release: planadapt shared (b)")]
#[test]
fn planadapt_same_prefix_same_b() {
    let db = load_recorded_db();
    let cases = recorded_cases(&db, 24);
    let spec = planadapt_light();
    let Some((case, judge, plan, plan_seed, me)) = find_drawing_plan(&db, &spec, &cases) else {
        panic!("need a drawing plan");
    };
    let mut found = false;
    for w in 0..8u32 {
        let dealt = deal_plan_world(
            &judge,
            &case.state,
            me,
            plan_seed,
            w,
            None,
            false,
            None,
            None,
        );
        let mut split = dealt.clone();
        let Some(rest) = planadapt_split(&db, &mut split, &plan, me, false, false) else {
            continue;
        };
        let prefix_len = plan.len() - rest.len();
        let mut plan_alt = plan[..prefix_len].to_vec();
        if rest.is_empty() {
            plan_alt.push(Action::EndTurn);
        }
        assert_ne!(
            plan_alt, plan,
            "{} world {w} rest was not distinct",
            case.label
        );
        let seed = planadapt_seed(plan_seed, w, PLANADAPT_LOOK_SALT);
        let mut split_alt = dealt.clone();
        let some_alt = planadapt_split(&db, &mut split_alt, &plan_alt, me, false, false);
        assert!(
            some_alt.is_some(),
            "{} world {w} alt did not split",
            case.label
        );
        assert_eq!(
            hash(&split),
            hash(&split_alt),
            "{} world {w} post-draw",
            case.label
        );
        let mut b1 = split.clone();
        let mut b2 = split_alt;
        let mut q1 = parse_h0(BUILTIN_QUICK_SPEC);
        let mut q2 = parse_h0(BUILTIN_QUICK_SPEC);
        q1.threads = 1;
        q2.threads = 1;
        play_quick_turn(&db, &mut b1, &mut q1, seed);
        play_quick_turn(&db, &mut b2, &mut q2, seed);
        assert_eq!(hash(&b1), hash(&b2), "{} world {w} (b) hash", case.label);
        found = true;
        break;
    }
    assert!(found, "need a drawing world for the shared-(b) check");
}

/// (d) `planadapt=1` without plans or without roundbot, and `planadapt=2`.
#[test]
fn planadapt_parse_errors() {
    let bot = BUILTIN_QUICK_NAME;
    let err = AnyPolicy::parse_spec("h0:planadapt=1").unwrap_err();
    assert!(err.contains("plans") && err.contains("planadapt"), "{err}");
    let err = AnyPolicy::parse_spec("h0:alloc=world,plans=4,planw=4,planadapt=1").unwrap_err();
    assert!(
        err.contains("roundbot") && err.contains("planadapt"),
        "{err}"
    );
    let err = AnyPolicy::parse_spec("h0:planadapt=2").unwrap_err();
    assert!(err.contains("planadapt"), "{err}");
    let off = parse_h0("h0:nodes=100");
    assert!(!off.planadapt);
    assert!(!AnyPolicy::H0(off).spec().contains("planadapt="));
    let zero = parse_h0(&format!(
        "h0:nodes=80,alloc=world,plans=4,planw=4,rounds=2,roundbot={bot},planadapt=0"
    ));
    assert!(!zero.planadapt);
    assert!(!AnyPolicy::H0(zero).spec().contains("planadapt="));
    let on = parse_h0(&format!(
        "h0:nodes=80,alloc=world,plans=4,planw=4,rounds=2,roundbot={bot},planadapt=1"
    ));
    assert!(on.planadapt);
    let printed = AnyPolicy::H0(on).spec();
    assert!(printed.contains("planadapt=1"), "{printed}");
}

/// (e) `planadapt=1`: threads 1/3/8, job mode, and the look-world pool agree.
#[cfg_attr(debug_assertions, ignore = "release: planadapt threads/job/pool")]
#[test]
fn planadapt_threads_job_pool_agree() {
    let db = load_recorded_db();
    let cases = recorded_cases(&db, 10);
    assert!(cases.len() >= 10, "need 10, got {}", cases.len());
    let spec = planadapt_light();
    for (i, case) in cases.iter().enumerate() {
        if matches!(case.state.phase, Phase::Mulligan { .. }) {
            continue;
        }
        let t1 = decide(&spec, &db, case, true, 1);
        for th in [3u32, 8] {
            let got = decide(&spec, &db, case, true, th);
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
        let seed = case.seed.wrapping_add(i as u64);
        let native = play_own_turn_indices(&spec, &db, &case.state, seed, None);
        assert!(!native.is_empty(), "{} empty native turn", case.label);
        for w in [1u32, 8] {
            let job = play_own_turn_indices(&spec, &db, &case.state, seed, Some(w));
            assert_eq!(job, native, "{} job workers={w}", case.label);
        }
    }
}

/// A normal (no-explain) pool decision must not replay look worlds for `adapted`.
#[cfg_attr(debug_assertions, ignore = "release: pool skips look adapted replay")]
#[test]
fn planadapt_pool_skips_look_adapted_replay() {
    let db = load_recorded_db();
    let cases = recorded_cases(&db, 6);
    let spec = planadapt_light();
    let _ = take_count_look_adapted_calls();
    let mut ran = 0u32;
    for (i, case) in cases.iter().enumerate() {
        if matches!(case.state.phase, Phase::Mulligan { .. }) {
            continue;
        }
        let seed = case.seed.wrapping_add(i as u64);
        let job = play_own_turn_indices(&spec, &db, &case.state, seed, Some(1));
        assert!(!job.is_empty(), "{} empty pool turn", case.label);
        ran += 1;
        if ran >= 3 {
            break;
        }
    }
    assert!(ran >= 1, "need a pool decision");
    assert_eq!(
        take_count_look_adapted_calls(),
        0,
        "normal pool decision must not replay look worlds for adapted"
    );
}

/// (f) Sabotage: worse end, seed depends on the plan's number, key ignored in rounds.
#[cfg_attr(debug_assertions, ignore = "release: planadapt sabotage")]
#[test]
fn planadapt_sabotage() {
    let db = load_recorded_db();
    let cases = recorded_cases(&db, 40);
    let spec = planadapt_light();
    let mut worse_broke = false;
    let mut mix_broke = false;
    let mut skip_broke = false;
    let mut splits = 0u32;
    let mut searches = 0u32;
    for case in &cases {
        let legal = legal_actions(&db, &case.state);
        if legal.len() < 2 || matches!(case.state.phase, Phase::Mulligan { .. }) {
            continue;
        }
        let mut h = parse_h0(&spec);
        h.threads = 1;
        let mut rng = policy_rng(case.seed);
        let _ = h.choose(&db, &case.state, &legal, &mut rng);
        let me = acting_player(&case.state);
        let plan_seed = h.last_plan_seed();
        if plan_seed == 0 {
            continue;
        }
        for plan in own_plans_from(&h) {
            for w in 0..8u32 {
                let dealt =
                    deal_plan_world(&h, &case.state, me, plan_seed, w, None, false, None, None);
                let seed = planadapt_seed(plan_seed, w, PLANADAPT_LOOK_SALT);
                let mut split = dealt.clone();
                if planadapt_split(&db, &mut split, &plan, me, false, false).is_none() {
                    continue;
                }
                splits += 1;
                let mut honest = dealt.clone();
                apply_plan_adapt(&h, &db, &mut honest, &plan, me, seed);
                h.planadapt_sabotage_worse = true;
                let mut worse = dealt.clone();
                apply_plan_adapt(&h, &db, &mut worse, &plan, me, seed);
                h.planadapt_sabotage_worse = false;
                if hash(&worse) != hash(&honest) {
                    worse_broke = true;
                }
                let mixed = mix_seed(seed, 3);
                let mut b_hon = split.clone();
                let mut b_mix = split;
                let mut qh = parse_h0(BUILTIN_QUICK_SPEC);
                let mut qm = parse_h0(BUILTIN_QUICK_SPEC);
                qh.threads = 1;
                qm.threads = 1;
                let (s_h, play_h) = play_quick_turn(&db, &mut b_hon, &mut qh, seed);
                let (s_m, play_m) = play_quick_turn(&db, &mut b_mix, &mut qm, mixed);
                searches += s_h + s_m;
                if play_h != play_m || hash(&b_hon) != hash(&b_mix) {
                    mix_broke = true;
                }
                let mut quick = parse_h0(BUILTIN_QUICK_SPEC);
                quick.threads = 1;
                let (honest_c, _, hon_end) = continuation_value_end(
                    &h,
                    &mut quick,
                    &db,
                    &case.state,
                    me,
                    &plan,
                    plan_seed,
                    w,
                    None,
                );
                h.planadapt_sabotage_skip_rounds = true;
                let (skip_c, _, skip_end) = continuation_value_end(
                    &h,
                    &mut quick,
                    &db,
                    &case.state,
                    me,
                    &plan,
                    plan_seed,
                    w,
                    None,
                );
                h.planadapt_sabotage_skip_rounds = false;
                if honest_c.to_bits() != skip_c.to_bits() || hash(&hon_end) != hash(&skip_end) {
                    skip_broke = true;
                }
                if worse_broke && mix_broke && skip_broke {
                    return;
                }
            }
        }
    }
    assert!(worse_broke, "taking the worse end must fail");
    assert!(
        mix_broke,
        "the seed depending on the plan's number must fail (splits={splits} searches={searches})"
    );
    assert!(skip_broke, "ignoring the key in the rounds must fail");
}

#[cfg_attr(debug_assertions, ignore = "release: planadapt timing 20 positions")]
#[test]
fn planadapt_timing_twenty() {
    let db = load_recorded_db();
    let mut cases = recorded_cases(&db, 28);
    cases.retain(|c| c.state.turn >= 3);
    cases.truncate(20);
    assert!(
        cases.len() >= 20,
        "need 20 from turn 3, got {}",
        cases.len()
    );
    let off = cheap_served_rounds();
    let on = format!("{off},planadapt=1");
    let fat = format!("{off},plans=32,planin=30,roundin=30,roundp=24");
    let fat_on = format!("{fat},planadapt=1");
    let mut off_s = 0.0;
    let mut on_s = 0.0;
    let mut fat_s = 0.0;
    let mut fat_on_s = 0.0;
    for case in &cases {
        let t0 = Instant::now();
        let _ = decide(&off, &db, case, false, 1);
        off_s += t0.elapsed().as_secs_f64();
        let t1 = Instant::now();
        let _ = decide(&on, &db, case, false, 1);
        on_s += t1.elapsed().as_secs_f64();
        let t2 = Instant::now();
        let _ = decide(&fat, &db, case, false, 1);
        fat_s += t2.elapsed().as_secs_f64();
        let t3 = Instant::now();
        let _ = decide(&fat_on, &db, case, false, 1);
        fat_on_s += t3.elapsed().as_secs_f64();
    }
    let n = cases.len() as f64;
    eprintln!(
        "planadapt_timing_twenty: {n} positions, threads=1, off={:.4}s/dec, planadapt=1={:.4}s/dec, plans32 off={:.4}s/dec, plans32 on={:.4}s/dec",
        off_s / n,
        on_s / n,
        fat_s / n,
        fat_on_s / n
    );
}

/// Cheap nodes, served plan counts (`plans=40`, `roundp=32`, `roundown=0.4`).
/// Job mode and native threads agree on one recorded first action.
#[cfg_attr(debug_assertions, ignore = "release: 40-plan job counts")]
#[test]
fn served_plan_counts_threads_job_agree() {
    let db = load_recorded_db();
    let cases = recorded_cases(&db, 4);
    assert!(!cases.is_empty(), "need a recorded position");
    let spec = patch_h0_keys(&cheap_served_rounds(), &[("plans", "40"), ("roundp", "32")]);
    let h = parse_h0(&spec);
    assert_eq!(h.plans, 40);
    assert_eq!(h.roundp, 32);
    assert!((h.roundown - 0.4).abs() < 1e-6);
    let case = cases
        .iter()
        .find(|c| !matches!(c.state.phase, Phase::Mulligan { .. }))
        .expect("non-mulligan");
    let t1 = decide(&spec, &db, case, false, 1);
    let t8 = decide(&spec, &db, case, false, 8);
    assert_eq!(t8.idx, t1.idx, "{} threads=8", case.label);
    let job = play_own_turn_indices(&spec, &db, &case.state, case.seed, Some(8));
    assert_eq!(job.first().copied(), Some(t1.idx), "{} job", case.label);
}

/// New Full strength string: 10 recorded first actions, threads 1/8 and job.
#[test]
#[ignore = "served Full: 10 positions threads/job"]
fn served_strong_threads_job_agree() {
    let db = load_recorded_db();
    let cases = recorded_cases(&db, 40);
    assert!(cases.len() >= 10, "need 10, got {}", cases.len());
    let spec = SERVED_STRONG_NOW;
    let h = parse_h0(spec);
    assert_eq!(h.determinizations, 4);
    assert_eq!(h.plans, 24);
    assert_eq!(h.roundp, 24);
    assert_eq!(h.rounds, 3);
    assert_eq!(h.roundavg_from, 4);
    assert_eq!(h.roundavg_to, 4);
    assert_eq!(h.roundw, 32);
    assert_eq!(h.endw, 4096);
    assert_eq!(h.endp, 12);
    assert_eq!(h.endpk, 8);
    assert_eq!(h.endcap, 5);
    assert!((h.endsd - 27.0).abs() < 1e-6);
    assert!((h.endcost - 0.0002).abs() < 1e-6);
    assert!(h.lostrace);
    assert!(h.trim);
    assert!(h.rsync);
    assert!(!h.planadapt);
    assert!(!h.planadapt_chance);
    assert!(h.roundline);
    assert!(h.planfirst);
    assert_eq!(h.planvar, 3);
    assert_eq!(h.planvarof, 2);
    assert_eq!(h.planpol, 8);
    assert_eq!(h.okcheck, 32);
    assert!(h.planrace);
    assert_eq!(h.roundbot_path.as_deref(), Some("h0-quick-v9"));
    let mut n = 0usize;
    for case in cases.iter() {
        if matches!(case.state.phase, Phase::Mulligan { .. }) {
            continue;
        }
        // A new net can take a kill and skip plans; identity of those pins stays on former strings.
        let probe = decide(spec, &db, case, true, 1);
        if probe.plans_json.is_none() {
            continue;
        }
        n += 1;
        assert_okcheck_native_job(&case.label, spec, &db, &case.state, case.seed);
        if n >= 10 {
            break;
        }
    }
    assert!(
        n >= 10,
        "need 10 non-mulligan positions with plans, got {n}"
    );
}

/// Whole own-turn wall time at `threads=8` on the same `max-speed-turns`
/// forest slice as `ui/tests/rounds-speed-turns.spec.ts`.
#[test]
#[ignore = "8-worker served turn times for Full/Max labels"]
fn served_hint_timing_eight() {
    let db = load_recorded_db();
    let root = repo_root();
    let list: Value = load_json(&root.join("ui/tests/fixtures/max-speed-turns.json"));
    let forest = list["forest"].as_array().expect("forest");
    assert!(
        forest.len() >= 8,
        "need 8 max-speed-turns, got {}",
        forest.len()
    );
    let strong_line = format!("{SERVED_STRONG_NOW},roundline=1");
    let max_line = format!("{SERVED_MAX_NOW},roundline=1");
    for (name, spec) in [
        ("Full", SERVED_STRONG_NOW),
        ("Full roundline=1", strong_line.as_str()),
        ("Max", SERVED_MAX_NOW),
        ("Max roundline=1", max_line.as_str()),
    ] {
        let mut secs = Vec::new();
        for t in forest.iter().take(8) {
            let path = root.join(t["path"].as_str().expect("path"));
            let cap = load_json(&path);
            let ply = t["start_ply"].as_u64().unwrap_or(0) as usize;
            let turn = t["turn"].as_u64().unwrap_or(0);
            let Some(st) = replay_capture(&db, &cap, ply) else {
                eprintln!("{name} t{turn} skip replay");
                continue;
            };
            if legal_actions(&db, &st).is_empty() {
                continue;
            }
            let seed = policy_seed(&cap, ply);
            let wall = play_own_turn_wall(spec, &db, &st, seed);
            eprintln!("{name} t{turn} ply={ply} {wall:.3}s");
            secs.push(wall);
        }
        assert!(
            secs.len() >= 4,
            "{name}: need 4 timed turns, got {}",
            secs.len()
        );
        let mean = secs.iter().sum::<f64>() / secs.len() as f64;
        let longest = secs.iter().copied().fold(0.0_f64, f64::max);
        eprintln!(
            "{name} 8w n={} mean={mean:.3}s longest={longest:.3}s",
            secs.len()
        );
    }
}

/// Full / Max with and without `okcheck=32` on the same forest turns as
/// `served_hint_timing_eight`, plus the owner position of test 3. Native
/// `threads=8` (this machine: `nproc`).
#[test]
#[ignore = "8-worker Full/Max ±okcheck turn times"]
fn okcheck_timing_eight() {
    let db = load_recorded_db();
    let root = repo_root();
    let list: Value = load_json(&root.join("ui/tests/fixtures/max-speed-turns.json"));
    let forest = list["forest"].as_array().expect("forest");
    assert!(
        forest.len() >= 8,
        "need 8 max-speed-turns, got {}",
        forest.len()
    );
    let off_strong = drop_h0_key(SERVED_STRONG_NOW, "okcheck");
    let off_max = drop_h0_key(SERVED_MAX_NOW, "okcheck");
    for (name, spec) in [
        ("Full off", off_strong.as_str()),
        ("Full okcheck=32", SERVED_STRONG_NOW),
        ("Max off", off_max.as_str()),
        ("Max okcheck=32", SERVED_MAX_NOW),
    ] {
        let mut secs = Vec::new();
        for t in forest.iter().take(8) {
            let path = root.join(t["path"].as_str().expect("path"));
            let cap = load_json(&path);
            let ply = t["start_ply"].as_u64().unwrap_or(0) as usize;
            let turn = t["turn"].as_u64().unwrap_or(0);
            let Some(st) = replay_capture(&db, &cap, ply) else {
                eprintln!("{name} t{turn} skip replay");
                continue;
            };
            if legal_actions(&db, &st).is_empty() {
                continue;
            }
            let seed = policy_seed(&cap, ply);
            let wall = play_own_turn_wall(spec, &db, &st, seed);
            eprintln!("{name} t{turn} ply={ply} {wall:.3}s");
            secs.push(wall);
        }
        assert!(
            secs.len() >= 4,
            "{name}: need 4 timed turns, got {}",
            secs.len()
        );
        let mean = secs.iter().sum::<f64>() / secs.len() as f64;
        let longest = secs.iter().copied().fold(0.0_f64, f64::max);
        eprintln!(
            "{name} 8w n={} mean={mean:.3}s longest={longest:.3}s",
            secs.len()
        );
    }
    let live = load_db();
    let owner = owner_okcheck_case(&live);
    for (name, spec) in [
        ("owner Full off", off_strong.as_str()),
        ("owner Full okcheck=32", SERVED_STRONG_NOW),
    ] {
        let wall = play_own_turn_wall(spec, &live, &owner.state, owner.seed);
        eprintln!("{name} {wall:.3}s");
    }
}

/// `py/serve.py` on `main` today (FORMER_SERVED_*_V108). Saved menus map here.
const MAIN_STRONG: &str = "h0:nodes=64000,horizon=3,k=16,tkill=10000,tkroll=8,hbcheck=2000,fuseguard=1,okill=15,hbk=16,alloc=world,threads=8,lostrank=4000,order=h0-order-v59,oorder=h0-order-v59,oopen=1,ocut=1,onext=0,deal=block,net=h0-value-v108,mull=leaf,mulls=256,mullcards=h0-mullcards-v3,osteps=12,xrules=thestae1+pp4+keep1+combo3,endpts=h0-endpts-v4,hand=h0-hand-v1,plans=16,planw=24,planin=12,planoopen=3,planhres=1600,rounds=2,roundw=64,roundp=8,roundin=12,roundshare=0.65/0.85/0.45/0.75/0.7,roundn0=8,roundbot=h0-quick-v3";
const MAIN_MAX: &str = "h0:horizon=3,k=16,tkill=10000,tkroll=8,hbcheck=2000,fuseguard=1,okill=15,hbk=16,alloc=world,threads=8,lostrank=4000,order=h0-order-v59,oorder=h0-order-v59,oopen=1,ocut=1,onext=0,deal=block,net=h0-value-v108,mull=leaf,mulls=256,mullcards=h0-mullcards-v3,osteps=12,xrules=thestae1+pp4+keep1+combo3,endpts=h0-endpts-v4,hand=h0-hand-v1,beam=12,depth=10,nodes=1024000,plans=24,planw=32,planin=12,planoopen=3,planhres=1600,rounds=2,roundw=128,roundp=8,roundin=12,roundshare=0.65/0.85/0.45/0.75/0.7,roundn0=8,roundbot=h0-quick-v3";

/// X28d release strings and the two Full-strength race variants on forest[:8].
#[test]
#[ignore = "8-worker X28d release turn times"]
fn served_x28d_release_times() {
    let db = load_recorded_db();
    let root = repo_root();
    let list: Value = load_json(&root.join("ui/tests/fixtures/max-speed-turns.json"));
    let forest = list["forest"].as_array().expect("forest");
    assert!(
        forest.len() >= 8,
        "need 8 max-speed-turns, got {}",
        forest.len()
    );
    let k1 = drop_h0_key(
        &patch_h0_keys(
            SERVED_STRONG_NOW,
            &[
                ("plans", "40"),
                ("planin", "30"),
                ("roundin", "30"),
                ("roundp", "32"),
                ("roundw", "192"),
            ],
        ),
        "planvarp",
    );
    let s5 = patch_h0_keys(
        &k1,
        &[
            ("planw", "8"),
            ("planhres", "800"),
            ("planvarp", "8"),
            ("roundw", "128"),
        ],
    );
    let rows: [(&str, &str); 6] = [
        ("Full", SERVED_STRONG_NOW),
        ("Max", SERVED_MAX_NOW),
        ("main Full", MAIN_STRONG),
        ("main Max", MAIN_MAX),
        ("K1", k1.as_str()),
        ("S5", s5.as_str()),
    ];
    for (name, spec) in rows {
        let h = parse_h0(spec);
        assert_eq!(h.threads, 8, "{name} threads");
    }
    let take_n = std::env::var("ARENA_TIMING_N")
        .ok()
        .and_then(|s| s.parse::<usize>().ok())
        .unwrap_or(8)
        .min(forest.len());
    eprintln!("served_x28d_release_times: forest[:{take_n}] threads=8");
    for (name, spec) in rows {
        let mut secs = Vec::new();
        for t in forest.iter().take(take_n) {
            let path = root.join(t["path"].as_str().expect("path"));
            let cap = load_json(&path);
            let ply = t["start_ply"].as_u64().unwrap_or(0) as usize;
            let turn = t["turn"].as_u64().unwrap_or(0);
            let Some(st) = replay_capture(&db, &cap, ply) else {
                eprintln!("{name} t{turn} skip replay");
                continue;
            };
            if legal_actions(&db, &st).is_empty() {
                continue;
            }
            let seed = policy_seed(&cap, ply);
            let wall = play_own_turn_wall(spec, &db, &st, seed);
            eprintln!("{name} t{turn} ply={ply} {wall:.3}s");
            secs.push(wall);
        }
        assert!(
            secs.len() >= take_n.clamp(1, 4),
            "{name}: need timed turns, got {}",
            secs.len()
        );
        let mean = secs.iter().sum::<f64>() / secs.len() as f64;
        let longest = secs.iter().copied().fold(0.0_f64, f64::max);
        eprintln!(
            "{name} 8w n={} mean={mean:.3}s longest={longest:.3}s",
            secs.len()
        );
    }
}

fn play_own_turn_wall(spec: &str, db: &CardDb, start: &State, seed: u64) -> f64 {
    let mut h = parse_h0(spec);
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

fn take_roundbot(spec: &str) -> H0 {
    let mut h = parse_h0(spec);
    h.take_nested_roundbot().expect("roundbot")
}

fn wgp_deck(stem: &str) -> Vec<CardId> {
    load_deck_file(repo_root().join(format!("oracle/decks/{stem}.json")))
}

fn skip_opening(db: &CardDb, st: &mut State) {
    let mut n = 0u32;
    while matches!(st.phase, Phase::Mulligan { .. }) && st.winner.is_none() && n < 16 {
        let legal = legal_actions(db, st);
        if legal.is_empty() {
            break;
        }
        if apply(db, st, legal[0].clone()).is_err() {
            break;
        }
        n += 1;
    }
}

fn replay_legal(db: &CardDb, start: &State, played: &[Action]) -> bool {
    let mut st = start.clone();
    for a in played {
        let legal = legal_actions(db, &st);
        if !legal.iter().any(|x| x == a) {
            return false;
        }
        if apply(db, &mut st, a.clone()).is_err() {
            return false;
        }
    }
    true
}

fn roundline_parent(on: bool) -> String {
    if on {
        format!("h0:roundbot={BUILTIN_QUICK_V3_NAME},roundline=1")
    } else {
        format!("h0:roundbot={BUILTIN_QUICK_V3_NAME}")
    }
}

fn roundline_light() -> String {
    format!(
        "{LOOK_BASE},rounds=2,roundw=8,roundp=8,roundin=12,roundbot={BUILTIN_QUICK_NAME},roundline=1"
    )
}

/// `roundline=1` without roundbot, and `roundline=2`. Spec prints only when 1.
#[test]
fn roundline_parse_errors() {
    let bot = BUILTIN_QUICK_NAME;
    let err = AnyPolicy::parse_spec("h0:roundline=1").unwrap_err();
    assert!(
        err.contains("roundbot") && err.contains("roundline"),
        "{err}"
    );
    let err = AnyPolicy::parse_spec("h0:roundline=2").unwrap_err();
    assert!(err.contains("roundline"), "{err}");
    let off = parse_h0("h0:nodes=100");
    assert!(!off.roundline);
    assert!(!off.keep_line);
    assert!(!AnyPolicy::H0(off).spec().contains("roundline="));
    let zero = parse_h0(&format!("h0:roundbot={bot},roundline=0"));
    assert!(!zero.roundline);
    assert!(!zero.nested_keep_line());
    assert!(!AnyPolicy::H0(zero).spec().contains("roundline="));
    let on = parse_h0(&format!("h0:roundbot={bot},roundline=1"));
    assert!(on.roundline);
    assert!(!on.keep_line, "keep_line is on the nested quick bot");
    assert!(on.nested_keep_line());
    let printed = AnyPolicy::H0(on).spec();
    assert!(printed.contains("roundline=1"), "{printed}");
    assert!(!printed.contains("keep_line"), "{printed}");
    let again = parse_h0(&printed);
    assert!(again.roundline);
    assert!(again.nested_keep_line());
    assert_eq!(AnyPolicy::H0(again).spec(), printed);
}

/// Key off: `last_line` stays empty; `roundline=0` matches omitting the key.
#[test]
fn roundline_off_last_line_none() {
    let db = load_recorded_db();
    let cases = recorded_cases(&db, 6);
    let omitted = take_roundbot(&roundline_parent(false));
    let zero = take_roundbot(&format!("h0:roundbot={BUILTIN_QUICK_V3_NAME},roundline=0"));
    assert!(!omitted.keep_line);
    assert!(!zero.keep_line);
    let mut ran = 0u32;
    for case in &cases {
        if matches!(case.state.phase, Phase::Mulligan { .. }) {
            continue;
        }
        let legal = legal_actions(&db, &case.state);
        if legal.len() < 2 {
            continue;
        }
        for (label, mut bot) in [("omit", omitted.clone()), ("zero", zero.clone())] {
            bot.capture_line = true;
            let mut rng = policy_rng(case.seed);
            let _ = bot.choose(&db, &case.state, &legal, &mut rng);
            assert!(
                bot.last_line.is_none(),
                "{} {}: last_line must stay None with the key off",
                case.label,
                label
            );
        }
        ran += 1;
        if ran >= 3 {
            break;
        }
    }
    assert!(ran >= 1, "need a branching recorded position");
}

/// Key on: the nested bot keeps a line after a captured search.
#[test]
fn roundline_on_keeps_last_line() {
    let db = load_recorded_db();
    let cases = recorded_cases(&db, 8);
    let template = take_roundbot(&roundline_parent(true));
    assert!(template.keep_line);
    let mut found = false;
    for case in &cases {
        if matches!(case.state.phase, Phase::Mulligan { .. }) {
            continue;
        }
        let legal = legal_actions(&db, &case.state);
        if legal.len() < 2 {
            continue;
        }
        let mut bot = template.clone();
        bot.capture_line = true;
        let mut rng = policy_rng(case.seed);
        let _ = bot.choose(&db, &case.state, &legal, &mut rng);
        if bot.last_line.is_some() {
            found = true;
            break;
        }
    }
    assert!(found, "roundline=1 must keep last_line after a search");
}

struct QuickGames {
    searches: u32,
    turns: u32,
    all_legal: bool,
    any_line: bool,
    none_line: bool,
}

fn play_wgp_quick_games(bot: H0, n_games: u32) -> QuickGames {
    let db = load_recorded_db();
    let a_deck = wgp_deck("wgp-forest-combo");
    let b_deck = wgp_deck("wgp-rune-test-subject");
    let mut searches = 0u32;
    let mut turns = 0u32;
    let mut all_legal = true;
    let mut any_line = false;
    let mut none_line = true;
    for g in 0..n_games {
        let Ok(mut st) = new_game(
            &db,
            GameConfig {
                seed: 24u64.wrapping_add(u64::from(g) * 97),
                deck_a: a_deck.clone(),
                deck_b: b_deck.clone(),
                first: First::A,
                opening_hands: None,
            },
        ) else {
            continue;
        };
        skip_opening(&db, &mut st);
        let mut n = 0u32;
        while st.winner.is_none() && !matches!(st.phase, Phase::Terminal) && n < MAX_TURNS {
            let start = st.clone();
            let mut q = bot.clone();
            let (s, played) = play_quick_turn(&db, &mut st, &mut q, 1000 + u64::from(n));
            if q.last_line.is_some() {
                any_line = true;
                none_line = false;
            }
            if played.is_empty() {
                let legal = legal_actions(&db, &st);
                if legal.is_empty() {
                    break;
                }
                if apply(&db, &mut st, legal[0].clone()).is_err() {
                    break;
                }
            } else {
                searches += s;
                turns += 1;
                if !replay_legal(&db, &start, &played) {
                    all_legal = false;
                }
            }
            n += 1;
        }
    }
    QuickGames {
        searches,
        turns,
        all_legal,
        any_line,
        none_line,
    }
}

/// Five WGP games: with the key, fewer than 2.5 searches a turn and every action legal.
#[test]
fn roundline_on_fewer_searches() {
    let off = play_wgp_quick_games(take_roundbot(&roundline_parent(false)), 5);
    let zero = play_wgp_quick_games(
        take_roundbot(&format!("h0:roundbot={BUILTIN_QUICK_V3_NAME},roundline=0")),
        5,
    );
    let on = play_wgp_quick_games(take_roundbot(&roundline_parent(true)), 5);
    assert!(off.turns >= 8, "need turns, got {}", off.turns);
    assert_eq!(off.searches, zero.searches, "roundline=0 must match today");
    assert_eq!(off.turns, zero.turns);
    assert!(off.none_line, "key off must leave last_line empty");
    assert!(on.any_line, "key on must keep a line");
    assert!(on.all_legal, "every action with roundline=1 must be legal");
    let avg = on.searches as f64 / on.turns as f64;
    let off_avg = off.searches as f64 / off.turns as f64;
    assert!(
        avg < 2.5,
        "roundline=1 avg searches/turn {avg:.3} (searches={} turns={}); off was {off_avg:.3}",
        on.searches,
        on.turns
    );
    assert!(
        on.searches < off.searches,
        "on {} searches vs off {}",
        on.searches,
        off.searches
    );
}

/// After a draw the quick bot searches again. Sabotage keeps the old line.
#[test]
fn roundline_researches_after_draw() {
    let db = load_recorded_db();
    let a_deck = wgp_deck("wgp-forest-combo");
    let b_deck = wgp_deck("wgp-rune-test-subject");
    let honest_t = take_roundbot(&roundline_parent(true));
    let mut sabotage_t = honest_t.clone();
    sabotage_t.roundline_sabotage_keep_after_draw = true;
    let mut found = false;
    for g in 0..18u32 {
        let Ok(mut st) = new_game(
            &db,
            GameConfig {
                seed: 24u64.wrapping_add(u64::from(g) * 97),
                deck_a: a_deck.clone(),
                deck_b: b_deck.clone(),
                first: First::A,
                opening_hands: None,
            },
        ) else {
            continue;
        };
        skip_opening(&db, &mut st);
        let mut n = 0u32;
        while st.winner.is_none() && !matches!(st.phase, Phase::Terminal) && n < MAX_TURNS {
            let start = st.clone();
            let mut honest = honest_t.clone();
            let mut sabotage = sabotage_t.clone();
            let mut pos_h = start.clone();
            let mut pos_s = start.clone();
            let (sh, played_h) = play_quick_turn(&db, &mut pos_h, &mut honest, 1000 + u64::from(n));
            let (ss, played_s) =
                play_quick_turn(&db, &mut pos_s, &mut sabotage, 1000 + u64::from(n));
            assert!(replay_legal(&db, &start, &played_h), "honest illegal g={g}");
            if sh > ss {
                found = true;
            }
            st = pos_h;
            if played_h.is_empty() {
                let legal = legal_actions(&db, &st);
                if legal.is_empty() {
                    break;
                }
                if apply(&db, &mut st, legal[0].clone()).is_err() {
                    break;
                }
            }
            let _ = played_s;
            n += 1;
        }
        if found {
            break;
        }
    }
    assert!(
        found,
        "need a turn where keeping the old line after a draw skips a re-search"
    );
}

/// Cheap spec + `roundline=1`: threads 1/3/8, job, and the look-world pool agree.
#[cfg_attr(debug_assertions, ignore = "release: roundline threads/job/pool")]
#[test]
fn roundline_threads_job_pool_agree() {
    let db = load_recorded_db();
    let cases = recorded_cases(&db, 6);
    assert!(!cases.is_empty(), "need a recorded position");
    let spec = roundline_light();
    let h = parse_h0(&spec);
    assert!(h.roundline);
    assert!(h.nested_keep_line());
    let mut n = 0usize;
    for (i, case) in cases.iter().enumerate() {
        if matches!(case.state.phase, Phase::Mulligan { .. }) {
            continue;
        }
        n += 1;
        let t1 = decide(&spec, &db, case, false, 1);
        for th in [3u32, 8] {
            let got = decide(&spec, &db, case, false, th);
            assert_eq!(got.idx, t1.idx, "{} threads={th}", case.label);
        }
        let seed = case.seed.wrapping_add(i as u64);
        let native = play_own_turn_indices(&spec, &db, &case.state, seed, None);
        assert!(!native.is_empty(), "{} empty native turn", case.label);
        for w in [1u32, 8] {
            let job = play_own_turn_indices(&spec, &db, &case.state, seed, Some(w));
            assert_eq!(job, native, "{} job workers={w}", case.label);
        }
        if n >= 3 {
            break;
        }
    }
    assert!(n >= 3, "need 3 non-mulligan positions, got {n}");
}

/// Served Full + `roundline=1`: 3 recorded first actions, threads 1/3/8, job, pool.
#[test]
#[ignore = "served Full + roundline=1: 3 positions threads/job/pool"]
fn served_strong_roundline_threads_job_pool_agree() {
    let db = load_recorded_db();
    let cases = recorded_cases(&db, 6);
    let spec = format!("{SERVED_STRONG_NOW},roundline=1");
    let h = parse_h0(&spec);
    assert!(h.roundline);
    assert!(h.nested_keep_line());
    assert!(!h.keep_line);
    let mut n = 0usize;
    for case in cases.iter() {
        if matches!(case.state.phase, Phase::Mulligan { .. }) {
            continue;
        }
        n += 1;
        let t1 = decide(&spec, &db, case, false, 1);
        for th in [3u32, 8] {
            let got = decide(&spec, &db, case, false, th);
            assert_eq!(got.idx, t1.idx, "{} threads={th}", case.label);
        }
        let native = play_own_turn_indices(&spec, &db, &case.state, case.seed, None);
        assert_eq!(
            native.first().copied(),
            Some(t1.idx),
            "{} native first action",
            case.label
        );
        for w in [1u32, 8] {
            let job = play_own_turn_indices(&spec, &db, &case.state, case.seed, Some(w));
            assert_eq!(job, native, "{} job workers={w}", case.label);
        }
        if n >= 3 {
            break;
        }
    }
    assert!(n >= 3, "need 3 non-mulligan positions, got {n}");
}

/// A small string with a large `roundw` needs more than 256 job steps (each
/// rounds batch is 8 then 4 worlds). Dummy look values keep it under a few
/// seconds; the browser driver used to abort at 256.
#[test]
fn plans_job_many_round_batches_exceed_256_steps() {
    let db = load_recorded_db();
    let cases = recorded_cases(&db, 4);
    let case = cases
        .iter()
        .find(|c| !matches!(c.state.phase, Phase::Mulligan { .. }))
        .expect("non-mulligan");
    let spec = "h0:nodes=80,k=1,alloc=world,threads=1,horizon=1,tt=0,deal=block,plans=2,planw=2,planin=4,rounds=2,roundw=1100,roundp=2,roundin=4,roundbot=h0-quick-v1,roundline=1,planfirst=1,planbonus=1,planvar=1,planvarp=4,planbot=h0-quick-v1";
    let n = count_job_steps(spec, &db, &case.state, case.seed, true);
    assert!(
        n > 256,
        "expected more than 256 job steps with roundw=1100, got {n}"
    );
    assert!(
        n <= 4096,
        "job should finish within the new 4096 guard, got {n}"
    );
}

/// Cheapened new Full / Max: native threads 1/3/8 and job workers 1/8 agree
/// on recorded first actions (the part-B positions).
#[cfg_attr(debug_assertions, ignore = "release: cheap served identity")]
#[test]
fn served_x28d_cheap_threads_job_agree() {
    let db = load_recorded_db();
    let cases = recorded_cases(&db, 6);
    assert!(!cases.is_empty(), "need a recorded position");
    let specs = [
        ("Full", cheap_served_now(SERVED_STRONG_NOW)),
        ("Max", cheap_served_now(SERVED_MAX_NOW)),
    ];
    for (name, spec) in specs {
        let h = parse_h0(&spec);
        assert_eq!(h.determinizations, 1, "{name} cheap k");
        assert!(h.roundline, "{name} roundline");
        assert!(!h.planadapt, "{name} served has no planadapt");
        assert!(h.planfirst, "{name} planfirst");
        assert_eq!(h.planvar, 3, "{name} planvar");
        assert_eq!(h.planvarof, 2, "{name} planvarof");
        let mut n = 0usize;
        for (i, case) in cases.iter().enumerate() {
            if matches!(case.state.phase, Phase::Mulligan { .. }) {
                continue;
            }
            n += 1;
            let t1 = decide(&spec, &db, case, false, 1);
            for th in [3u32, 8] {
                let got = decide(&spec, &db, case, false, th);
                assert_eq!(got.idx, t1.idx, "{name} {} threads={th}", case.label);
            }
            let seed = case.seed.wrapping_add(i as u64);
            let native = play_own_turn_indices(&spec, &db, &case.state, seed, None);
            assert_eq!(
                native.first().copied(),
                Some(t1.idx),
                "{name} {} native first",
                case.label
            );
            for w in [1u32, 8] {
                let job = play_own_turn_indices(&spec, &db, &case.state, seed, Some(w));
                assert_eq!(job, native, "{name} {} job workers={w}", case.label);
            }
            if n >= 3 {
                break;
            }
        }
        assert!(n >= 3, "{name}: need 3 non-mulligan positions, got {n}");
    }
}

/// Cheapened Full/Max with `planrace=1`: native 1/3/8 and job 1/8 agree.
#[cfg_attr(debug_assertions, ignore = "release: cheap planrace identity")]
#[test]
fn served_x28e_cheap_planrace_threads_job_agree() {
    let db = load_recorded_db();
    let cases = recorded_cases(&db, 6);
    assert!(!cases.is_empty(), "need a recorded position");
    let specs = [
        (
            "Full",
            format!("{},planrace=1", cheap_served_now(SERVED_STRONG_NOW)),
        ),
        (
            "Max",
            format!("{},planrace=1", cheap_served_now(SERVED_MAX_NOW)),
        ),
    ];
    for (name, spec) in specs {
        let h = parse_h0(&spec);
        assert!(h.planrace, "{name} planrace");
        assert_eq!(h.planvar, 3, "{name} planvar");
        assert_eq!(h.planvarof, 2, "{name} planvarof");
        let mut n = 0usize;
        for (i, case) in cases.iter().enumerate() {
            if matches!(case.state.phase, Phase::Mulligan { .. }) {
                continue;
            }
            n += 1;
            let t1 = decide(&spec, &db, case, false, 1);
            for th in [3u32, 8] {
                let got = decide(&spec, &db, case, false, th);
                assert_eq!(got.idx, t1.idx, "{name} {} threads={th}", case.label);
            }
            let seed = case.seed.wrapping_add(i as u64);
            let native = play_own_turn_indices(&spec, &db, &case.state, seed, None);
            assert_eq!(
                native.first().copied(),
                Some(t1.idx),
                "{name} {} native first",
                case.label
            );
            for w in [1u32, 8] {
                let job = play_own_turn_indices(&spec, &db, &case.state, seed, Some(w));
                assert_eq!(job, native, "{name} {} job workers={w}", case.label);
            }
            if n >= 3 {
                break;
            }
        }
        assert!(n >= 3, "{name}: need 3 non-mulligan positions, got {n}");
    }
}

/// X28e: K1 and Max with `planrace=1,planvarp=8` on forest[:8].
#[test]
#[ignore = "8-worker X28e planrace turn times"]
fn served_x28e_planrace_times() {
    let db = load_recorded_db();
    let root = repo_root();
    let list: Value = load_json(&root.join("ui/tests/fixtures/max-speed-turns.json"));
    let forest = list["forest"].as_array().expect("forest");
    assert!(
        forest.len() >= 8,
        "need 8 max-speed-turns, got {}",
        forest.len()
    );
    let k1 = drop_h0_key(
        &patch_h0_keys(
            SERVED_STRONG_NOW,
            &[
                ("plans", "40"),
                ("planin", "30"),
                ("roundin", "30"),
                ("roundp", "32"),
                ("roundw", "192"),
            ],
        ),
        "planvarp",
    );
    let k1_race = format!("{k1},planrace=1,planvarp=8");
    let max_race = format!("{},planrace=1,planvarp=8", SERVED_MAX_NOW);
    let rows: [(&str, &str); 2] = [
        ("K1 planrace=1", k1_race.as_str()),
        ("Max planrace=1 planvarp=8", max_race.as_str()),
    ];
    for (name, spec) in rows {
        let h = parse_h0(spec);
        assert!(h.planrace, "{name} planrace");
        assert_eq!(h.planvarp, 8, "{name} planvarp");
        assert_eq!(h.threads, 8, "{name} threads");
    }
    let take_n = std::env::var("ARENA_TIMING_N")
        .ok()
        .and_then(|s| s.parse::<usize>().ok())
        .unwrap_or(8)
        .min(forest.len());
    eprintln!("served_x28e_planrace_times: forest[:{take_n}] threads=8");
    for (name, spec) in rows {
        let mut secs = Vec::new();
        for t in forest.iter().take(take_n) {
            let path = root.join(t["path"].as_str().expect("path"));
            let cap = load_json(&path);
            let ply = t["start_ply"].as_u64().unwrap_or(0) as usize;
            let turn = t["turn"].as_u64().unwrap_or(0);
            let Some(st) = replay_capture(&db, &cap, ply) else {
                eprintln!("{name} t{turn} skip replay");
                continue;
            };
            if legal_actions(&db, &st).is_empty() {
                continue;
            }
            let seed = policy_seed(&cap, ply);
            let wall = play_own_turn_wall(spec, &db, &st, seed);
            eprintln!("{name} t{turn} ply={ply} {wall:.3}s");
            secs.push(wall);
        }
        assert!(
            secs.len() >= 4,
            "{name}: need 4 timed turns, got {}",
            secs.len()
        );
        let mean = secs.iter().sum::<f64>() / secs.len() as f64;
        let longest = secs.iter().copied().fold(0.0_f64, f64::max);
        eprintln!(
            "{name} 8w n={} mean={mean:.3}s longest={longest:.3}s",
            secs.len()
        );
    }
}

fn x29_keys(spec: &str) -> String {
    patch_h0_keys(
        spec,
        &[
            ("roundshare", "0.9/0.9/0.9/0.9/0.9"),
            ("rounddrop", "0.1"),
            ("roundeps", "0.2"),
            ("roundgrow", "1"),
            ("planrace", "1"),
        ],
    )
}

fn x29_cheap(spec: &str) -> String {
    patch_h0_keys(&x29_keys(&cheap_served_now(spec)), &[("roundw", "64")])
}

#[test]
fn roundeps_zero_matches_omitted_on_recorded() {
    let db = load_recorded_db();
    let cases = recorded_cases(&db, 4);
    assert!(!cases.is_empty());
    let base = light_rounds_spec();
    let with_zero = format!("{base},rounddrop=0,roundeps=0,roundgrow=0");
    for case in &cases {
        if matches!(case.state.phase, Phase::Mulligan { .. }) {
            continue;
        }
        let a = decide(&base, &db, case, false, 1);
        let b = decide(&with_zero, &db, case, false, 1);
        assert_eq!(a.idx, b.idx, "{} move", case.label);
        assert_eq!(a.value_bits, b.value_bits, "{} value", case.label);
        assert_eq!(
            a.stats.rounds_continuations, b.stats.rounds_continuations,
            "{} counts",
            case.label
        );
        assert_eq!(
            a.stats.rounds_continuations_run, b.stats.rounds_continuations_run,
            "{} run",
            case.label
        );
    }
}

#[cfg_attr(debug_assertions, ignore = "release: roundeps gain stop")]
#[test]
fn roundeps_stops_gain_within_24_worlds_on_recorded() {
    let db = load_recorded_db();
    let cases = recorded_cases(&db, 12);
    let on = format!("{},roundeps=0.3,roundw=64", light_rounds_spec());
    let off = format!("{},roundw=64", light_rounds_spec());
    let mut found = false;
    for case in &cases {
        if matches!(case.state.phase, Phase::Mulligan { .. }) {
            continue;
        }
        let mut h = parse_h0(&on);
        h.arm_explain();
        h.threads = 1;
        let legal = legal_actions(&db, &case.state);
        if legal.len() < 2 {
            continue;
        }
        let mut rng = policy_rng(case.seed);
        let _ = h.choose(&db, &case.state, &legal, &mut rng);
        let rec = h.take_explain().expect("explain");
        let Some(plans) = rec.plans else { continue };
        let Some(rounds) = plans.rounds else { continue };
        if rounds.stopped.as_deref() != Some("gain") {
            continue;
        }
        let n = plans
            .candidates
            .iter()
            .map(|c| c.round_count)
            .max()
            .unwrap_or(0);
        assert!(
            n <= 24,
            "{} gain-stop after {n} worlds (want ≤24)",
            case.label
        );
        let off_d = decide(&off, &db, case, true, 1);
        let off_n = off_d
            .stats
            .rounds_continuations
            .max(off_d.stats.rounds_continuations_run);
        assert!(
            off_n >= u64::from(n) * 2 || off_n > 24,
            "{} without roundeps should keep racing (off_n={off_n} on_n={n})",
            case.label
        );
        found = true;
        break;
    }
    assert!(
        found,
        "need a recorded position where roundeps=0.3 stops with gain"
    );
}

#[cfg_attr(debug_assertions, ignore = "release: roundeps keeps racing")]
#[test]
fn roundeps_keeps_racing_past_24_when_lines_differ() {
    let db = load_recorded_db();
    let cases = recorded_cases(&db, 40);
    let on = format!("{},roundeps=0.3,roundw=64", light_rounds_spec());
    let mut found = false;
    for case in &cases {
        if matches!(case.state.phase, Phase::Mulligan { .. }) {
            continue;
        }
        let mut h = parse_h0(&on);
        h.arm_explain();
        h.threads = 1;
        let legal = legal_actions(&db, &case.state);
        if legal.len() < 2 {
            continue;
        }
        let mut rng = policy_rng(case.seed);
        let _ = h.choose(&db, &case.state, &legal, &mut rng);
        let rec = h.take_explain().expect("explain");
        let Some(plans) = rec.plans else { continue };
        let Some(rounds) = plans.rounds else { continue };
        let n = plans
            .candidates
            .iter()
            .map(|c| c.round_count)
            .max()
            .unwrap_or(0);
        if n > 24 && rounds.stopped.as_deref() != Some("gain") {
            found = true;
            break;
        }
    }
    assert!(
        found,
        "need a recorded position where roundeps=0.3 still races past 24 worlds"
    );
}

/// Cheapened Full/Max + roundeps/roundgrow/planrace: native 1/3/8 = job 1/8.
/// Job sabotage that ignores roundeps must disagree on continuation count.
#[cfg_attr(debug_assertions, ignore = "release: cheap roundeps identity")]
#[test]
fn served_x29_cheap_roundeps_threads_job_agree() {
    let db = load_recorded_db();
    let cases = recorded_cases(&db, 6);
    assert!(!cases.is_empty(), "need a recorded position");
    let specs = [
        ("Full", x29_cheap(SERVED_STRONG_NOW)),
        ("Max", x29_cheap(SERVED_MAX_NOW)),
    ];
    let mut sabotage_hit = false;
    for (name, spec) in specs {
        let h = parse_h0(&spec);
        assert!(h.planrace, "{name} planrace");
        assert!(h.roundgrow, "{name} roundgrow");
        assert!((h.rounddrop - 0.1).abs() < 1e-6, "{name} rounddrop");
        assert!((h.roundeps - 0.2).abs() < 1e-6, "{name} roundeps");
        assert!(
            h.roundshare.iter().all(|&x| (x - 0.9).abs() < 1e-6),
            "{name} roundshare={:?}",
            h.roundshare
        );
        let mut n = 0usize;
        for case in cases.iter() {
            if matches!(case.state.phase, Phase::Mulligan { .. }) {
                continue;
            }
            n += 1;
            let t1 = decide(&spec, &db, case, false, 1);
            for th in [3u32, 8] {
                let got = decide(&spec, &db, case, false, th);
                assert_eq!(got.idx, t1.idx, "{name} {} threads={th}", case.label);
            }
            let native = play_own_turn_indices(&spec, &db, &case.state, case.seed, None);
            assert_eq!(
                native.first().copied(),
                Some(t1.idx),
                "{name} {} native first",
                case.label
            );
            for w in [1u32, 8] {
                let job = play_own_turn_indices(&spec, &db, &case.state, case.seed, Some(w));
                assert_eq!(job, native, "{name} {} job workers={w}", case.label);
            }
            if n >= 3 {
                break;
            }
        }
        assert!(n >= 3, "{name}: need 3 non-mulligan positions, got {n}");
    }
    let stop_spec = format!("{},roundeps=0.3,roundw=64", light_rounds_spec());
    for case in cases.iter() {
        if matches!(case.state.phase, Phase::Mulligan { .. }) {
            continue;
        }
        let (_, run_ok) =
            drive_job_rounds_sabotage(&stop_spec, &db, &case.state, case.seed, None, 1, false);
        let (_, run_sab) =
            drive_job_rounds_sabotage(&stop_spec, &db, &case.state, case.seed, None, 1, true);
        if run_sab > run_ok {
            sabotage_hit = true;
            break;
        }
    }
    assert!(
        sabotage_hit,
        "job roundeps sabotage must run more continuations than the job that honours roundeps"
    );
}

fn play_own_turn_wall_stats(spec: &str, db: &CardDb, start: &State, seed: u64) -> (f64, u64) {
    let mut h = parse_h0(spec);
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
    (t0.elapsed().as_secs_f64(), h.stats.rounds_continuations_run)
}

fn play_own_turn_wall_end(spec: &str, db: &CardDb, start: &State, seed: u64) -> (f64, u64, u64) {
    let mut h = parse_h0(spec);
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
    (
        t0.elapsed().as_secs_f64(),
        h.stats.rounds_continuations_run,
        h.stats.rounds_end_games,
    )
}

fn x29b_a(spec: &str) -> String {
    patch_h0_keys(
        spec,
        &[
            ("roundshare", "0.9/0.9/0.9/0.9/0.9"),
            ("rounddrop", "0.1"),
            ("roundeps", "0.2"),
            ("roundgrow", "1"),
            ("planrace", "1"),
        ],
    )
}

fn x29b_time_rows() -> [(String, String); 8] {
    let full = SERVED_STRONG_NOW.to_string();
    let a = x29b_a(SERVED_STRONG_NOW);
    let a_eps = patch_h0_keys(&a, &[("roundeps", "0.3")]);
    let a_grow0 = patch_h0_keys(&a, &[("roundgrow", "0")]);
    let a_k8 = patch_h0_keys(&a, &[("k", "8"), ("nodes", "512000")]);
    let max = SERVED_MAX_NOW.to_string();
    let b = patch_h0_keys(
        &a,
        &[
            ("k", "8"),
            ("nodes", "2048000"),
            ("beam", "16"),
            ("depth", "12"),
            ("roundw", "256"),
            ("rounddrop", "0.05"),
            ("roundeps", "0.1"),
        ],
    );
    let b_more = patch_h0_keys(
        &b,
        &[
            ("plans", "40"),
            ("planw", "24"),
            ("planin", "30"),
            ("roundin", "30"),
            ("roundp", "24"),
            ("planvarp", "16"),
        ],
    );
    [
        ("Full".into(), full),
        ("A".into(), a),
        ("A roundeps=0.3".into(), a_eps),
        ("A roundgrow=0".into(), a_grow0),
        ("A k=8,nodes=512000".into(), a_k8),
        ("Max".into(), max),
        ("B".into(), b),
        ("B plans=40,…".into(), b_more),
    ]
}

/// X29b: eight Forest turns, 8 threads. Browser-pool wall times are the PR table;
/// this native pass supplies continuation counts on the same rows.
#[test]
#[ignore = "8-worker X29b rounddrop/roundeps turn times"]
fn served_x29_roundeps_times() {
    let db = load_recorded_db();
    let root = repo_root();
    let list: Value = load_json(&root.join("ui/tests/fixtures/max-speed-turns.json"));
    let forest = list["forest"].as_array().expect("forest");
    assert!(
        forest.len() >= 8,
        "need 8 max-speed-turns, got {}",
        forest.len()
    );
    let rows = x29b_time_rows();
    let rows: [(&str, &str); 8] = std::array::from_fn(|i| (rows[i].0.as_str(), rows[i].1.as_str()));
    for (name, spec) in rows {
        let h = parse_h0(spec);
        assert_eq!(h.threads, 8, "{name} threads");
    }
    let take_n = std::env::var("ARENA_TIMING_N")
        .ok()
        .and_then(|s| s.parse::<usize>().ok())
        .unwrap_or(8)
        .min(forest.len());
    eprintln!("served_x29_roundeps_times: forest[:{take_n}] threads=8");
    let mut positions: Vec<(String, State, u64)> = Vec::new();
    for t in forest.iter().take(take_n) {
        let path = root.join(t["path"].as_str().expect("path"));
        if !path.exists() {
            eprintln!("missing {}", path.display());
            continue;
        }
        let cap = load_json(&path);
        let ply = t["start_ply"].as_u64().unwrap_or(0) as usize;
        let turn = t["turn"].as_u64().unwrap_or(0);
        let Some(st) = replay_capture(&db, &cap, ply) else {
            eprintln!("t{turn} skip replay");
            continue;
        };
        if legal_actions(&db, &st).is_empty() {
            continue;
        }
        let seed = policy_seed(&cap, ply);
        positions.push((format!("forest t{turn} ply={ply}"), st, seed));
    }
    if positions.len() < 4 {
        eprintln!(
            "forest captures missing ({} found); falling back to recorded review cases",
            positions.len()
        );
        for case in recorded_cases(&db, take_n) {
            if matches!(case.state.phase, Phase::Mulligan { .. }) {
                continue;
            }
            if legal_actions(&db, &case.state).is_empty() {
                continue;
            }
            positions.push((case.label.clone(), case.state.clone(), case.seed));
            if positions.len() >= take_n {
                break;
            }
        }
    }
    for (name, spec) in rows {
        let mut secs = Vec::new();
        let mut runs = Vec::new();
        for (label, st, seed) in &positions {
            let (wall, run) = play_own_turn_wall_stats(spec, &db, st, *seed);
            eprintln!("{name} {label} {wall:.3}s run={run}");
            secs.push(wall);
            runs.push(run);
        }
        assert!(
            secs.len() >= 4,
            "{name}: need 4 timed turns, got {}",
            secs.len()
        );
        let mean = secs.iter().sum::<f64>() / secs.len() as f64;
        let longest = secs.iter().copied().fold(0.0_f64, f64::max);
        let run_mean = runs.iter().sum::<u64>() as f64 / runs.len() as f64;
        eprintln!(
            "{name} 8w n={} mean={mean:.3}s longest={longest:.3}s run_mean={run_mean:.1}",
            secs.len()
        );
    }
}

struct JobSplit {
    serial: f64,
    worlds: f64,
    look: f64,
    rounds: f64,
    run: u64,
}

fn drive_job_split(
    spec: &str,
    db: &CardDb,
    st: &State,
    seed: u64,
    carried: Option<Vec<Action>>,
    workers: u32,
) -> (JobSplit, usize) {
    let t_all = Instant::now();
    let (mut job, mut step) =
        H0Job::start_skip_carried(db, st, spec, seed, 0, carried).unwrap_or_else(|e| panic!("{e}"));
    let mut worlds = 0.0f64;
    let mut look = 0.0f64;
    let mut rounds = 0.0f64;
    loop {
        match step {
            JobStep::Done { index, .. } => {
                let run = job.choose_stats().rounds_continuations_run;
                let wall = t_all.elapsed().as_secs_f64();
                let accounted = worlds + look + rounds;
                return (
                    JobSplit {
                        serial: (wall - accounted).max(0.0),
                        worlds,
                        look,
                        rounds,
                        run,
                    },
                    index as usize,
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
                let t0 = Instant::now();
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
                worlds += t0.elapsed().as_secs_f64();
            }
            JobStep::Tasks {
                stage,
                plan_seed,
                plans,
                tasks,
            } => {
                let t0 = Instant::now();
                let decoded: Vec<Vec<_>> = plans
                    .iter()
                    .map(|p| {
                        p.iter()
                            .map(|s| decode_engine_action(s).expect("plan action"))
                            .collect()
                    })
                    .collect();
                let values = eval_stage_tasks(spec, db, st, plan_seed, &decoded, &tasks, workers);
                step = job
                    .provide_tasks(db, &values, false)
                    .expect("provide_tasks");
                let dt = t0.elapsed().as_secs_f64();
                if stage >= 2 && stage.is_multiple_of(2) {
                    rounds += dt;
                } else {
                    look += dt;
                }
            }
        }
    }
}

fn play_own_turn_job_split(spec: &str, db: &CardDb, start: &State, seed: u64) -> JobSplit {
    let mut st = start.clone();
    let me = acting_player(&st);
    let turn = st.turn;
    let mut host = PlansHost::from_spec(spec).expect("PlansHost");
    let mut acc = JobSplit {
        serial: 0.0,
        worlds: 0.0,
        look: 0.0,
        rounds: 0.0,
        run: 0,
    };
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
        let mut tmp = parse_h0(spec);
        tmp.threads = 1;
        let (split, idx) = match host.begin_decision(&mut tmp, db, &st, &legal, false) {
            PlansHostOutcome::Follow { index } => (
                JobSplit {
                    serial: 0.0,
                    worlds: 0.0,
                    look: 0.0,
                    rounds: 0.0,
                    run: 0,
                },
                index,
            ),
            PlansHostOutcome::Off => {
                drive_job_split(spec, db, &st, seed.wrapping_add(u64::from(n)), None, 8)
            }
            PlansHostOutcome::Search { carried } => {
                drive_job_split(spec, db, &st, seed.wrapping_add(u64::from(n)), carried, 8)
            }
        };
        acc.serial += split.serial;
        acc.worlds += split.worlds;
        acc.look += split.look;
        acc.rounds += split.rounds;
        acc.run += split.run;
        if apply(db, &mut st, legal[idx].clone()).is_err() {
            break;
        }
        n += 1;
    }
    acc
}

/// Job-side lastTrace split for served Full and Full+roundeps/roundgrow/planrace.
#[test]
#[ignore = "8-worker X29 lastTrace splits"]
fn served_x29_last_trace_split() {
    let db = load_recorded_db();
    let root = repo_root();
    let list: Value = load_json(&root.join("ui/tests/fixtures/max-speed-turns.json"));
    let forest = list["forest"].as_array().expect("forest");
    let take_n = std::env::var("ARENA_TIMING_N")
        .ok()
        .and_then(|s| s.parse::<usize>().ok())
        .unwrap_or(8)
        .min(forest.len());
    let mut positions: Vec<(String, State, u64)> = Vec::new();
    for t in forest.iter().take(take_n) {
        let path = root.join(t["path"].as_str().expect("path"));
        if !path.exists() {
            continue;
        }
        let cap = load_json(&path);
        let ply = t["start_ply"].as_u64().unwrap_or(0) as usize;
        let turn = t["turn"].as_u64().unwrap_or(0);
        let Some(st) = replay_capture(&db, &cap, ply) else {
            continue;
        };
        if legal_actions(&db, &st).is_empty() {
            continue;
        }
        positions.push((format!("t{turn}"), st, policy_seed(&cap, ply)));
    }
    assert!(positions.len() >= 4, "need forest captures");
    let full = SERVED_STRONG_NOW;
    let a = x29b_a(full);
    for (name, spec) in [("Full", full), ("A", a.as_str())] {
        let mut serial = 0.0;
        let mut worlds = 0.0;
        let mut look = 0.0;
        let mut rounds = 0.0;
        let mut run = 0u64;
        let mut n = 0u32;
        for (label, st, seed) in &positions {
            let s = play_own_turn_job_split(spec, &db, st, *seed);
            eprintln!(
                "{name} {label} serial={:.3} worlds={:.3} look={:.3} rounds={:.3} run={}",
                s.serial, s.worlds, s.look, s.rounds, s.run
            );
            serial += s.serial;
            worlds += s.worlds;
            look += s.look;
            rounds += s.rounds;
            run += s.run;
            n += 1;
        }
        let n = n as f64;
        eprintln!(
            "{name} mean serial={:.3}s worlds={:.3}s look={:.3}s rounds={:.3}s run={:.1}",
            serial / n,
            worlds / n,
            look / n,
            rounds / n,
            run as f64 / n
        );
    }
}

fn x32_light() -> String {
    format!(
        "{},roundavg=3-4,endw=64,endcost=0.002,endnodes=100,planbonus=1,planvar=1,planvarp=4",
        light_rounds_spec()
    )
}

struct EndDrive {
    idx: usize,
    value_bits: Option<u32>,
    saw_end: bool,
    world0: Option<u32>,
    n_end: u32,
    pack_sum: f64,
    plans: Vec<u32>,
}

fn drive_job_end(
    spec: &str,
    db: &CardDb,
    st: &State,
    seed: u64,
    workers: u32,
    sabotage_race: bool,
    sabotage_sys: bool,
    abort_end: bool,
) -> (usize, Option<u32>, bool) {
    let d = drive_job_end_fp(
        spec,
        db,
        st,
        seed,
        workers,
        sabotage_race,
        sabotage_sys,
        abort_end,
    );
    (d.idx, d.value_bits, d.saw_end)
}

/// Decision plus end-stage fingerprint: first world, task count, packed-value
/// sum, and plan indices of the first batch.
fn drive_job_end_fp(
    spec: &str,
    db: &CardDb,
    st: &State,
    seed: u64,
    workers: u32,
    sabotage_race: bool,
    sabotage_sys: bool,
    abort_end: bool,
) -> EndDrive {
    let (mut job, mut step) =
        H0Job::start_skip_carried(db, st, spec, seed, 0, None).unwrap_or_else(|e| panic!("{e}"));
    if sabotage_race {
        job.set_end_sabotage_race_worlds(true);
    }
    if sabotage_sys {
        job.set_end_sabotage_ignore_sys(true);
    }
    let mut saw_end = false;
    let mut end_world0 = None;
    let mut n_end = 0u32;
    let mut pack_sum = 0.0f64;
    let mut end_plans: Vec<u32> = Vec::new();
    loop {
        match step {
            JobStep::Done { index, value } => {
                return EndDrive {
                    idx: index as usize,
                    value_bits: value.map(f32::to_bits),
                    saw_end,
                    world0: end_world0,
                    n_end,
                    pack_sum,
                    plans: end_plans,
                };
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
                stage,
                plan_seed,
                plans,
                tasks,
            } => {
                let is_end = stage == 100 || tasks.iter().any(|t| t.stage == 100);
                if is_end {
                    saw_end = true;
                    n_end += tasks.len() as u32;
                    if end_world0.is_none() {
                        end_world0 = tasks.first().map(|t| t.world);
                        let mut ps: Vec<u32> = tasks.iter().map(|t| t.plan).collect();
                        ps.sort_unstable();
                        ps.dedup();
                        end_plans = ps;
                    }
                }
                let decoded: Vec<Vec<_>> = plans
                    .iter()
                    .map(|p| {
                        p.iter()
                            .map(|s| decode_engine_action(s).expect("plan action"))
                            .collect()
                    })
                    .collect();
                let values = eval_stage_tasks(spec, db, st, plan_seed, &decoded, &tasks, workers);
                if is_end {
                    for &v in &values {
                        pack_sum += f64::from(v);
                    }
                }
                step = job
                    .provide_tasks(db, &values, abort_end && is_end)
                    .expect("provide_tasks");
            }
        }
    }
}

#[test]
fn roundavg_3_3_matches_off_to_the_bit() {
    let db = load_recorded_db();
    let cases = recorded_cases(&db, 8);
    let off = light_rounds_spec();
    let on = format!("{off},roundavg=3-3");
    let mut n = 0u32;
    for case in &cases {
        if matches!(case.state.phase, Phase::Mulligan { .. }) {
            continue;
        }
        let Some((_, plan, plan_seed, me)) = first_plan_from(&db, &off, case) else {
            continue;
        };
        let judge_off = parse_h0(&off);
        let judge_on = parse_h0(&on);
        let mut quick = parse_h0(&fs::read_to_string(roundbot_path()).expect("roundbot"));
        quick.threads = 1;
        for w in 0..4u32 {
            let (a, _) = continuation_value(
                &judge_off,
                &mut quick,
                &db,
                &case.state,
                me,
                &plan,
                plan_seed,
                w,
                None,
            );
            let (b, _) = continuation_value(
                &judge_on,
                &mut quick,
                &db,
                &case.state,
                me,
                &plan,
                plan_seed,
                w,
                None,
            );
            assert_eq!(
                a.to_bits(),
                b.to_bits(),
                "roundavg=3-3 vs off {} world {w}: {a} vs {b}",
                case.label
            );
        }
        n += 1;
        if n >= 3 {
            break;
        }
    }
    assert!(
        n >= 3,
        "need 3 positions for roundavg=3-3 identity, got {n}"
    );
}

#[test]
fn roundavg_3_4_first_word_is_today_and_second_matches_hand() {
    let db = load_recorded_db();
    let off = light_rounds_spec();
    let avg34 = format!("{off},roundavg=3-4");
    let avg33 = format!("{off},roundavg=3-3");
    let avg44 = format!("{off},roundavg=4-4");
    let mut open = 0u32;
    let mut finished = 0u32;
    // Finished game: lethal plan from the dedicated setup.
    {
        let mut st = started(&db, 7);
        give_pp(&mut st, PlayerId::A, 7, 7);
        let slot = put_field(&db, &mut st, PlayerId::A, "88001110");
        st.player_mut(PlayerId::B).leader_defense = 1;
        let plan = vec![
            Action::Attack {
                attacker: Slot(slot),
                target: AttackTarget::Leader,
            },
            Action::EndTurn,
        ];
        let judge_off = parse_h0(&off);
        let judge_34 = parse_h0(&avg34);
        let mut quick = parse_h0(&fs::read_to_string(roundbot_path()).expect("roundbot"));
        let (today, _) = continuation_value(
            &judge_off,
            &mut quick,
            &db,
            &st,
            PlayerId::A,
            &plan,
            99,
            0,
            None,
        );
        let (v34, _) = continuation_value(
            &judge_34,
            &mut quick,
            &db,
            &st,
            PlayerId::A,
            &plan,
            99,
            0,
            None,
        );
        assert_eq!(today.to_bits(), v34.to_bits(), "finished 3-4 mean vs today");
        assert_eq!(today, judge_off.wv);
        finished += 1;
    }
    let cases = recorded_cases(&db, 12);
    for case in &cases {
        let Some((_, plan, plan_seed, me)) = first_plan_from(&db, &off, case) else {
            continue;
        };
        let judge_off = parse_h0(&off);
        let judge_33 = parse_h0(&avg33);
        let judge_34 = parse_h0(&avg34);
        let judge_44 = parse_h0(&avg44);
        let mut quick = parse_h0(&fs::read_to_string(roundbot_path()).expect("roundbot"));
        quick.threads = 1;
        for w in 0..2u32 {
            let (today, _) = continuation_value(
                &judge_off,
                &mut quick,
                &db,
                &case.state,
                me,
                &plan,
                plan_seed,
                w,
                None,
            );
            let (v33, _) = continuation_value(
                &judge_33,
                &mut quick,
                &db,
                &case.state,
                me,
                &plan,
                plan_seed,
                w,
                None,
            );
            let (v34, _, end34) = continuation_value_end(
                &judge_34,
                &mut quick,
                &db,
                &case.state,
                me,
                &plan,
                plan_seed,
                w,
                None,
            );
            let (v44, _, end44) = continuation_value_end(
                &judge_44,
                &mut quick,
                &db,
                &case.state,
                me,
                &plan,
                plan_seed,
                w,
                None,
            );
            assert_eq!(
                today.to_bits(),
                v33.to_bits(),
                "first word {} w={w}",
                case.label
            );
            let mean = (v33 + v44) / 2.0;
            assert!(
                (v34 - mean).abs() < 1e-4,
                "3-4 mean {} w={w}: {v34} vs ({v33}+{v44})/2={mean}",
                case.label
            );
            let ended = end34.winner.is_some() || matches!(end34.phase, Phase::Terminal);
            if ended {
                finished += 1;
                assert!(
                    (v44 - v33).abs() < 1e-4,
                    "finished game fills later words {} w={w}",
                    case.label
                );
            } else {
                open += 1;
                let mirror = -score_continuation(&judge_44, &quick, &db, &end44, me.opponent());
                let even = score_half_turn(&judge_44, &quick, &db, &end44, me, 4);
                assert!(
                    (even - mirror).abs() < 1e-5,
                    "even word = -score_continuation(opponent as me) {} w={w}: {even} vs {mirror}",
                    case.label
                );
                assert!(
                    (v44 - even).abs() < 1e-4,
                    "4-4 is the even word {} w={w}",
                    case.label
                );
            }
        }
        if open >= 1 && finished >= 1 {
            break;
        }
    }
    assert!(finished >= 1, "need a finished-game 3-4 check");
    assert!(open >= 1, "need an open 3-4 check");
}

#[test]
fn end_game_winners_endcap_and_pack() {
    let db = load_recorded_db();
    let cases = recorded_cases(&db, 8);
    let off = light_rounds_spec();
    let cap3 = format!("{off},endcap=3");
    let mut n = 0u32;
    let mut finished = 0u32;
    for case in &cases {
        let Some((_, plan, plan_seed, me)) = first_plan_from(&db, &off, case) else {
            continue;
        };
        let judge_off = parse_h0(&off);
        let mut quick = parse_h0(BUILTIN_QUICK_SPEC);
        quick.threads = 1;
        quick.capture_line = true;
        for w in 0..200u32 {
            let world = END_WORLD + w;
            let packed = rounds_look_world(&off, &db, &case.state, &plan, plan_seed, world)
                .expect("end game");
            let (x, z) = unpack_end(packed);
            let (x2, z2) = unpack_end(pack_end(x, z, z.abs() >= 59.5));
            assert!((x2 - x).abs() < 1e-2, "pack round-trip x");
            let _ = z2;
            if z.abs() >= 59.5 {
                finished += 1;
            }
            if w < 8 {
                let (today, _) = continuation_value(
                    &judge_off,
                    &mut quick,
                    &db,
                    &case.state,
                    me,
                    &plan,
                    plan_seed,
                    world,
                    None,
                );
                let p3 = rounds_look_world(&cap3, &db, &case.state, &plan, plan_seed, world)
                    .expect("endcap=3");
                let (x3, z3) = unpack_end(p3);
                assert!(
                    (x3 - today).abs() < 2e-2,
                    "endcap=3 x is the race word {} w={w}: {x3} vs {today}",
                    case.label
                );
                let want_z = today.clamp(-60.0, 60.0);
                assert!(
                    (z3 - want_z).abs() < 1.1,
                    "endcap=3 z is the race word clamped to 60 {} w={w}: {z3} vs {want_z} today={today}",
                    case.label
                );
            }
            n += 1;
        }
        break;
    }
    assert_eq!(n, 200, "need 200 worlds");
    assert!(
        finished + 20 >= 200,
        "end games should finish in all but a few of 200 worlds (finished={finished})"
    );
}

#[test]
fn end_keys_zero_match_omitted() {
    let db = load_recorded_db();
    let cases = recorded_cases(&db, 4);
    let base = light_rounds_spec();
    let with_zero =
        format!("{base},endw=0,endp=8,endcost=0.003,endsys=0.2,endsd=50,endnodes=0,endcap=40");
    for case in &cases {
        if matches!(case.state.phase, Phase::Mulligan { .. }) {
            continue;
        }
        let a = decide(&base, &db, case, false, 1);
        let b = decide(&with_zero, &db, case, false, 1);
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

#[cfg_attr(debug_assertions, ignore = "release: x32 threads/job identity")]
#[test]
fn roundavg_end_threads_job_agree() {
    let db = load_recorded_db();
    let cases = recorded_cases(&db, 16);
    let spec = x32_light();
    let h = parse_h0(&spec);
    assert_eq!(h.roundavg_from, 3);
    assert_eq!(h.roundavg_to, 4);
    assert_eq!(h.endw, 64);
    assert_eq!(h.endnodes, 100);
    let mut n = 0usize;
    let mut bonus = false;
    let mut var_lines = false;
    for case in cases.iter() {
        if matches!(case.state.phase, Phase::Mulligan { .. }) {
            continue;
        }
        let t1 = decide(&spec, &db, case, true, 1);
        for th in [3u32, 8] {
            let got = decide(&spec, &db, case, false, th);
            assert_eq!(got.idx, t1.idx, "{} threads={th}", case.label);
            assert_eq!(
                got.value_bits, t1.value_bits,
                "{} value threads={th}",
                case.label
            );
        }
        let native = play_own_turn_indices(&spec, &db, &case.state, case.seed, None);
        assert_eq!(
            native.first().copied(),
            Some(t1.idx),
            "{} native first",
            case.label
        );
        for w in [1u32, 3, 8] {
            let job = play_own_turn_indices(&spec, &db, &case.state, case.seed, Some(w));
            assert_eq!(job, native, "{} job workers={w}", case.label);
        }
        if let Some(js) = &t1.plans_json {
            if js.contains("\"bonus\"") {
                bonus = true;
            }
            if js.contains("\"var1\"") || js.contains("\"var2\"") {
                var_lines = true;
            }
        }
        n += 1;
        if n >= 8 && bonus && var_lines {
            break;
        }
    }
    assert!(n >= 8, "need 8 positions, got {n}");
    assert!(bonus, "need a bonus-point position among the eight");
    assert!(var_lines, "need a planvar line among the eight");
}

fn write_pnet_roundbot() -> PathBuf {
    let dir = std::env::temp_dir().join(format!("arena-end-pnet-{}", std::process::id()));
    let _ = fs::create_dir_all(&dir);
    let model = dir.join("tiny.json");
    fs::write(&model, random_policy_json(1, 16, 8, 12, 10, 6, 32, 4)).expect("write pnet");
    let bot = dir.join("quick.txt");
    let spec = format!(
        "h0:k=1,pnet={},endpts=h0-endpts-quick-v3,pk=1,tkill=0",
        model.display()
    );
    fs::write(&bot, spec).expect("write roundbot");
    bot
}

/// End stage with a `pnet` quick bot (`endnodes` only sets `node_cap`, so it is a no-op).
#[test]
fn end_stage_pnet_roundbot_native_equals_job() {
    let db = load_recorded_db();
    let cases = recorded_cases(&db, 16);
    let bot = write_pnet_roundbot();
    let spec = format!(
        "{LOOK_BASE},rounds=2,roundw=8,roundp=8,roundin=12,roundbot={},endw=16,endnodes=16",
        bot.display()
    );
    let mut h = parse_h0(&spec);
    assert_eq!(h.endw, 16);
    assert_eq!(h.endnodes, 16);
    let quick = h.take_nested_roundbot().expect("roundbot");
    assert!(quick.pnet.is_some(), "roundbot should load pnet");
    let case = cases
        .iter()
        .find(|c| {
            if matches!(c.state.phase, Phase::Mulligan { .. }) {
                return false;
            }
            decide(&spec, &db, c, false, 1).stats.rounds_end_games > 0
        })
        .expect("recorded position with end-stage games");
    let native = play_own_turn_indices(&spec, &db, &case.state, case.seed, None);
    assert!(!native.is_empty(), "{} empty native", case.label);
    let job = play_own_turn_indices(&spec, &db, &case.state, case.seed, Some(1));
    assert_eq!(job, native, "{} job vs native", case.label);
}

#[cfg_attr(debug_assertions, ignore = "release: x32 job sabotage")]
#[test]
fn end_stage_job_sabotage_turns_red() {
    let db = load_recorded_db();
    let cases = recorded_cases(&db, 12);
    let spec = x32_light();
    let mut race_hit = false;
    let mut sys_hit = false;
    for case in cases.iter() {
        if matches!(case.state.phase, Phase::Mulligan { .. }) {
            continue;
        }
        let ok = drive_job_end_fp(&spec, &db, &case.state, case.seed, 1, false, false, false);
        if !ok.saw_end {
            continue;
        }
        let race = drive_job_end_fp(&spec, &db, &case.state, case.seed, 1, true, false, false);
        let sys = drive_job_end_fp(&spec, &db, &case.state, case.seed, 1, false, true, false);
        // Race-world sabotage must not use END_WORLD, and packed end values differ.
        if race.world0 != ok.world0
            || race.pack_sum != ok.pack_sum
            || race.idx != ok.idx
            || race.value_bits != ok.value_bits
        {
            race_hit = true;
        }
        // Leaving out endsys changes the drop, the games played, or the decision.
        if sys.idx != ok.idx
            || sys.value_bits != ok.value_bits
            || sys.n_end != ok.n_end
            || sys.plans != ok.plans
            || (sys.pack_sum - ok.pack_sum).abs() > 1e-3
        {
            sys_hit = true;
        }
        if race_hit && sys_hit {
            break;
        }
    }
    assert!(
        race_hit,
        "job that uses race worlds instead of END_WORLD+w must disagree"
    );
    assert!(sys_hit, "job that leaves out endsys must disagree");
}

#[test]
fn end_stage_guard_returns_legal_at_once() {
    let db = load_recorded_db();
    let cases = recorded_cases(&db, 8);
    let spec = format!(
        "{},roundavg=3-4,endw=64,endcost=0.002,endnodes=100",
        light_rounds_spec()
    );
    let mut hit = false;
    for case in cases.iter() {
        if matches!(case.state.phase, Phase::Mulligan { .. }) {
            continue;
        }
        let legal = legal_actions(&db, &case.state);
        if legal.is_empty() {
            continue;
        }
        let (idx, _, saw_end) =
            drive_job_end(&spec, &db, &case.state, case.seed, 1, false, false, true);
        if !saw_end {
            continue;
        }
        assert!(idx < legal.len(), "guard decision must be legal: {idx}");
        hit = true;
        break;
    }
    assert!(
        hit,
        "need a position where the end stage ran so the guard can fire"
    );
}

fn x32_s(spec: &str) -> String {
    patch_h0_keys(
        spec,
        &[
            ("roundshare", "0.9/0.9/0.9/0.9/0.9"),
            ("rounddrop", "0.1"),
            ("roundeps", "0.3"),
            ("roundgrow", "1"),
            ("planrace", "1"),
        ],
    )
}

#[test]
#[ignore = "8-worker X32 Forest turn times"]
fn served_x32_end_times() {
    let db = load_recorded_db();
    let root = repo_root();
    let list: Value = load_json(&root.join("ui/tests/fixtures/max-speed-turns.json"));
    let forest = list["forest"].as_array().expect("forest");
    assert!(forest.len() >= 8, "need 8 forest turns");
    let s = x32_s(SERVED_STRONG_NOW);
    let rows = [
        ("Full", SERVED_STRONG_NOW.to_string()),
        ("S", s.clone()),
        (
            "S+avg",
            patch_h0_keys(&s, &[("roundavg", "3-4"), ("endnodes", "100")]),
        ),
        (
            "S+end128",
            patch_h0_keys(
                &s,
                &[
                    ("roundavg", "3-4"),
                    ("endnodes", "100"),
                    ("endw", "128"),
                    ("endcost", "0.006"),
                ],
            ),
        ),
        (
            "S+end512",
            patch_h0_keys(
                &s,
                &[
                    ("roundavg", "3-4"),
                    ("endnodes", "100"),
                    ("endw", "512"),
                    ("endcost", "0.002"),
                ],
            ),
        ),
    ];
    let take_n = std::env::var("ARENA_TIMING_N")
        .ok()
        .and_then(|s| s.parse::<usize>().ok())
        .unwrap_or(8)
        .min(forest.len());
    eprintln!("served_x32_end_times: forest[:{take_n}] native 8 threads and job 8 workers");
    let mut positions: Vec<(String, State, u64)> = Vec::new();
    for t in forest.iter().take(take_n) {
        let path = root.join(t["path"].as_str().expect("path"));
        if !path.exists() {
            eprintln!("missing {}", path.display());
            continue;
        }
        let cap = load_json(&path);
        let ply = t["start_ply"].as_u64().unwrap_or(0) as usize;
        let turn = t["turn"].as_u64().unwrap_or(0);
        let Some(st) = replay_capture(&db, &cap, ply) else {
            continue;
        };
        if legal_actions(&db, &st).is_empty() {
            continue;
        }
        positions.push((format!("t{turn}"), st, policy_seed(&cap, ply)));
    }
    if positions.len() < 4 {
        eprintln!(
            "forest captures missing ({} found); falling back to recorded review cases",
            positions.len()
        );
        for case in recorded_cases(&db, take_n) {
            if matches!(case.state.phase, Phase::Mulligan { .. }) {
                continue;
            }
            if legal_actions(&db, &case.state).is_empty() {
                continue;
            }
            positions.push((case.label.clone(), case.state.clone(), case.seed));
            if positions.len() >= take_n {
                break;
            }
        }
    }
    assert!(
        positions.len() >= 4,
        "need 4 timed turns, got {}",
        positions.len()
    );
    for (name, spec) in &rows {
        let spec8 = patch_h0_keys(spec, &[("threads", "8")]);
        let mut native_secs = Vec::new();
        let mut job_secs = Vec::new();
        let mut games = 0u64;
        let mut conts = 0u64;
        for (_label, st, seed) in &positions {
            let (sec, cont, endg) = play_own_turn_wall_end(&spec8, &db, st, *seed);
            native_secs.push(sec);
            conts += cont;
            games += endg;
            let t0 = Instant::now();
            let _ = play_own_turn_indices(spec, &db, st, *seed, Some(8));
            job_secs.push(t0.elapsed().as_secs_f64());
        }
        let n = native_secs.len().max(1) as f64;
        let nmean = native_secs.iter().sum::<f64>() / n;
        let nlong = native_secs.iter().copied().fold(0.0_f64, f64::max);
        let jmean = job_secs.iter().sum::<f64>() / n;
        let jlong = job_secs.iter().copied().fold(0.0_f64, f64::max);
        eprintln!(
            "{name} n={} native mean={nmean:.3}s longest={nlong:.3}s job8 mean={jmean:.3}s longest={jlong:.3}s cont/turn={:.1} end-games/turn={:.1}",
            native_secs.len(),
            conts as f64 / n,
            games as f64 / n
        );
    }
}

#[test]
#[ignore = "one end-game vs one continuation timing"]
fn one_end_game_vs_continuation_times() {
    let db = load_recorded_db();
    let cases = recorded_cases(&db, 4);
    let off = light_rounds_spec();
    let case = cases
        .iter()
        .find(|c| !matches!(c.state.phase, Phase::Mulligan { .. }))
        .expect("position");
    let Some((_, plan, plan_seed, _me)) = first_plan_from(&db, &off, case) else {
        panic!("need a plan");
    };
    for nodes in [0u32, 100] {
        let spec = if nodes == 0 {
            format!("{off},roundavg=3-4,endcap=40")
        } else {
            format!("{off},roundavg=3-4,endnodes={nodes},endcap=40")
        };
        let t0 = Instant::now();
        for w in 0..8u32 {
            let _ = rounds_look_world(&spec, &db, &case.state, &plan, plan_seed, w).expect("cont");
        }
        let cont = t0.elapsed().as_secs_f64() / 8.0;
        let t1 = Instant::now();
        for w in 0..8u32 {
            let _ = rounds_look_world(&spec, &db, &case.state, &plan, plan_seed, END_WORLD + w)
                .expect("end");
        }
        let end = t1.elapsed().as_secs_f64() / 8.0;
        eprintln!(
            "endnodes={nodes} continuation={cont:.4}s end-game={end:.4}s ratio={:.2}",
            end / cont.max(1e-9)
        );
    }
}

/// Cheap string as in PR #267 (`policy_net::cheap_served_policy`): keep `depth=10` so the
/// look actually runs. `cheap_served_now` sets `depth=1` (OnePly) and skips plans.
fn cheap_okcheck(spec: &str) -> String {
    let mut pairs = vec![
        ("nodes", "2000"),
        ("threads", "1"),
        ("roundw", "16"),
        ("plans", "8"),
        ("planw", "4"),
        ("planpol", "2"),
        ("okcheck", "32"),
    ];
    if spec.contains("endw=") {
        pairs.push(("endw", "16"));
        pairs.push(("endp", "2"));
        pairs.push(("endscreen", "4"));
    }
    patch_h0_keys(spec, &pairs)
}

fn f32_bits_json(v: Option<&Value>) -> Option<u32> {
    v.and_then(|x| x.as_f64()).map(|f| (f as f32).to_bits())
}

type OkcheckFp = (
    Option<(u32, u32, u32, u32)>,
    Vec<(Option<String>, Option<u32>, u32, Option<u32>, u32)>,
    Option<(u32, u32, String, bool)>,
);

fn cand_okcheck_fp(pe: &Value) -> OkcheckFp {
    let kills = pe
        .get("rounds")
        .and_then(|r| r.get("kills"))
        .and_then(|k| k.as_array())
        .map(|a| {
            (
                a.first().and_then(|x| x.as_u64()).unwrap_or(0) as u32,
                a.get(1).and_then(|x| x.as_u64()).unwrap_or(0) as u32,
                a.get(2).and_then(|x| x.as_u64()).unwrap_or(0) as u32,
                a.get(3).and_then(|x| x.as_u64()).unwrap_or(0) as u32,
            )
        });
    let empty = Vec::new();
    let cands = pe
        .get("candidates")
        .and_then(|c| c.as_array())
        .unwrap_or(&empty)
        .iter()
        .map(|c| {
            (
                c.get("src").and_then(|s| s.as_str()).map(str::to_string),
                f32_bits_json(c.get("round_mean")),
                c.get("round_count").and_then(|x| x.as_u64()).unwrap_or(0) as u32,
                f32_bits_json(c.get("end_mean")),
                c.get("end_count").and_then(|x| x.as_u64()).unwrap_or(0) as u32,
            )
        })
        .collect();
    let end = pe.get("rounds").and_then(|r| r.get("end")).map(|e| {
        (
            e.get("games").and_then(|x| x.as_u64()).unwrap_or(0) as u32,
            e.get("worlds").and_then(|x| x.as_u64()).unwrap_or(0) as u32,
            e.get("stopped")
                .and_then(|s| s.as_str())
                .unwrap_or("")
                .to_string(),
            e.get("deep").and_then(|d| d.as_bool()).unwrap_or(false),
        )
    });
    (kills, cands, end)
}

fn drive_job_explain(
    spec: &str,
    db: &CardDb,
    st: &State,
    seed: u64,
    workers: u32,
) -> (usize, Option<u32>, Option<PlansExplain>) {
    let (mut job, mut step) =
        H0Job::start_skip_carried(db, st, spec, seed, 0, None).unwrap_or_else(|e| panic!("{e}"));
    job.arm_explain();
    loop {
        match step {
            JobStep::Done { index, value } => {
                let pe = job.take_explain().and_then(|r| r.plans);
                return (index as usize, value.map(f32::to_bits), pe);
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
                let values = eval_stage_tasks(spec, db, st, plan_seed, &decoded, &tasks, workers);
                step = job
                    .provide_tasks(db, &values, false)
                    .expect("provide_tasks");
            }
        }
    }
}

fn assert_okcheck_native_job(label: &str, spec: &str, db: &CardDb, st: &State, seed: u64) {
    let case = Case {
        label: label.to_string(),
        state: st.clone(),
        seed,
    };
    let t1 = decide(spec, db, &case, true, 1);
    let th = 8u32;
    let got = decide(spec, db, &case, true, th);
    assert_eq!(got.idx, t1.idx, "{label} threads={th} action");
    assert_eq!(got.value_bits, t1.value_bits, "{label} threads={th} value");
    let pe1: Value = serde_json::from_str(t1.plans_json.as_ref().expect("explain")).expect("pe1");
    let pe: Value = serde_json::from_str(got.plans_json.as_ref().expect("explain")).expect("pe");
    assert_eq!(
        cand_okcheck_fp(&pe),
        cand_okcheck_fp(&pe1),
        "{label} threads={th} cands/kills"
    );
    for w in [1u32, 8] {
        let (idx, value, pe) = drive_job_explain(spec, db, st, seed, w);
        assert_eq!(idx, t1.idx, "{label} job workers={w} action");
        assert_eq!(value, t1.value_bits, "{label} job workers={w} value");
        let pe = serde_json::to_value(pe.expect("job explain")).expect("pe json");
        assert_eq!(
            cand_okcheck_fp(&pe),
            cand_okcheck_fp(&pe1),
            "{label} job workers={w} cands/kills"
        );
    }
}

/// Native threads 1 = 8 and job workers 1 = 8 with `okcheck=32`.
/// `plan_lines_positions.txt` has only four POSITION blocks, so identity uses the same
/// recorded review fixtures as PR #267 (`collect_review`).
#[cfg_attr(debug_assertions, ignore = "release: okcheck native = job")]
#[test]
fn okcheck_cheap_native_job_agree() {
    let db = load_recorded_db();
    let cases = recorded_cases(&db, 40);
    let specs = [
        ("cheap", cheap_okcheck(SERVED_STRONG_NOW)),
        (
            "cheap-endw16",
            patch_h0_keys(&cheap_okcheck(SERVED_STRONG_NOW), &[("endw", "16")]),
        ),
    ];
    for (name, spec) in specs {
        let h = parse_h0(&spec);
        assert_eq!(h.okcheck, 32, "{name} okcheck");
        assert_eq!(h.depth, 10, "{name} depth");
        assert!(!h.planadapt, "{name} served has no planadapt");
        {
            let live = load_db();
            let missile = missile_ply73(&live);
            assert_okcheck_native_job(
                &format!("{name} {}", missile.label),
                &spec,
                &live,
                &missile.state,
                missile.seed,
            );
        }
        let mut n = 1usize;
        for (i, case) in cases.iter().enumerate() {
            if matches!(case.state.phase, Phase::Mulligan { .. }) {
                continue;
            }
            if legal_actions(&db, &case.state).len() < 2 {
                continue;
            }
            let seed = case.seed.wrapping_add(i as u64);
            let probe = decide(
                &spec,
                &db,
                &Case {
                    label: case.label.clone(),
                    state: case.state.clone(),
                    seed,
                },
                true,
                1,
            );
            let Some(js) = probe.plans_json.as_ref() else {
                continue;
            };
            let pe: Value = serde_json::from_str(js).expect("pe");
            if pe.get("rounds").is_none() {
                continue;
            }
            n += 1;
            assert_okcheck_native_job(
                &format!("{name} {}", case.label),
                &spec,
                &db,
                &case.state,
                seed,
            );
            if n >= 10 {
                break;
            }
        }
        assert!(n >= 10, "{name}: need 10 recorded positions, got {n}");
    }
}

fn owner_okcheck_case(db: &CardDb) -> Case {
    let path = crate_dir().join("tests/data/okcheck_owner.json");
    let cap = load_json(&path);
    let human = match cap["humanSide"].as_str() {
        Some("b") | Some("B") => PlayerId::B,
        _ => PlayerId::A,
    };
    let bot = human.opponent();
    let n_actions = cap["actions"].as_array().expect("actions").len();
    let mut last_ok = 0usize;
    let mut mains = Vec::new();
    for ply in 0..=n_actions {
        let Some(st) = replay_capture(db, &cap, ply) else {
            continue;
        };
        last_ok = ply;
        if matches!(st.phase, Phase::Main) && acting_player(&st) == bot {
            mains.push((ply, st.turn));
            if st.turn == 9 {
                return Case {
                    label: format!("owner-t9-ply{ply}"),
                    state: st,
                    seed: 5,
                };
            }
        }
    }
    panic!(
        "owner fixture: no main-phase bot decision in turn 9 (last_ok_ply={last_ok}/{n_actions}, bot_mains={mains:?})"
    );
}

fn chosen_plan_actions(db: &CardDb, origin: &State, pe: &Value) -> Vec<Action> {
    let me = acting_player(origin);
    let mut walk = origin.clone();
    let mut acts = Vec::new();
    let chosen = pe.get("chosen").and_then(|c| c.as_u64()).unwrap_or(0) as usize;
    let actions = pe
        .get("candidates")
        .and_then(|c| c.as_array())
        .and_then(|c| c.get(chosen))
        .and_then(|c| c.get("actions"))
        .cloned()
        .unwrap_or(Value::Array(Vec::new()));
    let neus: Vec<NeutralAction> = serde_json::from_value(actions).expect("chosen plan actions");
    for neu in &neus {
        let Some(a) = from_neutral(&walk, neu) else {
            break;
        };
        let _ = apply(db, &mut walk, a.clone());
        acts.push(a);
        if acting_player(&walk) != me {
            break;
        }
    }
    acts
}

fn unseen_forced_kills(
    db: &CardDb,
    h: &H0,
    origin: &State,
    plan: &[Action],
    deal_seed: u64,
    worlds: u32,
) -> u32 {
    let me = acting_player(origin);
    let mut n = 0u32;
    for w in 0..worlds {
        let mut pos = deal_round_world(h, origin, me, deal_seed, w, None);
        apply_plan(db, &mut pos, plan, me, false);
        if pos.winner.is_some() || matches!(pos.phase, Phase::Terminal) {
            continue;
        }
        if acting_player(&pos) == me {
            continue;
        }
        if matches!(
            forced_lethal_det(db, &pos, 30_000),
            LethalVerdict::Lethal { .. }
        ) {
            n += 1;
        }
    }
    n
}

/// Owner's game: without `okcheck` the race plays a line with a certain enemy
/// kill in most dealt worlds; with `okcheck=32` it does not.
/// Slow job (workers=8) is ignored in CI when it exceeds ~60 s; see
/// `SERVED_STRONG_NOW`.
#[cfg_attr(debug_assertions, ignore = "release: owner okcheck Full strength")]
#[test]
fn okcheck_owner_position_avoids_certain_kill() {
    let db = load_db();
    let case = owner_okcheck_case(&db);
    let off = FORMER_SERVED_STRONG_RACE;
    let on = SERVED_STRONG_NOW;
    let d_off = decide(off, &db, &case, true, 8);
    let pe_off: Value =
        serde_json::from_str(d_off.plans_json.as_ref().expect("explain")).expect("pe off");
    let plan_off = chosen_plan_actions(&db, &case.state, &pe_off);
    let h_off = parse_h0(off);
    let other = plan_seed_from_decision_seed(case.seed).wrapping_add(1);
    let n_off = unseen_forced_kills(&db, &h_off, &case.state, &plan_off, other, 32);
    assert!(
        n_off >= 28,
        "{} without okcheck: certain kill in {n_off}/32 worlds (want ≥28)",
        case.label
    );

    let d_on = decide(on, &db, &case, true, 8);
    let pe_on: Value =
        serde_json::from_str(d_on.plans_json.as_ref().expect("explain")).expect("pe on");
    let plan_on = chosen_plan_actions(&db, &case.state, &pe_on);
    let h_on = parse_h0(on);
    let n_on = unseen_forced_kills(&db, &h_on, &case.state, &plan_on, other, 32);
    assert!(
        n_on <= 1,
        "{} with okcheck=32: certain kill in {n_on}/32 worlds (want ≤1)",
        case.label
    );

    let mut h_sab = parse_h0(on);
    h_sab.okcheck_sabotage_never = true;
    h_sab.threads = 8;
    h_sab.arm_explain();
    let legal = legal_actions(&db, &case.state);
    let mut rng = policy_rng(case.seed);
    let _ = h_sab.choose(&db, &case.state, &legal, &mut rng);
    let pe_sab = serde_json::to_value(
        h_sab
            .take_explain()
            .and_then(|r| r.plans)
            .expect("sabotage explain"),
    )
    .expect("sabotage json");
    let plan_sab = chosen_plan_actions(&db, &case.state, &pe_sab);
    let n_sab = unseen_forced_kills(&db, &h_sab, &case.state, &plan_sab, other, 32);
    assert!(
        n_sab >= 28,
        "{} sabotage never-kill: certain kill in {n_sab}/32 (want ≥28 so the switch is live)",
        case.label
    );
}

#[test]
#[ignore = "slow job: owner okcheck Full strength, workers 8"]
fn okcheck_owner_position_job_agrees() {
    let db = load_db();
    let case = owner_okcheck_case(&db);
    let spec = SERVED_STRONG_NOW;
    assert_okcheck_native_job(&case.label, spec, &db, &case.state, case.seed);
}

fn capture_first_bot_turn(db: &CardDb, path: &Path, turn: u32) -> Case {
    let cap = load_json(path);
    let human = match cap["humanSide"].as_str() {
        Some("b") | Some("B") => PlayerId::B,
        _ => PlayerId::A,
    };
    let bot = human.opponent();
    let n_actions = cap["actions"].as_array().expect("actions").len();
    let mut last_ok = 0usize;
    let mut mains = Vec::new();
    for ply in 0..=n_actions {
        let Some(st) = replay_capture(db, &cap, ply) else {
            continue;
        };
        last_ok = ply;
        if matches!(st.phase, Phase::Main) && acting_player(&st) == bot {
            mains.push((ply, st.turn));
            if st.turn == turn {
                return Case {
                    label: format!(
                        "{}-t{turn}-ply{ply}",
                        path.file_stem().unwrap().to_string_lossy()
                    ),
                    state: st,
                    seed: policy_seed(&cap, ply),
                };
            }
        }
    }
    panic!(
        "{}: no main-phase bot decision in turn {turn} (last_ok_ply={last_ok}/{n_actions}, bot_mains={mains:?})",
        path.display()
    );
}

fn mean_close(got: f32, want: f32, eps: f32) -> bool {
    (got - want).abs() <= eps
}

fn enemy_loss_end_games(
    spec: &str,
    db: &CardDb,
    origin: &State,
    plan: &[Action],
    plan_seed: u64,
    deep: bool,
    sabotage: bool,
) -> u32 {
    let mut judge = parse_h0(spec);
    judge.end_sabotage_ignore_deep = sabotage;
    let mut quick = judge.take_nested_roundbot().expect("roundbot");
    let me = acting_player(origin);
    let mut n = 0u32;
    for w in 0..32u32 {
        let world = END_WORLD + w + if deep { END_DEEP } else { 0 };
        let (_x, z, ended, _) = continuation_end_game(
            &judge, &mut quick, db, origin, me, plan, plan_seed, world, None, None,
        );
        if ended && z < 0.0 {
            n += 1;
        }
    }
    n
}

/// PR #273 Full string (no `endw`): native threads 1 = 8 and job workers 1 = 8.
#[cfg_attr(debug_assertions, ignore = "release: former okcheck Full native=job")]
#[test]
fn former_okcheck_full_native_job_agree() {
    let db = load_recorded_db();
    let cases = recorded_cases(&db, 40);
    let spec = cheap_okcheck(FORMER_SERVED_STRONG_OKCHECK);
    let h = parse_h0(&spec);
    assert_eq!(h.okcheck, 32);
    assert_eq!(h.endw, 0);
    assert_eq!(h.endpk, 0);
    assert!(!h.planadapt_chance);
    let mut n = 0usize;
    for (i, case) in cases.iter().enumerate() {
        if matches!(case.state.phase, Phase::Mulligan { .. }) {
            continue;
        }
        if legal_actions(&db, &case.state).len() < 2 {
            continue;
        }
        let seed = case.seed.wrapping_add(i as u64);
        let probe = decide(
            &spec,
            &db,
            &Case {
                label: case.label.clone(),
                state: case.state.clone(),
                seed,
            },
            true,
            1,
        );
        let Some(js) = probe.plans_json.as_ref() else {
            continue;
        };
        let pe: Value = serde_json::from_str(js).expect("pe");
        if pe.get("rounds").is_none() {
            continue;
        }
        n += 1;
        assert_okcheck_native_job(
            &format!("former {}", case.label),
            &spec,
            &db,
            &case.state,
            seed,
        );
        if n >= 10 {
            break;
        }
    }
    assert!(n >= 10, "need 10 recorded positions, got {n}");
}

#[test]
fn former_okcheck_strings_parse_without_endpk() {
    let full = parse_h0(FORMER_SERVED_STRONG_OKCHECK);
    assert_eq!(full.endw, 0);
    assert_eq!(full.endpk, 0);
    assert!(!full.planadapt);
    assert!(!full.planadapt_chance);
    assert!(!AnyPolicy::H0(full).spec().contains("endpk="));
    let max = parse_h0(FORMER_SERVED_MAX_OKCHECK);
    assert_eq!(max.endw, 512);
    assert_eq!(max.endp, 8);
    assert_eq!(max.endpk, 0);
    assert!(!max.planadapt_chance);
    assert!(!AnyPolicy::H0(max).spec().contains("endpk="));
}

/// `planadapt=1` is bit-identical to omitting the key.
#[cfg_attr(debug_assertions, ignore = "release: planadapt=1 vs off")]
#[test]
fn planadapt_1_matches_omitted() {
    let db = load_recorded_db();
    let cases = recorded_cases(&db, 8);
    let off = drop_h0_key(&cheap_okcheck(SERVED_STRONG_NOW), "planadapt");
    let on = patch_h0_keys(&off, &[("planadapt", "1")]);
    assert!(parse_h0(&on).planadapt);
    assert!(!parse_h0(&on).planadapt_chance);
    let mut n = 0usize;
    for (i, case) in cases.iter().enumerate() {
        if matches!(case.state.phase, Phase::Mulligan { .. }) {
            continue;
        }
        if legal_actions(&db, &case.state).len() < 2 {
            continue;
        }
        let seed = case.seed.wrapping_add(i as u64);
        let a = decide(
            &off,
            &db,
            &Case {
                label: case.label.clone(),
                state: case.state.clone(),
                seed,
            },
            true,
            1,
        );
        let b = decide(
            &on,
            &db,
            &Case {
                label: case.label.clone(),
                state: case.state.clone(),
                seed,
            },
            true,
            1,
        );
        assert_eq!(a.idx, b.idx, "{} action", case.label);
        assert_eq!(a.value_bits, b.value_bits, "{} value", case.label);
        let pa: Value = serde_json::from_str(a.plans_json.as_ref().expect("pe")).expect("a");
        let pb: Value = serde_json::from_str(b.plans_json.as_ref().expect("pe")).expect("b");
        assert_eq!(
            cand_okcheck_fp(&pa),
            cand_okcheck_fp(&pb),
            "{} cands",
            case.label
        );
        n += 1;
        if n >= 3 {
            break;
        }
    }
    assert!(n >= 3, "need 3 positions, got {n}");
}

#[test]
fn endpk_restores_quick_bot_pk_after_choose() {
    let db = load_recorded_db();
    let cases = recorded_cases(&db, 4);
    let spec = cheap_okcheck(SERVED_STRONG_NOW);
    let mut judge = parse_h0(&spec);
    assert_eq!(judge.endpk, 8);
    let mut quick = judge.take_nested_roundbot().expect("roundbot");
    let pk0 = quick.pk;
    let case = cases
        .iter()
        .find(|c| !matches!(c.state.phase, Phase::Mulligan { .. }))
        .expect("non-mulligan");
    let me = acting_player(&case.state);
    let legal = legal_actions(&db, &case.state);
    let plan = vec![legal[0].clone()];
    let _ = continuation_end_game(
        &judge,
        &mut quick,
        &db,
        &case.state,
        me,
        &plan,
        1,
        END_WORLD,
        None,
        None,
    );
    assert_eq!(quick.pk, pk0);
}

/// New Full + cheap Full: native = job on recorded positions, owner, and kill-aware capture.
/// `plan_lines_positions.txt` has only four POSITION blocks, so identity uses the same
/// recorded review fixtures as PR #273.
#[cfg_attr(debug_assertions, ignore = "release: Full/cheap native=job")]
#[test]
fn served_now_cheap_and_full_native_job_agree() {
    let db = load_recorded_db();
    let cases = recorded_cases(&db, 40);
    let cheap = cheap_okcheck(SERVED_STRONG_NOW);
    let h = parse_h0(&cheap);
    assert_eq!(h.roundw, 16);
    assert_eq!(h.endw, 16);
    assert_eq!(h.endpk, 8);
    let mut n = 0usize;
    for (i, case) in cases.iter().enumerate() {
        if matches!(case.state.phase, Phase::Mulligan { .. }) {
            continue;
        }
        if legal_actions(&db, &case.state).len() < 2 {
            continue;
        }
        let seed = case.seed.wrapping_add(i as u64);
        let probe = decide(
            &cheap,
            &db,
            &Case {
                label: case.label.clone(),
                state: case.state.clone(),
                seed,
            },
            true,
            1,
        );
        let Some(js) = probe.plans_json.as_ref() else {
            continue;
        };
        let pe: Value = serde_json::from_str(js).expect("pe");
        if pe.get("rounds").is_none() {
            continue;
        }
        n += 1;
        assert_okcheck_native_job(
            &format!("cheap {}", case.label),
            &cheap,
            &db,
            &case.state,
            seed,
        );
        if n >= 10 {
            break;
        }
    }
    assert!(n >= 10, "need 10 recorded positions, got {n}");
}

#[test]
#[ignore = "kill-aware capture Full/Max native=job"]
fn end_deep_capture_native_job_and_flag() {
    let db = load_db();
    let path = crate_dir().join("tests/data/end_deep_capture.json");
    let case = capture_first_bot_turn(&db, &path, 8);
    for spec in [SERVED_STRONG_NOW, SERVED_MAX_NOW] {
        let d = decide(spec, &db, &case, true, 8);
        let pe: Value = serde_json::from_str(d.plans_json.as_ref().expect("explain")).expect("pe");
        let deep = pe
            .pointer("/rounds/end/deep")
            .and_then(|v| v.as_bool())
            .unwrap_or(false);
        assert!(deep, "{} {} end.deep", case.label, spec);
    }
    assert_okcheck_native_job(&case.label, SERVED_STRONG_NOW, &db, &case.state, case.seed);
}

/// Dangerous PR #267 line: kill-aware games see the enemy kill; ordinary ones often miss it.
#[test]
#[ignore = "kill-aware games on owner line"]
fn kill_aware_games_see_owner_certain_kill() {
    let db = load_db();
    let case = owner_okcheck_case(&db);
    let d = decide(FORMER_SERVED_STRONG_RACE, &db, &case, true, 8);
    let pe: Value = serde_json::from_str(d.plans_json.as_ref().expect("explain")).expect("pe");
    let plan = chosen_plan_actions(&db, &case.state, &pe);
    let mut h = parse_h0(FORMER_SERVED_STRONG_RACE);
    h.arm_explain();
    h.threads = 8;
    let legal = legal_actions(&db, &case.state);
    let mut rng = policy_rng(case.seed);
    let _ = h.choose(&db, &case.state, &legal, &mut rng);
    let plan_seed = h.last_plan_seed();
    let n_deep = enemy_loss_end_games(
        SERVED_STRONG_NOW,
        &db,
        &case.state,
        &plan,
        plan_seed,
        true,
        false,
    );
    let n_ord = enemy_loss_end_games(
        SERVED_STRONG_NOW,
        &db,
        &case.state,
        &plan,
        plan_seed,
        false,
        false,
    );
    assert!(
        n_deep >= 28,
        "kill-aware: enemy wins in {n_deep}/32 (want ≥28, measured 31)"
    );
    assert!(
        n_ord <= 22,
        "ordinary: enemy wins in {n_ord}/32 (want ≤22, measured 15)"
    );
    let n_sab = enemy_loss_end_games(
        SERVED_STRONG_NOW,
        &db,
        &case.state,
        &plan,
        plan_seed,
        true,
        true,
    );
    assert!(
        n_sab <= 22,
        "sabotage ignore END_DEEP: enemy wins in {n_sab}/32 (want ≤22 so the switch is live)"
    );
}

/// `planadapt=2` splits after a random-hit missile; `planadapt=1` does not.
#[test]
#[ignore = "planadapt=2 missile capture"]
fn planadapt_2_missile_look_and_race() {
    let db = load_db();
    let path = crate_dir().join("tests/data/planadapt_chance_capture.json");
    let cap = load_json(&path);
    let st = replay_capture(&db, &cap, 73).expect("replay 73");
    assert_eq!(st.turn, 7, "turn after 73 actions");
    assert_eq!(acting_player(&st), PlayerId::A);
    let case = Case {
        label: "missile-ply73".into(),
        state: st,
        seed: 6,
    };
    let spec1 = patch_h0_keys(FORMER_SERVED_STRONG_FEWER, &[("planadapt", "1")]);
    let spec2 = patch_h0_keys(FORMER_SERVED_STRONG_FEWER, &[("planadapt", "2")]);
    let d1 = decide(&spec1, &db, &case, true, 8);
    let d2 = decide(&spec2, &db, &case, true, 8);
    let pe1: Value = serde_json::from_str(d1.plans_json.as_ref().expect("pe1")).expect("pe1");
    let pe2: Value = serde_json::from_str(d2.plans_json.as_ref().expect("pe2")).expect("pe2");
    let c1 = pe1
        .get("candidates")
        .and_then(|c| c.as_array())
        .expect("c1");
    let c2 = pe2
        .get("candidates")
        .and_then(|c| c.as_array())
        .expect("c2");
    assert_eq!(c1.len(), 74, "planadapt=1 n cands");
    assert_eq!(
        pe1.get("merged").and_then(|m| m.as_u64()).unwrap_or(0),
        2,
        "planadapt=1 merged"
    );
    assert_eq!(c2.len(), 66, "planadapt=2 n cands");
    assert_eq!(
        pe2.get("merged").and_then(|m| m.as_u64()).unwrap_or(0),
        10,
        "planadapt=2 merged"
    );
    let m1 = c1.get(1).expect("cand 1");
    let m2 = c2.get(1).expect("cand 1");
    assert!(
        m1.to_string().contains("90031310") || m2.to_string().contains("90031310"),
        "candidate 1 should play a missile"
    );
    let look1 = m1.get("mean").and_then(|v| v.as_f64()).expect("look 1") as f32;
    let look2 = m2.get("mean").and_then(|v| v.as_f64()).expect("look 2") as f32;
    assert!(
        mean_close(look1, -80.0, 0.05),
        "planadapt=1 missile look mean {look1} want -80.0"
    );
    assert!(
        mean_close(look2, -47.7, 0.2),
        "planadapt=2 missile look mean {look2} want -47.7"
    );
    let round2 = m2
        .get("round_mean")
        .and_then(|v| v.as_f64())
        .expect("round 2") as f32;
    let n2 = m2.get("round_count").and_then(|v| v.as_u64()).unwrap_or(0);
    assert_eq!(n2, 32, "planadapt=2 round_count");
    assert!(
        mean_close(round2, -43.27, 0.2),
        "planadapt=2 round_mean {round2} want -43.27"
    );

    let mut h_sab = parse_h0(&spec2);
    h_sab.planadapt_sabotage_no_chance = true;
    h_sab.threads = 8;
    h_sab.arm_explain();
    let legal = legal_actions(&db, &case.state);
    let mut rng = policy_rng(case.seed);
    let _ = h_sab.choose(&db, &case.state, &legal, &mut rng);
    let pe_sab = serde_json::to_value(
        h_sab
            .take_explain()
            .and_then(|r| r.plans)
            .expect("sabotage explain"),
    )
    .expect("sab json");
    let c_sab = pe_sab
        .get("candidates")
        .and_then(|c| c.as_array())
        .expect("c sab");
    let m_sab = c_sab.get(1).expect("sab cand 1");
    let look_sab = m_sab
        .get("mean")
        .and_then(|v| v.as_f64())
        .expect("look sab") as f32;
    assert!(
        mean_close(look_sab, -80.0, 0.05),
        "sabotage no-chance look mean {look_sab} want -80.0 so the switch is live"
    );

    assert_okcheck_native_job(&case.label, &spec2, &db, &case.state, case.seed);
}

fn missile_ply73(db: &CardDb) -> Case {
    let path = crate_dir().join("tests/data/planadapt_chance_capture.json");
    let cap = load_json(&path);
    let st = replay_capture(db, &cap, 73).expect("replay 73");
    Case {
        label: "missile-ply73".into(),
        state: st,
        seed: 6,
    }
}

/// Native, one thread: served Full / Max, and the same strings with `planadapt=2`,
/// on missile ply 73, seed 6.
#[test]
#[ignore = "served Full/Max planadapt=2 missile reference"]
fn served_planadapt2_missile_reference() {
    let db = load_db();
    let case = missile_ply73(&db);
    assert_eq!(case.state.turn, 7, "turn after 73 actions");
    assert_eq!(acting_player(&case.state), PlayerId::A);
    let mut saw_draw = false;
    for (name, spec, merged, chosen, idx, cont, run, searches, adapt2) in [
        (
            "Full",
            FORMER_SERVED_STRONG_FEWER.to_string(),
            2u64,
            23u64,
            9usize,
            576u64,
            576u64,
            3233u64,
            false,
        ),
        (
            "Max",
            FORMER_SERVED_MAX_FEWER.to_string(),
            2,
            23,
            9,
            776,
            776,
            4380,
            false,
        ),
        (
            "Full+planadapt=2",
            with_planadapt2(FORMER_SERVED_STRONG_FEWER),
            10,
            46,
            6,
            248,
            852,
            1497,
            true,
        ),
        (
            "Max+planadapt=2",
            with_planadapt2(FORMER_SERVED_MAX_FEWER),
            10,
            46,
            6,
            256,
            1032,
            1542,
            true,
        ),
    ] {
        let h = parse_h0(&spec);
        if adapt2 {
            assert!(h.planadapt && h.planadapt_chance, "{name} planadapt=2");
        } else {
            assert!(
                !h.planadapt && !h.planadapt_chance,
                "{name} served has no planadapt"
            );
        }
        assert_eq!(h.endw, 1024, "{name} endw");
        assert!((h.endcost - 0.001).abs() < 1e-6, "{name} endcost");
        let d = decide(&spec, &db, &case, true, 1);
        let pe: Value = serde_json::from_str(d.plans_json.as_ref().expect("pe")).expect("pe");
        let cands = pe
            .get("candidates")
            .and_then(|c| c.as_array())
            .expect("cands");
        assert_eq!(cands.len(), 66, "{name} n cands");
        assert_eq!(
            pe.get("merged").and_then(|m| m.as_u64()).unwrap_or(0),
            merged,
            "{name} merged"
        );
        assert_eq!(
            pe.get("chosen").and_then(|c| c.as_u64()).unwrap_or(0),
            chosen,
            "{name} plans.chosen"
        );
        assert_eq!(d.idx, idx, "{name} legal index of the played action");
        let legal = legal_actions(&db, &case.state);
        let neu = to_neutral(&case.state, &legal[d.idx]);
        let neu_js = serde_json::to_value(&neu).expect("legal neu");
        let chosen_i = pe["chosen"].as_u64().unwrap() as usize;
        let act = &cands[chosen_i]["action"];
        if adapt2 {
            let play = neu_js.get("play").unwrap_or(&neu_js);
            assert!(
                neu_js.get("play").is_some(),
                "{name} legal[{}] play, got {neu_js}",
                d.idx
            );
            assert_eq!(
                play.get("card").and_then(|v| v.as_str()),
                Some("10833110"),
                "{name} play card, got {neu_js}"
            );
            assert_eq!(
                play.get("hand_pos").and_then(|v| v.as_u64()),
                Some(6),
                "{name} play hand_pos, got {neu_js}"
            );
            let play = act.get("play").unwrap_or(act);
            assert!(
                act.get("play").is_some() || act.to_string().contains("play"),
                "{name} chosen action play, got {act}"
            );
            assert_eq!(
                play.get("card").and_then(|v| v.as_str()),
                Some("10833110"),
                "{name} chosen play card, got {act}"
            );
            assert_eq!(
                play.get("hand_pos").and_then(|v| v.as_u64()),
                Some(6),
                "{name} chosen play hand_pos, got {act}"
            );
        } else {
            let fuse = neu_js.get("fuse").unwrap_or(&neu_js);
            assert!(
                neu_js.get("fuse").is_some(),
                "{name} legal[{}] fuse, got {neu_js}",
                d.idx
            );
            assert_eq!(
                fuse.get("host_pos").and_then(|v| v.as_u64()),
                Some(5),
                "{name} fuse host_pos, got {neu_js}"
            );
            let fuse = act.get("fuse").unwrap_or(act);
            assert!(
                act.get("fuse").is_some() || act.to_string().contains("fuse"),
                "{name} chosen action fuse, got {act}"
            );
            assert_eq!(
                fuse.get("host_pos").and_then(|v| v.as_u64()),
                Some(5),
                "{name} fuse host_pos, got {act}"
            );
        }
        let rounds = pe.get("rounds").expect("rounds");
        assert_eq!(
            rounds.get("continuations").and_then(|v| v.as_u64()),
            Some(cont),
            "{name} continuations"
        );
        assert_eq!(
            rounds.get("run").and_then(|v| v.as_u64()),
            Some(run),
            "{name} run"
        );
        assert_eq!(
            rounds.get("searches").and_then(|v| v.as_u64()),
            Some(searches),
            "{name} searches"
        );
        if name == "Full+planadapt=2" {
            saw_draw = some_cand_has_own_draw(&db, &case.state, cands);
        }
    }
    assert!(
        saw_draw,
        "missile ply73 Full+planadapt=2 must have a line with an own draw before its end"
    );
}

/// Cheap Full with `planadapt=2`: native = job on missile ply73 (own draw).
#[cfg_attr(debug_assertions, ignore = "release: missile cheap native=job")]
#[test]
fn planadapt2_missile_cheap_native_job() {
    let db = load_db();
    let case = missile_ply73(&db);
    let spec = with_planadapt2(&cheap_okcheck(SERVED_STRONG_NOW));
    assert!(parse_h0(&spec).planadapt_chance, "cheap Full planadapt=2");
    let d = decide(&spec, &db, &case, true, 1);
    let pe: Value = serde_json::from_str(d.plans_json.as_ref().expect("pe")).expect("pe");
    let cands = pe
        .get("candidates")
        .and_then(|c| c.as_array())
        .expect("cands");
    assert!(
        some_cand_has_own_draw(&db, &case.state, cands),
        "missile ply73 must have a line with an own draw before its end"
    );
    assert_okcheck_native_job(&case.label, &spec, &db, &case.state, case.seed);
}

fn some_cand_has_own_draw(db: &CardDb, st: &State, cands: &[Value]) -> bool {
    let me = acting_player(st);
    for acts in cand_actions(cands) {
        let mut pos = st.clone();
        let mut plan = Vec::new();
        for v in &acts {
            let Ok(n) = serde_json::from_value::<NeutralAction>(v.clone()) else {
                break;
            };
            let Some(a) = from_neutral(&pos, &n) else {
                break;
            };
            plan.push(a.clone());
            if apply(db, &mut pos, a).is_err() {
                break;
            }
        }
        let mut probe = st.clone();
        if planadapt_split(db, &mut probe, &plan, me, false, false).is_some() {
            return true;
        }
    }
    false
}

fn cand_actions(cands: &[Value]) -> Vec<Vec<Value>> {
    cands
        .iter()
        .map(|c| {
            c.get("actions")
                .and_then(|a| a.as_array())
                .cloned()
                .unwrap_or_default()
        })
        .collect()
}

fn shared_prefix_len(a: &[Value], b: &[Value]) -> usize {
    a.iter().zip(b.iter()).take_while(|(x, y)| x == y).count()
}

/// An action that uses the generator but has only one possible result does not split.
#[test]
fn planadapt_2_certain_rng_does_not_split() {
    let db = load_db();
    let case = missile_ply73(&db);
    let me = acting_player(&case.state);
    let opp = me.opponent();
    let mut pos = case.state.clone();
    let mut seen = false;
    for slot in pos.player_mut(opp).field.iter_mut() {
        if slot.is_some() {
            if seen {
                *slot = None;
            } else {
                seen = true;
            }
        }
    }
    assert_eq!(pos.player(opp).field_count(), 1, "one enemy follower");
    let mut found = false;
    for a in legal_actions(&db, &pos) {
        if matches!(a, Action::EndTurn) {
            continue;
        }
        let before = pos.clone();
        let mut after = pos.clone();
        if apply(&db, &mut after, a.clone()).is_err() {
            continue;
        }
        if after.rng.fingerprint() == before.rng.fingerprint() {
            continue;
        }
        if after.player(me).deck.len() < before.player(me).deck.len() {
            continue;
        }
        let got = hash(&after);
        let varies = (1u64..=6).any(|s| {
            let mut p = before.clone();
            p.reseed(s);
            apply(&db, &mut p, a.clone()).is_ok() && hash(&p) != got
        });
        if varies {
            continue;
        }
        if after.winner.is_some() || matches!(after.phase, Phase::Terminal) {
            continue;
        }
        if acting_player(&after) != me || after.turn != pos.turn {
            continue;
        }
        let more = legal_actions(&db, &after)
            .into_iter()
            .find(|x| !matches!(x, Action::EndTurn));
        let Some(next) = more else {
            continue;
        };
        let plan = vec![a.clone(), next, Action::EndTurn];
        let mut probe = before.clone();
        let rest = planadapt_split(&db, &mut probe, &plan, me, false, true);
        assert!(
            rest != Some(&plan[1..]),
            "certain rng action {a:?} split after itself"
        );
        let roll0 = before.rng.fingerprint();
        let mut used = before;
        apply(&db, &mut used, a).expect("apply");
        assert_ne!(
            used.rng.fingerprint(),
            roll0,
            "the action uses the generator"
        );
        found = true;
        break;
    }
    assert!(
        found,
        "need an action that uses the generator with only one possible result"
    );
}

/// Two lines that differ only after a random hit are merged with `planadapt=2` and not with 1.
#[test]
#[ignore = "planadapt=2 missile capture"]
fn planadapt_2_merges_lines_after_random_hit() {
    let db = load_db();
    let case = missile_ply73(&db);
    let spec1 = patch_h0_keys(SERVED_STRONG_NOW, &[("planadapt", "1")]);
    let spec2 = patch_h0_keys(SERVED_STRONG_NOW, &[("planadapt", "2")]);
    let d1 = decide(&spec1, &db, &case, true, 8);
    let d2 = decide(&spec2, &db, &case, true, 8);
    let pe1: Value = serde_json::from_str(d1.plans_json.as_ref().expect("pe1")).expect("pe1");
    let pe2: Value = serde_json::from_str(d2.plans_json.as_ref().expect("pe2")).expect("pe2");
    let c1 = pe1
        .get("candidates")
        .and_then(|c| c.as_array())
        .expect("c1");
    let c2 = pe2
        .get("candidates")
        .and_then(|c| c.as_array())
        .expect("c2");
    let a1 = cand_actions(c1);
    let a2 = cand_actions(c2);
    let mut pair: Option<(usize, usize, usize)> = None;
    for i in 0..a1.len() {
        for j in i + 1..a1.len() {
            let n = shared_prefix_len(&a1[i], &a1[j]);
            if n == 0 || n >= a1[i].len() || n >= a1[j].len() {
                continue;
            }
            let prefix = a1[i][..n]
                .iter()
                .map(ToString::to_string)
                .collect::<String>();
            if !prefix.contains("90031310") {
                continue;
            }
            pair = Some((i, j, n));
            break;
        }
        if pair.is_some() {
            break;
        }
    }
    let (i, j, n) = pair.expect("planadapt=1: two lines that differ after a missile");
    assert!(
        a1.iter().any(|a| a == &a1[i]) && a1.iter().any(|a| a == &a1[j]),
        "planadapt=1 keeps both lines after shared prefix {n}"
    );
    let both_kept = a2.iter().any(|a| a == &a1[i]) && a2.iter().any(|a| a == &a1[j]);
    assert!(
        !both_kept,
        "planadapt=2 should merge lines {i} and {j} that differ after a missile (prefix {n})"
    );
}

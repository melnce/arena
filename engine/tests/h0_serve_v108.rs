//! Served v108 tables: World Grand Prix nets parse by name; WGP lists in mullcards-v3.

use arena_engine::{
    builtin_mullcards_v2, builtin_mullcards_v3, deck_fingerprint_player, new_game, play_game,
    policy_rng, AnyPolicy, CardId, First, GameConfig, MullCardsTerms, PlayerId,
    BUILTIN_ENDPTS_V4_NAME, BUILTIN_HAND_V2_NAME, BUILTIN_MULLCARDS_V3_NAME, BUILTIN_OWN_V3_NAME,
    BUILTIN_POLICY_NAME, BUILTIN_QUICK_V3_NAME, BUILTIN_QUICK_V3_SPEC, BUILTIN_QUICK_V4_NAME,
    BUILTIN_QUICK_V4_SPEC, BUILTIN_QUICK_V5_NAME, BUILTIN_QUICK_V5_SPEC, BUILTIN_VALUE_V108_NAME,
    H0,
};

mod common;
use common::*;

const DEFAULT_STRONG: &str = "h0:nodes=8000,horizon=3,k=4,tkill=10000,tkroll=8,hbcheck=2000,fuseguard=1,okill=15,hbk=16,alloc=world,threads=8,lostrank=4000,order=h0-order-v59,oorder=h0-order-v59,oopen=1,ocut=1,onext=0,deal=block,net=h0-value-v108,mull=leaf,mulls=256,mullcards=h0-mullcards-v3,osteps=12,xrules=thestae1+pp4+keep1+combo3,endpts=h0-endpts-v4,hand=h0-hand-v2,plans=24,planw=4,planin=30,planoopen=3,planhres=1600,rounds=2,roundw=32,roundp=24,roundin=30,roundshare=0.9/0.9/0.9/0.9/0.9,roundn0=8,roundbot=h0-quick-v5,beam=12,depth=10,roundown=0.4,planfirst=1,planbonus=1,planvar=1,planbot=h0-quick-v5,roundline=1,planvarp=8,rounddrop=0.02,roundeps=0.05,roundgrow=1,planrace=1,planpol=8,okcheck=32,endw=1024,endp=12,endcost=0.001,endpk=4";
const DEFAULT_MAX: &str = "h0:nodes=64000,horizon=3,k=4,tkill=10000,tkroll=8,hbcheck=2000,fuseguard=1,okill=15,hbk=16,alloc=world,threads=8,lostrank=4000,order=h0-order-v59,oorder=h0-order-v59,oopen=1,ocut=1,onext=0,deal=block,net=h0-value-v108,mull=leaf,mulls=256,mullcards=h0-mullcards-v3,osteps=12,xrules=thestae1+pp4+keep1+combo3,endpts=h0-endpts-v4,hand=h0-hand-v2,plans=24,planw=4,planin=40,planoopen=3,planhres=1600,rounds=2,roundw=32,roundp=32,roundin=40,roundshare=0.9/0.9/0.9/0.9/0.9,roundn0=8,roundbot=h0-quick-v5,beam=12,depth=10,roundown=0.4,planfirst=1,planbonus=1,planvar=1,planbot=h0-quick-v5,roundline=1,planvarp=8,rounddrop=0.01,roundeps=0.02,roundgrow=1,planrace=1,planpol=8,endw=1024,endp=16,okcheck=32,endcost=0.001,endpk=4";
const DEFAULT_CHEAT: &str = "h0:nodes=64000,horizon=3,k=16,info=all,tkill=10000,tkroll=8,hbcheck=2000,fuseguard=1,okill=15,hbk=16,alloc=world,threads=8,lostrank=4000,order=h0-order-v59,oorder=h0-order-v59,oopen=1,ocut=1,onext=0,osteps=12,net=h0-value-v108";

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

fn wgp_stems() -> Vec<String> {
    let text =
        std::fs::read_to_string(repo_root().join("oracle/decks/POOLS.json")).expect("POOLS.json");
    let pools: serde_json::Value = serde_json::from_str(&text).expect("pools json");
    pools["wgp"]
        .as_array()
        .expect("wgp pool")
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

#[test]
fn served_v108_strings_parse_builtins_only() {
    assert!(!DEFAULT_CHEAT.contains("roundown"));
    assert!(!DEFAULT_STRONG.contains("planadapt="));
    assert!(!DEFAULT_MAX.contains("planadapt="));
    assert!(DEFAULT_STRONG.contains("roundline=1"));
    assert!(DEFAULT_MAX.contains("roundline=1"));

    let strong = parse_h0(DEFAULT_STRONG);
    assert_eq!(strong.net_path.as_deref(), Some(BUILTIN_VALUE_V108_NAME));
    assert_eq!(
        strong.mullcards_path.as_deref(),
        Some(BUILTIN_MULLCARDS_V3_NAME)
    );
    assert_eq!(strong.endpts_path.as_deref(), Some(BUILTIN_ENDPTS_V4_NAME));
    assert_eq!(strong.hand_path.as_deref(), Some(BUILTIN_HAND_V2_NAME));
    assert_eq!(strong.roundbot_path.as_deref(), Some(BUILTIN_QUICK_V5_NAME));
    assert_eq!(strong.planbot_path.as_deref(), Some(BUILTIN_QUICK_V5_NAME));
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
    let quick5 = nested.take_nested_roundbot().expect("roundbot");
    assert_eq!(quick5.node_cap, 1);
    assert_eq!(quick5.pnet_path.as_deref(), Some(BUILTIN_POLICY_NAME));
    assert!(quick5.pnet.is_some());
    assert_eq!(quick5.tkill, 300);
    assert_eq!(quick5.tknear, 4);
    let printed = AnyPolicy::H0(strong.clone()).spec();
    assert!(printed.contains(BUILTIN_VALUE_V108_NAME), "{printed}");
    assert!(printed.contains(BUILTIN_MULLCARDS_V3_NAME), "{printed}");
    assert!(printed.contains(BUILTIN_ENDPTS_V4_NAME), "{printed}");
    assert!(printed.contains(BUILTIN_HAND_V2_NAME), "{printed}");
    assert!(printed.contains(BUILTIN_QUICK_V5_NAME), "{printed}");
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
    assert_eq!(max.net_path.as_deref(), Some(BUILTIN_VALUE_V108_NAME));
    assert_eq!(max.hand_path.as_deref(), Some(BUILTIN_HAND_V2_NAME));
    assert_eq!(max.roundbot_path.as_deref(), Some(BUILTIN_QUICK_V5_NAME));
    assert_eq!(max.planbot_path.as_deref(), Some(BUILTIN_QUICK_V5_NAME));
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
    assert!(max_printed.contains(BUILTIN_QUICK_V5_NAME), "{max_printed}");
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
    assert_eq!(cheat.net_path.as_deref(), Some(BUILTIN_VALUE_V108_NAME));

    let quick = parse_h0(BUILTIN_QUICK_V3_SPEC);
    assert_eq!(quick.net_path.as_deref(), Some(BUILTIN_VALUE_V108_NAME));
    assert_eq!(quick.endpts_path.as_deref(), Some("h0-endpts-quick-v3"));
    assert_eq!(quick.node_cap, 100);
    assert_eq!(quick.beam, 1);
    let named = parse_h0(&format!(
        "h0:alloc=world,plans=16,rounds=2,roundbot={BUILTIN_QUICK_V3_NAME}"
    ));
    assert_eq!(named.roundbot_path.as_deref(), Some(BUILTIN_QUICK_V3_NAME));

    let quick4 = parse_h0(BUILTIN_QUICK_V4_SPEC);
    assert_eq!(quick4.net_path.as_deref(), Some(BUILTIN_VALUE_V108_NAME));
    assert_eq!(quick4.node_cap, 300);
    assert_eq!(quick4.beam, 2);
    let named4 = parse_h0(&format!(
        "h0:alloc=world,plans=16,rounds=2,roundbot={BUILTIN_QUICK_V4_NAME}"
    ));
    assert_eq!(named4.roundbot_path.as_deref(), Some(BUILTIN_QUICK_V4_NAME));

    let quick5_named = parse_h0(BUILTIN_QUICK_V5_SPEC);
    assert_eq!(
        quick5_named.net_path.as_deref(),
        Some(BUILTIN_VALUE_V108_NAME)
    );
    assert_eq!(quick5_named.node_cap, 1);
    assert_eq!(quick5_named.beam, 2);
    assert_eq!(quick5_named.pnet_path.as_deref(), Some(BUILTIN_POLICY_NAME));
    assert!(quick5_named.pnet.is_some());
    assert_eq!(quick5_named.tkill, 300);
    assert_eq!(quick5_named.tknear, 4);
    let named5 = parse_h0(&format!(
        "h0:alloc=world,plans=16,rounds=2,roundbot={BUILTIN_QUICK_V5_NAME}"
    ));
    assert_eq!(named5.roundbot_path.as_deref(), Some(BUILTIN_QUICK_V5_NAME));

    let own = parse_h0(&format!("h0:net={BUILTIN_OWN_V3_NAME}"));
    assert_eq!(own.net_path.as_deref(), Some(BUILTIN_OWN_V3_NAME));

    for spec in [
        DEFAULT_STRONG,
        DEFAULT_MAX,
        DEFAULT_CHEAT,
        BUILTIN_QUICK_V3_SPEC,
        BUILTIN_QUICK_V4_SPEC,
        BUILTIN_QUICK_V5_SPEC,
        "h0:net=h0-value-v108",
        "h0:net=h0-own-v3",
        "h0:net=h0-value-v108,endpts=h0-endpts-v4",
        "h0:mull=leaf,mullcards=h0-mullcards-v3",
        "h0:hand=h0-hand-v2",
    ] {
        round_trip(spec);
    }
}

#[test]
fn wgp_lists_score_in_mullcards_v3_not_v2() {
    let db = load_db();
    let stems = wgp_stems();
    assert_eq!(stems.len(), 14, "World Grand Prix pool");
    let m2 = builtin_mullcards_v2();
    let m3 = builtin_mullcards_v3();
    let masks = all_masks();
    let opp = load_deck_file(repo_root().join("oracle/decks/wgp-rune-test-subject.json"));

    for (i, stem) in stems.iter().enumerate() {
        let a = load_deck_file(repo_root().join(format!("oracle/decks/{stem}.json")));
        let mut scored = false;
        for seed in 1u64..40 {
            let Ok(st) = new_game(
                &db,
                GameConfig {
                    seed: 3000 + i as u64 * 40 + seed,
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
                m2.score_masks(
                    &own_fp,
                    Some(&opp_fp),
                    true,
                    &dealt,
                    &masks,
                    MullCardsTerms::ALL,
                )
                .is_none(),
                "{stem} must be unknown to mullcards-v2"
            );
            assert!(
                m3.score_masks(
                    &own_fp,
                    Some(&opp_fp),
                    true,
                    &dealt,
                    &masks,
                    MullCardsTerms::ALL,
                )
                .is_some(),
                "{stem} must score in mullcards-v3"
            );
            scored = true;
            break;
        }
        assert!(scored, "{stem}: never dealt a 4-card opening");
    }
}

/// Full served search on one WGP pairing. Ignored in the usual suites: a
/// 256 000-node game with plans/rounds is minutes, not under a minute.
#[test]
#[ignore]
fn served_strong_wgp_game_threads_1() {
    let db = load_db();
    let a_deck = load_deck_file(repo_root().join("oracle/decks/wgp-forest-combo.json"));
    let b_deck = load_deck_file(repo_root().join("oracle/decks/wgp-rune-test-subject.json"));
    let mut state = new_game(
        &db,
        GameConfig {
            seed: 24,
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
    let _ = play_game(&db, &mut state, &mut a, &mut b, &mut policy_rng(24));
}

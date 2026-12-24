//! Served v107 tables: 16 meta lists stay bit-identical; lind lists differ.
//! Cheap: leaf / endpts / mullcards only, no searches.

use arena_engine::{
    acting_player, apply, builtin_endpts_v2, builtin_endpts_v3, builtin_mullcards,
    builtin_mullcards_v2, deck_fingerprint_player, legal_actions, new_game, policy_rng, AnyPolicy,
    CardId, First, GameConfig, MullCardsTerms, Phase, PlayerId, Policy, BUILTIN_ENDPTS_V3_NAME,
    BUILTIN_MULLCARDS_V2_NAME, BUILTIN_OWN_V2_NAME, BUILTIN_QUICK_V2_NAME, BUILTIN_QUICK_V2_SPEC,
    BUILTIN_VALUE_V107_NAME, H0,
};

mod common;
use common::*;

const DEFAULT_STRONG: &str = "h0:nodes=64000,horizon=3,k=16,tkill=10000,tkroll=8,hbcheck=2000,fuseguard=1,okill=15,hbk=16,alloc=world,threads=8,lostrank=4000,order=h0-order-v59,oorder=h0-order-v59,oopen=1,ocut=1,onext=0,deal=block,net=h0-value-v107,mull=leaf,mulls=256,mullcards=h0-mullcards-v2,osteps=12,xrules=thestae1+pp4+keep1+combo3+cevo+shymmevo+corder+depths+depthsgo,endpts=h0-endpts-v3,hand=h0-hand-v1,plans=16,planw=24,planin=12,planoopen=3,planhres=1600,rounds=2,roundw=64,roundp=8,roundin=12,roundshare=0.65/0.85/0.45/0.75/0.7,roundn0=8,roundbot=h0-quick-v2";
const DEFAULT_MAX: &str = "h0:horizon=3,k=16,tkill=10000,tkroll=8,hbcheck=2000,fuseguard=1,okill=15,hbk=16,alloc=world,threads=8,lostrank=4000,order=h0-order-v59,oorder=h0-order-v59,oopen=1,ocut=1,onext=0,deal=block,net=h0-value-v107,mull=leaf,mulls=256,mullcards=h0-mullcards-v2,osteps=12,xrules=thestae1+pp4+keep1+combo3+cevo+shymmevo+corder+depths+depthsgo,endpts=h0-endpts-v3,hand=h0-hand-v1,beam=12,depth=10,nodes=1024000,plans=24,planw=32,planin=12,planoopen=3,planhres=1600,rounds=2,roundw=128,roundp=8,roundin=12,roundshare=0.65/0.85/0.45/0.75/0.7,roundn0=8,roundbot=h0-quick-v2";
const DEFAULT_CHEAT: &str = "h0:nodes=64000,horizon=3,k=16,info=all,tkill=10000,tkroll=8,hbcheck=2000,fuseguard=1,okill=15,hbk=16,alloc=world,threads=8,lostrank=4000,order=h0-order-v59,oorder=h0-order-v59,oopen=1,ocut=1,onext=0,osteps=12,net=h0-value-v107";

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

fn play_first_legal_until_other_main(
    db: &arena_engine::CardDb,
    st: &mut arena_engine::State,
    me: PlayerId,
) -> bool {
    let mut n = 0u32;
    while n < 400 && st.winner.is_none() {
        if matches!(st.phase, Phase::Main) && acting_player(st) != me {
            return true;
        }
        let legal = legal_actions(db, st);
        if legal.is_empty() {
            return false;
        }
        apply(db, st, legal[0].clone()).expect("first legal");
        n += 1;
    }
    false
}

#[test]
fn served_v107_strings_parse_builtins_only() {
    let strong = parse_h0(DEFAULT_STRONG);
    assert_eq!(strong.net_path.as_deref(), Some(BUILTIN_VALUE_V107_NAME));
    assert_eq!(
        strong.mullcards_path.as_deref(),
        Some(BUILTIN_MULLCARDS_V2_NAME)
    );
    assert_eq!(strong.endpts_path.as_deref(), Some(BUILTIN_ENDPTS_V3_NAME));
    assert_eq!(strong.roundbot_path.as_deref(), Some(BUILTIN_QUICK_V2_NAME));
    assert!(strong.endpts.is_some());
    assert!(strong.mullcards.is_some());
    let printed = AnyPolicy::H0(strong).spec();
    assert!(!printed.contains(".json"), "{printed}");

    let max = parse_h0(DEFAULT_MAX);
    assert_eq!(max.net_path.as_deref(), Some(BUILTIN_VALUE_V107_NAME));
    assert_eq!(max.roundbot_path.as_deref(), Some(BUILTIN_QUICK_V2_NAME));
    assert_eq!(max.node_cap, 1_024_000);

    let cheat = parse_h0(DEFAULT_CHEAT);
    assert_eq!(cheat.net_path.as_deref(), Some(BUILTIN_VALUE_V107_NAME));

    let quick = parse_h0(BUILTIN_QUICK_V2_SPEC);
    assert_eq!(quick.net_path.as_deref(), Some(BUILTIN_VALUE_V107_NAME));
    assert_eq!(quick.endpts_path.as_deref(), Some("h0-endpts-quick-v2"));
    let named = parse_h0(&format!(
        "h0:alloc=world,plans=16,rounds=2,roundbot={BUILTIN_QUICK_V2_NAME}"
    ));
    assert_eq!(named.roundbot_path.as_deref(), Some(BUILTIN_QUICK_V2_NAME));

    let own = parse_h0(&format!("h0:net={BUILTIN_OWN_V2_NAME}"));
    assert_eq!(own.net_path.as_deref(), Some(BUILTIN_OWN_V2_NAME));
}

#[test]
fn v107_tables_match_v106_on_sixteen_meta_lists() {
    let db = load_db();
    let stems = meta_stems();
    assert_eq!(stems.len(), 16);
    let h106 = parse_h0("h0:net=h0-value-v106");
    let h107 = parse_h0("h0:net=h0-value-v107");
    let own1 = parse_h0("h0:net=h0-own-v1");
    let own2 = parse_h0("h0:net=h0-own-v2");
    let e2 = builtin_endpts_v2();
    let e3 = builtin_endpts_v3();
    let m1 = builtin_mullcards();
    let m2 = builtin_mullcards_v2();
    let masks = all_masks();

    let mut seen = std::collections::BTreeSet::new();
    let mut n_start = 0u32;
    let mut n_end = 0u32;
    for g in 0u32..8 {
        let i = g as usize;
        let j = (i + 5) % 16;
        seen.insert(stems[i].clone());
        seen.insert(stems[j].clone());
        let a = load_meta(&stems[i]);
        let b = load_meta(&stems[j]);
        let seed = 11 + u64::from(g) * 17;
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
        if matches!(st.phase, Phase::Main) {
            let me = acting_player(&st);
            let v106 = h106.evaluate(&db, &st, me);
            let v107 = h107.evaluate(&db, &st, me);
            assert_eq!(
                v106.to_bits(),
                v107.to_bits(),
                "value start {i}/{j} seed={seed}"
            );
            let o1 = own1.evaluate(&db, &st, me);
            let o2 = own2.evaluate(&db, &st, me);
            assert_eq!(o1.to_bits(), o2.to_bits(), "own start {i}/{j} seed={seed}");
            n_start += 1;
        }
        if play_first_legal_until_other_main(&db, &mut st, PlayerId::A) {
            let p2 = e2.points(&db, &st, PlayerId::A);
            let p3 = e3.points(&db, &st, PlayerId::A);
            assert_eq!(
                p2.to_bits(),
                p3.to_bits(),
                "endpts finished {i}/{j} seed={seed}"
            );
            let v106 = h106.evaluate(&db, &st, PlayerId::A);
            let v107 = h107.evaluate(&db, &st, PlayerId::A);
            assert_eq!(
                v106.to_bits(),
                v107.to_bits(),
                "value finished {i}/{j} seed={seed}"
            );
            let o1 = own1.evaluate(&db, &st, PlayerId::A);
            let o2 = own2.evaluate(&db, &st, PlayerId::A);
            assert_eq!(
                o1.to_bits(),
                o2.to_bits(),
                "own finished {i}/{j} seed={seed}"
            );
            n_end += 1;
        }
    }
    assert!(seen.len() >= 6, "need ≥6 meta lists, got {seen:?}");
    assert!(n_start >= 4, "need turn starts, got {n_start}");
    assert!(n_end >= 4, "need finished turns, got {n_end}");

    for (i, stem) in stems.iter().enumerate() {
        let j = (i + 3) % 16;
        let a = load_meta(stem);
        let b = load_meta(&stems[j]);
        let st = new_game(
            &db,
            GameConfig {
                seed: 2000 + i as u64,
                deck_a: a,
                deck_b: b,
                first: First::A,
                opening_hands: None,
            },
        )
        .expect("new_game");
        let me = st.player(PlayerId::A);
        let dealt: Vec<CardId> = me.hand.iter().take(4).map(|c| c.card).collect();
        if dealt.len() != 4 {
            continue;
        }
        let own_fp = deck_fingerprint_player(me);
        let opp_fp = deck_fingerprint_player(st.player(PlayerId::B));
        let s1 = m1
            .score_masks(
                &own_fp,
                Some(&opp_fp),
                true,
                &dealt,
                &masks,
                MullCardsTerms::ALL,
            )
            .unwrap_or_else(|| panic!("{stem} missing from v1"));
        let s2 = m2
            .score_masks(
                &own_fp,
                Some(&opp_fp),
                true,
                &dealt,
                &masks,
                MullCardsTerms::ALL,
            )
            .unwrap_or_else(|| panic!("{stem} missing from v2"));
        assert_eq!(s1.len(), s2.len(), "{stem}");
        for (a, b) in s1.iter().zip(&s2) {
            assert_eq!(a.to_bits(), b.to_bits(), "{stem} mullcards bits");
        }
    }
}

#[test]
fn v107_differs_on_pro_forest_lind() {
    let db = load_db();
    let lind = load_meta("pro-forest-lind");
    let opp = load_meta("meta-rune-spell");
    let h106 = parse_h0("h0:net=h0-value-v106");
    let h107 = parse_h0("h0:net=h0-value-v107");
    let own1 = parse_h0("h0:net=h0-own-v1");
    let own2 = parse_h0("h0:net=h0-own-v2");
    let e2 = builtin_endpts_v2();
    let e3 = builtin_endpts_v3();
    let m1 = builtin_mullcards();
    let m2 = builtin_mullcards_v2();
    let masks = all_masks();

    let mut differed = false;
    let mut saw_mull_none = false;
    let mut saw_mull_some = false;
    for seed in 11u64..40 {
        let Ok(mut st) = new_game(
            &db,
            GameConfig {
                seed,
                deck_a: lind.clone(),
                deck_b: opp.clone(),
                first: First::A,
                opening_hands: None,
            },
        ) else {
            continue;
        };
        let me_p = st.player(PlayerId::A);
        let dealt: Vec<CardId> = me_p.hand.iter().take(4).map(|c| c.card).collect();
        if dealt.len() == 4 {
            let own_fp = deck_fingerprint_player(me_p);
            let opp_fp = deck_fingerprint_player(st.player(PlayerId::B));
            let v1 = m1.score_masks(
                &own_fp,
                Some(&opp_fp),
                true,
                &dealt,
                &masks,
                MullCardsTerms::ALL,
            );
            let v2 = m2.score_masks(
                &own_fp,
                Some(&opp_fp),
                true,
                &dealt,
                &masks,
                MullCardsTerms::ALL,
            );
            assert!(v1.is_none(), "v1 must not know pro-forest-lind");
            assert!(v2.is_some(), "v2 must score pro-forest-lind");
            saw_mull_none = true;
            saw_mull_some = true;
        }
        skip_mulligan(&db, &mut st);
        if matches!(st.phase, Phase::Main) {
            let me = acting_player(&st);
            if h106.evaluate(&db, &st, me).to_bits() != h107.evaluate(&db, &st, me).to_bits() {
                differed = true;
            }
            if own1.evaluate(&db, &st, me).to_bits() != own2.evaluate(&db, &st, me).to_bits() {
                differed = true;
            }
        }
        if play_first_legal_until_other_main(&db, &mut st, PlayerId::A)
            && e2.points(&db, &st, PlayerId::A).to_bits()
                != e3.points(&db, &st, PlayerId::A).to_bits()
        {
            differed = true;
        }
        if differed && saw_mull_none && saw_mull_some {
            break;
        }
    }
    assert!(
        differed,
        "pro-forest-lind must differ on value, own, or endpts"
    );
    assert!(
        saw_mull_none && saw_mull_some,
        "mullcards v1 None / v2 Some"
    );
}

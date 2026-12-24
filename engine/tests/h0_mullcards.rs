//! `mullcards=`: card-level scores on `mull=leaf` (default off).

use std::collections::BTreeMap;

use arena_engine::{
    acting_player, builtin_mullcards, deck_fingerprint_player, legal_actions, new_game, policy_rng,
    score_hand, Action, AnyPolicy, CardDb, CardId, First, GameConfig, H0Job, JobStep,
    MullCardsTable, MullCardsTerms, Phase, PlayerId, Policy, H0,
};

mod common;
use common::*;

const WITH: &str = "h0:mull=leaf,mulls=32,mullcards=h0-mullcards-v1";
const WITHOUT: &str = "h0:mull=leaf,mulls=32";
const SEEDS: [u64; 4] = [11, 29, 47, 83];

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

fn fixture_masks(v: &serde_json::Value) -> Vec<[bool; 4]> {
    v.as_array()
        .expect("masks")
        .iter()
        .map(|m| {
            let a = m.as_array().expect("mask");
            let mut swap = [false; 4];
            for (i, bit) in swap.iter_mut().enumerate() {
                *bit = a[i].as_u64().expect("bit") != 0;
            }
            swap
        })
        .collect()
}

fn parse_ids(v: &serde_json::Value) -> Vec<CardId> {
    v.as_array()
        .expect("ids")
        .iter()
        .map(|x| CardId::parse(x.as_str().expect("id")).expect("card id"))
        .collect()
}

fn name_to_fp(table: &MullCardsTable) -> BTreeMap<String, String> {
    table
        .decks
        .iter()
        .map(|(fp, d)| (d.name.clone(), fp.clone()))
        .collect()
}

fn golden_root() -> serde_json::Value {
    let path = crate_dir().join("tests/fixtures/mullcards-golden.json");
    serde_json::from_str(&std::fs::read_to_string(path).expect("golden")).expect("golden json")
}

fn score_case(
    table: &MullCardsTable,
    names: &BTreeMap<String, String>,
    case: &serde_json::Value,
    masks: &[[bool; 4]],
    terms: MullCardsTerms,
) -> Option<Vec<f64>> {
    let deck = case["deck"].as_str().expect("deck");
    let own_fp = names
        .get(deck)
        .unwrap_or_else(|| panic!("unknown deck {deck}"));
    let opp_fp = match case["opponent"].as_str() {
        Some(name) => Some(names.get(name).map(|s| s.as_str()).unwrap_or("missing-fp")),
        None => None,
    };
    let first = case["first"].as_bool().expect("first");
    let dealt = parse_ids(&case["dealt"]);
    table.score_masks(own_fp, opp_fp, first, &dealt, masks, terms)
}

fn reach_mulligan(
    db: &CardDb,
    deck_a: &[CardId],
    deck_b: &[CardId],
    seed: u64,
    want: PlayerId,
) -> arena_engine::State {
    let mut st = new_game(
        db,
        GameConfig {
            seed,
            deck_a: deck_a.to_vec(),
            deck_b: deck_b.to_vec(),
            first: First::A,
            opening_hands: None,
        },
    )
    .expect("new_game");
    let mut builtin = parse_h0("h0:mull=builtin");
    let mut rng = policy_rng(seed);
    loop {
        match st.phase {
            Phase::Mulligan { player } if player == want => return st,
            Phase::Mulligan { .. } => {
                let legal = legal_actions(db, &st);
                let idx = builtin.choose(db, &st, &legal, &mut rng);
                arena_engine::apply(db, &mut st, legal[idx].clone()).expect("builtin mull");
            }
            _ => panic!("expected mulligan, got {:?}", st.phase),
        }
    }
}

fn job_mull_index(spec: &str, db: &CardDb, st: &arena_engine::State, seed: u64) -> usize {
    let (job, step) = H0Job::start(db, st, spec, seed).expect("job start");
    match step {
        JobStep::Done { index, .. } => {
            let _ = job;
            index as usize
        }
        _ => panic!("unexpected job step for mulligan"),
    }
}

fn argmax_sum(values: &[f32], cards: &[f32]) -> usize {
    let mut best_i = 0usize;
    let mut best = f32::NEG_INFINITY;
    for (i, (&v, &c)) in values.iter().zip(cards.iter()).enumerate() {
        if v.is_nan() {
            continue;
        }
        let s = v + c;
        if s > best || (s == best && i < best_i) {
            best = s;
            best_i = i;
        }
    }
    best_i
}

fn each_combination(n: usize, k: usize, mut f: impl FnMut(&[usize])) {
    if k == 0 {
        f(&[]);
        return;
    }
    if k > n {
        return;
    }
    let mut idx: Vec<usize> = (0..k).collect();
    loop {
        f(&idx);
        let mut i = k;
        loop {
            if i == 0 {
                return;
            }
            i -= 1;
            if idx[i] != i + n - k {
                idx[i] += 1;
                for j in i + 1..k {
                    idx[j] = idx[j - 1] + 1;
                }
                break;
            }
        }
    }
}

#[test]
fn mullcards_spec_round_trips() {
    for spec in [
        "h0:mull=leaf,mullcards=h0-mullcards-v1",
        "h0:mull=leaf,mulls=16,mullcards=h0-mullcards-v1",
        "h0:mull=leaf,mulls=64,mullm=1.5,mullcards=h0-mullcards-v1",
    ] {
        let parsed = AnyPolicy::parse_spec(spec).unwrap();
        assert_eq!(parsed.spec(), spec, "round trip {spec}");
        let again = AnyPolicy::parse_spec(&parsed.spec()).unwrap();
        assert_eq!(again, parsed);
    }
    let leaf = AnyPolicy::parse_spec("h0:mull=leaf").unwrap();
    assert_eq!(leaf.spec(), "h0:mull=leaf");
    assert!(!leaf.spec().contains("mullcards"));
}

#[test]
fn mullcards_spec_errors() {
    let e = AnyPolicy::parse_spec("h0:mullcards=h0-mullcards-v1").unwrap_err();
    assert!(e.contains("mullcards requires mull=leaf"), "{e}");
    let e = AnyPolicy::parse_spec("h0:mull=rule,mullcards=h0-mullcards-v1").unwrap_err();
    assert!(e.contains("mullcards requires mull=leaf"), "{e}");
    let e = AnyPolicy::parse_spec("h0:mull=leaf,mullcards=").unwrap_err();
    assert!(e.contains("mullcards"), "{e}");
    let missing = "/no/such/mullcards.json";
    let e = AnyPolicy::parse_spec(&format!("h0:mull=leaf,mullcards={missing}")).unwrap_err();
    assert!(e.contains(missing), "{e}");
}

#[test]
fn mullcards_h0_fields_eq() {
    let a = parse_h0("h0:mull=leaf,mullcards=h0-mullcards-v1");
    let b = parse_h0("h0:mull=leaf,mullcards=h0-mullcards-v1");
    assert_eq!(a.mullcards_path.as_deref(), Some("h0-mullcards-v1"));
    assert_eq!(AnyPolicy::H0(a.clone()), AnyPolicy::H0(b));
    let off = parse_h0("h0:mull=leaf");
    assert!(off.mullcards_path.is_none());
    assert_ne!(AnyPolicy::H0(a), AnyPolicy::H0(off));
}

#[test]
fn mullcards_golden() {
    let table = builtin_mullcards();
    let names = name_to_fp(&table);
    let root = golden_root();
    let masks = fixture_masks(&root["masks"]);
    assert_eq!(masks.len(), 16);
    let cases = root["cases"].as_array().expect("cases");
    assert_eq!(cases.len(), 336);
    for (ci, case) in cases.iter().enumerate() {
        let got = score_case(&table, &names, case, &masks, MullCardsTerms::ALL)
            .unwrap_or_else(|| panic!("case {ci} own list missing"));
        let want = case["scores"].as_array().expect("scores");
        assert_eq!(got.len(), 16, "case {ci}");
        for (j, (g, w)) in got.iter().zip(want).enumerate() {
            let w = w.as_f64().expect("score");
            assert!(
                (g - w).abs() <= 0.01,
                "case {ci} mask {j}: got {g} want {w}"
            );
        }
    }
}

#[test]
fn mullcards_brute_force() {
    let db = load_db();
    let table = builtin_mullcards();
    let names = name_to_fp(&table);
    let own_stem = "meta-rune-test-subject";
    let opp_stem = "meta-sword-rally";
    let own = load_meta(own_stem);
    let opp = load_meta(opp_stem);
    let own_fp = names.get(own_stem).expect("own fp");
    let opp_fp = names.get(opp_stem).expect("opp fp");
    let deck = table.lookup(own_fp).expect("own deck");
    let mut hands = 0u32;
    for seed in 1u64..=40 {
        if hands >= 20 {
            break;
        }
        let st = new_game(
            &db,
            GameConfig {
                seed,
                deck_a: own.clone(),
                deck_b: opp.clone(),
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
        let rest: Vec<CardId> = me.deck.iter().map(|c| c.card).collect();
        if rest.len() != 36 {
            continue;
        }
        hands += 1;
        for mask_u in 0..16u8 {
            let mut mask = [false; 4];
            for (i, bit) in mask.iter_mut().enumerate() {
                *bit = (mask_u & (1 << i)) != 0;
            }
            let n = mask.iter().filter(|b| **b).count();
            if n > 2 {
                continue;
            }
            let closed = table
                .score_masks(
                    own_fp,
                    Some(opp_fp),
                    true,
                    &dealt,
                    &[mask],
                    MullCardsTerms::ALL,
                )
                .expect("score")[0];
            let kept: Vec<CardId> = dealt
                .iter()
                .enumerate()
                .filter(|(i, _)| !mask[*i])
                .map(|(_, c)| *c)
                .collect();
            let mut acc = 0.0;
            let mut cnt = 0u64;
            each_combination(36, n, |idx| {
                let mut hand = kept.clone();
                for &i in idx {
                    hand.push(rest[i]);
                }
                acc += score_hand(deck, Some(opp_stem), true, &hand, MullCardsTerms::ALL);
                cnt += 1;
            });
            let avg = acc / cnt as f64;
            assert!(
                (avg - closed).abs() < 1e-6,
                "seed={seed} mask={mask:?} n={n} brute={avg} closed={closed} cnt={cnt}"
            );
        }
    }
    assert_eq!(hands, 20);
}

#[test]
fn mullcards_decisions() {
    let db = load_db();
    let stems = meta_stems();
    assert_eq!(stems.len(), 16);
    let mut total = 0u32;
    let mut changed = 0u32;
    for (si, stem) in stems.iter().enumerate() {
        let meta = load_meta(stem);
        let opp_stem = &stems[(si + 1) % stems.len()];
        let opp = load_meta(opp_stem);
        for meta_is_second in [false, true] {
            let want = if meta_is_second {
                PlayerId::B
            } else {
                PlayerId::A
            };
            let (deck_a, deck_b) = if meta_is_second {
                (opp.as_slice(), meta.as_slice())
            } else {
                (meta.as_slice(), opp.as_slice())
            };
            for &seed in &SEEDS {
                let st = reach_mulligan(&db, deck_a, deck_b, seed, want);
                let legal = legal_actions(&db, &st);
                let bot_seed = seed ^ 0xdead_beef;
                let mut off = parse_h0(WITHOUT);
                off.arm_explain();
                let off_idx = off.choose(&db, &st, &legal, &mut policy_rng(bot_seed));
                let off_rec = off.take_explain().expect("explain off");
                let off_m = off_rec.mull.as_ref().expect("mull off");
                assert!(off_m.cards.is_none(), "cards present with key off");

                let mut on = parse_h0(WITH);
                on.arm_explain();
                let on_idx = on.choose(&db, &st, &legal, &mut policy_rng(bot_seed));
                let on_rec = on.take_explain().expect("explain on");
                let on_m = on_rec.mull.as_ref().expect("mull on");
                assert_eq!(on_m.values.len(), legal.len());
                assert_eq!(off_m.values.len(), on_m.values.len());
                for (a, b) in off_m.values.iter().zip(on_m.values.iter()) {
                    assert_eq!(a.to_bits(), b.to_bits(), "values drifted");
                }
                let cards = on_m.cards.as_ref().expect("cards");
                assert_eq!(cards.len(), legal.len());
                assert_eq!(
                    on_idx,
                    argmax_sum(&on_m.values, cards),
                    "{stem} seed={seed}"
                );
                total += 1;
                if on_idx != off_idx {
                    changed += 1;
                }
            }
        }
    }
    let share = changed as f64 / total as f64;
    eprintln!(
        "mullcards decisions changed={changed}/{total} ({:.1}%)",
        100.0 * share
    );
    assert!(
        share >= 0.25,
        "changed masks {changed}/{total} = {share:.3} < 0.25 (dead key?)"
    );
}

#[test]
fn mullcards_unknown_own_list_matches_without_key() {
    let db = load_db();
    let unknown = pad_deck(&["10001110"], 40);
    let meta = load_meta("meta-sword-rally");
    let st = reach_mulligan(&db, &unknown, &meta, 99, PlayerId::A);
    let legal = legal_actions(&db, &st);
    let mut off = parse_h0(WITHOUT);
    off.arm_explain();
    let off_idx = off.choose(&db, &st, &legal, &mut policy_rng(7));
    let off_rec = off.take_explain().expect("explain");
    let mut on = parse_h0(WITH);
    on.arm_explain();
    let on_idx = on.choose(&db, &st, &legal, &mut policy_rng(7));
    let on_rec = on.take_explain().expect("explain");
    assert_eq!(off_idx, on_idx);
    let on_m = on_rec.mull.as_ref().expect("mull");
    assert!(on_m.cards.is_none(), "unknown own list must omit cards");
    let off_m = off_rec.mull.as_ref().expect("mull off");
    assert_eq!(off_m.values.len(), on_m.values.len());
    for (a, b) in off_m.values.iter().zip(on_m.values.iter()) {
        assert_eq!(a.to_bits(), b.to_bits());
    }
}

#[test]
fn mullcards_unknown_opponent_uses_other() {
    let db = load_db();
    let table = builtin_mullcards();
    let names = name_to_fp(&table);
    let meta = load_meta("meta-abyss-aggro");
    let unknown = pad_deck(&["10001110"], 40);
    let st = reach_mulligan(&db, &meta, &unknown, 123, PlayerId::A);
    let me = acting_player(&st);
    let own_fp = deck_fingerprint_player(st.player(me));
    let opp_fp = deck_fingerprint_player(st.player(me.opponent()));
    assert!(table.lookup(&own_fp).is_some());
    assert!(table.lookup(&opp_fp).is_none());
    let dealt: Vec<CardId> = st.player(me).hand.iter().take(4).map(|c| c.card).collect();
    let legal = legal_actions(&db, &st);
    let masks: Vec<[bool; 4]> = legal
        .iter()
        .map(|a| match a {
            Action::MulliganConfirm { swap } => *swap,
            _ => [false; 4],
        })
        .collect();
    let via_live = table
        .score_masks(
            &own_fp,
            Some(&opp_fp),
            st.first == me,
            &dealt,
            &masks,
            MullCardsTerms::ALL,
        )
        .expect("own list");
    let via_other = table
        .score_masks(
            names.get("meta-abyss-aggro").expect("fp"),
            None,
            st.first == me,
            &dealt,
            &masks,
            MullCardsTerms::ALL,
        )
        .expect("other");
    for (a, b) in via_live.iter().zip(via_other.iter()) {
        assert!((a - b).abs() < 1e-12, "{a} vs {b}");
    }
}

#[test]
fn mullcards_job_matches_native() {
    let db = load_db();
    let stems = meta_stems();
    assert_eq!(stems.len(), 16);
    for (si, stem) in stems.iter().enumerate() {
        let meta = load_meta(stem);
        let opp = load_meta(&stems[(si + 3) % stems.len()]);
        let seed = SEEDS[si % SEEDS.len()];
        let st = reach_mulligan(&db, &meta, &opp, seed, PlayerId::A);
        let legal = legal_actions(&db, &st);
        let bot_seed = seed ^ 0x1111;
        let mut native = parse_h0(WITH);
        let idx = native.choose(&db, &st, &legal, &mut policy_rng(bot_seed));
        let job_idx = job_mull_index(WITH, &db, &st, bot_seed);
        assert_eq!(idx, job_idx, "{stem} seed={seed}");
    }
}

#[test]
fn mullcards_sabotage() {
    let table = builtin_mullcards();
    let names = name_to_fp(&table);
    let root = golden_root();
    let masks = fixture_masks(&root["masks"]);
    let cases = root["cases"].as_array().expect("cases");

    let sabotages: [(&str, MullCardsTerms); 4] = [
        (
            "drop second_copy",
            MullCardsTerms {
                second_copy: false,
                ..MullCardsTerms::ALL
            },
        ),
        (
            "ignore opponent",
            MullCardsTerms {
                opponent: false,
                ..MullCardsTerms::ALL
            },
        ),
        (
            "ignore first",
            MullCardsTerms {
                first: false,
                ..MullCardsTerms::ALL
            },
        ),
        (
            "ignore pairs",
            MullCardsTerms {
                pairs: false,
                ..MullCardsTerms::ALL
            },
        ),
    ];

    eprintln!("mullcards sabotage (which checks fail with that term dropped):");
    for (label, terms) in sabotages {
        let mut golden_fail = 0u32;
        for case in cases {
            let got = score_case(&table, &names, case, &masks, terms).expect("score");
            let want = case["scores"].as_array().expect("scores");
            let mismatch = got.iter().zip(want).any(|(g, w)| {
                let w = w.as_f64().unwrap();
                (g - w).abs() > 0.01
            });
            if mismatch {
                golden_fail += 1;
            }
        }

        // Brute: closed form with sabotage vs brute of the full (unsabotaged)
        // score of realized hands — must disagree for n<=2 on a known hand.
        let db = load_db();
        let own = load_meta("meta-forest-combo");
        let opp = load_meta("meta-sword-rally");
        let st = new_game(
            &db,
            GameConfig {
                seed: 3,
                deck_a: own,
                deck_b: opp,
                first: First::A,
                opening_hands: None,
            },
        )
        .expect("game");
        let me = st.player(PlayerId::A);
        let dealt: Vec<CardId> = me.hand.iter().take(4).map(|c| c.card).collect();
        let rest: Vec<CardId> = me.deck.iter().map(|c| c.card).collect();
        let own_fp = names.get("meta-forest-combo").unwrap();
        let opp_fp = names.get("meta-sword-rally").unwrap();
        let deck = table.lookup(own_fp).unwrap();
        let mut brute_fail = false;
        for mask_u in 0..16u8 {
            let mut mask = [false; 4];
            for (i, bit) in mask.iter_mut().enumerate() {
                *bit = (mask_u & (1 << i)) != 0;
            }
            let n = mask.iter().filter(|b| **b).count();
            if n > 2 {
                continue;
            }
            let closed = table
                .score_masks(own_fp, Some(opp_fp), true, &dealt, &[mask], terms)
                .unwrap()[0];
            let kept: Vec<CardId> = dealt
                .iter()
                .enumerate()
                .filter(|(i, _)| !mask[*i])
                .map(|(_, c)| *c)
                .collect();
            let mut acc = 0.0;
            let mut cnt = 0u64;
            each_combination(36, n, |idx| {
                let mut hand = kept.clone();
                for &i in idx {
                    hand.push(rest[i]);
                }
                acc += score_hand(
                    deck,
                    Some("meta-sword-rally"),
                    true,
                    &hand,
                    MullCardsTerms::ALL,
                );
                cnt += 1;
            });
            let avg = acc / cnt as f64;
            if (avg - closed).abs() >= 1e-6 {
                brute_fail = true;
                break;
            }
        }

        eprintln!(
            "  {label}: golden mismatches {golden_fail}/336; brute-force {}",
            if brute_fail { "fails" } else { "still matches" }
        );
        assert!(
            golden_fail > 0,
            "{label}: golden still matches — term is unused"
        );
        assert!(
            brute_fail,
            "{label}: brute-force still matches the sabotaged closed form"
        );
    }
}

#[test]
fn mullcards_key_off_explain_omits_cards() {
    let db = load_db();
    let a = load_meta("meta-haven-evo");
    let b = load_meta("meta-dragon-ramp");
    let st = reach_mulligan(&db, &a, &b, 5, PlayerId::A);
    let legal = legal_actions(&db, &st);
    let mut h = parse_h0("h0:mull=leaf");
    h.arm_explain();
    let _ = h.choose(&db, &st, &legal, &mut policy_rng(5));
    let rec = h.take_explain().expect("explain");
    let json = serde_json::to_string(rec.mull.as_ref().expect("mull")).unwrap();
    assert!(
        !json.contains("\"cards\""),
        "cards must be omitted when the key is off: {json}"
    );
}

#[test]
fn mullcards_load_errors_name_file_and_field() {
    let dir = std::env::temp_dir();
    let path = dir.join("arena-mullcards-bad.json");
    std::fs::write(&path, r#"{"version":2,"kind":"mullcards","decks":{}}"#).unwrap();
    let name = path.display().to_string();
    let e = MullCardsTable::load(&path).unwrap_err();
    assert!(e.contains(&name), "{e}");
    assert!(e.contains("version"), "{e}");
    std::fs::write(&path, r#"{"version":1,"kind":"nope","decks":{}}"#).unwrap();
    let e = MullCardsTable::load(&path).unwrap_err();
    assert!(e.contains(&name), "{e}");
    assert!(e.contains("kind"), "{e}");
    let _ = std::fs::remove_file(&path);
}

//! Built-in nets ignore encoding-3's new numbers (served values stay put).

use arena_engine::{
    acting_player, apply, builtin_net_by_name, builtin_order_by_name, encode_version,
    legal_actions, new_game, policy_rng, vocab, EncodingVersion, First, GameConfig, Phase,
    PlayerId, PolicyNet,
};

mod common;
use common::*;

fn skip_mull(db: &arena_engine::CardDb, st: &mut arena_engine::State) {
    while matches!(st.phase, Phase::Mulligan { .. }) {
        let legal = legal_actions(db, st);
        if legal.is_empty() {
            break;
        }
        let _ = apply(db, st, legal[0].clone());
    }
}

fn collect_s11(want: usize) -> Vec<arena_engine::State> {
    let db = load_db();
    let decks = [
        "s11-sword-enhance",
        "s11-portal-puppet",
        "s11-rune-spell",
        "s11-abyss-vania",
        "s11-dragon-fennie",
    ];
    let loaded: Vec<Vec<arena_engine::CardId>> = decks
        .iter()
        .map(|stem| load_deck_file(repo_root().join(format!("oracle/decks/{stem}.json"))))
        .collect();
    let mut out = Vec::new();
    let mut seed = 1u64;
    while out.len() < want && seed < 800 {
        let da = &loaded[seed as usize % loaded.len()];
        let dbk = &loaded[(seed as usize / 3) % loaded.len()];
        let Ok(mut st) = new_game(
            &db,
            GameConfig {
                seed: 21_001 + seed * 19,
                deck_a: da.clone(),
                deck_b: dbk.clone(),
                first: First::A,
                opening_hands: None,
            },
        ) else {
            seed += 1;
            continue;
        };
        skip_mull(&db, &mut st);
        let mut rng = policy_rng(seed.wrapping_mul(41) + 3);
        let mut nact = 0u32;
        while out.len() < want && nact < 120 {
            if matches!(st.phase, Phase::Terminal) {
                break;
            }
            out.push(st.clone());
            let legal = legal_actions(&db, &st);
            if legal.is_empty() {
                break;
            }
            let i = (rng.next_u64() as usize) % legal.len();
            if apply(&db, &mut st, legal[i].clone()).is_err() {
                break;
            }
            nact += 1;
        }
        seed += 1;
    }
    out
}

fn new_numbers_nonzero(st: &arena_engine::State, db: &arena_engine::CardDb) -> bool {
    for me in [PlayerId::A, PlayerId::B] {
        let obs = encode_version(st, me, EncodingVersion::V3, Some(db));
        if (144..153).any(|i| obs.features.get(i).copied().unwrap_or(0.0) != 0.0) {
            return true;
        }
        for base in [153usize, 253] {
            for slot in 0..5 {
                if obs
                    .features
                    .get(base + slot * 20 + 18)
                    .copied()
                    .unwrap_or(0.0)
                    != 0.0
                {
                    return true;
                }
            }
        }
    }
    false
}

fn zero_new_numbers(obs: &mut arena_engine::Observation) {
    for i in 144..153 {
        if i < obs.features.len() {
            obs.features[i] = 0.0;
        }
    }
    for base in [153usize, 253] {
        for slot in 0..5 {
            let i = base + slot * 20 + 18;
            if i < obs.features.len() {
                obs.features[i] = 0.0;
            }
        }
    }
}

#[test]
fn builtins_ignore_new_encoding3_numbers() {
    let db = load_db();
    let pos = collect_s11(220);
    assert!(pos.len() >= 200, "got {}", pos.len());
    let nonzero = pos.iter().filter(|st| new_numbers_nonzero(st, &db)).count();
    assert!(
        nonzero > 0,
        "need positions where the new numbers are not 0"
    );
    eprintln!(
        "hidden_nets: {} positions, {} with a new number ≠ 0",
        pos.len(),
        nonzero
    );

    let value_names = [
        "builtin",
        "h0-linear-v4",
        "h0-value-v64",
        "h0-value-v65",
        "h0-value-v66",
        "h0-value-v69",
        "h0-value-v73",
        "h0-value-v75",
        "h0-value-v77",
        "h0-value-v83",
        "h0-value-v87",
        "h0-value-v89",
        "h0-value-v92",
        "h0-value-v97",
        "h0-value-v106",
        "h0-value-v107",
        "h0-value-v108",
        "h0-value-v110",
        "h0-value-v111",
        "h0-own-v1",
        "h0-own-v2",
        "h0-own-v3",
        "h0-own-v4",
        "h0-own-v5",
    ];
    let order_names = ["h0-order-v53", "h0-order-v59", "h0-order-v60"];
    let policy_names = ["h0-policy-v1", "h0-policy-v2", "h0-policy-v3"];

    for st in &pos {
        let me = acting_player(st);
        let vcb = vocab(st);
        let legal = legal_actions(&db, st);
        for name in value_names {
            let Some(net) = builtin_net_by_name(name) else {
                continue;
            };
            let obs = encode_version(st, me, net.encoding, Some(&db));
            if net.encoding == EncodingVersion::V3 {
                let mut z = obs.clone();
                zero_new_numbers(&mut z);
                for clip in [0.0f32, 5.0] {
                    let a = net.value_clipped(&obs, clip);
                    let b = net.value_clipped(&z, clip);
                    assert_eq!(
                        a.to_bits(),
                        b.to_bits(),
                        "{name} clip={clip} changed when new numbers were zeroed"
                    );
                }
                if let Some(fa) = net.value_state(st, me, &vcb, &db, 0.0) {
                    let fb = net.value(&obs);
                    assert_eq!(fa.to_bits(), fb.to_bits(), "{name} sparse vs dense");
                }
            } else {
                let _ = net.value(&obs);
            }
        }
        for name in order_names {
            let Some(net) = builtin_order_by_name(name) else {
                continue;
            };
            let obs = encode_version(st, me, net.encoding, Some(&db));
            if net.encoding == EncodingVersion::V3 {
                let mut z = obs.clone();
                zero_new_numbers(&mut z);
                let a = net.value(&obs);
                let b = net.value(&z);
                assert_eq!(a.to_bits(), b.to_bits(), "{name} order leaf");
            } else {
                let _ = net.value(&obs);
            }
        }
        if !legal.is_empty() {
            for name in policy_names {
                let Ok(net) = PolicyNet::load_named(name) else {
                    continue;
                };
                let mut a = Vec::new();
                net.logits(&db, st, me, 0, &legal, &mut a);
                let obs = encode_version(st, me, EncodingVersion::V3, Some(&db));
                let mut z = obs.clone();
                zero_new_numbers(&mut z);
                let ha = net.first_hidden_dense(&obs.features, &obs.ids);
                let hb = net.first_hidden_dense(&z.features, &z.ids);
                for (i, (x, y)) in ha.iter().zip(hb.iter()).enumerate() {
                    assert_eq!(
                        x.to_bits(),
                        y.to_bits(),
                        "{name} policy hidden {i} sees new numbers"
                    );
                }
            }
        }
    }
}

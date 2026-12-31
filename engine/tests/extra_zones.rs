//! Extra histogram zones after the 13 encoding-3 zones (value nets).

use std::fs;

use arena_engine::{
    acting_player, apply, encode_with_vocab, legal_actions, new_game, policy_rng, vocab, AnyPolicy,
    EncodingVersion, First, GameConfig, Observation, PlayerId, ValueNet,
};

mod common;
use common::*;

fn tiny_path() -> std::path::PathBuf {
    repo_root().join("py/tests/fixtures/order_residual/tiny-residual.json")
}

fn extra_zone() -> serde_json::Value {
    serde_json::json!({
        "name": "own_hand_boosts",
        "id_offset": 0,
        "count": 9,
        "hist_offset": 108,
    })
}

fn tiny_with_hand_boosts() -> String {
    let text = fs::read_to_string(tiny_path()).expect("tiny residual");
    let mut j: serde_json::Value = serde_json::from_str(&text).expect("json");
    let zones = j["zones"].as_array_mut().expect("zones");
    assert_eq!(zones.len(), 13, "fixture still has 13 zones");
    zones.push(extra_zone());

    let mut rng = 0xC0FFEE_u64;
    let mut next = || {
        rng = rng.wrapping_mul(6364136223846793005).wrapping_add(1);
        ((rng >> 33) as i32 as f32) * (1.0 / 2147483648.0) * 0.02
    };

    let emb = j["mlp"]["emb"].as_array_mut().expect("emb");
    let vlen = emb[0].as_array().expect("emb row").len();
    let dim = emb[0][0].as_array().expect("emb dim").len();
    let mut extra_emb = Vec::with_capacity(vlen);
    for i in 0..vlen {
        let mut row = Vec::with_capacity(dim);
        for _ in 0..dim {
            row.push(if i == 0 { 0.0 } else { next() });
        }
        extra_emb.push(row);
    }
    emb.push(serde_json::json!(extra_emb));

    let w1 = j["mlp"]["w1"].as_array_mut().expect("w1");
    for row in w1.iter_mut() {
        let r = row.as_array_mut().expect("w1 row");
        for _ in 0..dim {
            r.push(serde_json::json!(next()));
        }
    }

    let zone_w = j["linear"]["zone_w"].as_array_mut().expect("zone_w");
    let mut extra_w = Vec::with_capacity(vlen);
    extra_w.push(0.0);
    for _ in 1..vlen {
        extra_w.push(next());
    }
    zone_w.push(serde_json::json!(extra_w));

    serde_json::to_string(&j).expect("serialize")
}

fn skip_mull(db: &arena_engine::CardDb, st: &mut arena_engine::State) {
    while matches!(st.phase, arena_engine::Phase::Mulligan { .. }) {
        let legal = legal_actions(db, st);
        if legal.is_empty() {
            break;
        }
        let _ = apply(db, st, legal[0].clone());
    }
}

fn hand_has_spellboost(st: &arena_engine::State, who: PlayerId) -> bool {
    st.player(who)
        .hand
        .iter()
        .any(|c| c.card.0 != 0 && c.spellboost_count > 0)
}

/// Play `s11-rune-spell` games until `want` encodings of positions whose own hand
/// holds a Spellboosted card.
fn collect_spellboost_obs(want: usize) -> Vec<Observation> {
    let db = load_db();
    let rune = load_deck_file(repo_root().join("oracle/decks/s11-rune-spell.json"));
    let other = load_deck_file(repo_root().join("oracle/decks/s11-dragon-fennie.json"));
    let mut out = Vec::new();
    for seed in 1u64..400 {
        if out.len() >= want {
            break;
        }
        let Ok(mut st) = new_game(
            &db,
            GameConfig {
                seed: 9_001 + seed * 17,
                deck_a: rune.clone(),
                deck_b: other.clone(),
                first: First::A,
                opening_hands: None,
            },
        ) else {
            continue;
        };
        skip_mull(&db, &mut st);
        let mut rng = policy_rng(seed.wrapping_mul(31) + 7);
        for _ in 0..80 {
            if out.len() >= want {
                break;
            }
            if matches!(st.phase, arena_engine::Phase::Terminal) {
                break;
            }
            let who = acting_player(&st);
            if who == PlayerId::A && hand_has_spellboost(&st, who) {
                let v = vocab(&st);
                out.push(encode_with_vocab(
                    &st,
                    who,
                    &v,
                    EncodingVersion::V3,
                    Some(&db),
                ));
            }
            let legal = legal_actions(&db, &st);
            if legal.is_empty() {
                break;
            }
            let i = (rng.next_u64() as usize) % legal.len();
            if apply(&db, &mut st, legal[i].clone()).is_err() {
                break;
            }
        }
    }
    out
}

fn assert_paths_agree(net: &ValueNet, obs: &Observation, tol: f32) {
    for clip in [0.0f32, 5.0f32] {
        let dense = net.value_residual_dense(obs, clip);
        let fast = if clip == 0.0 {
            net.value(obs)
        } else {
            net.value_clipped(obs, clip)
        };
        let fused = net.value_clipped_fused(obs, clip);
        let std = net.value_standardize_forward(obs, clip);
        for (name, got) in [("fast", fast), ("fused", fused), ("std", std)] {
            let d = (got - dense).abs();
            assert!(
                d <= tol,
                "clip={clip} {name}={got} dense={dense} |Δ|={d} tol={tol}"
            );
        }
    }
}

#[test]
fn extra_zone_forward_matches_dense_on_spellboost_hands() {
    let net = ValueNet::from_json(&tiny_with_hand_boosts()).expect("14-zone tiny");
    assert_eq!(net.zone_count(), 14);
    let obs = collect_spellboost_obs(20);
    assert!(
        obs.len() >= 20,
        "need 20 s11-rune-spell Spellboost positions, got {}",
        obs.len()
    );
    let boosted = obs
        .iter()
        .filter(|o| (108..117).any(|i| o.features.get(i).copied().unwrap_or(0.0) != 0.0))
        .count();
    assert!(
        boosted >= 20,
        "need 20 observations with own_hand_spellboost, got {boosted}"
    );
    let tol = net.scale() * 1e-4;
    for ob in &obs[..20] {
        assert_paths_agree(&net, ob, tol);
        let mut zeroed = ob.clone();
        for i in 108..117 {
            if i < zeroed.features.len() {
                zeroed.features[i] = 0.0;
            }
        }
        let with = net.value_residual_dense(ob, 0.0);
        let without = net.value_residual_dense(&zeroed, 0.0);
        assert!(
            (with - without).abs() > 1e-6,
            "own_hand_boosts must change the value (with={with} without={without})"
        );
    }
}

#[test]
fn extra_zone_refuses_bad_files() {
    let text = fs::read_to_string(tiny_path()).expect("tiny");
    let base: serde_json::Value = serde_json::from_str(&text).expect("json");

    let mut no_hist = base.clone();
    no_hist["zones"]
        .as_array_mut()
        .unwrap()
        .push(serde_json::json!({
            "name": "own_hand_boosts",
            "id_offset": 0,
            "count": 9,
        }));
    let err = ValueNet::from_json(&serde_json::to_string(&no_hist).unwrap()).unwrap_err();
    assert!(
        err.contains("own_hand_boosts") && err.contains("hist_offset"),
        "unexpected err: {err}"
    );

    let mut past_end = base.clone();
    past_end["zones"]
        .as_array_mut()
        .unwrap()
        .push(serde_json::json!({
            "name": "own_hand_boosts",
            "id_offset": 0,
            "count": 9,
            "hist_offset": 955,
        }));
    let err = ValueNet::from_json(&serde_json::to_string(&past_end).unwrap()).unwrap_err();
    assert!(err.contains("hist range"), "unexpected err: {err}");

    let mut twelve = base.clone();
    twelve["zones"].as_array_mut().unwrap().pop();
    let err = ValueNet::from_json(&serde_json::to_string(&twelve).unwrap()).unwrap_err();
    assert!(err.contains("want 13"), "unexpected err: {err}");
}

#[test]
fn existing_builtins_keep_thirteen_zones_and_path_bits() {
    let obs = collect_spellboost_obs(8);
    assert!(obs.len() >= 8, "need positions, got {}", obs.len());
    for name in ["h0-value-v110", "h0-own-v4", "h0-value-v106"] {
        let spec = format!("h0:net={name}");
        let parsed = AnyPolicy::parse_spec(&spec).unwrap_or_else(|e| panic!("{name}: {e}"));
        assert_eq!(parsed.spec(), format!("h0:value=net,net={name}"));
        let net = arena_engine::builtin_net_by_name(name).expect(name);
        assert_eq!(net.zone_count(), 13, "{name}");
        for ob in &obs {
            for clip in [0.0f32, 5.0f32] {
                let dense = net.value_residual_dense(ob, clip);
                let fused = net.value_clipped_fused(ob, clip);
                let std = net.value_standardize_forward(ob, clip);
                assert_eq!(
                    fused.to_bits(),
                    std.to_bits(),
                    "{name} clip={clip} fused vs std"
                );
                let fast = if clip == 0.0 {
                    net.value(ob)
                } else {
                    net.value_clipped(ob, clip)
                };
                let d = (fast - dense).abs();
                assert!(
                    d <= 1e-3,
                    "{name} clip={clip} fast={fast} dense={dense} |Δ|={d}"
                );
            }
        }
    }
}

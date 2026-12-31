//! Histogram zone `stride` on encoding-3 extra zones.

use std::fs;

use arena_engine::{
    acting_player, apply, encode_sparse, encode_with_vocab, encoding3_zones_with_board_strides,
    legal_actions, new_game, policy_rng, random_policy_json_with_zones, random_residual_json,
    vocab, EncodingVersion, First, GameConfig, Observation, PlayerId, PolicyNet, SparseObs,
    ValueNet, VocabTable,
};

mod common;
use common::*;

fn tiny_path() -> std::path::PathBuf {
    repo_root().join("py/tests/fixtures/order_residual/tiny-residual.json")
}

fn next_f(rng: &mut u64) -> f32 {
    *rng = rng.wrapping_mul(6364136223846793005).wrapping_add(1);
    ((*rng >> 33) as i32 as f32) * (1.0 / 2147483648.0) * 0.02
}

fn add_extra_zone(j: &mut serde_json::Value, zone: serde_json::Value, rng: &mut u64) {
    j["zones"].as_array_mut().expect("zones").push(zone);
    let emb = j["mlp"]["emb"].as_array_mut().expect("emb");
    let vlen = emb[0].as_array().expect("emb row").len();
    let dim = emb[0][0].as_array().expect("emb dim").len();
    let mut extra_emb = Vec::with_capacity(vlen);
    for i in 0..vlen {
        let mut row = Vec::with_capacity(dim);
        for _ in 0..dim {
            row.push(if i == 0 { 0.0 } else { next_f(rng) });
        }
        extra_emb.push(row);
    }
    emb.push(serde_json::json!(extra_emb));
    let w1 = j["mlp"]["w1"].as_array_mut().expect("w1");
    for row in w1.iter_mut() {
        let r = row.as_array_mut().expect("w1 row");
        for _ in 0..dim {
            r.push(serde_json::json!(next_f(rng)));
        }
    }
    let zone_w = j["linear"]["zone_w"].as_array_mut().expect("zone_w");
    let mut extra_w = Vec::with_capacity(vlen);
    extra_w.push(0.0);
    for _ in 1..vlen {
        extra_w.push(next_f(rng));
    }
    zone_w.push(serde_json::json!(extra_w));
}

fn tiny_with_board_strides() -> (String, serde_json::Value) {
    let text = fs::read_to_string(tiny_path()).expect("tiny residual");
    let mut j: serde_json::Value = serde_json::from_str(&text).expect("json");
    assert_eq!(j["zones"].as_array().unwrap().len(), 13);
    let mut rng = 0xC0FFEE_u64;
    let extras = encoding3_zones_with_board_strides();
    for z in extras.into_iter().skip(13) {
        add_extra_zone(&mut j, z, &mut rng);
    }
    let text = serde_json::to_string(&j).expect("serialize");
    (text, j)
}

fn f32_list(v: &serde_json::Value) -> Vec<f32> {
    v.as_array()
        .expect("array")
        .iter()
        .map(|x| x.as_f64().expect("f") as f32)
        .collect()
}

fn residual_plain(j: &serde_json::Value, feats: &[f32], ids: &[u32], clip: f32) -> f32 {
    let mean = f32_list(&j["feat_mean"]);
    let std = f32_list(&j["feat_std"]);
    let w = f32_list(&j["linear"]["w"]);
    let zone_w: Vec<Vec<f32>> = j["linear"]["zone_w"]
        .as_array()
        .unwrap()
        .iter()
        .map(f32_list)
        .collect();
    let b = j["linear"]["b"].as_f64().unwrap() as f32;
    let scale = j["scale"].as_f64().unwrap() as f32;
    let vocab: Vec<u32> = j["vocab"]
        .as_array()
        .unwrap()
        .iter()
        .map(|x| x.as_u64().unwrap() as u32)
        .collect();
    let id_index = |id: u32| vocab.binary_search(&id).unwrap_or(0);
    let unseen = |i: usize| -> bool {
        let never = (144..153).contains(&i)
            || [153usize, 253]
                .iter()
                .any(|&base| i >= base && i < base + 100 && matches!((i - base) % 20, 16..=18));
        never
            && mean.get(i).copied() == Some(0.0)
            && std.get(i).copied().is_some_and(|s| s <= 0.001)
    };
    let std_f = |i: usize, v: f32| {
        let v = if unseen(i) { 0.0 } else { v };
        let x = (v - mean[i]) / std[i];
        if clip > 0.0 {
            x.clamp(-clip, clip)
        } else {
            x
        }
    };
    let nfeat = w.len();
    let mut x = vec![0.0f32; nfeat];
    for (i, xi) in x.iter_mut().enumerate() {
        *xi = std_f(i, feats.get(i).copied().unwrap_or(0.0));
    }
    let mut pre = b + w.iter().zip(x.iter()).map(|(wi, xi)| wi * xi).sum::<f32>();
    let zones = j["zones"].as_array().unwrap();
    let emb = j["mlp"]["emb"].as_array().unwrap();
    let emb_dim = emb[0][0].as_array().unwrap().len();
    let mut e = vec![0.0f32; zones.len() * emb_dim];
    for (z, zone) in zones.iter().enumerate() {
        let id_off = zone["id_offset"].as_u64().unwrap() as usize;
        let count = zone["count"].as_u64().unwrap() as usize;
        let hist = zone.get("hist_offset").and_then(|v| v.as_u64());
        let stride = zone
            .get("stride")
            .and_then(|v| v.as_u64())
            .unwrap_or(1)
            .max(1) as usize;
        for slot in 0..count {
            let count_v = match hist {
                Some(h) => feats
                    .get(h as usize + slot * stride)
                    .copied()
                    .unwrap_or(0.0),
                None => 1.0,
            };
            if hist.is_some() && count_v == 0.0 {
                continue;
            }
            let id = ids.get(id_off + slot).copied().unwrap_or(0);
            let idx = id_index(id);
            pre += count_v * zone_w[z].get(idx).copied().unwrap_or(0.0);
            if let Some(row) = emb[z].as_array().and_then(|t| t.get(idx)) {
                for (k, ev) in row.as_array().unwrap().iter().enumerate() {
                    e[z * emb_dim + k] += count_v * (ev.as_f64().unwrap() as f32);
                }
            }
        }
    }
    let w1 = j["mlp"]["w1"].as_array().unwrap();
    let b1 = f32_list(&j["mlp"]["b1"]);
    let w2 = f32_list(&j["mlp"]["w2"]);
    let b2 = j["mlp"]["b2"].as_f64().unwrap() as f32;
    let mut hsum = b2;
    for (hi, row) in w1.iter().enumerate() {
        let r = row.as_array().unwrap();
        let mut acc = b1[hi];
        for (i, xi) in x.iter().enumerate() {
            acc += (r[i].as_f64().unwrap() as f32) * *xi;
        }
        for (j, ej) in e.iter().enumerate() {
            acc += (r[nfeat + j].as_f64().unwrap() as f32) * *ej;
        }
        hsum += w2[hi] * acc.max(0.0);
    }
    scale * (pre + hsum).tanh()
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

fn collect_both_boards(want: usize) -> Vec<(arena_engine::State, Observation)> {
    let db = load_db();
    let a = load_deck_file(repo_root().join("oracle/decks/s11-sword-enhance.json"));
    let b = load_deck_file(repo_root().join("oracle/decks/s11-portal-puppet.json"));
    let mut out = Vec::new();
    for seed in 1u64..400 {
        if out.len() >= want {
            break;
        }
        let Ok(mut st) = new_game(
            &db,
            GameConfig {
                seed: 31_001 + seed * 23,
                deck_a: a.clone(),
                deck_b: b.clone(),
                first: First::A,
                opening_hands: None,
            },
        ) else {
            continue;
        };
        skip_mull(&db, &mut st);
        let mut rng = policy_rng(seed.wrapping_mul(17) + 5);
        for _ in 0..80 {
            if out.len() >= want {
                break;
            }
            if matches!(st.phase, arena_engine::Phase::Terminal) {
                break;
            }
            let own = st.player(PlayerId::A).field.iter().flatten().count();
            let opp = st.player(PlayerId::B).field.iter().flatten().count();
            if own > 0 && opp > 0 {
                let who = acting_player(&st);
                let v = vocab(&st);
                let obs = encode_with_vocab(&st, who, &v, EncodingVersion::V3, Some(&db));
                out.push((st.clone(), obs));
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

#[test]
fn stride_board_zones_match_plain_and_sparse() {
    let (text, json) = tiny_with_board_strides();
    let net = ValueNet::from_json(&text).expect("stride residual");
    assert!(net.zone_count() > 13);
    let pairs = collect_both_boards(20);
    assert!(
        pairs.len() >= 20,
        "need 20 both-board positions, got {}",
        pairs.len()
    );
    let db = load_db();
    let tol = net.scale() * 1e-4;
    let mut table = VocabTable::new();
    let mut sparse = SparseObs::new();
    for (st, obs) in &pairs[..20] {
        let who = acting_player(st);
        let v = vocab(st);
        table.bind(&v);
        encode_sparse(st, who, &table, &db, &mut sparse);
        let mut rebuilt = vec![0.0f32; obs.features.len()];
        for &(i, val) in &sparse.feats {
            rebuilt[i as usize] = val;
        }
        for (i, (&a, &b)) in obs.features.iter().zip(rebuilt.iter()).enumerate() {
            assert_eq!(a.to_bits(), b.to_bits(), "dense vs sparse feat {i}");
        }
        let plain = residual_plain(&json, &obs.features, &obs.ids, 0.0);
        let dense = net.value_residual_dense(obs, 0.0);
        let fast = net.value(obs);
        let fused = net.value_clipped_fused(obs, 0.0);
        let std = net.value_standardize_forward(obs, 0.0);
        let sparse_v = net.value_state(st, who, &v, &db, 0.0).expect("sparse path");
        for (name, got) in [
            ("dense", dense),
            ("fast", fast),
            ("fused", fused),
            ("std", std),
            ("sparse", sparse_v),
        ] {
            let d = (got - plain).abs();
            assert!(d <= tol, "{name}={got} plain={plain} |Δ|={d} tol={tol}");
        }
    }
}

#[test]
fn stride_policy_sparse_matches_dense() {
    let zones = encoding3_zones_with_board_strides();
    let json = random_policy_json_with_zones(9, 16, 8, 12, 10, 6, 4, &[0, 1001, 1002], &zones);
    let net = PolicyNet::from_json(&json).expect("stride policy");
    let pairs = collect_both_boards(20);
    assert!(pairs.len() >= 20);
    for (_, obs) in &pairs[..20] {
        let dense = net.first_hidden_dense(&obs.features, &obs.ids);
        let sparse = net.first_hidden_sparse_obs(&obs.features, &obs.ids);
        assert_eq!(dense.len(), sparse.len());
        for (i, (a, b)) in dense.iter().zip(sparse.iter()).enumerate() {
            assert_eq!(a.to_bits(), b.to_bits(), "policy hidden {i}");
        }
        let mut zeroed = obs.features.clone();
        for (i, v) in zeroed.iter_mut().enumerate() {
            // Zero stride-owned board attacks (153 + k*20) so the extra zone must change h.
            if (153..253).contains(&i) && (i - 153) % 20 == 0 {
                *v = 0.0;
            }
        }
        let z = net.first_hidden_dense(&zeroed, &obs.ids);
        let changed = dense
            .iter()
            .zip(z.iter())
            .any(|(a, b)| (a - b).abs() > 1e-8);
        let had_atk = (0..5).any(|k| obs.features.get(153 + k * 20).copied().unwrap_or(0.0) != 0.0);
        if had_atk {
            assert!(
                changed,
                "board-stride attack zone must affect the policy hidden"
            );
        }
    }
}

#[test]
fn stride_refusals() {
    let text = fs::read_to_string(tiny_path()).expect("tiny");
    let base: serde_json::Value = serde_json::from_str(&text).expect("json");

    let mut zero = base.clone();
    zero["zones"]
        .as_array_mut()
        .unwrap()
        .push(serde_json::json!({
            "name": "own_board_atk",
            "id_offset": 110,
            "count": 5,
            "hist_offset": 153,
            "stride": 0,
        }));
    let err = ValueNet::from_json(&serde_json::to_string(&zero).unwrap()).unwrap_err();
    assert!(err.contains("stride"), "stride 0: {err}");

    let mut past = base.clone();
    past["zones"]
        .as_array_mut()
        .unwrap()
        .push(serde_json::json!({
            "name": "own_board_atk",
            "id_offset": 110,
            "count": 5,
            "hist_offset": 940,
            "stride": 20,
        }));
    let err = ValueNet::from_json(&serde_json::to_string(&past).unwrap()).unwrap_err();
    assert!(err.contains("hist range"), "past end: {err}");

    let mut fixed = base.clone();
    fixed["zones"][0]["stride"] = serde_json::json!(20);
    let err = ValueNet::from_json(&serde_json::to_string(&fixed).unwrap()).unwrap_err();
    assert!(err.contains("stride"), "fixed zone stride: {err}");

    let mut text_stride = base.clone();
    text_stride["zones"]
        .as_array_mut()
        .unwrap()
        .push(serde_json::json!({
            "name": "own_board_atk",
            "id_offset": 110,
            "count": 5,
            "hist_offset": 153,
            "stride": "20",
        }));
    let err = ValueNet::from_json(&serde_json::to_string(&text_stride).unwrap()).unwrap_err();
    assert!(err.contains("stride"), "text stride: {err}");

    let pzones = encoding3_zones_with_board_strides();
    let mut pz = pzones.clone();
    pz[0]["stride"] = serde_json::json!(20);
    let pjson = random_policy_json_with_zones(3, 8, 4, 6, 6, 4, 4, &[0, 1], &pz);
    let err = PolicyNet::from_json(&pjson).unwrap_err();
    assert!(err.contains("stride"), "policy fixed stride: {err}");
}

#[test]
fn large_residual_loads_and_evaluates() {
    let json = random_residual_json(7, 256, 28, 18);
    let net = ValueNet::from_json(&json).expect("256/28/18 residual");
    assert_eq!(net.zone_count(), 28);
    let pairs = collect_both_boards(2);
    assert!(!pairs.is_empty());
    let obs = &pairs[0].1;
    let v = net.value(obs);
    assert!(v.is_finite(), "large net value {v}");
    let v5 = net.value_clipped(obs, 5.0);
    assert!(v5.is_finite(), "large net clip5 {v5}");
}

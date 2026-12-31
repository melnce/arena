//! Inputs a shipped network never saw (`once_used`, `sequence_index`, `bound`)
//! count as zero when `feat_mean` is 0 and `feat_std` is at the 0.001 floor.

use arena_engine::card::TriggerTag;
use arena_engine::{
    builtin_order_v59, builtin_own_v2, builtin_own_v3, builtin_value_v107, builtin_value_v108,
    encode_version, vocab, EncodingVersion, PlayerId, ValueNet,
};

mod common;
use common::*;

const BABELON: &str = "10703210";
const TIA: &str = "10814120";
const SEQ_OWN_SLOT0: usize = 153 + 17;

fn eval_all(net: &ValueNet, st: &arena_engine::State, db: &arena_engine::CardDb) -> Vec<f32> {
    let me = PlayerId::A;
    let vcb = vocab(st);
    let obs = encode_version(st, me, net.encoding, Some(db));
    let mut out = Vec::new();
    for clip in [0.0f32, 5.0] {
        out.push(net.value_clipped(&obs, clip));
        out.push(net.value_standardize_forward(&obs, clip));
        if let Some(fast) = net.value_state(st, me, &vcb, db, clip) {
            out.push(fast);
        }
    }
    out.push(net.value(&obs));
    out
}

fn assert_same_evals(label: &str, a: &[f32], b: &[f32]) {
    assert_eq!(a.len(), b.len(), "{label} path count");
    for (i, (x, y)) in a.iter().zip(b.iter()).enumerate() {
        assert_eq!(x.to_bits(), y.to_bits(), "{label} path {i}: {x} vs {y}");
    }
}

#[test]
fn babelon_sequence_index_is_ignored_by_shipped_nets() {
    let db = load_db();
    let mut st = started_decks(&db, 3, &[BABELON], &[BABELON]);
    put_field(&db, &mut st, PlayerId::A, BABELON);
    let nets = [
        ("h0-value-v107", builtin_value_v107()),
        ("h0-own-v2", builtin_own_v2()),
        ("h0-value-v108", builtin_value_v108()),
        ("h0-own-v3", builtin_own_v3()),
        ("h0-order-v59", builtin_order_v59()),
    ];
    for (name, net) in nets {
        let mut by_seq = Vec::new();
        for seq in [0u32, 1, 2] {
            st.player_mut(PlayerId::A).field[0]
                .as_mut()
                .unwrap()
                .sequence_index = seq;
            by_seq.push(eval_all(&net, &st, &db));
        }
        assert_same_evals(&format!("{name} seq 0 vs 1"), &by_seq[0], &by_seq[1]);
        assert_same_evals(&format!("{name} seq 0 vs 2"), &by_seq[0], &by_seq[2]);
    }
}

#[test]
fn tia_once_used_is_ignored_by_shipped_nets() {
    let db = load_db();
    let mut st = started_decks(&db, 5, &[TIA], &[TIA]);
    put_field(&db, &mut st, PlayerId::A, TIA);
    let nets = [
        ("h0-value-v107", builtin_value_v107()),
        ("h0-own-v2", builtin_own_v2()),
        ("h0-value-v108", builtin_value_v108()),
        ("h0-own-v3", builtin_own_v3()),
        ("h0-order-v59", builtin_order_v59()),
    ];
    for (name, net) in nets {
        st.player_mut(PlayerId::A).field[0]
            .as_mut()
            .unwrap()
            .once_used
            .clear();
        let off = eval_all(&net, &st, &db);
        st.player_mut(PlayerId::A).field[0]
            .as_mut()
            .unwrap()
            .once_used
            .push(TriggerTag::When);
        let on = eval_all(&net, &st, &db);
        assert_same_evals(&format!("{name} once_used"), &off, &on);
    }
}

fn linear_v1_at_seq(std: f32, weight: f32) -> std::sync::Arc<ValueNet> {
    let feature_len = arena_engine::encode::LEN_V1;
    let mut feat_mean = vec![0.0f32; feature_len];
    let mut feat_std = vec![1.0f32; feature_len];
    let mut w = vec![0.0f32; feature_len];
    feat_mean[SEQ_OWN_SLOT0] = 0.0;
    feat_std[SEQ_OWN_SLOT0] = std;
    w[SEQ_OWN_SLOT0] = weight;
    let json = serde_json::json!({
        "arch": "linear",
        "feature_len": feature_len,
        "feat_mean": feat_mean,
        "feat_std": feat_std,
        "vocab": [0u32],
        "zones": [
            {"name": "own_hand", "id_offset": 0, "count": 9},
            {"name": "own_deck", "id_offset": 9, "count": 96, "hist_offset": 353},
            {"name": "opp_board", "id_offset": 105, "count": 5},
            {"name": "own_board", "id_offset": 110, "count": 5},
            {"name": "opp_pool", "id_offset": 115, "count": 96, "hist_offset": 449},
        ],
        "scale": 1.0,
        "linear": {"w": w, "zone_w": vec![vec![0.0f32]; 5], "b": 0.0},
    });
    ValueNet::from_json(&json.to_string()).expect("tiny seq net")
}

fn babelon_seq_value(net: &ValueNet, db: &arena_engine::CardDb, seq: u32) -> f32 {
    let mut st = started_decks(db, 3, &[BABELON], &[BABELON]);
    put_field(db, &mut st, PlayerId::A, BABELON);
    st.player_mut(PlayerId::A).field[0]
        .as_mut()
        .unwrap()
        .sequence_index = seq;
    let obs = encode_version(&st, PlayerId::A, EncodingVersion::V1, Some(db));
    net.value(&obs)
}

#[test]
fn trained_std_still_reads_sequence_index() {
    let db = load_db();
    let net = linear_v1_at_seq(0.5, 1.0);
    let v0 = babelon_seq_value(&net, &db, 0);
    let v1 = babelon_seq_value(&net, &db, 1);
    assert_ne!(
        v0.to_bits(),
        v1.to_bits(),
        "feat_std 0.5 must still read sequence_index (v0={v0} v1={v1})"
    );
}

#[test]
fn floor_std_ignores_sequence_index_on_tiny_net() {
    let db = load_db();
    let net = linear_v1_at_seq(0.001, 1.0);
    let v0 = babelon_seq_value(&net, &db, 0);
    let v1 = babelon_seq_value(&net, &db, 1);
    assert_eq!(
        v0.to_bits(),
        v1.to_bits(),
        "feat_std floor must ignore sequence_index (v0={v0} v1={v1})"
    );
}

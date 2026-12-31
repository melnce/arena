//! Hand-rolled value-net inference. No ONNX, no extra crate: `serde_json`
//! parses `net.json` and [`ValueNet::value`] runs the forward pass.
//!
//! The built-in model is `include_str!`-embedded and parsed once through
//! `OnceLock` ([`crate::policy::builtin_net`]). [`ValueNet::load`] uses
//! `std::fs::read_to_string`, which compiles for `wasm32-unknown-unknown`
//! and is never called from the WASM client. [`ValueNet::from_json`]
//! names the source `<json>`; [`ValueNet::from_json_named`] names it
//! (the built-in uses `builtin:h0-linear-v4`).

use std::path::Path;
use std::sync::Arc;

use crate::encode::{
    encode_sparse_flags, race_features, EncodingVersion, Observation, BOARD_WIDTH, HIST_WIDTH,
    IDS_LEN_V3, IDS_OPP_POOL, IDS_OWN_DECK, RACE_LEN, RACE_NAMES, SABOTAGE_EMPTY_OCCUPIED,
    SABOTAGE_NO_REBUILD, SABOTAGE_SKIP_AMULET,
};
use crate::state::{FIELD_SIZE, HAND_LIMIT};

/// One input zone: a run of id slots, optionally weighted by a histogram.
#[derive(Debug, Clone)]
pub struct ZoneSpec {
    #[allow(dead_code)]
    pub name: String,
    pub id_offset: usize,
    pub count: usize,
    pub hist_offset: Option<usize>,
    /// Slot `k` reads feature `hist_offset + k * stride`. Default 1.
    pub stride: usize,
}

impl ZoneSpec {
    fn stride_or_1(&self) -> usize {
        self.stride.max(1)
    }

    fn hist_index(&self, slot: usize) -> Option<usize> {
        self.hist_offset.map(|h| h + slot * self.stride_or_1())
    }

    fn slot_of_feat(&self, i: usize) -> usize {
        let h = self.hist_offset.unwrap_or(0);
        (i - h) / self.stride_or_1()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NetArch {
    Linear,
    Mlp,
    Residual,
}

#[derive(Clone)]
struct Linear {
    w: Vec<f32>,
    zone_w: Vec<Vec<f32>>,
    b: f32,
}

#[derive(Clone)]
struct Mlp {
    emb: Vec<Vec<f32>>,
    w1: Vec<Vec<f32>>,
    b1: Vec<f32>,
    w2: Vec<f32>,
    b2: f32,
}

#[derive(Clone)]
struct ResidualMlp {
    emb: Vec<Vec<Vec<f32>>>,
    emb_dim: usize,
    hidden: usize,
    w1: Vec<Vec<f32>>,
    b1: Vec<f32>,
    w2: Vec<f32>,
    b2: f32,
    x0_clip0: Vec<f32>,
    x0_clip5: Vec<f32>,
    a0_clip0: Vec<f32>,
    a0_clip5: Vec<f32>,
    /// `w1[k][i]` stored column-major: index `i * hidden + k`.
    w1_feat_col: Vec<f32>,
    /// Zone/embedding columns of `w1`, column-major: `j * hidden + k`.
    w1_zone_col: Vec<f32>,
}

const RESIDUAL_HIDDEN_STACK: usize = 512;
const RESIDUAL_ZONE_EMB_STACK: usize = 1024;

/// The residual net as one sparse layer: `pre` and `h` start at their values for an empty observation, and every
/// non-zero feature and every occupied zone slot adds its column. Same function as [`ValueNet::residual_pre_sparse`];
/// the sums run in another order, so the last bits differ.
#[derive(Clone)]
struct FastResidual {
    /// Unique per parsed net: keys the per-thread vocabulary maps.
    uid: u64,
    /// Histogram zone of a feature, zone of an id slot outside the histograms; 255 = none.
    feat_zone: Vec<u8>,
    id_zone: Vec<u8>,
    hidden: usize,
    vlen: usize,
    /// For clip 0 and clip 5.
    lin0: [f32; 2],
    a0: [Vec<f32>; 2],
    /// Linear weight per column: features, then `zone * vlen + vocab index`.
    w: Vec<f32>,
    /// `hidden` weights per column.
    cols: Vec<f32>,
}

struct EvalScratch {
    table: crate::encode::VocabTable,
    obs: crate::encode::SparseObs,
    items: Vec<(u32, f32)>,
    /// Per net: its vocabulary index for every id slot (histogram slots fixed, the others set per position).
    maps: Vec<(u64, Vec<u16>)>,
}

thread_local! {
    static SCRATCH: std::cell::RefCell<Option<Box<EvalScratch>>> = const { std::cell::RefCell::new(None) };
}

fn eval_scratch() -> Box<EvalScratch> {
    Box::new(EvalScratch {
        table: crate::encode::VocabTable::new(),
        obs: crate::encode::SparseObs {
            feats: Vec::new(),
            ids: Vec::new(),
        },
        items: Vec::new(),
        maps: Vec::new(),
    })
}

#[derive(Clone)]
struct Race {
    mean: Vec<f32>,
    std: Vec<f32>,
    w: Vec<f32>,
}

/// Learned leaf value. `value` returns `scale × tanh(pre-activation)`.
#[derive(Clone)]
pub struct ValueNet {
    pub arch: NetArch,
    pub feature_len: usize,
    pub encoding: EncodingVersion,
    feat_mean: Vec<f32>,
    feat_std: Vec<f32>,
    /// Per-feature: training never activated this input (`feat_mean` 0 and
    /// `feat_std` at the 0.001 floor) among `once_used` / `sequence_index` /
    /// board place 18 and features 144..152. Counted as 0 in every evaluation
    /// path. A larger `feat_std` keeps the real value. Encoding 3 writes public
    /// crest / cost / leader / `granted_count` numbers at those indices; shipped
    /// nets still treat them as 0.
    unseen_zero: Vec<bool>,
    vocab: Vec<u32>,
    /// `vocab.binary_search(&id)` for every id in `vocab`, precomputed (see [`ValueNet::id_index`]).
    vocab_index: crate::fxhash::FxMap<u32, usize>,
    /// The standardized value of a feature that is exactly `+0.0`, per feature, at clip 0 and clip 5 (the two clips
    /// H0 uses): what [`ValueNet::std_feature`] returns for it, computed once.
    zero_x_clip0: Vec<f32>,
    zero_x_clip5: Vec<f32>,
    fast: Option<FastResidual>,
    zones: Vec<ZoneSpec>,
    scale: f32,
    linear: Option<Linear>,
    mlp: Option<Mlp>,
    residual_mlp: Option<ResidualMlp>,
    race: Option<Race>,
    pub path: String,
}

impl std::fmt::Debug for ValueNet {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ValueNet")
            .field("arch", &self.arch)
            .field("feature_len", &self.feature_len)
            .field("encoding", &self.encoding)
            .field("vocab", &self.vocab.len())
            .field("scale", &self.scale)
            .field("path", &self.path)
            .finish()
    }
}

impl ValueNet {
    /// Load `net.json` from disk. Errors name `path` and the field.
    pub fn load(path: impl AsRef<Path>) -> Result<Arc<ValueNet>, String> {
        let path = path.as_ref();
        let name = path.display().to_string();
        let text = std::fs::read_to_string(path).map_err(|e| format!("{name}: {e}"))?;
        Self::parse(&name, &text)
    }

    /// Parse a model document (tests / in-memory).
    pub fn from_json(text: &str) -> Result<Arc<ValueNet>, String> {
        Self::parse("<json>", text)
    }

    /// Parse a model document and name it in `Debug` / errors (`src`).
    pub fn from_json_named(name: &str, text: &str) -> Result<Arc<ValueNet>, String> {
        Self::parse(&format!("builtin:{name}"), text)
    }

    fn parse(src: &str, text: &str) -> Result<Arc<ValueNet>, String> {
        let v: serde_json::Value =
            serde_json::from_str(text).map_err(|e| format!("{src}: invalid JSON ({e})"))?;
        let obj = v
            .as_object()
            .ok_or_else(|| format!("{src}: expected object"))?;

        let feature_len = req_usize(src, obj, "feature_len")?;
        let encoding = match obj.get("encoding") {
            None | Some(serde_json::Value::Null) => EncodingVersion::V1,
            Some(v) => {
                let n = as_u8(v).ok_or_else(|| format!("{src}: bad field 'encoding'"))?;
                EncodingVersion::parse(n)
                    .ok_or_else(|| format!("{src}: bad field 'encoding' ({n})"))?
            }
        };
        let want_len = encoding.feature_len();
        if feature_len != want_len {
            return Err(format!(
                "{src}: bad field 'feature_len' (encoding {} wants {}, got {})",
                encoding.as_u8(),
                want_len,
                feature_len
            ));
        }
        let arch = match req_str(src, obj, "arch")? {
            "linear" => NetArch::Linear,
            "mlp" => NetArch::Mlp,
            "residual" => NetArch::Residual,
            other => return Err(format!("{src}: bad field 'arch' ({other})")),
        };
        if encoding == EncodingVersion::V3 && arch == NetArch::Mlp {
            return Err(format!(
                "{src}: encoding 3 requires arch 'linear' or 'residual'"
            ));
        }
        if arch == NetArch::Residual && encoding != EncodingVersion::V3 {
            return Err(format!("{src}: arch 'residual' requires encoding 3"));
        }
        let feat_mean = req_f32_vec(src, obj, "feat_mean", feature_len)?;
        let feat_std = req_f32_vec(src, obj, "feat_std", feature_len)?;
        let unseen_zero = unseen_zero_mask(&feat_mean, &feat_std, feature_len);
        let vocab = req_u32_vec(src, obj, "vocab")?;
        if vocab.is_empty() || vocab[0] != 0 {
            return Err(format!("{src}: bad field 'vocab' (index 0 must be 0)"));
        }
        if !vocab.windows(2).all(|w| w[0] <= w[1]) {
            return Err(format!("{src}: bad field 'vocab' (must be ascending)"));
        }
        let vlen = vocab.len();
        let zones = req_zones(src, obj, encoding, feature_len)?;
        let scale = req_f32(src, obj, "scale")?;
        let n_zones = zones.len();

        let race = match obj.get("race") {
            None | Some(serde_json::Value::Null) => None,
            Some(_) if arch != NetArch::Linear => {
                return Err(format!("{src}: field 'race' requires arch 'linear'"));
            }
            Some(v) => Some(parse_race(src, v)?),
        };

        let (linear, mlp, residual_mlp) = match arch {
            NetArch::Linear => {
                let lin = obj
                    .get("linear")
                    .and_then(|x| x.as_object())
                    .ok_or_else(|| format!("{src}: missing field 'linear'"))?;
                let w = req_f32_vec(src, lin, "w", feature_len)?;
                let zone_w = req_f32_mat(src, lin, "zone_w", n_zones, vlen)?;
                if encoding == EncodingVersion::V3 {
                    for (row, zone) in zone_w.iter().zip(zones.iter()).skip(5) {
                        if row.first().copied().unwrap_or(0.0) != 0.0 {
                            return Err(format!(
                                "{src}: bad field 'zone_w' (index 0 must be 0 for zone '{}')",
                                zone.name
                            ));
                        }
                    }
                }
                let b = req_f32(src, lin, "b")?;
                (Some(Linear { w, zone_w, b }), None, None)
            }
            NetArch::Residual => {
                if obj.get("race").is_some() {
                    return Err(format!("{src}: field 'race' requires arch 'linear'"));
                }
                let lin = obj
                    .get("linear")
                    .and_then(|x| x.as_object())
                    .ok_or_else(|| format!("{src}: missing field 'linear'"))?;
                let w = req_f32_vec(src, lin, "w", feature_len)?;
                let zone_w = req_f32_mat(src, lin, "zone_w", n_zones, vlen)?;
                for (row, zone) in zone_w.iter().zip(zones.iter()).skip(5) {
                    if row.first().copied().unwrap_or(0.0) != 0.0 {
                        return Err(format!(
                            "{src}: bad field 'zone_w' (index 0 must be 0 for zone '{}')",
                            zone.name
                        ));
                    }
                }
                let b = req_f32(src, lin, "b")?;
                let mlp_obj = obj
                    .get("mlp")
                    .and_then(|x| x.as_object())
                    .ok_or_else(|| format!("{src}: missing field 'mlp'"))?;
                let res_mlp = parse_residual_mlp(
                    src,
                    mlp_obj,
                    feature_len,
                    n_zones,
                    vlen,
                    &feat_mean,
                    &feat_std,
                )?;
                (Some(Linear { w, zone_w, b }), None, Some(res_mlp))
            }
            NetArch::Mlp => {
                if obj.get("race").is_some() {
                    return Err(format!("{src}: field 'race' requires arch 'linear'"));
                }
                let mlp = obj
                    .get("mlp")
                    .and_then(|x| x.as_object())
                    .ok_or_else(|| format!("{src}: missing field 'mlp'"))?;
                let emb = req_f32_mat(src, mlp, "emb", vlen, 0)?;
                let emb_dim = emb.first().map(|r| r.len()).unwrap_or(0);
                if emb_dim == 0 {
                    return Err(format!("{src}: bad field 'emb'"));
                }
                let in_dim = feature_len + 5 * emb_dim;
                let w1 = req_f32_mat(src, mlp, "w1", 0, in_dim)?;
                if w1.is_empty() {
                    return Err(format!("{src}: bad field 'w1'"));
                }
                let hidden = w1.len();
                let b1 = req_f32_vec(src, mlp, "b1", hidden)?;
                let w2 = req_f32_vec(src, mlp, "w2", hidden)?;
                let b2 = req_f32(src, mlp, "b2")?;
                (
                    None,
                    Some(Mlp {
                        emb,
                        w1,
                        b1,
                        w2,
                        b2,
                    }),
                    None,
                )
            }
        };

        let mut vocab_index = std::collections::HashMap::default();
        for &id in &vocab {
            vocab_index
                .entry(id)
                .or_insert_with(|| vocab.binary_search(&id).expect("id is in vocab"));
        }
        let zero_x = |clip: f32| -> Vec<f32> {
            (0..feature_len)
                .map(|i| std_value(0.0, &feat_mean, &feat_std, i, clip))
                .collect()
        };
        let zero_x_clip0 = zero_x(0.0);
        let zero_x_clip5 = zero_x(5.0);
        let fast = match (&linear, &residual_mlp) {
            (Some(lin), Some(m)) => {
                let (hidden, vlen, nz) = (m.hidden, vocab.len(), zones.len());
                let n = feature_len + nz * vlen;
                let mut w = vec![0.0f32; n];
                let mut cols = vec![0.0f32; n * hidden];
                w[..feature_len].copy_from_slice(&lin.w[..feature_len]);
                cols[..feature_len * hidden].copy_from_slice(&m.w1_feat_col);
                let mut lin0 = [lin.b as f64; 2];
                for i in 0..feature_len {
                    lin0[0] += lin.w[i] as f64 * m.x0_clip0[i] as f64;
                    lin0[1] += lin.w[i] as f64 * m.x0_clip5[i] as f64;
                }
                let mut a0 = [
                    m.a0_clip0.iter().map(|v| *v as f64).collect::<Vec<f64>>(),
                    m.a0_clip5.iter().map(|v| *v as f64).collect::<Vec<f64>>(),
                ];
                for z in 0..nz {
                    let row = |idx: usize, k: usize| -> f64 {
                        (0..m.emb_dim)
                            .map(|e| {
                                m.emb[z][idx][e] as f64
                                    * m.w1_zone_col[(z * m.emb_dim + e) * hidden + k] as f64
                            })
                            .sum()
                    };
                    let slots = if zones[z].hist_offset.is_none() {
                        zones[z].count as f64
                    } else {
                        0.0
                    };
                    let empty = slots > 0.0;
                    for idx in 0..vlen {
                        let c = feature_len + z * vlen + idx;
                        w[c] = (lin.zone_w[z][idx] as f64
                            - if empty { lin.zone_w[z][0] as f64 } else { 0.0 })
                            as f32;
                        for k in 0..hidden {
                            cols[c * hidden + k] =
                                (row(idx, k) - if empty { row(0, k) } else { 0.0 }) as f32;
                        }
                    }
                    if empty {
                        for b in 0..2 {
                            lin0[b] += slots * lin.zone_w[z][0] as f64;
                            for (k, v) in a0[b].iter_mut().enumerate() {
                                *v += slots * row(0, k);
                            }
                        }
                    }
                }
                static UID: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
                let mut feat_zone = vec![255u8; feature_len];
                let mut id_zone = vec![255u8; crate::encode::IDS_LEN_V3];
                for (z, zone) in zones.iter().enumerate() {
                    for slot in 0..zone.count {
                        match zone.hist_index(slot) {
                            Some(i) if i < feat_zone.len() => feat_zone[i] = z as u8,
                            Some(_) => {}
                            None => {
                                let pos = zone.id_offset + slot;
                                if pos < id_zone.len() {
                                    id_zone[pos] = z as u8;
                                }
                            }
                        }
                    }
                }
                Some(FastResidual {
                    uid: UID.fetch_add(1, std::sync::atomic::Ordering::Relaxed),
                    feat_zone,
                    id_zone,
                    hidden,
                    vlen,
                    lin0: [lin0[0] as f32, lin0[1] as f32],
                    a0: a0.map(|v| v.into_iter().map(|x| x as f32).collect()),
                    w,
                    cols,
                })
            }
            _ => None,
        };
        Ok(Arc::new(ValueNet {
            arch,
            feature_len,
            encoding,
            feat_mean,
            feat_std,
            unseen_zero,
            vocab,
            vocab_index,
            zero_x_clip0,
            zero_x_clip5,
            fast,
            zones,
            scale,
            linear,
            mlp,
            residual_mlp,
            race,
            path: src.to_string(),
        }))
    }

    fn race_linear(&self, obs: &Observation, clip: f32) -> f32 {
        let Some(race) = self.race.as_ref() else {
            return 0.0;
        };
        let r = race_features(&obs.features);
        let mut s = 0.0f32;
        for (j, rv) in r.iter().enumerate() {
            let x = (*rv - race.mean[j]) / race.std[j];
            let x = if clip > 0.0 { x.clamp(-clip, clip) } else { x };
            s += race.w[j] * x;
        }
        s
    }

    /// `self.vocab.binary_search(&id).unwrap_or(0)`, by table: the same index for every id.
    #[inline]
    fn id_index(&self, id: u32) -> usize {
        self.vocab_index.get(&id).copied().unwrap_or(0)
    }

    fn slot_count(&self, obs: &Observation, zone: &ZoneSpec, slot: usize) -> f32 {
        match zone.hist_index(slot) {
            Some(i) => obs.features.get(i).copied().unwrap_or(0.0),
            None => 1.0,
        }
    }

    fn zone_linear(&self, obs: &Observation, zone_w: &[Vec<f32>]) -> f32 {
        let mut extra = 0.0f32;
        for (z, zone) in self.zones.iter().enumerate() {
            let table = &zone_w[z];
            for slot in 0..zone.count {
                let count = self.slot_count(obs, zone, slot);
                if zone.hist_offset.is_some() && count == 0.0 {
                    continue;
                }
                let id = obs.ids.get(zone.id_offset + slot).copied().unwrap_or(0);
                let idx = self.id_index(id);
                extra += count * table.get(idx).copied().unwrap_or(0.0);
            }
        }
        extra
    }

    fn zone_embs(&self, obs: &Observation, emb: &[Vec<f32>], emb_dim: usize) -> Vec<f32> {
        let mut out = vec![0.0f32; 5 * emb_dim];
        for (z, zone) in self.zones.iter().enumerate() {
            let dest = z * emb_dim;
            for slot in 0..zone.count {
                let id = obs.ids.get(zone.id_offset + slot).copied().unwrap_or(0);
                let idx = self.id_index(id);
                let count = self.slot_count(obs, zone, slot);
                if let Some(row) = emb.get(idx) {
                    for e in 0..emb_dim {
                        out[dest + e] += count * row.get(e).copied().unwrap_or(0.0);
                    }
                }
            }
        }
        out
    }

    fn zone_embs_per_zone(
        &self,
        obs: &Observation,
        emb: &[Vec<Vec<f32>>],
        emb_dim: usize,
    ) -> Vec<f32> {
        let n_zones = emb.len();
        let mut out = vec![0.0f32; n_zones * emb_dim];
        for (z, zone) in self.zones.iter().enumerate() {
            let table = &emb[z];
            let dest = z * emb_dim;
            for slot in 0..zone.count {
                let id = obs.ids.get(zone.id_offset + slot).copied().unwrap_or(0);
                let idx = self.id_index(id);
                let count = self.slot_count(obs, zone, slot);
                if zone.hist_offset.is_some() && count == 0.0 {
                    continue;
                }
                if let Some(row) = table.get(idx) {
                    for e in 0..emb_dim {
                        out[dest + e] += count * row.get(e).copied().unwrap_or(0.0);
                    }
                }
            }
        }
        out
    }

    fn linear_pre(&self, x: &[f32], obs: &Observation) -> f32 {
        let lin = self.linear.as_ref().expect("linear weights");
        lin.b
            + lin
                .w
                .iter()
                .zip(x.iter())
                .map(|(wi, xi)| wi * xi)
                .sum::<f32>()
            + self.zone_linear(obs, &lin.zone_w)
    }

    fn residual_mlp_dense(&self, mlp: &ResidualMlp, x: &[f32], obs: &Observation) -> f32 {
        let z = self.zone_embs_per_zone(obs, &mlp.emb, mlp.emb_dim);
        let feat_off = self.feature_len;
        let h: Vec<f32> = mlp
            .w1
            .iter()
            .enumerate()
            .map(|(hi, row)| {
                let mut acc = mlp.b1.get(hi).copied().unwrap_or(0.0);
                for (wi, xi) in row.iter().zip(x.iter()) {
                    acc += wi * xi;
                }
                let extra = row.get(feat_off..).unwrap_or(&[]);
                for (wi, zi) in extra.iter().zip(z.iter()) {
                    acc += wi * zi;
                }
                acc.max(0.0)
            })
            .collect();
        mlp.b2
            + mlp
                .w2
                .iter()
                .zip(h.iter())
                .map(|(wi, hi)| wi * hi)
                .sum::<f32>()
    }

    #[inline]
    fn add_scaled_col(h: &mut [f32], scale: f32, col: &[f32]) {
        arena_simd::add_scaled_col(h, scale, col);
    }

    /// Fused linear + MLP residual pre-activation for `clip` 0 and 5 (no per-call heap).
    fn residual_pre_sparse(&self, x: &[f32], obs: &Observation, clip: f32) -> f32 {
        let lin = self.linear.as_ref().expect("linear weights");
        let mlp = self.residual_mlp.as_ref().expect("residual mlp");
        let (x0, a0) = if clip == 0.0 {
            (&mlp.x0_clip0, &mlp.a0_clip0)
        } else {
            (&mlp.x0_clip5, &mlp.a0_clip5)
        };
        let hidden = mlp.hidden;
        let feat_len = self.feature_len;
        let emb_dim = mlp.emb_dim;
        let n_zone_emb = self.zones.len() * emb_dim;

        let mut pre = lin.b
            + lin
                .w
                .iter()
                .zip(x.iter())
                .map(|(wi, xi)| *wi * *xi)
                .sum::<f32>();

        let mut h_stack = [0.0f32; RESIDUAL_HIDDEN_STACK];
        let mut h_vec: Vec<f32>;
        let h: &mut [f32] = if hidden <= RESIDUAL_HIDDEN_STACK {
            let h = &mut h_stack[..hidden];
            h.copy_from_slice(a0);
            h
        } else {
            h_vec = a0.to_vec();
            &mut h_vec
        };

        for i in 0..feat_len {
            let f = obs.features.get(i).copied().unwrap_or(0.0);
            if f == 0.0 {
                continue;
            }
            let d = x[i] - x0[i];
            if d == 0.0 {
                continue;
            }
            let col = &mlp.w1_feat_col[i * hidden..(i + 1) * hidden];
            Self::add_scaled_col(h, d, col);
        }

        let mut e_stack = [0.0f32; RESIDUAL_ZONE_EMB_STACK];
        let mut e_vec: Vec<f32>;
        let e: &mut [f32] = if n_zone_emb <= RESIDUAL_ZONE_EMB_STACK {
            let e = &mut e_stack[..n_zone_emb];
            e.fill(0.0);
            e
        } else {
            e_vec = vec![0.0; n_zone_emb];
            &mut e_vec
        };
        for (z, zone) in self.zones.iter().enumerate() {
            let zone_w_row = &lin.zone_w[z];
            let emb_table = &mlp.emb[z];
            let dest = z * emb_dim;
            for slot in 0..zone.count {
                let count = self.slot_count(obs, zone, slot);
                if zone.hist_offset.is_some() && count == 0.0 {
                    continue;
                }
                let id = obs.ids.get(zone.id_offset + slot).copied().unwrap_or(0);
                let idx = self.id_index(id);
                pre += count * zone_w_row.get(idx).copied().unwrap_or(0.0);
                if let Some(row) = emb_table.get(idx) {
                    for e_i in 0..emb_dim {
                        e[dest + e_i] += count * row.get(e_i).copied().unwrap_or(0.0);
                    }
                }
            }
        }

        for (j, ej) in e.iter().enumerate() {
            if *ej == 0.0 {
                continue;
            }
            let col = &mlp.w1_zone_col[j * hidden..(j + 1) * hidden];
            Self::add_scaled_col(h, *ej, col);
        }

        let mlp_add = mlp.b2
            + h.iter()
                .zip(mlp.w2.iter())
                .map(|(hk, wk)| wk * hk.max(0.0))
                .sum::<f32>();
        pre + mlp_add
    }

    /// [`residual_pre_sparse`] after standardizing onto the stack (no heap).
    fn residual_pre_from_obs(&self, obs: &Observation, clip: f32) -> f32 {
        const MAX_FEAT: usize = 1024;
        let feat_len = self.feature_len;
        debug_assert!(feat_len <= MAX_FEAT);
        let mut x_stack = [0.0f32; MAX_FEAT];
        let x = &mut x_stack[..feat_len];
        let zero_x: Option<&[f32]> = if clip == 0.0 {
            Some(&self.zero_x_clip0)
        } else if clip == 5.0 {
            Some(&self.zero_x_clip5)
        } else {
            None
        };
        for i in 0..feat_len {
            let f = obs.features.get(i).copied().unwrap_or(0.0);
            x[i] = match zero_x {
                Some(z) if f.to_bits() == 0 => z[i],
                _ => self.std_feature(f, i, clip),
            };
        }
        self.residual_pre_sparse(x, obs, clip)
    }

    /// `value_clipped(encode_with_vocab(state, me, vocab, V3, db), clip)` without the dense vectors. `None` when this
    /// net has no such route.
    pub fn value_state(
        &self,
        state: &crate::state::State,
        me: crate::ids::PlayerId,
        vocab: &[crate::card::CardId],
        db: &crate::db::CardDb,
        clip: f32,
    ) -> Option<f32> {
        self.value_state_flags::<0>(state, me, vocab, db, clip)
    }

    /// Test-only [`value_state`] with encode sabotage flags. Compiles to a distinct instance per flag.
    #[doc(hidden)]
    pub fn value_state_sabotage(
        &self,
        state: &crate::state::State,
        me: crate::ids::PlayerId,
        vocab: &[crate::card::CardId],
        db: &crate::db::CardDb,
        clip: f32,
        flags: u8,
    ) -> Option<f32> {
        match flags {
            0 => self.value_state_flags::<0>(state, me, vocab, db, clip),
            SABOTAGE_SKIP_AMULET => {
                self.value_state_flags::<SABOTAGE_SKIP_AMULET>(state, me, vocab, db, clip)
            }
            SABOTAGE_EMPTY_OCCUPIED => {
                self.value_state_flags::<SABOTAGE_EMPTY_OCCUPIED>(state, me, vocab, db, clip)
            }
            SABOTAGE_NO_REBUILD => {
                self.value_state_flags::<SABOTAGE_NO_REBUILD>(state, me, vocab, db, clip)
            }
            other => panic!("unknown encode sabotage {other}"),
        }
    }

    fn residual_ready(&self, clip: f32) -> bool {
        let Some(f) = self.fast.as_ref() else {
            return false;
        };
        self.race.is_none()
            && self.encoding == EncodingVersion::V3
            && f.hidden <= RESIDUAL_HIDDEN_STACK
            && (clip == 0.0 || clip == 5.0)
    }

    /// Forward on `s.obs` (already encoded, table already bound).
    fn residual_from_scratch(&self, s: &mut EvalScratch, clip: f32) -> f32 {
        let f = self.fast.as_ref().expect("fast residual");
        let which = usize::from(clip != 0.0);
        let x0 = if which == 0 {
            &self.zero_x_clip0
        } else {
            &self.zero_x_clip5
        };
        let none = self.id_index(0) as u16;
        let m = match s.maps.iter().position(|m| m.0 == f.uid) {
            Some(m) => m,
            None => {
                let mut idx = vec![none; IDS_LEN_V3];
                for (i, id) in s.table.vocab().iter().enumerate() {
                    let k = self.id_index(id.0) as u16;
                    idx[IDS_OWN_DECK + i] = k;
                    idx[IDS_OPP_POOL + i] = k;
                }
                s.maps.push((f.uid, idx));
                s.maps.len() - 1
            }
        };
        let idx = &mut s.maps[m].1;
        let items = &mut s.items;
        items.clear();
        let mut pre = f.lin0[which];
        for &(pos, id) in &s.obs.ids {
            let k = self.id_index(id);
            idx[pos as usize] = k as u16;
        }
        for &(pos, _) in &s.obs.ids {
            let z = f.id_zone[pos as usize];
            if z != 255 {
                let k = idx[pos as usize] as usize;
                let c = self.feature_len + z as usize * f.vlen + k;
                pre += f.w[c];
                items.push((c as u32, 1.0));
            }
        }
        for &(i, v) in &s.obs.feats {
            let i = i as usize;
            let d = self.std_feature(v, i, clip) - x0[i];
            pre += f.w[i] * d;
            items.push((i as u32, d));
            let z = f.feat_zone[i];
            if z != 255 {
                let zone = &self.zones[z as usize];
                let slot = zone.slot_of_feat(i);
                let k = idx[zone.id_offset + slot] as usize;
                let c = self.feature_len + z as usize * f.vlen + k;
                pre += f.w[c] * v;
                items.push((c as u32, v));
            }
        }
        for &(pos, _) in &s.obs.ids {
            idx[pos as usize] = none;
        }
        let mut h_stack = [0.0f32; RESIDUAL_HIDDEN_STACK];
        let h = &mut h_stack[..f.hidden];
        h.copy_from_slice(&f.a0[which]);
        arena_simd::accumulate(h, items, &f.cols);
        let mlp = self.residual_mlp.as_ref().expect("residual mlp");
        let pre = pre
            + mlp.b2
            + h.iter()
                .zip(mlp.w2.iter())
                .map(|(hk, wk)| wk * hk.max(0.0))
                .sum::<f32>();
        self.scale * pre.tanh()
    }

    fn value_state_flags<const FLAGS: u8>(
        &self,
        state: &crate::state::State,
        me: crate::ids::PlayerId,
        vocab: &[crate::card::CardId],
        db: &crate::db::CardDb,
        clip: f32,
    ) -> Option<f32> {
        if !self.residual_ready(clip) {
            return None;
        }
        Some(SCRATCH.with(|s| {
            let mut slot = s.borrow_mut();
            let s = slot.get_or_insert_with(eval_scratch);
            if s.table.bind_flags::<FLAGS>(vocab) {
                s.maps.clear();
            }
            encode_sparse_flags::<FLAGS>(state, me, &s.table, db, &mut s.obs);
            self.residual_from_scratch(s, clip)
        }))
    }

    /// Two residual nets on one sparse encoding of `state` (same `me` / vocab).
    pub fn value_state_pair(
        a: &ValueNet,
        b: &ValueNet,
        state: &crate::state::State,
        me: crate::ids::PlayerId,
        vocab: &[crate::card::CardId],
        db: &crate::db::CardDb,
        clip: f32,
    ) -> Option<(f32, f32)> {
        if !a.residual_ready(clip) || !b.residual_ready(clip) {
            return None;
        }
        Some(SCRATCH.with(|s| {
            let mut slot = s.borrow_mut();
            let s = slot.get_or_insert_with(eval_scratch);
            if s.table.bind(vocab) {
                s.maps.clear();
            }
            encode_sparse_flags::<0>(state, me, &s.table, db, &mut s.obs);
            let va = a.residual_from_scratch(s, clip);
            let vb = b.residual_from_scratch(s, clip);
            (va, vb)
        }))
    }

    /// [`residual_pre_sparse`] summed over the non-zero inputs only. Occupancy columns first (id-slot order), then
    /// features, so the same observation yields the same bits as [`value_state`].
    fn residual_pre_fast(&self, f: &FastResidual, obs: &Observation, clip: f32) -> f32 {
        let which = usize::from(clip != 0.0);
        let x0 = &if which == 0 {
            &self.zero_x_clip0
        } else {
            &self.zero_x_clip5
        }[..self.feature_len];
        let feats = &obs.features[..self.feature_len];
        let mut items: Vec<(u32, f32)> = Vec::with_capacity(256);
        let mut pre = f.lin0[which];
        let id_len = f.id_zone.len().min(obs.ids.len());
        for pos in 0..id_len {
            let z = f.id_zone[pos];
            if z == 255 {
                continue;
            }
            let id = obs.ids[pos];
            if id == 0 {
                continue;
            }
            let c = self.feature_len + z as usize * f.vlen + self.id_index(id);
            pre += f.w[c];
            items.push((c as u32, 1.0));
        }
        for (i, &v) in feats.iter().enumerate() {
            if v == 0.0 {
                continue;
            }
            let d = self.std_feature(v, i, clip) - x0[i];
            pre += f.w[i] * d;
            items.push((i as u32, d));
            let z = f.feat_zone[i];
            if z != 255 {
                let zone = &self.zones[z as usize];
                let slot = zone.slot_of_feat(i);
                let id = obs.ids.get(zone.id_offset + slot).copied().unwrap_or(0);
                let c = self.feature_len + z as usize * f.vlen + self.id_index(id);
                pre += f.w[c] * v;
                items.push((c as u32, v));
            }
        }
        let mut h_stack = [0.0f32; RESIDUAL_HIDDEN_STACK];
        let h = &mut h_stack[..f.hidden];
        h.copy_from_slice(&f.a0[which]);
        arena_simd::accumulate(h, &items, &f.cols);
        let mlp = self.residual_mlp.as_ref().expect("residual mlp");
        pre + mlp.b2
            + h.iter()
                .zip(mlp.w2.iter())
                .map(|(hk, wk)| wk * hk.max(0.0))
                .sum::<f32>()
    }

    fn standardize(&self, obs: &Observation, clip: f32) -> Vec<f32> {
        (0..self.feature_len)
            .map(|i| {
                let f = obs.features.get(i).copied().unwrap_or(0.0);
                self.std_feature(f, i, clip)
            })
            .collect()
    }

    /// Standardize feature `i`. Inputs the training data never activated
    /// (`unseen_zero`) count as 0.
    #[inline]
    fn std_feature(&self, f: f32, i: usize, clip: f32) -> f32 {
        let f = if self.unseen_zero.get(i).copied().unwrap_or(false) {
            0.0
        } else {
            f
        };
        std_value(f, &self.feat_mean, &self.feat_std, i, clip)
    }

    /// `scale × tanh(pre-activation)` on the standardized observation.
    pub fn value(&self, obs: &Observation) -> f32 {
        if let Some(f) = &self.fast {
            if f.hidden <= RESIDUAL_HIDDEN_STACK {
                let pre = self.residual_pre_fast(f, obs, 0.0) + self.race_linear(obs, 0.0);
                return self.scale * pre.tanh();
            }
        }
        if self.arch == NetArch::Residual {
            let pre = self.residual_pre_from_obs(obs, 0.0) + self.race_linear(obs, 0.0);
            return self.scale * pre.tanh();
        }
        let x: Vec<f32> = (0..self.feature_len)
            .map(|i| {
                let f = obs.features.get(i).copied().unwrap_or(0.0);
                self.std_feature(f, i, 0.0)
            })
            .collect();
        self.forward(&x, obs, 0.0)
    }

    /// Like [`value`], but clamps each standardised input to `[-clip, clip]`
    /// before the forward pass when `clip > 0`.
    pub fn value_clipped(&self, obs: &Observation, clip: f32) -> f32 {
        if self.arch == NetArch::Linear {
            // The same arithmetic as `standardize` + `forward` (Linear), in the same order, without the
            // standardized vector.
            let pre = self.linear_pre_fused(obs, clip) + self.race_linear(obs, clip);
            return self.scale * pre.tanh();
        }
        if let Some(f) = &self.fast {
            if (clip == 0.0 || clip == 5.0) && f.hidden <= RESIDUAL_HIDDEN_STACK {
                let pre = self.residual_pre_fast(f, obs, clip) + self.race_linear(obs, clip);
                return self.scale * pre.tanh();
            }
        }
        if self.arch == NetArch::Residual && (clip == 0.0 || clip == 5.0) {
            let pre = self.residual_pre_from_obs(obs, clip) + self.race_linear(obs, clip);
            return self.scale * pre.tanh();
        }
        let x = self.standardize(obs, clip);
        self.forward(&x, obs, clip)
    }

    /// [`linear_pre`] on the standardized observation, computed term by term in the same order. A feature that is
    /// exactly `+0.0` takes its precomputed standardized value (the same bits `standardize` computes for it).
    fn linear_pre_fused(&self, obs: &Observation, clip: f32) -> f32 {
        let lin = self.linear.as_ref().expect("linear weights");
        let n = lin.w.len().min(self.feature_len);
        let zero_x: Option<&[f32]> = if clip == 0.0 {
            Some(&self.zero_x_clip0)
        } else if clip == 5.0 {
            Some(&self.zero_x_clip5)
        } else {
            None
        };
        lin.b
            + lin.w[..n]
                .iter()
                .enumerate()
                .map(|(i, wi)| {
                    let f = obs.features.get(i).copied().unwrap_or(0.0);
                    let x = match zero_x {
                        Some(z) if f.to_bits() == 0 => z[i],
                        _ => self.std_feature(f, i, clip),
                    };
                    wi * x
                })
                .sum::<f32>()
            + self.zone_linear(obs, &lin.zone_w)
    }

    /// Dense fused residual (`residual_pre_from_obs`). Bit-identical to [`value_standardize_forward`] at clip 0 and 5.
    #[doc(hidden)]
    pub fn value_clipped_fused(&self, obs: &Observation, clip: f32) -> f32 {
        let pre = self.residual_pre_from_obs(obs, clip) + self.race_linear(obs, clip);
        self.scale * pre.tanh()
    }

    /// `forward(standardize(obs, clip), …)` — reference path for [`value_clipped`].
    #[doc(hidden)]
    pub fn value_standardize_forward(&self, obs: &Observation, clip: f32) -> f32 {
        let x = self.standardize(obs, clip);
        self.forward(&x, obs, clip)
    }

    /// `vocab_index` vs `vocab.binary_search` (missing ids → 0).
    #[doc(hidden)]
    pub fn vocab_id_index(&self, id: u32) -> usize {
        self.id_index(id)
    }

    #[doc(hidden)]
    pub fn vocab_ids(&self) -> &[u32] {
        &self.vocab
    }

    /// Dense residual forward for tests (sparse path must match for `clip` 0 and 5).
    #[doc(hidden)]
    pub fn value_residual_dense(&self, obs: &Observation, clip: f32) -> f32 {
        assert_eq!(self.arch, NetArch::Residual);
        let x = self.standardize(obs, clip);
        let mlp = self.residual_mlp.as_ref().expect("residual mlp");
        let pre = self.linear_pre(&x, obs) + self.residual_mlp_dense(mlp, &x, obs);
        self.scale * pre.tanh()
    }

    #[doc(hidden)]
    pub fn zone_count(&self) -> usize {
        self.zones.len()
    }

    #[doc(hidden)]
    pub fn scale(&self) -> f32 {
        self.scale
    }

    fn forward(&self, x: &[f32], obs: &Observation, clip: f32) -> f32 {
        let pre = match self.arch {
            NetArch::Linear => self.linear_pre(x, obs),
            NetArch::Mlp => {
                let mlp = self.mlp.as_ref().expect("mlp weights");
                let emb_dim = mlp.emb.first().map(|r| r.len()).unwrap_or(0);
                let z = self.zone_embs(obs, &mlp.emb, emb_dim);
                let h: Vec<f32> = mlp
                    .w1
                    .iter()
                    .enumerate()
                    .map(|(hi, row)| {
                        let mut acc = mlp.b1.get(hi).copied().unwrap_or(0.0);
                        for (wi, xi) in row.iter().zip(x.iter()) {
                            acc += wi * xi;
                        }
                        let extra = row.get(self.feature_len..).unwrap_or(&[]);
                        for (wi, zi) in extra.iter().zip(z.iter()) {
                            acc += wi * zi;
                        }
                        acc.max(0.0)
                    })
                    .collect();
                mlp.b2
                    + mlp
                        .w2
                        .iter()
                        .zip(h.iter())
                        .map(|(wi, hi)| wi * hi)
                        .sum::<f32>()
            }
            NetArch::Residual => {
                if clip == 0.0 || clip == 5.0 {
                    self.residual_pre_sparse(x, obs, clip)
                } else {
                    let mlp = self.residual_mlp.as_ref().expect("residual mlp");
                    self.linear_pre(x, obs) + self.residual_mlp_dense(mlp, x, obs)
                }
            }
        } + self.race_linear(obs, clip);
        self.scale * pre.tanh()
    }
}

const BOARD_ONCE_USED: usize = 16;
const BOARD_SEQUENCE_INDEX: usize = 17;
const BOARD_BOUND: usize = 18;
const OWN_BOARD: usize = 153;
const OPP_BOARD: usize = 253;
const OWN_HAND_ONCE_USED: usize = 144;
const UNSEEN_STD_FLOOR: f32 = 0.001;

fn is_never_seen_input_index(i: usize) -> bool {
    if (OWN_HAND_ONCE_USED..OWN_HAND_ONCE_USED + HAND_LIMIT).contains(&i) {
        return true;
    }
    for base in [OWN_BOARD, OPP_BOARD] {
        if i < base {
            continue;
        }
        let rel = i - base;
        if rel >= FIELD_SIZE * BOARD_WIDTH {
            continue;
        }
        let slot_off = rel % BOARD_WIDTH;
        if slot_off == BOARD_ONCE_USED
            || slot_off == BOARD_SEQUENCE_INDEX
            || slot_off == BOARD_BOUND
        {
            return true;
        }
    }
    false
}

fn unseen_zero_mask(feat_mean: &[f32], feat_std: &[f32], feature_len: usize) -> Vec<bool> {
    (0..feature_len)
        .map(|i| {
            is_never_seen_input_index(i)
                && feat_mean.get(i).copied() == Some(0.0)
                && feat_std
                    .get(i)
                    .copied()
                    .is_some_and(|s| s <= UNSEEN_STD_FLOOR)
        })
        .collect()
}

/// Feature `i` with value `f`, standardized exactly as [`ValueNet::standardize`] does it.
#[inline]
fn std_value(f: f32, feat_mean: &[f32], feat_std: &[f32], i: usize, clip: f32) -> f32 {
    let mean = feat_mean.get(i).copied().unwrap_or(0.0);
    let std = feat_std.get(i).copied().unwrap_or(1.0);
    let x = (f - mean) / std;
    if clip > 0.0 {
        x.clamp(-clip, clip)
    } else {
        x
    }
}

fn std_zero_feature(mean: f32, std: f32, clip: f32) -> f32 {
    let x = -mean / std;
    if clip > 0.0 {
        x.clamp(-clip, clip)
    } else {
        x
    }
}

fn parse_residual_mlp(
    src: &str,
    mlp: &serde_json::Map<String, serde_json::Value>,
    feature_len: usize,
    n_zones: usize,
    vlen: usize,
    feat_mean: &[f32],
    feat_std: &[f32],
) -> Result<ResidualMlp, String> {
    let emb = req_emb_per_zone(src, mlp, "emb", n_zones, vlen)?;
    let emb_dim = emb
        .first()
        .and_then(|t| t.first())
        .map(|r| r.len())
        .unwrap_or(0);
    if emb_dim == 0 {
        return Err(format!("{src}: bad field 'emb'"));
    }
    let zone_inputs = n_zones * emb_dim;
    if zone_inputs > RESIDUAL_ZONE_EMB_STACK {
        return Err(format!(
            "{src}: bad field 'emb' (embedding width {zone_inputs}, max {RESIDUAL_ZONE_EMB_STACK})"
        ));
    }
    let in_dim = feature_len + zone_inputs;
    let w1 = req_f32_mat(src, mlp, "w1", 0, in_dim)?;
    if w1.is_empty() {
        return Err(format!("{src}: bad field 'w1'"));
    }
    let hidden = w1.len();
    if hidden == 0 {
        return Err(format!("{src}: bad field 'w1'"));
    }
    if hidden > RESIDUAL_HIDDEN_STACK {
        return Err(format!(
            "{src}: bad field 'w1' (hidden {hidden}, max {RESIDUAL_HIDDEN_STACK})"
        ));
    }
    let b1 = req_f32_vec(src, mlp, "b1", hidden)?;
    let w2 = req_f32_vec(src, mlp, "w2", hidden)?;
    let b2 = req_f32(src, mlp, "b2")?;
    for (field, vals) in [("b1", &b1), ("w2", &w2)] {
        for (i, v) in vals.iter().enumerate() {
            if !v.is_finite() {
                return Err(format!("{src}: bad field '{field}' (index {i})"));
            }
        }
    }
    if !b2.is_finite() {
        return Err(format!("{src}: bad field 'b2'"));
    }
    for table in &emb {
        for row in table {
            for (i, v) in row.iter().enumerate() {
                if !v.is_finite() {
                    return Err(format!("{src}: bad field 'emb' (index {i})"));
                }
            }
        }
    }
    for row in &w1 {
        for (i, v) in row.iter().enumerate() {
            if !v.is_finite() {
                return Err(format!("{src}: bad field 'w1' (index {i})"));
            }
        }
    }

    let x0_clip0: Vec<f32> = feat_mean
        .iter()
        .zip(feat_std.iter())
        .map(|(m, s)| std_zero_feature(*m, *s, 0.0))
        .collect();
    let x0_clip5: Vec<f32> = feat_mean
        .iter()
        .zip(feat_std.iter())
        .map(|(m, s)| std_zero_feature(*m, *s, 5.0))
        .collect();
    let mut a0_clip0 = vec![0.0f32; hidden];
    let mut a0_clip5 = vec![0.0f32; hidden];
    let mut w1_feat_col = vec![0.0f32; feature_len * hidden];
    for (k, row) in w1.iter().enumerate() {
        let mut z0 = b1[k] as f64;
        let mut z5 = b1[k] as f64;
        for i in 0..feature_len {
            let wi = row[i];
            w1_feat_col[i * hidden + k] = wi;
            z0 += (wi as f64) * (x0_clip0[i] as f64);
            z5 += (wi as f64) * (x0_clip5[i] as f64);
        }
        a0_clip0[k] = z0 as f32;
        a0_clip5[k] = z5 as f32;
    }

    let zone_in = n_zones * emb_dim;
    let mut w1_zone_col = vec![0.0f32; zone_in * hidden];
    for (k, row) in w1.iter().enumerate() {
        for j in 0..zone_in {
            w1_zone_col[j * hidden + k] = row[feature_len + j];
        }
    }

    Ok(ResidualMlp {
        emb,
        emb_dim,
        hidden,
        w1,
        b1,
        w2,
        b2,
        x0_clip0,
        x0_clip5,
        a0_clip0,
        a0_clip5,
        w1_feat_col,
        w1_zone_col,
    })
}

fn req_emb_per_zone(
    src: &str,
    obj: &serde_json::Map<String, serde_json::Value>,
    field: &str,
    n_zones: usize,
    vlen: usize,
) -> Result<Vec<Vec<Vec<f32>>>, String> {
    let arr = obj
        .get(field)
        .and_then(|v| v.as_array())
        .ok_or_else(|| format!("{src}: missing field '{field}'"))?;
    if arr.len() != n_zones {
        return Err(format!(
            "{src}: bad field '{field}' (rows {}, want {n_zones})",
            arr.len()
        ));
    }
    let mut out = Vec::with_capacity(n_zones);
    let mut emb_dim = 0usize;
    for table in arr {
        let mat = table
            .as_array()
            .ok_or_else(|| format!("{src}: bad field '{field}'"))?;
        if mat.len() != vlen {
            return Err(format!("{src}: bad field '{field}'"));
        }
        let mut rows = Vec::with_capacity(vlen);
        for row in mat {
            let r = row
                .as_array()
                .ok_or_else(|| format!("{src}: bad field '{field}'"))?;
            if emb_dim == 0 {
                emb_dim = r.len();
                if emb_dim == 0 {
                    return Err(format!("{src}: bad field '{field}'"));
                }
            } else if r.len() != emb_dim {
                return Err(format!("{src}: bad field '{field}'"));
            }
            let mut vals = Vec::with_capacity(r.len());
            for v in r {
                vals.push(as_f32(v).ok_or_else(|| format!("{src}: bad field '{field}'"))?);
            }
            rows.push(vals);
        }
        out.push(rows);
    }
    Ok(out)
}

fn parse_race(src: &str, v: &serde_json::Value) -> Result<Race, String> {
    let obj = v
        .as_object()
        .ok_or_else(|| format!("{src}: bad field 'race'"))?;
    let version = req_usize(src, obj, "version")?;
    if version != 1 {
        return Err(format!("{src}: bad field 'race.version' ({version})"));
    }
    let names = obj
        .get("names")
        .and_then(|x| x.as_array())
        .ok_or_else(|| format!("{src}: missing field 'race.names'"))?;
    if names.len() != RACE_LEN {
        return Err(format!(
            "{src}: bad field 'race.names' (len {}, want {RACE_LEN})",
            names.len()
        ));
    }
    for (i, n) in names.iter().enumerate() {
        let s = n
            .as_str()
            .ok_or_else(|| format!("{src}: bad field 'race.names'"))?;
        if s != RACE_NAMES[i] {
            return Err(format!("{src}: bad field 'race.names' (index {i})"));
        }
    }
    let mean = req_f32_vec(src, obj, "mean", RACE_LEN)?;
    let std = req_f32_vec(src, obj, "std", RACE_LEN)?;
    let w = req_f32_vec(src, obj, "w", RACE_LEN)?;
    for (i, s) in std.iter().enumerate() {
        if !s.is_finite() {
            return Err(format!("{src}: bad field 'race.std' (index {i})"));
        }
        if *s <= 0.0 {
            return Err(format!("{src}: bad field 'race.std' (index {i})"));
        }
    }
    for (field, vals) in [("mean", &mean), ("w", &w)] {
        for (i, v) in vals.iter().enumerate() {
            if !v.is_finite() {
                return Err(format!("{src}: bad field 'race.{field}' (index {i})"));
            }
        }
    }
    Ok(Race { mean, std, w })
}

fn req_str<'a>(
    src: &str,
    obj: &'a serde_json::Map<String, serde_json::Value>,
    field: &str,
) -> Result<&'a str, String> {
    obj.get(field)
        .and_then(|v| v.as_str())
        .ok_or_else(|| format!("{src}: missing field '{field}'"))
}

fn req_f32(
    src: &str,
    obj: &serde_json::Map<String, serde_json::Value>,
    field: &str,
) -> Result<f32, String> {
    let v = obj
        .get(field)
        .ok_or_else(|| format!("{src}: missing field '{field}'"))?;
    as_f32(v).ok_or_else(|| format!("{src}: bad field '{field}'"))
}

fn req_usize(
    src: &str,
    obj: &serde_json::Map<String, serde_json::Value>,
    field: &str,
) -> Result<usize, String> {
    let v = obj
        .get(field)
        .ok_or_else(|| format!("{src}: missing field '{field}'"))?;
    as_usize(v).ok_or_else(|| format!("{src}: bad field '{field}'"))
}

fn req_f32_vec(
    src: &str,
    obj: &serde_json::Map<String, serde_json::Value>,
    field: &str,
    want: usize,
) -> Result<Vec<f32>, String> {
    let arr = obj
        .get(field)
        .and_then(|v| v.as_array())
        .ok_or_else(|| format!("{src}: missing field '{field}'"))?;
    if want > 0 && arr.len() != want {
        return Err(format!(
            "{src}: bad field '{field}' (len {}, want {want})",
            arr.len()
        ));
    }
    arr.iter()
        .map(|v| as_f32(v).ok_or_else(|| format!("{src}: bad field '{field}'")))
        .collect()
}

fn req_u32_vec(
    src: &str,
    obj: &serde_json::Map<String, serde_json::Value>,
    field: &str,
) -> Result<Vec<u32>, String> {
    let arr = obj
        .get(field)
        .and_then(|v| v.as_array())
        .ok_or_else(|| format!("{src}: missing field '{field}'"))?;
    arr.iter()
        .map(|v| as_u32(v).ok_or_else(|| format!("{src}: bad field '{field}'")))
        .collect()
}

/// `rows == 0` accepts any non-zero row count; `cols == 0` accepts any
/// non-zero column count (taken from the first row).
fn req_f32_mat(
    src: &str,
    obj: &serde_json::Map<String, serde_json::Value>,
    field: &str,
    rows: usize,
    cols: usize,
) -> Result<Vec<Vec<f32>>, String> {
    let arr = obj
        .get(field)
        .and_then(|v| v.as_array())
        .ok_or_else(|| format!("{src}: missing field '{field}'"))?;
    if rows > 0 && arr.len() != rows {
        return Err(format!(
            "{src}: bad field '{field}' (rows {}, want {rows})",
            arr.len()
        ));
    }
    let mut out = Vec::with_capacity(arr.len());
    let mut expect_cols = cols;
    for row in arr {
        let r = row
            .as_array()
            .ok_or_else(|| format!("{src}: bad field '{field}'"))?;
        if expect_cols == 0 {
            expect_cols = r.len();
            if expect_cols == 0 {
                return Err(format!("{src}: bad field '{field}'"));
            }
        } else if r.len() != expect_cols {
            return Err(format!("{src}: bad field '{field}'"));
        }
        let mut vals = Vec::with_capacity(r.len());
        for v in r {
            vals.push(as_f32(v).ok_or_else(|| format!("{src}: bad field '{field}'"))?);
        }
        out.push(vals);
    }
    Ok(out)
}

fn expected_zone_specs(
    encoding: EncodingVersion,
) -> Vec<(&'static str, usize, usize, Option<usize>)> {
    let mut out = vec![
        ("own_hand", 0, 9, None),
        ("own_deck", 9, HIST_WIDTH, Some(353)),
        ("opp_board", 105, 5, None),
        ("own_board", 110, 5, None),
        ("opp_pool", 115, HIST_WIDTH, Some(449)),
    ];
    if encoding == EncodingVersion::V3 {
        out.extend([
            ("own_crests", 220, 5, None),
            ("opp_crests", 225, 5, None),
            ("own_amulet_soon", 110, 5, Some(567)),
            ("opp_amulet_soon", 105, 5, Some(572)),
            ("own_entered", 9, HIST_WIDTH, Some(577)),
            ("opp_entered", 115, HIST_WIDTH, Some(673)),
            ("own_cemetery", 9, HIST_WIDTH, Some(769)),
            ("opp_cemetery", 115, HIST_WIDTH, Some(865)),
        ]);
    }
    out
}

fn req_zones(
    src: &str,
    obj: &serde_json::Map<String, serde_json::Value>,
    encoding: EncodingVersion,
    feature_len: usize,
) -> Result<Vec<ZoneSpec>, String> {
    if encoding == EncodingVersion::V3 {
        req_zones_v3(src, obj, feature_len)
    } else {
        req_zones_legacy(src, obj, encoding, feature_len)
    }
}

fn req_zones_legacy(
    src: &str,
    obj: &serde_json::Map<String, serde_json::Value>,
    encoding: EncodingVersion,
    feature_len: usize,
) -> Result<Vec<ZoneSpec>, String> {
    let arr = obj
        .get("zones")
        .and_then(|v| v.as_array())
        .ok_or_else(|| format!("{src}: missing field 'zones'"))?;
    if arr.len() != 5 {
        return Err(format!("{src}: bad field 'zones' (want 5)"));
    }
    let ids_cap = encoding.ids_len();
    let mut out = Vec::with_capacity(5);
    for z in arr {
        let o = z
            .as_object()
            .ok_or_else(|| format!("{src}: bad field 'zones'"))?;
        let name = req_str(src, o, "name")?.to_string();
        let id_offset = req_usize(src, o, "id_offset")?;
        let count = req_usize(src, o, "count")?;
        let hist_offset = match o.get("hist_offset") {
            None | Some(serde_json::Value::Null) => None,
            Some(v) => Some(as_usize(v).ok_or_else(|| format!("{src}: bad field 'hist_offset'"))?),
        };
        let stride = parse_stride(src, o)?;
        if stride != 1 {
            return Err(format!("{src}: bad field 'stride'"));
        }
        if id_offset.saturating_add(count) > ids_cap {
            return Err(format!("{src}: bad field 'zones' (id range)"));
        }
        check_zone_ranges(
            src,
            id_offset,
            count,
            hist_offset,
            stride,
            ids_cap,
            feature_len,
        )?;
        out.push(ZoneSpec {
            name,
            id_offset,
            count,
            hist_offset,
            stride,
        });
    }
    Ok(out)
}

fn parse_stride(
    src: &str,
    o: &serde_json::Map<String, serde_json::Value>,
) -> Result<usize, String> {
    match o.get("stride") {
        None | Some(serde_json::Value::Null) => Ok(1),
        Some(v) => {
            let Some(n) = v.as_u64() else {
                return Err(format!("{src}: bad field 'stride'"));
            };
            if n < 1 {
                return Err(format!("{src}: bad field 'stride'"));
            }
            usize::try_from(n).map_err(|_| format!("{src}: bad field 'stride'"))
        }
    }
}

fn parse_zone_fields(
    src: &str,
    o: &serde_json::Map<String, serde_json::Value>,
) -> Result<(String, usize, usize, Option<usize>, usize), String> {
    let name = req_str(src, o, "name")?.to_string();
    let id_offset = req_usize(src, o, "id_offset")?;
    let count = req_usize(src, o, "count")?;
    let hist_offset = match o.get("hist_offset") {
        None | Some(serde_json::Value::Null) => None,
        Some(v) => Some(as_usize(v).ok_or_else(|| format!("{src}: bad field 'hist_offset'"))?),
    };
    let stride = parse_stride(src, o)?;
    Ok((name, id_offset, count, hist_offset, stride))
}

fn check_zone_ranges(
    src: &str,
    id_offset: usize,
    count: usize,
    hist_offset: Option<usize>,
    stride: usize,
    ids_cap: usize,
    feature_len: usize,
) -> Result<(), String> {
    if id_offset.saturating_add(count) > ids_cap {
        return Err(format!("{src}: bad field 'zones' (id range)"));
    }
    if let Some(h) = hist_offset {
        if count == 0 || stride < 1 {
            return Err(format!("{src}: bad field 'zones' (hist range)"));
        }
        let last = match (count - 1)
            .checked_mul(stride)
            .and_then(|d| h.checked_add(d))
        {
            Some(last) => last,
            None => return Err(format!("{src}: bad field 'zones' (hist range)")),
        };
        if last >= feature_len || count > HIST_WIDTH {
            return Err(format!("{src}: bad field 'zones' (hist range)"));
        }
    }
    Ok(())
}

fn req_zones_v3(
    src: &str,
    obj: &serde_json::Map<String, serde_json::Value>,
    feature_len: usize,
) -> Result<Vec<ZoneSpec>, String> {
    let expected = expected_zone_specs(EncodingVersion::V3);
    let arr = obj
        .get("zones")
        .and_then(|v| v.as_array())
        .ok_or_else(|| format!("{src}: missing field 'zones'"))?;
    if arr.len() < expected.len() {
        return Err(format!(
            "{src}: bad field 'zones' (want {})",
            expected.len()
        ));
    }
    let ids_cap = EncodingVersion::V3.ids_len();
    let mut out = Vec::with_capacity(arr.len());
    for (z, (exp_name, exp_id, exp_count, exp_hist)) in
        arr.iter().zip(expected.iter()).take(expected.len())
    {
        let o = z
            .as_object()
            .ok_or_else(|| format!("{src}: bad field 'zones'"))?;
        let (name, id_offset, count, hist_offset, stride) = parse_zone_fields(src, o)?;
        if name != *exp_name
            || id_offset != *exp_id
            || count != *exp_count
            || hist_offset != *exp_hist
        {
            return Err(format!("{src}: bad field 'zones'"));
        }
        if stride != 1 {
            return Err(format!("{src}: bad field 'stride'"));
        }
        check_zone_ranges(
            src,
            id_offset,
            count,
            hist_offset,
            stride,
            ids_cap,
            feature_len,
        )?;
        out.push(ZoneSpec {
            name,
            id_offset,
            count,
            hist_offset,
            stride,
        });
    }
    for z in arr.iter().skip(expected.len()) {
        let o = z
            .as_object()
            .ok_or_else(|| format!("{src}: bad field 'zones'"))?;
        let (name, id_offset, count, hist_offset, stride) = parse_zone_fields(src, o)?;
        if hist_offset.is_none() {
            return Err(format!("{src}: extra zone '{name}' needs hist_offset"));
        }
        check_zone_ranges(
            src,
            id_offset,
            count,
            hist_offset,
            stride,
            ids_cap,
            feature_len,
        )?;
        out.push(ZoneSpec {
            name,
            id_offset,
            count,
            hist_offset,
            stride,
        });
    }
    Ok(out)
}

fn as_f32(v: &serde_json::Value) -> Option<f32> {
    match v {
        serde_json::Value::Number(n) => n.as_f64().map(|x| x as f32),
        _ => None,
    }
}

fn as_u8(v: &serde_json::Value) -> Option<u8> {
    match v {
        serde_json::Value::Number(n) => n
            .as_u64()
            .and_then(|x| u8::try_from(x).ok())
            .or_else(|| n.as_i64().and_then(|x| u8::try_from(x).ok())),
        _ => None,
    }
}

fn as_u32(v: &serde_json::Value) -> Option<u32> {
    match v {
        serde_json::Value::Number(n) => n
            .as_u64()
            .map(|x| x as u32)
            .or_else(|| n.as_i64().map(|x| x as u32)),
        _ => None,
    }
}

fn as_usize(v: &serde_json::Value) -> Option<usize> {
    match v {
        serde_json::Value::Number(n) => n
            .as_u64()
            .map(|x| x as usize)
            .or_else(|| n.as_i64().map(|x| x as usize)),
        _ => None,
    }
}

/// Seeded residual encoding-3 model for tests. `n_zones` must be at least 13;
/// extra histogram zones pad after the fixed layout (count 1, `hist_offset` 577+).
#[doc(hidden)]
pub fn random_residual_json(seed: u64, hidden: usize, n_zones: usize, emb_dim: usize) -> String {
    let mut zones = crate::policy::pnet::encoding3_zones();
    assert!(n_zones >= zones.len(), "n_zones must be at least 13");
    for i in zones.len()..n_zones {
        zones.push(serde_json::json!({
            "name": format!("extra_{i}"),
            "id_offset": 9,
            "count": 1,
            "hist_offset": 577 + (i - 13),
        }));
    }
    let feature_len = crate::encode::LEN_V3;
    let vocab = vec![0u32, 1];
    let vlen = vocab.len();
    let mut rng = seed;
    let mut next = || {
        rng = rng.wrapping_mul(6364136223846793005).wrapping_add(1);
        ((rng >> 33) as i32 as f32) * (1.0 / 2147483648.0) * 0.02
    };
    let mut w = vec![0.0f32; feature_len];
    for x in &mut w {
        *x = next();
    }
    let mut zone_w = Vec::with_capacity(n_zones);
    for z in 0..n_zones {
        let mut row = vec![0.0f32; vlen];
        if z >= 5 {
            row[0] = 0.0;
            for x in row.iter_mut().skip(1) {
                *x = next();
            }
        } else {
            for x in &mut row {
                *x = next();
            }
        }
        zone_w.push(row);
    }
    let mut emb = Vec::with_capacity(n_zones);
    for _ in 0..n_zones {
        let mut table = Vec::with_capacity(vlen);
        for i in 0..vlen {
            let mut row = vec![0.0f32; emb_dim];
            if i != 0 {
                for x in &mut row {
                    *x = next();
                }
            }
            table.push(row);
        }
        emb.push(table);
    }
    let in_dim = feature_len + n_zones * emb_dim;
    let mut w1 = Vec::with_capacity(hidden);
    for _ in 0..hidden {
        let mut row = vec![0.0f32; in_dim];
        for x in &mut row {
            *x = next();
        }
        w1.push(row);
    }
    let mut b1 = vec![0.0f32; hidden];
    for x in &mut b1 {
        *x = next();
    }
    let mut w2 = vec![0.0f32; hidden];
    for x in &mut w2 {
        *x = next();
    }
    let b2 = next();
    let mut mean = vec![0.0f32; feature_len];
    let mut std = vec![1.0f32; feature_len];
    for i in 0..feature_len {
        mean[i] = next() * 0.05;
        std[i] = 0.5 + next().abs();
    }
    serde_json::json!({
        "arch": "residual",
        "encoding": 3,
        "feature_len": feature_len,
        "feat_mean": mean,
        "feat_std": std,
        "vocab": vocab,
        "zones": zones,
        "scale": 1.0,
        "linear": {"w": w, "zone_w": zone_w, "b": next()},
        "mlp": {"emb": emb, "w1": w1, "b1": b1, "w2": w2, "b2": b2},
    })
    .to_string()
}

#[cfg(test)]
mod residual_sparse_tests {
    use super::*;
    use crate::encode::Observation;

    fn tiny_residual() -> Arc<ValueNet> {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../py/tests/fixtures/order_residual/tiny-residual.json");
        ValueNet::load(path).expect("tiny residual fixture")
    }

    fn synthetic_obs(net: &ValueNet, seed: u64) -> Observation {
        let mut st = seed;
        let mut features = vec![0.0f32; net.feature_len];
        for _ in 0..12 {
            st = st.wrapping_mul(6364136223846793005).wrapping_add(1);
            let i = (st as usize) % net.feature_len;
            st = st.wrapping_mul(6364136223846793005).wrapping_add(1);
            features[i] = ((st >> 32) as i32 as f32) * 0.001;
        }
        let mut ids = vec![0u32; 230];
        for id in &mut ids {
            st = st.wrapping_mul(6364136223846793005).wrapping_add(1);
            let vi = 1 + (st as usize % net.vocab.len().max(2));
            *id = net.vocab[vi.min(net.vocab.len() - 1)];
        }
        Observation { features, ids }
    }

    fn value_dense_residual(net: &ValueNet, obs: &Observation, clip: f32) -> f32 {
        let x = net.standardize(obs, clip);
        let mlp = net.residual_mlp.as_ref().expect("residual mlp");
        let lin = net.linear_pre(&x, obs);
        let add = net.residual_mlp_dense(mlp, &x, obs);
        net.scale * (lin + add).tanh()
    }

    #[test]
    fn sparse_first_layer_matches_dense() {
        let net = tiny_residual();
        let mut obs: Vec<Observation> = (0..30).map(|s| synthetic_obs(&net, 10_000 + s)).collect();
        let review = std::fs::read_to_string(
            std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../py/tests/fixtures/review13/games/4984932781931433298-b4973563.json"),
        )
        .expect("review");
        let cap: serde_json::Value = serde_json::from_str(&review).expect("json");
        let seed = cap["seed"].as_u64().expect("seed");
        let mut features = vec![0.0f32; net.feature_len];
        if let Some(arr) = cap.get("feat_snapshot").and_then(|v| v.as_array()) {
            for (i, v) in arr.iter().enumerate() {
                if i < features.len() {
                    features[i] = v.as_f64().unwrap_or(0.0) as f32;
                }
            }
        } else {
            features[42] = 1.5;
        }
        let ids = vec![0u32; 230];
        obs.push(Observation { features, ids });
        obs.push(synthetic_obs(&net, seed));

        for clip in [0.0f32, 5.0f32, 2.5f32] {
            for ob in &obs {
                let got = if clip == 0.0 {
                    net.value(ob)
                } else {
                    net.value_clipped(ob, clip)
                };
                let dense = value_dense_residual(&net, ob, clip);
                assert!(
                    (got - dense).abs() <= 1e-4,
                    "clip={clip} got={got} dense={dense}"
                );
            }
        }
    }
}

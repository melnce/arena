//! Policy network (`arena-policy-v1`). Sparse first layer like [`super::net::ValueNet`]'s
//! `FastResidual`: zone embeddings are expanded at load (`C[card] @ M[zone]` next
//! to the feature columns), and a forward pass is the sum of the columns of the
//! non-zero inputs.
#![allow(clippy::needless_range_loop, clippy::too_many_arguments)]

use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, OnceLock};

use crate::action::Action;
use crate::card::CardId;
use crate::db::CardDb;
use crate::encode::{
    encode_sparse, vocab, SparseObs, VocabTable, BOARD_WIDTH, IDS_LEN_V3, IDS_OPP_BOARD,
    IDS_OPP_POOL, IDS_OWN_BOARD, IDS_OWN_DECK, IDS_OWN_HAND, LEN_V3,
};
use crate::ids::{AttackTarget, PlayerId};
use crate::state::{ChoiceNode, Phase, State, TargetOpt};

/// Committed name of the built-in policy model (`engine/models/h0-policy-v1.json`).
#[cfg(not(target_arch = "wasm32"))]
pub const BUILTIN_POLICY_NAME: &str = "h0-policy-v1";
#[cfg(not(target_arch = "wasm32"))]
const BUILTIN_POLICY_JSON: &str = include_str!("../../models/h0-policy-v1.json");
#[cfg(not(target_arch = "wasm32"))]
static BUILTIN_POLICY: OnceLock<Arc<PolicyNet>> = OnceLock::new();

/// The built-in `h0-policy-v1` policy network, parsed once. A parse failure is a
/// build defect.
#[cfg(not(target_arch = "wasm32"))]
pub fn builtin_policy() -> Arc<PolicyNet> {
    BUILTIN_POLICY
        .get_or_init(|| {
            PolicyNet::from_json_named(BUILTIN_POLICY_NAME, BUILTIN_POLICY_JSON)
                .expect("built-in h0-policy-v1 parses")
        })
        .clone()
}

/// Committed name of the set-11 policy model (`engine/models/h0-policy-v2.json`).
#[cfg(not(target_arch = "wasm32"))]
pub const BUILTIN_POLICY_V2_NAME: &str = "h0-policy-v2";
#[cfg(not(target_arch = "wasm32"))]
const BUILTIN_POLICY_V2_JSON: &str = include_str!("../../models/h0-policy-v2.json");
#[cfg(not(target_arch = "wasm32"))]
static BUILTIN_POLICY_V2: OnceLock<Arc<PolicyNet>> = OnceLock::new();

/// The built-in `h0-policy-v2` policy network, parsed once. A parse failure is a
/// build defect.
#[cfg(not(target_arch = "wasm32"))]
pub fn builtin_policy_v2() -> Arc<PolicyNet> {
    BUILTIN_POLICY_V2
        .get_or_init(|| {
            PolicyNet::from_json_named(BUILTIN_POLICY_V2_NAME, BUILTIN_POLICY_V2_JSON)
                .expect("built-in h0-policy-v2 parses")
        })
        .clone()
}

/// Committed name of the Spellboost-zone policy model (`engine/models/h0-policy-v3.json`).
pub const BUILTIN_POLICY_V3_NAME: &str = "h0-policy-v3";
const BUILTIN_POLICY_V3_JSON: &str = include_str!("../../models/h0-policy-v3.json");
static BUILTIN_POLICY_V3: OnceLock<Arc<PolicyNet>> = OnceLock::new();

/// The built-in `h0-policy-v3` policy network, parsed once. A parse failure is a
/// build defect.
pub fn builtin_policy_v3() -> Arc<PolicyNet> {
    BUILTIN_POLICY_V3
        .get_or_init(|| {
            PolicyNet::from_json_named(BUILTIN_POLICY_V3_NAME, BUILTIN_POLICY_V3_JSON)
                .expect("built-in h0-policy-v3 parses")
        })
        .clone()
}

pub const NUM: usize = 18;
pub const N_KINDS: usize = 15;
pub const CLIP: f32 = 5.0;
pub const FEAT_LEN: usize = LEN_V3;

const HAND_COST: usize = 99;
const HAND_FUSED: usize = 126;
const OWN: usize = 153;
const OPP: usize = 253;
const PP: usize = 43;
const OPP_LIFE: usize = 70;

const KIND_PLAY: u8 = 0;
const KIND_ATTACK: u8 = 1;
const KIND_LEADER: u8 = 2;
const KIND_EVOLVE: u8 = 3;
const KIND_SUPER: u8 = 4;
const KIND_ENGAGE: u8 = 5;
const KIND_FUSE: u8 = 6;
const KIND_BONUS_PP: u8 = 7;
const KIND_OWN: u8 = 8;
const KIND_OPP: u8 = 9;
const KIND_CARD: u8 = 10;
const KIND_MODE: u8 = 11;
const KIND_FACE: u8 = 12;
const KIND_CONFIRM: u8 = 13;
const KIND_END_TURN: u8 = 14;

const H_STACK: usize = 256;
const A_STACK: usize = 128;
const O_STACK: usize = 64;
const M_STACK: usize = 256;

#[derive(Debug, Clone)]
struct ZoneSpec {
    id_offset: usize,
    count: usize,
    hist_offset: Option<usize>,
    stride: usize,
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

/// One legal action in the reference's neutral row.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ActionRow {
    pub kind: u8,
    pub c1: u16,
    pub c2: u16,
    pub x: [f32; NUM],
}

impl Eq for ActionRow {}

impl std::hash::Hash for ActionRow {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        self.kind.hash(state);
        self.c1.hash(state);
        self.c2.hash(state);
        for v in self.x {
            v.to_bits().hash(state);
        }
    }
}

struct EvalScratch {
    table: VocabTable,
    obs: SparseObs,
    items: Vec<(u32, f32)>,
    ids_idx: Vec<u16>,
    /// Per net: vocabulary index of every id slot. Histogram names (deck / pool)
    /// are filled once when the table is bound; occupancy is copied on top.
    maps: Vec<(u64, Vec<u16>)>,
    feat_dense: Vec<f32>,
}

thread_local! {
    static SCRATCH: std::cell::RefCell<Option<Box<EvalScratch>>> = const { std::cell::RefCell::new(None) };
}

fn eval_scratch() -> Box<EvalScratch> {
    Box::new(EvalScratch {
        table: VocabTable::new(),
        obs: SparseObs {
            feats: Vec::new(),
            ids: Vec::new(),
        },
        items: Vec::new(),
        ids_idx: vec![0; IDS_LEN_V3],
        maps: Vec::new(),
        feat_dense: vec![0.0; FEAT_LEN],
    })
}

/// Learned policy. Sizes come from the file; v1 is 961 / 13 / 651 / e=32 / h=256 / m=128 / a=96 / o=48.
#[derive(Clone)]
pub struct PolicyNet {
    pub path: String,
    /// Unique per parsed net: keys the per-thread count-zone maps.
    uid: u64,
    vocab: Vec<u32>,
    vocab_index: crate::fxhash::FxMap<u32, u16>,
    feature_len: usize,
    hidden: usize,
    e: usize,
    m: usize,
    a: usize,
    o: usize,
    #[allow(dead_code)]
    n_zones: usize,
    vlen: usize,
    zones: Vec<ZoneSpec>,
    live: Vec<bool>,
    mean: Vec<f32>,
    std: Vec<f32>,
    zero: Vec<f32>,
    /// Feature columns, then `zone * vlen + card` occupancy columns. Column-major `h`.
    cols: Vec<f32>,
    /// `b` plus empty occupancy of every non-histogram zone.
    start_h: Vec<f32>,
    /// Histogram zone of a feature; 255 = none.
    feat_zone: Vec<u8>,
    /// Occupancy (non-hist) zone of an id slot; 255 = none.
    id_zone: Vec<u8>,
    l2w: Vec<f32>,
    l2b: Vec<f32>,
    stw: Vec<f32>,
    stb: Vec<f32>,
    kind_col: Vec<f32>,
    card1_col: Vec<f32>,
    card2_col: Vec<f32>,
    x_col: Vec<f32>,
    actb: Vec<f32>,
    o1w: Vec<f32>,
    o1b: Vec<f32>,
    o2w: Vec<f32>,
    o2b: f32,
    /// `C` kept for row card lookups after load (acting / target).
    #[allow(dead_code)]
    c_emb: Vec<f32>,
}

impl std::fmt::Debug for PolicyNet {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PolicyNet")
            .field("path", &self.path)
            .field("hidden", &self.hidden)
            .field("e", &self.e)
            .field("a", &self.a)
            .field("o", &self.o)
            .field("vocab", &self.vocab.len())
            .finish()
    }
}

impl PolicyNet {
    pub fn load(path: impl AsRef<Path>) -> Result<Arc<PolicyNet>, String> {
        let path = path.as_ref();
        let name = path.display().to_string();
        let text = std::fs::read_to_string(path).map_err(|e| format!("{name}: {e}"))?;
        Self::parse(&name, &text)
    }

    pub fn from_json(text: &str) -> Result<Arc<PolicyNet>, String> {
        Self::parse("<json>", text)
    }

    pub fn from_json_named(name: &str, text: &str) -> Result<Arc<PolicyNet>, String> {
        Self::parse(&format!("builtin:{name}"), text)
    }

    /// Resolve a committed name or a filesystem path.
    pub fn load_named(name_or_path: &str) -> Result<Arc<PolicyNet>, String> {
        #[cfg(not(target_arch = "wasm32"))]
        if name_or_path == BUILTIN_POLICY_NAME {
            return Ok(builtin_policy());
        }
        #[cfg(not(target_arch = "wasm32"))]
        if name_or_path == BUILTIN_POLICY_V2_NAME {
            return Ok(builtin_policy_v2());
        }
        if name_or_path == BUILTIN_POLICY_V3_NAME {
            return Ok(builtin_policy_v3());
        }
        Self::load(name_or_path)
    }

    #[doc(hidden)]
    pub fn vocab_ids(&self) -> &[u32] {
        &self.vocab
    }

    fn parse(src: &str, text: &str) -> Result<Arc<PolicyNet>, String> {
        let v: serde_json::Value =
            serde_json::from_str(text).map_err(|e| format!("{src}: invalid JSON ({e})"))?;
        let obj = v
            .as_object()
            .ok_or_else(|| format!("{src}: expected object"))?;
        let version = obj
            .get("version")
            .and_then(|x| x.as_str())
            .ok_or_else(|| format!("{src}: missing field 'version'"))?;
        if version != "arena-policy-v1" {
            return Err(format!("{src}: wrong version '{version}'"));
        }
        let arrays = obj
            .get("arrays")
            .and_then(|x| x.as_object())
            .ok_or_else(|| format!("{src}: missing field 'arrays'"))?;

        let f = decode_array(src, arrays, "f")?;
        let b = decode_array(src, arrays, "b")?;
        let c = decode_array(src, arrays, "C")?;
        let mz = decode_array(src, arrays, "M")?;
        let l2w = decode_array(src, arrays, "l2w")?;
        let l2b = decode_array(src, arrays, "l2b")?;
        let stw = decode_array(src, arrays, "stw")?;
        let stb = decode_array(src, arrays, "stb")?;
        let kind = decode_array(src, arrays, "kind")?;
        let actw = decode_array(src, arrays, "actw")?;
        let actb = decode_array(src, arrays, "actb")?;
        let o1w = decode_array(src, arrays, "o1w")?;
        let o1b = decode_array(src, arrays, "o1b")?;
        let o2w = decode_array(src, arrays, "o2w")?;
        let o2b = decode_array(src, arrays, "o2b")?;

        let (feat_len, hidden) = match f.shape[..] {
            [n, h] => (n, h),
            _ => return Err(format!("{src}: bad shape 'f'")),
        };
        if feat_len != FEAT_LEN {
            return Err(format!("{src}: bad shape 'f' (want {FEAT_LEN} features)"));
        }
        if b.shape != [hidden] {
            return Err(format!("{src}: bad shape 'b'"));
        }
        let (vlen, e) = match c.shape[..] {
            [v, e] => (v, e),
            _ => return Err(format!("{src}: bad shape 'C'")),
        };
        let n_zones = match mz.shape[..] {
            [z, ee, hh] if ee == e && hh == hidden => z,
            _ => return Err(format!("{src}: bad shape 'M'")),
        };
        let mdim = match l2w.shape[..] {
            [md, hh] if hh == hidden => md,
            _ => return Err(format!("{src}: bad shape 'l2w'")),
        };
        if l2b.shape != [mdim] {
            return Err(format!("{src}: bad shape 'l2b'"));
        }
        let a = match stw.shape[..] {
            [aa, mm] if mm == mdim => aa,
            _ => return Err(format!("{src}: bad shape 'stw'")),
        };
        if stb.shape != [a] {
            return Err(format!("{src}: bad shape 'stb'"));
        }
        let kdim = match kind.shape[..] {
            [nk, kd] if nk == N_KINDS => kd,
            _ => return Err(format!("{src}: bad shape 'kind'")),
        };
        let act_in = kdim + 2 * e + NUM;
        if actw.shape != [a, act_in] {
            return Err(format!("{src}: bad shape 'actw'"));
        }
        if actb.shape != [a] {
            return Err(format!("{src}: bad shape 'actb'"));
        }
        let o = match o1w.shape[..] {
            [oo, aa] if aa == a => oo,
            _ => return Err(format!("{src}: bad shape 'o1w'")),
        };
        if o1b.shape != [o] {
            return Err(format!("{src}: bad shape 'o1b'"));
        }
        let o2w_data = match o2w.shape[..] {
            [oo] if oo == o => o2w.data,
            [1, oo] if oo == o => o2w.data,
            _ => return Err(format!("{src}: bad shape 'o2w'")),
        };
        let o2b0 = match o2b.shape[..] {
            [1] => o2b.data[0],
            [] => o2b.data.first().copied().unwrap_or(0.0),
            _ => return Err(format!("{src}: bad shape 'o2b'")),
        };

        let vocab = req_u32_vec(src, obj, "vocab")?;
        if vocab.is_empty() || vocab[0] != 0 {
            return Err(format!("{src}: bad field 'vocab' (index 0 must be 0)"));
        }
        if vocab.len() != vlen {
            return Err(format!(
                "{src}: bad field 'vocab' (len {} want {vlen})",
                vocab.len()
            ));
        }
        if !vocab.windows(2).all(|w| w[0] <= w[1]) {
            return Err(format!("{src}: bad field 'vocab' (must be ascending)"));
        }
        let mean = req_f32_vec(src, obj, "feat_mean", feat_len)?;
        let stdv = req_f32_vec(src, obj, "feat_std", feat_len)?;
        let dead = match obj.get("dead_inputs") {
            None | Some(serde_json::Value::Null) => Vec::new(),
            Some(serde_json::Value::Array(arr)) => arr
                .iter()
                .map(|x| {
                    x.as_u64()
                        .or_else(|| x.as_i64().map(|n| n as u64))
                        .ok_or_else(|| format!("{src}: bad field 'dead_inputs'"))
                        .map(|n| n as usize)
                })
                .collect::<Result<Vec<_>, _>>()?,
            _ => return Err(format!("{src}: bad field 'dead_inputs'")),
        };
        let mut live = vec![true; feat_len];
        for i in dead {
            if i < feat_len {
                live[i] = false;
            }
        }
        let mut zero = vec![0.0f32; feat_len];
        for i in 0..feat_len {
            zero[i] = clip5(-mean[i] / stdv[i]);
        }

        let zones = parse_zones(src, obj, n_zones, feat_len)?;

        let mut feat_zone = vec![255u8; feat_len];
        let mut id_zone = vec![255u8; IDS_LEN_V3];
        for (zi, z) in zones.iter().enumerate() {
            if z.hist_offset.is_some() {
                for k in 0..z.count {
                    if let Some(i) = z.hist_index(k) {
                        if i < feat_zone.len() {
                            feat_zone[i] = zi as u8;
                        }
                    }
                }
            } else {
                for k in 0..z.count {
                    let pos = z.id_offset + k;
                    if pos < id_zone.len() && id_zone[pos] == 255 {
                        id_zone[pos] = zi as u8;
                    }
                }
            }
        }

        let n_feat_cols = feat_len;
        let n_zone_cols = n_zones * vlen;
        let n_cols = n_feat_cols + n_zone_cols;
        let mut cols = vec![0.0f32; n_cols * hidden];
        // Feature columns: f[i] is already (hidden,).
        cols[..feat_len * hidden].copy_from_slice(&f.data);
        // Zone columns: C[c] @ M[z]. Non-hist stores (C[c] - C[0]) @ M[z].
        let mut start_h = b.data.clone();
        for z in 0..n_zones {
            let hist = zones[z].hist_offset.is_some();
            let mut c0 = vec![0.0f32; hidden];
            for ee in 0..e {
                let cw = c.data[ee]; // C[0, ee]
                if cw == 0.0 {
                    continue;
                }
                let mrow = z * e * hidden + ee * hidden;
                for k in 0..hidden {
                    c0[k] += cw * mz.data[mrow + k];
                }
            }
            if !hist {
                let count = zones[z].count as f32;
                for k in 0..hidden {
                    start_h[k] += count * c0[k];
                }
            }
            for card in 0..vlen {
                let col = n_feat_cols + z * vlen + card;
                let dest = col * hidden;
                for ee in 0..e {
                    let cw = c.data[card * e + ee];
                    if cw == 0.0 {
                        continue;
                    }
                    let mrow = z * e * hidden + ee * hidden;
                    for k in 0..hidden {
                        cols[dest + k] += cw * mz.data[mrow + k];
                    }
                }
                if !hist {
                    for k in 0..hidden {
                        cols[dest + k] -= c0[k];
                    }
                }
            }
        }

        // Project kind / C / C / x through actw at load.
        // concat = [kind (kdim), C (e), C (e), x (NUM)]
        let mut kind_col = vec![0.0f32; N_KINDS * a];
        for k in 0..N_KINDS {
            for i in 0..a {
                let mut s = 0.0f32;
                let row = i * act_in;
                for t in 0..kdim {
                    s += actw.data[row + t] * kind.data[k * kdim + t];
                }
                kind_col[k * a + i] = s;
            }
        }
        let mut card1_col = vec![0.0f32; vlen * a];
        let mut card2_col = vec![0.0f32; vlen * a];
        let off1 = kdim;
        let off2 = kdim + e;
        for card in 0..vlen {
            for i in 0..a {
                let mut s1 = 0.0f32;
                let mut s2 = 0.0f32;
                let row = i * act_in;
                for t in 0..e {
                    let ce = c.data[card * e + t];
                    s1 += actw.data[row + off1 + t] * ce;
                    s2 += actw.data[row + off2 + t] * ce;
                }
                card1_col[card * a + i] = s1;
                card2_col[card * a + i] = s2;
            }
        }
        let offx = kdim + 2 * e;
        let mut x_col = vec![0.0f32; NUM * a];
        for j in 0..NUM {
            for i in 0..a {
                x_col[j * a + i] = actw.data[i * act_in + offx + j];
            }
        }

        let mut vocab_index = crate::fxhash::FxMap::default();
        for (i, &id) in vocab.iter().enumerate() {
            vocab_index.insert(id, i as u16);
        }

        static UID: AtomicU64 = AtomicU64::new(1);
        Ok(Arc::new(PolicyNet {
            path: src.to_string(),
            uid: UID.fetch_add(1, Ordering::Relaxed),
            vocab,
            vocab_index,
            feature_len: feat_len,
            hidden,
            e,
            m: mdim,
            a,
            o,
            n_zones,
            vlen,
            zones,
            live,
            mean,
            std: stdv,
            zero,
            cols,
            start_h,
            feat_zone,
            id_zone,
            // Column-major so gemv walks one output column per input (SIMD across outputs).
            l2w: transpose_rm(&l2w.data, mdim, hidden),
            l2b: l2b.data,
            stw: transpose_rm(&stw.data, a, mdim),
            stb: stb.data,
            kind_col,
            card1_col,
            card2_col,
            x_col,
            actb: actb.data,
            o1w: transpose_rm(&o1w.data, o, a),
            o1b: o1b.data,
            o2w: o2w_data,
            o2b: o2b0,
            c_emb: c.data,
        }))
    }

    pub fn card_index(&self, card: u32) -> u16 {
        self.vocab_index.get(&card).copied().unwrap_or(0)
    }

    #[doc(hidden)]
    pub fn zone_count(&self) -> usize {
        self.n_zones
    }

    fn first_hidden_from_items(&self, items: &[(u32, f32)]) -> Vec<f32> {
        let mut h = self.start_h.clone();
        arena_simd::accumulate(&mut h, items, &self.cols);
        for v in &mut h {
            *v = v.max(0.0);
        }
        h
    }

    /// Dense first layer from a full observation (tests).
    #[doc(hidden)]
    pub fn first_hidden_dense(&self, feats: &[f32], ids: &[u32]) -> Vec<f32> {
        let mut items: Vec<(u32, f32)> = Vec::with_capacity(256);
        let id_len = self.id_zone.len().min(ids.len());
        for pos in 0..id_len {
            let z = self.id_zone[pos];
            if z == 255 {
                continue;
            }
            let id = ids[pos];
            if id == 0 {
                continue;
            }
            let c = self.card_index(id) as usize;
            let col = self.feature_len + z as usize * self.vlen + c;
            items.push((col as u32, 1.0));
        }
        let nfeat = self.feature_len.min(feats.len());
        for i in 0..nfeat {
            let v = feats[i];
            if v != 0.0 && i < self.live.len() && self.live[i] {
                let d = clip5((v - self.mean[i]) / self.std[i]) - self.zero[i];
                if d != 0.0 {
                    items.push((i as u32, d));
                }
            }
            let z = *self.feat_zone.get(i).unwrap_or(&255);
            if z != 255 && v != 0.0 {
                let zone = &self.zones[z as usize];
                let slot = zone.slot_of_feat(i);
                let id = ids.get(zone.id_offset + slot).copied().unwrap_or(0);
                let c = self.card_index(id) as usize;
                let col = self.feature_len + z as usize * self.vlen + c;
                items.push((col as u32, v));
            }
        }
        self.first_hidden_from_items(&items)
    }

    /// Sparse first layer from the non-zero entries of a full observation (tests).
    #[doc(hidden)]
    pub fn first_hidden_sparse_obs(&self, feats: &[f32], ids: &[u32]) -> Vec<f32> {
        let mut items: Vec<(u32, f32)> = Vec::with_capacity(256);
        let id_len = self.id_zone.len().min(ids.len());
        for pos in 0..id_len {
            let z = self.id_zone[pos];
            if z == 255 {
                continue;
            }
            let id = ids[pos];
            if id == 0 {
                continue;
            }
            let c = self.card_index(id) as usize;
            let col = self.feature_len + z as usize * self.vlen + c;
            items.push((col as u32, 1.0));
        }
        let nfeat = self.feature_len.min(feats.len());
        for i in 0..nfeat {
            let v = feats[i];
            if v == 0.0 {
                continue;
            }
            if i < self.live.len() && self.live[i] {
                let d = clip5((v - self.mean[i]) / self.std[i]) - self.zero[i];
                if d != 0.0 {
                    items.push((i as u32, d));
                }
            }
            let z = *self.feat_zone.get(i).unwrap_or(&255);
            if z != 255 {
                let zone = &self.zones[z as usize];
                let slot = zone.slot_of_feat(i);
                let id = ids.get(zone.id_offset + slot).copied().unwrap_or(0);
                let c = self.card_index(id) as usize;
                let col = self.feature_len + z as usize * self.vlen + c;
                items.push((col as u32, v));
            }
        }
        self.first_hidden_from_items(&items)
    }

    /// Context card after `a`, looked up before it is applied. 0 at the start of a turn.
    pub fn acted(&self, state: &State, who: PlayerId, a: &Action, last: u32) -> u32 {
        match a {
            Action::Play { hand } => state
                .player(who)
                .hand
                .get(*hand as usize)
                .map(|c| self.card_index(c.card.0) as u32)
                .unwrap_or(last),
            Action::Evolve { slot, .. } | Action::Engage { slot } => state
                .player(who)
                .field
                .get(slot.idx())
                .and_then(|c| c.as_ref())
                .map(|c| self.card_index(c.card.0) as u32)
                .unwrap_or(last),
            Action::Fuse { host } => state
                .player(who)
                .hand
                .get(*host as usize)
                .map(|c| self.card_index(c.card.0) as u32)
                .unwrap_or(last),
            _ => last,
        }
    }

    /// One logit per entry of `legal` (engine order).
    pub fn logits(
        &self,
        db: &CardDb,
        state: &State,
        who: PlayerId,
        last: u32,
        legal: &[Action],
        out: &mut Vec<f32>,
    ) {
        out.clear();
        out.resize(legal.len(), 0.0);
        if legal.is_empty() {
            return;
        }
        self.with_position(db, state, who, |st, ids, feats| {
            for (i, a) in legal.iter().enumerate() {
                let row = self.row(state, who, a, last, feats, ids);
                out[i] = self.action_logit(st, &row);
            }
        });
    }

    pub fn row_of(
        &self,
        db: &CardDb,
        state: &State,
        who: PlayerId,
        last: u32,
        a: &Action,
    ) -> ActionRow {
        self.with_position(db, state, who, |_st, ids, feats| {
            self.row(state, who, a, last, feats, ids)
        })
    }

    pub fn unique_rows(
        &self,
        db: &CardDb,
        state: &State,
        who: PlayerId,
        last: u32,
        legal: &[Action],
    ) -> (Vec<f32>, Vec<ActionRow>, Vec<usize>, Vec<Action>) {
        let v = vocab(state);
        self.unique_rows_vocab(db, state, who, last, legal, &v)
    }

    /// Same as [`Self::unique_rows`] with names given by the caller (one bind per search).
    pub fn unique_rows_vocab(
        &self,
        db: &CardDb,
        state: &State,
        who: PlayerId,
        last: u32,
        legal: &[Action],
        names: &[CardId],
    ) -> (Vec<f32>, Vec<ActionRow>, Vec<usize>, Vec<Action>) {
        self.with_position_opts(db, state, who, true, Some(names), |st, ids, feats| {
            let mut rows = Vec::new();
            let mut logits = Vec::new();
            let mut first_ix = Vec::new();
            let mut acts = Vec::new();
            for (i, a) in legal.iter().enumerate() {
                let row = self.row(state, who, a, last, feats, ids);
                if rows.contains(&row) {
                    continue;
                }
                logits.push(self.action_logit(st, &row));
                rows.push(row);
                first_ix.push(i);
                acts.push(a.clone());
            }
            (logits, rows, first_ix, acts)
        })
    }

    /// Same as [`Self::logits`] but count-zone names stay 0 (the bug before the maps fill).
    #[doc(hidden)]
    pub fn logits_without_count_vocab(
        &self,
        db: &CardDb,
        state: &State,
        who: PlayerId,
        last: u32,
        legal: &[Action],
        out: &mut Vec<f32>,
    ) {
        out.clear();
        out.resize(legal.len(), 0.0);
        if legal.is_empty() {
            return;
        }
        self.with_position_opts(db, state, who, false, None, |st, ids, feats| {
            for (i, a) in legal.iter().enumerate() {
                let row = self.row(state, who, a, last, feats, ids);
                out[i] = self.action_logit(st, &row);
            }
        });
    }

    fn with_position<R>(
        &self,
        db: &CardDb,
        state: &State,
        who: PlayerId,
        f: impl FnOnce(&[f32], &[u16], &[f32]) -> R,
    ) -> R {
        self.with_position_opts(db, state, who, true, None, f)
    }

    fn with_position_opts<R>(
        &self,
        db: &CardDb,
        state: &State,
        who: PlayerId,
        fill_count_vocab: bool,
        names: Option<&[CardId]>,
        f: impl FnOnce(&[f32], &[u16], &[f32]) -> R,
    ) -> R {
        SCRATCH.with(|cell| {
            let mut slot = cell.borrow_mut();
            let s = slot.get_or_insert_with(eval_scratch);
            let owned;
            let v: &[CardId] = match names {
                Some(n) => n,
                None => {
                    owned = vocab(state);
                    &owned
                }
            };
            if s.table.bind(v) {
                s.maps.clear();
            }
            encode_sparse(state, who, &s.table, db, &mut s.obs);
            if s.ids_idx.len() != IDS_LEN_V3 {
                s.ids_idx.clear();
                s.ids_idx.resize(IDS_LEN_V3, 0);
            }
            if fill_count_vocab {
                let m = match s.maps.iter().position(|m| m.0 == self.uid) {
                    Some(m) => m,
                    None => {
                        let mut idx = vec![0u16; IDS_LEN_V3];
                        for (i, id) in s.table.vocab().iter().enumerate() {
                            let k = self.card_index(id.0);
                            if IDS_OWN_DECK + i < idx.len() {
                                idx[IDS_OWN_DECK + i] = k;
                            }
                            if IDS_OPP_POOL + i < idx.len() {
                                idx[IDS_OPP_POOL + i] = k;
                            }
                        }
                        s.maps.push((self.uid, idx));
                        s.maps.len() - 1
                    }
                };
                s.ids_idx.copy_from_slice(&s.maps[m].1);
            } else {
                s.ids_idx.fill(0);
            }
            if s.feat_dense.len() != self.feature_len {
                s.feat_dense.clear();
                s.feat_dense.resize(self.feature_len, 0.0);
            } else {
                s.feat_dense.fill(0.0);
            }
            for &(pos, id) in &s.obs.ids {
                let i = pos as usize;
                if i < s.ids_idx.len() {
                    s.ids_idx[i] = self.card_index(id);
                }
            }
            for &(i, val) in &s.obs.feats {
                let i = i as usize;
                if i < s.feat_dense.len() {
                    s.feat_dense[i] = val;
                }
            }
            s.items.clear();
            for &(pos, _) in &s.obs.ids {
                let z = *self.id_zone.get(pos as usize).unwrap_or(&255);
                if z == 255 {
                    continue;
                }
                let c = s.ids_idx[pos as usize] as usize;
                let col = self.feature_len + z as usize * self.vlen + c;
                s.items.push((col as u32, 1.0));
            }
            for &(i, val) in &s.obs.feats {
                let i = i as usize;
                if i < self.live.len() && self.live[i] {
                    let d = clip5((val - self.mean[i]) / self.std[i]) - self.zero[i];
                    if d != 0.0 {
                        s.items.push((i as u32, d));
                    }
                }
                let z = *self.feat_zone.get(i).unwrap_or(&255);
                if z != 255 {
                    let zone = &self.zones[z as usize];
                    let slot = zone.slot_of_feat(i);
                    let c = s.ids_idx.get(zone.id_offset + slot).copied().unwrap_or(0) as usize;
                    let col = self.feature_len + z as usize * self.vlen + c;
                    s.items.push((col as u32, val));
                }
            }
            let mut h_stack = [0.0f32; H_STACK];
            let mut h_heap: Vec<f32>;
            let h: &mut [f32] = if self.hidden <= H_STACK {
                let h = &mut h_stack[..self.hidden];
                h.copy_from_slice(&self.start_h);
                h
            } else {
                h_heap = self.start_h.clone();
                &mut h_heap
            };
            arena_simd::accumulate(h, &s.items, &self.cols);
            for v in h.iter_mut() {
                *v = v.max(0.0);
            }
            let mut h2_stack = [0.0f32; M_STACK];
            let mut h2_heap: Vec<f32> = Vec::new();
            let h2: &mut [f32] = if self.m <= M_STACK {
                &mut h2_stack[..self.m]
            } else {
                h2_heap.resize(self.m, 0.0);
                &mut h2_heap
            };
            gemv_cols(h2, &self.l2w, h, &self.l2b);
            for v in h2.iter_mut() {
                *v = v.max(0.0);
            }
            let mut st_stack = [0.0f32; A_STACK];
            let mut st_heap: Vec<f32> = Vec::new();
            let st: &mut [f32] = if self.a <= A_STACK {
                &mut st_stack[..self.a]
            } else {
                st_heap.resize(self.a, 0.0);
                &mut st_heap
            };
            gemv_cols(st, &self.stw, h2, &self.stb);
            f(st, &s.ids_idx, &s.feat_dense)
        })
    }

    fn row(
        &self,
        state: &State,
        who: PlayerId,
        a: &Action,
        last: u32,
        f: &[f32],
        ids: &[u16],
    ) -> ActionRow {
        let mut x = [0.0f32; NUM];
        let kind;
        let mut c1 = 0u16;
        let mut c2 = 0u16;
        let me = state.player(who);
        let opp = state.player(who.opponent());
        match a {
            Action::Play { hand } => {
                kind = KIND_PLAY;
                let hp = *hand as usize;
                let cost = f.get(HAND_COST + hp).copied().unwrap_or(0.0);
                let pp = f.get(PP).copied().unwrap_or(0.0);
                c1 = me
                    .hand
                    .get(hp)
                    .map(|c| self.card_index(c.card.0))
                    .unwrap_or(0);
                x[0] = cost / 5.0;
                x[1] = (pp - cost) / 5.0;
                x[2] = f.get(HAND_FUSED + hp).copied().unwrap_or(0.0);
                x[3] = f32::from(pp == cost);
            }
            Action::Fuse { host } => {
                kind = KIND_FUSE;
                let hp = *host as usize;
                c1 = ids.get(IDS_OWN_HAND + hp).copied().unwrap_or(0);
                x[0] = f.get(HAND_COST + hp).copied().unwrap_or(0.0) / 5.0;
            }
            Action::Attack { attacker, target } => {
                let slot = attacker.idx();
                let b = board_slice(f, OWN, slot);
                c1 = ids.get(IDS_OWN_BOARD + slot).copied().unwrap_or(0);
                x[4] = b[0] / 5.0;
                x[5] = b[1] / 5.0;
                x[6] = f32::from(b[3] != 0.0 || b[4] != 0.0);
                x[7] = b[8];
                match target {
                    AttackTarget::Leader => {
                        kind = KIND_LEADER;
                        let life = f.get(OPP_LIFE).copied().unwrap_or(0.0);
                        x[13] = b[0] / life.max(1.0);
                        x[15] = f32::from(b[0] >= life);
                    }
                    AttackTarget::Slot(s) => {
                        kind = KIND_ATTACK;
                        let qslot = s.idx();
                        let q = board_slice(f, OPP, qslot);
                        c2 = ids.get(IDS_OPP_BOARD + qslot).copied().unwrap_or(0);
                        x[8] = q[0] / 5.0;
                        x[9] = q[1] / 5.0;
                        x[12] = q[5];
                        x[10] = f32::from((b[0] >= q[1] || b[8] != 0.0) && q[10] == 0.0);
                        x[11] =
                            f32::from((q[0] >= b[1] || q[8] != 0.0) && b[10] == 0.0 && b[4] == 0.0);
                        x[13] = (b[0] - q[1]) / 5.0;
                        x[14] = (b[1] - q[0]) / 5.0;
                    }
                }
            }
            Action::Evolve { slot, super_evolve } => {
                kind = if *super_evolve {
                    KIND_SUPER
                } else {
                    KIND_EVOLVE
                };
                let s = slot.idx();
                let b = board_slice(f, OWN, s);
                c1 = ids.get(IDS_OWN_BOARD + s).copied().unwrap_or(0);
                x[4] = b[0] / 5.0;
                x[5] = b[1] / 5.0;
                x[16] = f32::from(b[15] > 0.0);
            }
            Action::Engage { slot } => {
                kind = KIND_ENGAGE;
                c1 = ids.get(IDS_OWN_BOARD + slot.idx()).copied().unwrap_or(0);
            }
            Action::BonusPp => {
                kind = KIND_BONUS_PP;
            }
            Action::Choose(i) => {
                c1 = last as u16;
                match choose_option(state, *i) {
                    ChooseView::Face => kind = KIND_FACE,
                    ChooseView::Slot { slot, player } => {
                        let s = slot as usize;
                        let mine = match player {
                            Some(p) => p == who,
                            None => {
                                ids.get(IDS_OWN_BOARD + s).copied().unwrap_or(0) != 0
                                    && ids.get(IDS_OPP_BOARD + s).copied().unwrap_or(0) == 0
                            }
                        };
                        let b = if mine {
                            board_slice(f, OWN, s)
                        } else {
                            board_slice(f, OPP, s)
                        };
                        if mine {
                            kind = KIND_OWN;
                            c2 = ids.get(IDS_OWN_BOARD + s).copied().unwrap_or(0);
                        } else {
                            kind = KIND_OPP;
                            c2 = ids.get(IDS_OPP_BOARD + s).copied().unwrap_or(0);
                        }
                        x[8] = b[0] / 5.0;
                        x[9] = b[1] / 5.0;
                        x[12] = b[5];
                    }
                    ChooseView::Card(id) => {
                        kind = KIND_CARD;
                        c2 = self.card_index(id);
                    }
                    ChooseView::Mode(mode) => {
                        kind = KIND_MODE;
                        x[17] = mode as f32 / 4.0 + 0.1;
                    }
                }
            }
            Action::Confirm => {
                kind = KIND_CONFIRM;
                c1 = last as u16;
            }
            Action::EndTurn => {
                kind = KIND_END_TURN;
                x[1] = f.get(PP).copied().unwrap_or(0.0) / 5.0;
            }
            Action::MulliganConfirm { .. } => {
                kind = KIND_END_TURN;
            }
        }
        let _ = (me, opp);
        ActionRow { kind, c1, c2, x }
    }

    fn action_logit(&self, st: &[f32], row: &ActionRow) -> f32 {
        let a = self.a;
        let mut y_stack = [0.0f32; A_STACK];
        let mut y_heap: Vec<f32>;
        let y: &mut [f32] = if a <= A_STACK {
            let y = &mut y_stack[..a];
            y.copy_from_slice(&self.actb);
            for i in 0..a {
                y[i] += st[i];
            }
            y
        } else {
            y_heap = self.actb.clone();
            for i in 0..a {
                y_heap[i] += st[i];
            }
            &mut y_heap
        };
        add_row(&mut y[..a], &self.kind_col[row.kind as usize * a..]);
        let c1 = (row.c1 as usize).min(self.vlen.saturating_sub(1));
        let c2 = (row.c2 as usize).min(self.vlen.saturating_sub(1));
        add_row(&mut y[..a], &self.card1_col[c1 * a..]);
        add_row(&mut y[..a], &self.card2_col[c2 * a..]);
        for j in 0..NUM {
            let xj = row.x[j];
            if xj != 0.0 {
                arena_simd::add_scaled_col(&mut y[..a], xj, &self.x_col[j * a..j * a + a]);
            }
        }
        for v in y.iter_mut() {
            *v = v.max(0.0);
        }
        let mut h_stack = [0.0f32; O_STACK];
        let mut h_heap: Vec<f32> = Vec::new();
        let h: &mut [f32] = if self.o <= O_STACK {
            &mut h_stack[..self.o]
        } else {
            h_heap.resize(self.o, 0.0);
            &mut h_heap
        };
        gemv_cols(h, &self.o1w, &y[..a], &self.o1b);
        for v in h.iter_mut() {
            *v = v.max(0.0);
        }
        let mut out = self.o2b;
        for (w, v) in self.o2w.iter().zip(h.iter()) {
            out += w * v;
        }
        out
    }
}

enum ChooseView {
    Face,
    Slot { slot: u8, player: Option<PlayerId> },
    Card(u32),
    Mode(u8),
}

fn choose_option(state: &State, i: u8) -> ChooseView {
    let Phase::Choice { node, player, .. } = &state.phase else {
        return ChooseView::Mode(i);
    };
    match node {
        ChoiceNode::Targets { options, .. } | ChoiceNode::MultiPick { options, .. } => {
            match options.get(i as usize) {
                Some(TargetOpt::Leader { .. }) => ChooseView::Face,
                Some(TargetOpt::Slot { player: p, slot }) => {
                    let mut saw_a = false;
                    let mut saw_b = false;
                    for t in options {
                        if let TargetOpt::Slot { player: q, .. } = t {
                            match q {
                                PlayerId::A => saw_a = true,
                                PlayerId::B => saw_b = true,
                            }
                        }
                    }
                    ChooseView::Slot {
                        slot: *slot,
                        player: (saw_a && saw_b).then_some(*p),
                    }
                }
                Some(TargetOpt::Card(id)) => ChooseView::Card(id.0),
                Some(TargetOpt::Mode(m)) => ChooseView::Mode(*m),
                Some(TargetOpt::Hand { player: hp, pos }) => {
                    match state.player(*hp).hand.get(*pos as usize) {
                        Some(c) => ChooseView::Card(c.card.0),
                        None => ChooseView::Mode(i),
                    }
                }
                Some(TargetOpt::Deck { player: dp, id }) => {
                    match state.player(*dp).deck.iter().find(|c| c.id == *id) {
                        Some(c) => ChooseView::Card(c.card.0),
                        None => ChooseView::Mode(i),
                    }
                }
                None => ChooseView::Mode(i),
            }
        }
        ChoiceNode::Modes { options, .. } => {
            ChooseView::Mode(options.get(i as usize).copied().unwrap_or(i))
        }
        ChoiceNode::Cards { options, .. } => match options.get(i as usize) {
            Some(c) => ChooseView::Card(c.0),
            None => ChooseView::Mode(i),
        },
        ChoiceNode::FusePartners {
            options, picked, ..
        } => {
            if let Some(&pos) = options.get(i as usize) {
                match state.player(*player).hand.get(pos as usize) {
                    Some(c) => ChooseView::Card(c.card.0),
                    None => ChooseView::Mode(i),
                }
            } else {
                let _ = picked;
                ChooseView::Mode(i)
            }
        }
    }
}

fn board_slice(f: &[f32], off: usize, slot: usize) -> [f32; BOARD_WIDTH] {
    let mut b = [0.0f32; BOARD_WIDTH];
    let base = off + slot * BOARD_WIDTH;
    for i in 0..BOARD_WIDTH {
        b[i] = f.get(base + i).copied().unwrap_or(0.0);
    }
    b
}

#[inline]
fn clip5(x: f32) -> f32 {
    x.clamp(-CLIP, CLIP)
}

/// `w` is column-major: `x.len()` columns of `out.len()`. Mul then add, no FMA.
fn gemv_cols(out: &mut [f32], w: &[f32], x: &[f32], b: &[f32]) {
    debug_assert_eq!(out.len(), b.len());
    debug_assert_eq!(w.len(), out.len() * x.len());
    out.copy_from_slice(b);
    let m = out.len();
    for (j, &xj) in x.iter().enumerate() {
        if xj != 0.0 {
            arena_simd::add_scaled_col(out, xj, &w[j * m..j * m + m]);
        }
    }
}

/// Row-major `[rows, cols]` → column-major `[cols, rows]`.
fn transpose_rm(src: &[f32], rows: usize, cols: usize) -> Vec<f32> {
    debug_assert_eq!(src.len(), rows * cols);
    let mut dest = vec![0.0f32; rows * cols];
    for i in 0..rows {
        for j in 0..cols {
            dest[j * rows + i] = src[i * cols + j];
        }
    }
    dest
}

fn add_row(y: &mut [f32], col: &[f32]) {
    let n = y.len().min(col.len());
    for i in 0..n {
        y[i] += col[i];
    }
}

struct Arr {
    data: Vec<f32>,
    shape: Vec<usize>,
}

fn decode_array(
    src: &str,
    arrays: &serde_json::Map<String, serde_json::Value>,
    name: &str,
) -> Result<Arr, String> {
    let v = arrays
        .get(name)
        .ok_or_else(|| format!("{src}: missing array '{name}'"))?;
    let obj = v
        .as_object()
        .ok_or_else(|| format!("{src}: bad array '{name}'"))?;
    let shape = obj
        .get("shape")
        .and_then(|s| s.as_array())
        .ok_or_else(|| format!("{src}: bad shape '{name}'"))?;
    let shape: Vec<usize> = shape
        .iter()
        .map(|x| {
            x.as_u64()
                .or_else(|| x.as_i64().map(|n| n as u64))
                .map(|n| n as usize)
                .ok_or_else(|| format!("{src}: bad shape '{name}'"))
        })
        .collect::<Result<_, _>>()?;
    let data_b64 = obj
        .get("data")
        .and_then(|d| d.as_str())
        .ok_or_else(|| format!("{src}: missing data '{name}'"))?;
    let bytes = decode_b64(data_b64).map_err(|e| format!("{src}: bad data '{name}' ({e})"))?;
    if bytes.len() % 2 != 0 {
        return Err(format!("{src}: bad data '{name}' (odd length)"));
    }
    let n = bytes.len() / 2;
    let want: usize = shape.iter().product();
    if n != want {
        return Err(format!(
            "{src}: bad shape '{name}' (got {n} values, want {want})"
        ));
    }
    let mut data = Vec::with_capacity(n);
    for i in 0..n {
        let h = u16::from_le_bytes([bytes[2 * i], bytes[2 * i + 1]]);
        data.push(f16_to_f32(h));
    }
    Ok(Arr { data, shape })
}

fn decode_b64(s: &str) -> Result<Vec<u8>, &'static str> {
    fn val(c: u8) -> Option<u8> {
        match c {
            b'A'..=b'Z' => Some(c - b'A'),
            b'a'..=b'z' => Some(c - b'a' + 26),
            b'0'..=b'9' => Some(c - b'0' + 52),
            b'+' => Some(62),
            b'/' => Some(63),
            _ => None,
        }
    }
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len() * 3 / 4);
    let mut buf = 0u32;
    let mut n = 0u32;
    for &c in bytes {
        if c == b'=' || c.is_ascii_whitespace() {
            continue;
        }
        let v = val(c).ok_or("invalid base64")?;
        buf = (buf << 6) | u32::from(v);
        n += 1;
        if n == 4 {
            out.push((buf >> 16) as u8);
            out.push((buf >> 8) as u8);
            out.push(buf as u8);
            buf = 0;
            n = 0;
        }
    }
    match n {
        0 => {}
        2 => out.push((buf >> 4) as u8),
        3 => {
            out.push((buf >> 10) as u8);
            out.push((buf >> 2) as u8);
        }
        _ => return Err("invalid base64 length"),
    }
    Ok(out)
}

fn f16_to_f32(h: u16) -> f32 {
    let s = (h as u32 & 0x8000) << 16;
    let e = (h >> 10) & 0x1f;
    let m = h & 0x3ff;
    let bits = if e == 0 {
        if m == 0 {
            s
        } else {
            let mut m = m as u32;
            let mut exp = 127 - 15 + 1;
            while m & 0x400 == 0 {
                m <<= 1;
                exp -= 1;
            }
            m &= 0x3ff;
            s | (exp << 23) | (m << 13)
        }
    } else if e == 31 {
        s | 0x7f80_0000 | ((m as u32) << 13)
    } else {
        s | ((((e as u32) + (127 - 15)) << 23) | ((m as u32) << 13))
    };
    f32::from_bits(bits)
}

pub fn f32_to_f16(f: f32) -> u16 {
    let x = f.to_bits();
    let sign = ((x >> 16) as u16) & 0x8000;
    let mut exp = ((x >> 23) & 0xff) as i32;
    let mut frac = x & 0x7f_ffff;
    if exp == 255 {
        if frac == 0 {
            return sign | 0x7c00;
        }
        return sign | 0x7c00 | ((frac >> 13) as u16);
    }
    if exp == 0 {
        return sign;
    }
    exp -= 127 - 15;
    if exp >= 31 {
        return sign | 0x7c00;
    }
    if exp <= 0 {
        if exp < -10 {
            return sign;
        }
        frac |= 0x800000;
        let shift = (1 - exp) as u32 + 13;
        let rounded = (frac + (1 << (shift - 1))) >> shift;
        return sign | (rounded as u16);
    }
    let rounded = frac + 0x1000;
    if rounded & 0x800000 != 0 {
        exp += 1;
        frac = 0;
    } else {
        frac = rounded;
    }
    if exp >= 31 {
        return sign | 0x7c00;
    }
    sign | ((exp as u16) << 10) | ((frac >> 13) as u16)
}

fn parse_zones(
    src: &str,
    obj: &serde_json::Map<String, serde_json::Value>,
    n_zones: usize,
    feature_len: usize,
) -> Result<Vec<ZoneSpec>, String> {
    let arr = obj
        .get("zones")
        .and_then(|v| v.as_array())
        .ok_or_else(|| format!("{src}: missing field 'zones'"))?;
    if arr.len() != n_zones {
        return Err(format!("{src}: bad field 'zones' (want {n_zones})"));
    }
    let mut out = Vec::with_capacity(n_zones);
    for (zi, z) in arr.iter().enumerate() {
        let o = z
            .as_object()
            .ok_or_else(|| format!("{src}: bad field 'zones'"))?;
        let id_offset =
            o.get("id_offset")
                .and_then(|v| v.as_u64().or_else(|| v.as_i64().map(|n| n as u64)))
                .ok_or_else(|| format!("{src}: bad field 'id_offset'"))? as usize;
        let count = o
            .get("count")
            .and_then(|v| v.as_u64().or_else(|| v.as_i64().map(|n| n as u64)))
            .ok_or_else(|| format!("{src}: bad field 'count'"))? as usize;
        let hist_offset = match o.get("hist_offset") {
            None | Some(serde_json::Value::Null) => None,
            Some(v) => Some(
                v.as_u64()
                    .or_else(|| v.as_i64().map(|n| n as u64))
                    .ok_or_else(|| format!("{src}: bad field 'hist_offset'"))?
                    as usize,
            ),
        };
        let stride = match o.get("stride") {
            None | Some(serde_json::Value::Null) => 1usize,
            Some(v) => {
                let Some(n) = v.as_u64() else {
                    return Err(format!("{src}: bad field 'stride'"));
                };
                if n < 1 {
                    return Err(format!("{src}: bad field 'stride'"));
                }
                usize::try_from(n).map_err(|_| format!("{src}: bad field 'stride'"))?
            }
        };
        if zi < 13 && stride != 1 {
            return Err(format!("{src}: bad field 'stride'"));
        }
        if id_offset.saturating_add(count) > IDS_LEN_V3 {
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
            if last >= feature_len {
                return Err(format!("{src}: bad field 'zones' (hist range)"));
            }
        }
        out.push(ZoneSpec {
            id_offset,
            count,
            hist_offset,
            stride,
        });
    }
    Ok(out)
}

fn req_u32_vec(
    src: &str,
    obj: &serde_json::Map<String, serde_json::Value>,
    key: &str,
) -> Result<Vec<u32>, String> {
    let arr = obj
        .get(key)
        .and_then(|v| v.as_array())
        .ok_or_else(|| format!("{src}: missing field '{key}'"))?;
    arr.iter()
        .map(|x| {
            x.as_u64()
                .or_else(|| x.as_i64().map(|n| n as u64))
                .map(|n| n as u32)
                .ok_or_else(|| format!("{src}: bad field '{key}'"))
        })
        .collect()
}

fn req_f32_vec(
    src: &str,
    obj: &serde_json::Map<String, serde_json::Value>,
    key: &str,
    n: usize,
) -> Result<Vec<f32>, String> {
    let arr = obj
        .get(key)
        .and_then(|v| v.as_array())
        .ok_or_else(|| format!("{src}: missing field '{key}'"))?;
    if arr.len() != n {
        return Err(format!(
            "{src}: bad field '{key}' (len {} want {n})",
            arr.len()
        ));
    }
    arr.iter()
        .map(|x| {
            x.as_f64()
                .map(|n| n as f32)
                .ok_or_else(|| format!("{src}: bad field '{key}'"))
        })
        .collect()
}

/// Encoding-3 zone layout (same as the value nets).
pub fn encoding3_zones() -> Vec<serde_json::Value> {
    let z = |name: &str, id_offset: usize, count: usize, hist: Option<usize>| {
        let mut o = serde_json::json!({
            "name": name,
            "id_offset": id_offset,
            "count": count,
        });
        if let Some(h) = hist {
            o["hist_offset"] = serde_json::json!(h);
        } else {
            o["hist_offset"] = serde_json::Value::Null;
        }
        o
    };
    vec![
        z("own_hand", 0, 9, None),
        z("own_deck", 9, 96, Some(353)),
        z("opp_board", 105, 5, None),
        z("own_board", 110, 5, None),
        z("opp_pool", 115, 96, Some(449)),
        z("own_crests", 220, 5, None),
        z("opp_crests", 225, 5, None),
        z("own_amulet_soon", 110, 5, Some(567)),
        z("opp_amulet_soon", 105, 5, Some(572)),
        z("own_entered", 9, 96, Some(577)),
        z("opp_entered", 115, 96, Some(673)),
        z("own_cemetery", 9, 96, Some(769)),
        z("opp_cemetery", 115, 96, Some(865)),
    ]
}

/// Encoding-3 zones plus `own_hand_boosts` (Spellboost of each own-hand slot, tied to the card).
pub fn encoding3_zones_with_hand_boosts() -> Vec<serde_json::Value> {
    let mut z = encoding3_zones();
    z.push(serde_json::json!({
        "name": "own_hand_boosts",
        "id_offset": 0,
        "count": 9,
        "hist_offset": 108,
    }));
    z
}

/// Encoding-3 zones plus Spellboost and board-stride extra zones (attack / defence / evolved / sequence / granted).
pub fn encoding3_zones_with_board_strides() -> Vec<serde_json::Value> {
    let mut z = encoding3_zones_with_hand_boosts();
    let board = |name: &str, id_offset: usize, hist: usize| {
        serde_json::json!({
            "name": name,
            "id_offset": id_offset,
            "count": 5,
            "hist_offset": hist,
            "stride": 20,
        })
    };
    z.extend([
        board("own_board_atk", 110, 153),
        board("own_board_def", 110, 154),
        board("own_board_evo", 110, 156),
        board("own_board_step", 110, 170),
        board("own_board_given", 110, 171),
        board("opp_board_atk", 105, 253),
        board("opp_board_def", 105, 254),
        board("opp_board_evo", 105, 256),
        board("opp_board_step", 105, 270),
        board("opp_board_given", 105, 271),
    ]);
    z
}

pub fn encode_f16_array(data: &[f32], shape: &[usize]) -> serde_json::Value {
    let mut bytes = Vec::with_capacity(data.len() * 2);
    for &x in data {
        bytes.extend_from_slice(&f32_to_f16(x).to_le_bytes());
    }
    serde_json::json!({
        "shape": shape,
        "data": encode_b64(&bytes),
    })
}

fn encode_b64(bytes: &[u8]) -> String {
    const T: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    let mut i = 0;
    while i + 3 <= bytes.len() {
        let n = ((bytes[i] as u32) << 16) | ((bytes[i + 1] as u32) << 8) | (bytes[i + 2] as u32);
        out.push(T[((n >> 18) & 63) as usize] as char);
        out.push(T[((n >> 12) & 63) as usize] as char);
        out.push(T[((n >> 6) & 63) as usize] as char);
        out.push(T[(n & 63) as usize] as char);
        i += 3;
    }
    match bytes.len() - i {
        1 => {
            let n = (bytes[i] as u32) << 16;
            out.push(T[((n >> 18) & 63) as usize] as char);
            out.push(T[((n >> 12) & 63) as usize] as char);
            out.push('=');
            out.push('=');
        }
        2 => {
            let n = ((bytes[i] as u32) << 16) | ((bytes[i + 1] as u32) << 8);
            out.push(T[((n >> 18) & 63) as usize] as char);
            out.push(T[((n >> 12) & 63) as usize] as char);
            out.push(T[((n >> 6) & 63) as usize] as char);
            out.push('=');
        }
        _ => {}
    }
    out
}

/// Seeded random model for tests. Tiny: `h=16,e=8,m=12,a=10,o=6`. Real sizes pass the v1 dims.
/// Vocab is `[0, 1001, 1002, …]` so every real card maps to 0 (the count-zone bug is invisible).
pub fn random_policy_json(
    seed: u64,
    h: usize,
    e: usize,
    m: usize,
    a: usize,
    o: usize,
    vlen: usize,
    kdim: usize,
) -> String {
    let mut vocab = vec![0u32; vlen];
    for i in 1..vlen {
        vocab[i] = 1000 + i as u32;
    }
    random_policy_json_with_vocab(seed, h, e, m, a, o, kdim, &vocab)
}

/// Like [`random_policy_json`] but the model's card names are `vocab` (`vocab[0] == 0`).
pub fn random_policy_json_with_vocab(
    seed: u64,
    h: usize,
    e: usize,
    m: usize,
    a: usize,
    o: usize,
    kdim: usize,
    vocab: &[u32],
) -> String {
    random_policy_json_with_vocab_zones(seed, h, e, m, a, o, kdim, vocab, &encoding3_zones())
}

/// Like [`random_policy_json_with_vocab`] with an extra `own_hand_boosts` zone.
pub fn random_policy_json_with_hand_boosts(
    seed: u64,
    h: usize,
    e: usize,
    m: usize,
    a: usize,
    o: usize,
    kdim: usize,
    vocab: &[u32],
) -> String {
    random_policy_json_with_vocab_zones(
        seed,
        h,
        e,
        m,
        a,
        o,
        kdim,
        vocab,
        &encoding3_zones_with_hand_boosts(),
    )
}

/// Like [`random_policy_json_with_vocab`] with caller-supplied zones (stride extras, etc.).
pub fn random_policy_json_with_zones(
    seed: u64,
    h: usize,
    e: usize,
    m: usize,
    a: usize,
    o: usize,
    kdim: usize,
    vocab: &[u32],
    zones: &[serde_json::Value],
) -> String {
    random_policy_json_with_vocab_zones(seed, h, e, m, a, o, kdim, vocab, zones)
}

fn random_policy_json_with_vocab_zones(
    seed: u64,
    h: usize,
    e: usize,
    m: usize,
    a: usize,
    o: usize,
    kdim: usize,
    vocab: &[u32],
    zones: &[serde_json::Value],
) -> String {
    let feat = FEAT_LEN;
    let n_zones = zones.len();
    let vlen = vocab.len();
    let mut rng = seed;
    let mut next = || {
        rng = rng.wrapping_mul(6364136223846793005).wrapping_add(1);
        let u = (rng >> 33) as i32;
        (u as f32) * (1.0 / 2147483648.0) * 0.05
    };
    let mut f = vec![0.0f32; feat * h];
    for x in &mut f {
        *x = next();
    }
    let mut b = vec![0.0f32; h];
    for x in &mut b {
        *x = next();
    }
    let mut c = vec![0.0f32; vlen * e];
    for x in &mut c {
        *x = next();
    }
    let mut mz = vec![0.0f32; n_zones * e * h];
    for x in &mut mz {
        *x = next();
    }
    let mut l2w = vec![0.0f32; m * h];
    for x in &mut l2w {
        *x = next();
    }
    let mut l2b = vec![0.0f32; m];
    for x in &mut l2b {
        *x = next();
    }
    let mut stw = vec![0.0f32; a * m];
    for x in &mut stw {
        *x = next();
    }
    let mut stb = vec![0.0f32; a];
    for x in &mut stb {
        *x = next();
    }
    let mut kind = vec![0.0f32; N_KINDS * kdim];
    for x in &mut kind {
        *x = next();
    }
    let act_in = kdim + 2 * e + NUM;
    let mut actw = vec![0.0f32; a * act_in];
    for x in &mut actw {
        *x = next();
    }
    let mut actb = vec![0.0f32; a];
    for x in &mut actb {
        *x = next();
    }
    let mut o1w = vec![0.0f32; o * a];
    for x in &mut o1w {
        *x = next();
    }
    let mut o1b = vec![0.0f32; o];
    for x in &mut o1b {
        *x = next();
    }
    let mut o2w = vec![0.0f32; o];
    for x in &mut o2w {
        *x = next();
    }
    let o2b = vec![next()];
    let mut mean = vec![0.0f32; feat];
    let mut stdv = vec![1.0f32; feat];
    for i in 0..feat {
        mean[i] = next() * 0.1;
        stdv[i] = 0.5 + next().abs();
    }
    let mut arrays = serde_json::Map::new();
    arrays.insert("f".into(), encode_f16_array(&f, &[feat, h]));
    arrays.insert("b".into(), encode_f16_array(&b, &[h]));
    arrays.insert("C".into(), encode_f16_array(&c, &[vlen, e]));
    arrays.insert("M".into(), encode_f16_array(&mz, &[n_zones, e, h]));
    arrays.insert("l2w".into(), encode_f16_array(&l2w, &[m, h]));
    arrays.insert("l2b".into(), encode_f16_array(&l2b, &[m]));
    arrays.insert("stw".into(), encode_f16_array(&stw, &[a, m]));
    arrays.insert("stb".into(), encode_f16_array(&stb, &[a]));
    arrays.insert("kind".into(), encode_f16_array(&kind, &[N_KINDS, kdim]));
    arrays.insert("actw".into(), encode_f16_array(&actw, &[a, act_in]));
    arrays.insert("actb".into(), encode_f16_array(&actb, &[a]));
    arrays.insert("o1w".into(), encode_f16_array(&o1w, &[o, a]));
    arrays.insert("o1b".into(), encode_f16_array(&o1b, &[o]));
    arrays.insert("o2w".into(), encode_f16_array(&o2w, &[o]));
    arrays.insert("o2b".into(), encode_f16_array(&o2b, &[1]));
    let doc = serde_json::json!({
        "version": "arena-policy-v1",
        "vocab": vocab,
        "feat_mean": mean,
        "feat_std": stdv,
        "dead_inputs": [7, 8],
        "zones": zones,
        "arrays": arrays,
    });
    serde_json::to_string(&doc).expect("json")
}

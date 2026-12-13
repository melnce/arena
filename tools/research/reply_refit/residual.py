"""Residual order-net forward (numpy + torch) and JSON export matching v59."""

from __future__ import annotations

import bisect
import json
from copy import deepcopy
from pathlib import Path
from typing import Any

import numpy as np

FEATURE_LEN = 961
IDS_LEN = 230
N_ZONES = 13
EMB_DIM = 8
HIDDEN = 64
VOCAB_LEN = 245
CLIP_DEFAULT = 5.0
SCALE_DEFAULT = 60.0

REPO_ROOT = Path(__file__).resolve().parents[3]
V59_PATH = REPO_ROOT / "engine" / "models" / "h0-order-v59.json"


def _id_index(vocab: list[int], card_id: int) -> int:
    i = bisect.bisect_left(vocab, card_id)
    if i < len(vocab) and vocab[i] == card_id:
        return i
    return 0


def _slot_count(features: np.ndarray, zone: dict, slot: int) -> float:
    h = zone.get("hist_offset")
    if h is None:
        return 1.0
    return float(features[h + slot])


def residual_value(
    model: dict,
    features: np.ndarray,
    ids: np.ndarray,
    *,
    clip: float,
) -> float:
    """Dense float64 reference: standardize → linear + zone → MLP on [x‖e] → scale·tanh.

    Matches ``py/tests/test_order_residual.py`` and the engine residual path.
    """
    mean = np.asarray(model["feat_mean"], dtype=np.float64)
    std = np.asarray(model["feat_std"], dtype=np.float64)
    f = np.asarray(features, dtype=np.float64)
    x = (f - mean) / std
    if clip > 0:
        x = np.clip(x, -clip, clip)

    vocab = model["vocab"]
    zones = model["zones"]
    lin = model["linear"]
    pre = float(lin["b"])
    w = np.asarray(lin["w"], dtype=np.float64)
    pre += float(np.dot(w, x))
    for z, zone in enumerate(zones):
        table = np.asarray(lin["zone_w"][z], dtype=np.float64)
        off = zone["id_offset"]
        for slot in range(zone["count"]):
            count = _slot_count(f, zone, slot)
            if zone.get("hist_offset") is not None and count == 0.0:
                continue
            idx = _id_index(vocab, int(ids[off + slot]))
            pre += count * table[idx]

    mlp = model["mlp"]
    emb_dim = len(mlp["emb"][0][0])
    emb_parts: list[np.ndarray] = []
    for z, zone in enumerate(zones):
        ez = np.zeros(emb_dim, dtype=np.float64)
        table = mlp["emb"][z]
        off = zone["id_offset"]
        for slot in range(zone["count"]):
            count = _slot_count(f, zone, slot)
            if zone.get("hist_offset") is not None and count == 0.0:
                continue
            idx = _id_index(vocab, int(ids[off + slot]))
            ez += count * np.asarray(table[idx], dtype=np.float64)
        emb_parts.append(ez)
    e = np.concatenate(emb_parts)
    w1 = np.asarray(mlp["w1"], dtype=np.float64)
    b1 = np.asarray(mlp["b1"], dtype=np.float64)
    w2 = np.asarray(mlp["w2"], dtype=np.float64)
    inp = np.concatenate([x, e])
    h = np.maximum(0.0, w1 @ inp + b1)
    pre += float(mlp["b2"]) + float(np.dot(w2, h))
    return float(model["scale"]) * float(np.tanh(pre))


def residual_values_batch(
    model: dict,
    features: np.ndarray,
    ids: np.ndarray,
    *,
    clip: float,
) -> np.ndarray:
    """Vectorised-enough loop over rows (N, 961) / (N, 230)."""
    n = int(features.shape[0])
    out = np.empty(n, dtype=np.float64)
    for i in range(n):
        out[i] = residual_value(model, features[i], ids[i], clip=clip)
    return out


def load_model(path: Path | str) -> dict:
    return json.loads(Path(path).read_text(encoding="utf-8"))


def model_key_shapes(model: dict) -> dict[str, Any]:
    """Architecture fingerprint: keys and array shapes, not weight values."""
    lin = model["linear"]
    mlp = model["mlp"]
    zones = [
        (z["name"], int(z["id_offset"]), int(z["count"]), z.get("hist_offset"))
        for z in model["zones"]
    ]
    return {
        "top": sorted(k for k in model.keys() if k != "trained_on"),
        "arch": model["arch"],
        "encoding": model["encoding"],
        "feature_len": model["feature_len"],
        "scale": model["scale"],
        "vocab_len": len(model["vocab"]),
        "vocab0": model["vocab"][0],
        "zones": zones,
        "feat_mean": len(model["feat_mean"]),
        "feat_std": len(model["feat_std"]),
        "linear_keys": sorted(lin.keys()),
        "linear_w": len(lin["w"]),
        "linear_zone_w": [len(lin["zone_w"]), len(lin["zone_w"][0])],
        "mlp_keys": sorted(mlp.keys()),
        "emb": [len(mlp["emb"]), len(mlp["emb"][0]), len(mlp["emb"][0][0])],
        "w1": [len(mlp["w1"]), len(mlp["w1"][0])],
        "b1": len(mlp["b1"]),
        "w2": len(mlp["w2"]),
    }


def assert_v59_shapes(model: dict, v59: dict | None = None) -> None:
    if v59 is None:
        v59 = load_model(V59_PATH)
    got = model_key_shapes(model)
    want = model_key_shapes(v59)
    if got != want:
        raise SystemExit(f"model shapes/keys differ from v59:\n got={got}\nwant={want}")


def _to_list(arr) -> list:
    if isinstance(arr, np.ndarray):
        if arr.ndim == 0:
            return float(arr)
        return arr.tolist()
    return arr


def export_residual_json(
    template: dict,
    *,
    feat_mean: np.ndarray,
    feat_std: np.ndarray,
    linear_w: np.ndarray,
    linear_b: float,
    zone_w: np.ndarray,
    emb: np.ndarray,
    w1: np.ndarray,
    b1: np.ndarray,
    w2: np.ndarray,
    b2: float,
    trained_on: dict,
    path: Path,
) -> dict:
    """Write a residual JSON with the same keys/shapes as ``template`` (v59)."""
    out = deepcopy(template)
    out["feat_mean"] = np.asarray(feat_mean, dtype=np.float64).tolist()
    out["feat_std"] = np.asarray(feat_std, dtype=np.float64).tolist()
    out["linear"] = {
        "w": np.asarray(linear_w, dtype=np.float64).tolist(),
        "b": float(linear_b),
        "zone_w": np.asarray(zone_w, dtype=np.float64).tolist(),
    }
    out["mlp"] = {
        "emb": np.asarray(emb, dtype=np.float64).tolist(),
        "w1": np.asarray(w1, dtype=np.float64).tolist(),
        "b1": np.asarray(b1, dtype=np.float64).tolist(),
        "w2": np.asarray(w2, dtype=np.float64).tolist(),
        "b2": float(b2),
    }
    # Engine requires vocab-index 0 of stacked encoding-3 zones to stay 0.
    zw = np.asarray(out["linear"]["zone_w"], dtype=np.float64)
    for row in zw[5:]:
        row[0] = 0.0
    out["linear"]["zone_w"] = zw.tolist()
    out["trained_on"] = trained_on
    assert_v59_shapes(out, template)
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(json.dumps(out, separators=(",", ":")), encoding="utf-8")
    return out


def build_id_index(vocab: list[int]) -> dict[int, int]:
    return {int(c): i for i, c in enumerate(vocab)}


def ids_to_vocab_index(ids: np.ndarray, index: dict[int, int]) -> np.ndarray:
    arr = np.asarray(ids)
    if arr.size == 0:
        return arr.astype(np.int64)
    max_id = int(arr.max())
    table = np.zeros(max_id + 1, dtype=np.int64)
    for cid, idx in index.items():
        if 0 <= cid <= max_id:
            table[cid] = idx
    return table[arr]

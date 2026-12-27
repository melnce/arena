#!/usr/bin/env python3
"""Listwise softmax trainer for a residual oorder net. Warm-starts from v59."""

from __future__ import annotations

import argparse
import json
import sys
import time
from pathlib import Path
from typing import Any

import numpy as np

_HERE = Path(__file__).resolve().parent
if str(_HERE) not in sys.path:
    sys.path.insert(0, str(_HERE))

from residual import (  # noqa: E402
    CLIP_DEFAULT,
    V59_PATH,
    assert_v59_shapes,
    build_id_index,
    export_residual_json,
    ids_to_vocab_index,
    load_model,
    residual_value,
)

SPLIT_CODE = {"train": 0, "val": 1, "holdout": 2}


def iter_shards(rows_dir: Path) -> list[Path]:
    return sorted(rows_dir.glob("*.npz"))


def load_shard(path: Path) -> dict[str, Any]:
    data = np.load(path, allow_pickle=True)
    meta = list(data["meta"])
    return {
        "features": np.asarray(data["features"], dtype=np.float32),
        "ids": np.asarray(data["ids"], dtype=np.uint32),
        "starts": np.asarray(data["starts"], dtype=np.int64),
        "n_legal": np.asarray(data["n_legal"], dtype=np.int32),
        "chosen": np.asarray(data["chosen"], dtype=np.int32),
        "engine_scores": np.asarray(data["engine_scores"], dtype=np.float32),
        "meta": meta,
        "path": path,
    }


def filter_split(shard: dict[str, Any], split: str) -> dict[str, Any] | None:
    keep = [i for i, m in enumerate(shard["meta"]) if m["split"] == split]
    if not keep:
        return None
    starts = []
    n_legal = []
    chosen = []
    meta = []
    feat_parts = []
    id_parts = []
    eng_parts = []
    off = 0
    for i in keep:
        s = int(shard["starts"][i])
        n = int(shard["n_legal"][i])
        feat_parts.append(shard["features"][s : s + n])
        id_parts.append(shard["ids"][s : s + n])
        eng_parts.append(shard["engine_scores"][s : s + n])
        starts.append(off)
        n_legal.append(n)
        chosen.append(int(shard["chosen"][i]))
        meta.append(shard["meta"][i])
        off += n
    return {
        "features": np.concatenate(feat_parts, axis=0),
        "ids": np.concatenate(id_parts, axis=0),
        "starts": np.asarray(starts, dtype=np.int64),
        "n_legal": np.asarray(n_legal, dtype=np.int32),
        "chosen": np.asarray(chosen, dtype=np.int32),
        "engine_scores": np.concatenate(eng_parts, axis=0),
        "meta": meta,
    }


def concat_shards(parts: list[dict[str, Any]]) -> dict[str, Any]:
    if len(parts) == 1:
        return parts[0]
    starts = []
    n_legal = []
    chosen = []
    meta = []
    feat = []
    ids = []
    eng = []
    off = 0
    for p in parts:
        feat.append(p["features"])
        ids.append(p["ids"])
        eng.append(p["engine_scores"])
        for i, n in enumerate(p["n_legal"]):
            starts.append(off)
            n_legal.append(int(n))
            chosen.append(int(p["chosen"][i]))
            meta.append(p["meta"][i])
            off += int(n)
    return {
        "features": np.concatenate(feat, axis=0),
        "ids": np.concatenate(ids, axis=0),
        "starts": np.asarray(starts, dtype=np.int64),
        "n_legal": np.asarray(n_legal, dtype=np.int32),
        "chosen": np.asarray(chosen, dtype=np.int32),
        "engine_scores": np.concatenate(eng, axis=0),
        "meta": meta,
    }


def load_split(rows_dir: Path, split: str, archives: list[str] | None) -> dict[str, Any]:
    parts = []
    for path in iter_shards(rows_dir):
        raw = load_shard(path)
        if archives:
            raw["meta"] = [
                m if m["archive"] in archives else {**m, "split": "_drop"}
                for m in raw["meta"]
            ]
        got = filter_split(raw, split)
        if got is not None:
            parts.append(got)
    if not parts:
        return None
    return concat_shards(parts)


class ResidualModule:
    def __init__(self, model: dict, torch):
        self.torch = torch
        nn = torch.nn
        self.clip = CLIP_DEFAULT
        self.scale = float(model["scale"])
        self.zones = model["zones"]
        mean = np.asarray(model["feat_mean"], dtype=np.float32)
        std = np.asarray(model["feat_std"], dtype=np.float32)
        lin = model["linear"]
        mlp = model["mlp"]
        self.feat_mean = nn.Parameter(torch.tensor(mean), requires_grad=False)
        self.feat_std = nn.Parameter(torch.tensor(std), requires_grad=False)
        self.linear_w = nn.Parameter(torch.tensor(np.asarray(lin["w"], dtype=np.float32)))
        self.linear_b = nn.Parameter(torch.tensor(float(lin["b"]), dtype=torch.float32))
        self.zone_w = nn.Parameter(torch.tensor(np.asarray(lin["zone_w"], dtype=np.float32)))
        self.emb = nn.Parameter(torch.tensor(np.asarray(mlp["emb"], dtype=np.float32)))
        self.w1 = nn.Parameter(torch.tensor(np.asarray(mlp["w1"], dtype=np.float32)))
        self.b1 = nn.Parameter(torch.tensor(np.asarray(mlp["b1"], dtype=np.float32)))
        self.w2 = nn.Parameter(torch.tensor(np.asarray(mlp["w2"], dtype=np.float32)))
        self.b2 = nn.Parameter(torch.tensor(float(mlp["b2"]), dtype=torch.float32))

    def parameters(self):
        return [
            self.linear_w,
            self.linear_b,
            self.zone_w,
            self.emb,
            self.w1,
            self.b1,
            self.w2,
            self.b2,
        ]

    def scores(self, features, ids_idx):
        torch = self.torch
        x = (features - self.feat_mean) / self.feat_std
        x = torch.clamp(x, -self.clip, self.clip)
        pre = self.linear_b + (x * self.linear_w).sum(dim=-1)
        emb_parts = []
        for z, zone in enumerate(self.zones):
            off = int(zone["id_offset"])
            count_n = int(zone["count"])
            idx = ids_idx[:, off : off + count_n]
            if zone.get("hist_offset") is not None:
                h0 = int(zone["hist_offset"])
                count = features[:, h0 : h0 + count_n]
                count = count * (count != 0).to(count.dtype)
            else:
                count = torch.ones(
                    features.shape[0],
                    count_n,
                    dtype=features.dtype,
                    device=features.device,
                )
            pre = pre + (self.zone_w[z][idx] * count).sum(dim=-1)
            ez = self.emb[z][idx]
            emb_parts.append((ez * count.unsqueeze(-1)).sum(dim=1))
        e = torch.cat(emb_parts, dim=-1)
        inp = torch.cat([x, e], dim=-1)
        h = torch.relu(inp @ self.w1.T + self.b1)
        pre = pre + self.b2 + (h * self.w2).sum(dim=-1)
        return float(self.scale) * torch.tanh(pre)

    def numpy_export(self) -> dict[str, Any]:
        def cpu(t):
            return t.detach().cpu().numpy()

        return {
            "feat_mean": cpu(self.feat_mean),
            "feat_std": cpu(self.feat_std),
            "linear_w": cpu(self.linear_w),
            "linear_b": float(self.linear_b.detach().cpu()),
            "zone_w": cpu(self.zone_w),
            "emb": cpu(self.emb),
            "w1": cpu(self.w1),
            "b1": cpu(self.b1),
            "w2": cpu(self.w2),
            "b2": float(self.b2.detach().cpu()),
        }


def listwise_loss(scores, starts, n_legal, chosen, temperature: float, torch):
    """Mean softmax CE over decisions. scores is 1-d over concatenated actions."""
    losses = []
    for s, n, c in zip(starts.tolist(), n_legal.tolist(), chosen.tolist()):
        s = int(s)
        n = int(n)
        chunk = scores[s : s + n] / temperature
        logp = chunk - torch.logsumexp(chunk, dim=0)
        losses.append(-logp[int(c)])
    return torch.stack(losses).mean()


def metrics_for(scores: np.ndarray, data: dict[str, Any], temperature: float) -> dict[str, Any]:
    starts = data["starts"]
    n_legal = data["n_legal"]
    chosen = data["chosen"]
    meta = data["meta"]
    top1 = 0
    logloss = 0.0
    n = len(chosen)
    by_deck: dict[str, list[float]] = {}
    by_deck_top: dict[str, list[int]] = {}
    for i in range(n):
        s = int(starts[i])
        k = int(n_legal[i])
        c = int(chosen[i])
        sc = scores[s : s + k].astype(np.float64)
        pred = int(np.argmax(sc))
        hit = int(pred == c)
        top1 += hit
        z = sc / temperature
        z = z - np.max(z)
        p = np.exp(z)
        p = p / p.sum()
        ll = float(-np.log(max(p[c], 1e-12)))
        logloss += ll
        deck = str(meta[i]["deck"])
        by_deck.setdefault(deck, []).append(ll)
        by_deck_top.setdefault(deck, []).append(hit)
    per_list = {
        d: {
            "n": len(by_deck[d]),
            "logloss": float(np.mean(by_deck[d])),
            "top1": float(np.mean(by_deck_top[d])),
        }
        for d in sorted(by_deck)
    }
    return {
        "n": n,
        "top1": top1 / max(n, 1),
        "logloss": logloss / max(n, 1),
        "per_list": per_list,
    }


def numpy_scores(model: dict, data: dict[str, Any]) -> np.ndarray:
    feats = data["features"]
    ids = data["ids"]
    out = np.empty(feats.shape[0], dtype=np.float64)
    for i in range(feats.shape[0]):
        out[i] = residual_value(model, feats[i], ids[i], clip=CLIP_DEFAULT)
    return out


def torch_scores(net: ResidualModule, data: dict[str, Any], index: dict[int, int], torch, chunk: int = 512):
    feats = data["features"]
    ids = ids_to_vocab_index(data["ids"], index)
    out = np.empty(feats.shape[0], dtype=np.float64)
    net_params_device = net.linear_w.device
    with torch.no_grad():
        for i in range(0, feats.shape[0], chunk):
            f = torch.tensor(feats[i : i + chunk], dtype=torch.float32, device=net_params_device)
            ix = torch.tensor(ids[i : i + chunk], dtype=torch.int64, device=net_params_device)
            out[i : i + chunk] = net.scores(f, ix).cpu().numpy()
    return out


def train_one(
    *,
    name: str,
    v59: dict,
    train_dir: Path,
    train_archives: list[str] | None,
    val: dict[str, Any],
    hold: dict[str, Any] | None,
    temperature: float,
    lr: float,
    seed: int,
    max_epochs: int,
    patience: int,
    batch_decisions: int,
    warm: bool,
    out_json: Path,
    report_path: Path,
) -> dict[str, Any]:
    import torch

    torch.manual_seed(seed)
    np.random.seed(seed)
    if warm:
        model = v59
    else:
        model = json.loads(json.dumps(v59))
        rng = np.random.default_rng(seed)
        model["linear"]["w"] = rng.normal(0, 0.02, size=len(model["linear"]["w"])).tolist()
        model["linear"]["b"] = 0.0
        zw = np.asarray(model["linear"]["zone_w"], dtype=np.float32)
        model["linear"]["zone_w"] = (rng.normal(0, 0.02, size=zw.shape)).tolist()
        emb = np.asarray(model["mlp"]["emb"], dtype=np.float32)
        model["mlp"]["emb"] = rng.normal(0, 0.02, size=emb.shape).tolist()
        w1 = np.asarray(model["mlp"]["w1"], dtype=np.float32)
        model["mlp"]["w1"] = rng.normal(0, 0.02, size=w1.shape).tolist()
        model["mlp"]["b1"] = np.zeros(w1.shape[0]).tolist()
        model["mlp"]["w2"] = rng.normal(0, 0.02, size=w1.shape[0]).tolist()
        model["mlp"]["b2"] = 0.0

    net = ResidualModule(model, torch)
    opt = torch.optim.Adam(net.parameters(), lr=lr)
    index = build_id_index(v59["vocab"])
    shard_paths = iter_shards(train_dir)
    n_train = 0
    n_train_actions = 0
    archives: set[str] = set()
    best_val = float("inf")
    best_epoch = -1
    best_state = net.numpy_export()
    history = []
    t0 = time.perf_counter()
    stall = 0

    def shard_train(raw: dict[str, Any]) -> dict[str, Any] | None:
        if train_archives:
            raw = dict(raw)
            raw["meta"] = [
                m if m["archive"] in train_archives else {**m, "split": "_drop"}
                for m in raw["meta"]
            ]
        return filter_split(raw, "train")

    def decision_batch(data: dict[str, Any], idx: np.ndarray) -> tuple:
        feat = []
        ids = []
        starts = []
        n_legal = []
        chosen = []
        off = 0
        for j in idx:
            s = int(data["starts"][j])
            n = int(data["n_legal"][j])
            feat.append(data["features"][s : s + n])
            ids.append(data["ids"][s : s + n])
            starts.append(off)
            n_legal.append(n)
            chosen.append(int(data["chosen"][j]))
            off += n
        f = torch.tensor(np.concatenate(feat, axis=0), dtype=torch.float32)
        ix = torch.tensor(
            ids_to_vocab_index(np.concatenate(ids, axis=0), index), dtype=torch.int64
        )
        return f, ix, starts, n_legal, chosen

    for epoch in range(1, max_epochs + 1):
        net_losses = []
        n_train = 0
        n_train_actions = 0
        archives.clear()
        rng_epoch = np.random.default_rng(seed + epoch)
        order_files = list(shard_paths)
        rng_epoch.shuffle(order_files)
        for path in order_files:
            raw = load_shard(path)
            data = shard_train(raw)
            del raw
            if data is None:
                continue
            n_dec = len(data["chosen"])
            n_train += n_dec
            n_train_actions += int(data["features"].shape[0])
            archives.update(m["archive"] for m in data["meta"])
            order = np.arange(n_dec)
            rng_epoch.shuffle(order)
            for b0 in range(0, n_dec, batch_decisions):
                idx = order[b0 : b0 + batch_decisions]
                f, ix, starts, n_legal, chosen = decision_batch(data, idx)
                opt.zero_grad()
                sc = net.scores(f, ix)
                loss = listwise_loss(
                    sc,
                    np.asarray(starts),
                    np.asarray(n_legal),
                    np.asarray(chosen),
                    temperature,
                    torch,
                )
                loss.backward()
                torch.nn.utils.clip_grad_norm_(net.parameters(), 5.0)
                opt.step()
                net_losses.append(float(loss.detach()))
            del data
        val_scores = torch_scores(net, val, index, torch)
        val_m = metrics_for(val_scores, val, temperature)
        row = {
            "epoch": epoch,
            "train_loss": float(np.mean(net_losses)) if net_losses else None,
            "val_logloss": val_m["logloss"],
            "val_top1": val_m["top1"],
            "n_train": n_train,
        }
        history.append(row)
        print(row, flush=True)
        if val_m["logloss"] < best_val - 1e-5:
            best_val = val_m["logloss"]
            best_epoch = epoch
            best_state = net.numpy_export()
            stall = 0
        else:
            stall += 1
            if stall >= patience:
                break

    train_s = time.perf_counter() - t0
    exported = export_residual_json(
        v59,
        **best_state,
        trained_on={
            "archives": sorted(archives),
            "split": {
                "data127": "train 70 / val 10 / holdout 20 (hash archive:index)",
                "data143": "train 90 / val 10 / holdout none",
            },
            "epochs": best_epoch,
            "max_epochs": max_epochs,
            "seed": seed,
            "temperature": temperature,
            "lr": lr,
            "warm_start": "h0-order-v59" if warm else None,
            "variant": name,
        },
        path=out_json,
    )
    loaded = load_model(out_json)
    assert_v59_shapes(loaded, v59)

    def eval_split(data: dict[str, Any] | None) -> dict[str, Any] | None:
        if data is None:
            return None
        v59_net = ResidualModule(v59, torch)
        v59_sc = torch_scores(v59_net, data, index, torch)
        ref_sc = numpy_scores(exported, data) if data["features"].shape[0] < 8000 else torch_scores(
            ResidualModule(exported, torch), data, index, torch
        )
        return {
            "v59": metrics_for(v59_sc, data, temperature),
            "refit": metrics_for(ref_sc, data, temperature),
        }

    report = {
        "name": name,
        "best_epoch": best_epoch,
        "best_val_logloss": best_val,
        "train_seconds": train_s,
        "history": history,
        "n_train": n_train,
        "n_train_actions": n_train_actions,
        "n_val": len(val["chosen"]),
        "n_holdout": None if hold is None else len(hold["chosen"]),
        "rss_mb": _rss_mb(),
        "validation": eval_split(val),
        "holdout": eval_split(hold),
        "out": str(out_json),
    }
    report_path.write_text(json.dumps(report, indent=2), encoding="utf-8")
    print(json.dumps({k: report[k] for k in report if k not in ("history", "validation", "holdout")}, indent=2))
    return report


def _rss_mb() -> float:
    try:
        with open("/proc/self/status", encoding="utf-8") as f:
            for line in f:
                if line.startswith("VmRSS:"):
                    return int(line.split()[1]) / 1024.0
    except OSError:
        return 0.0
    return 0.0


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("--rows", type=Path, required=True)
    ap.add_argument("--out-dir", type=Path, default=_HERE / "models")
    ap.add_argument("--temperature", type=float, default=3.0)
    ap.add_argument("--lr", type=float, default=3e-4)
    ap.add_argument("--seed", type=int, default=7)
    ap.add_argument("--max-epochs", type=int, default=12)
    ap.add_argument("--patience", type=int, default=3)
    ap.add_argument("--batch-decisions", type=int, default=256)
    ap.add_argument("--skip-fresh", action="store_true")
    args = ap.parse_args()

    v59 = load_model(V59_PATH)
    print("loading val/holdout...", flush=True)
    t_load = time.perf_counter()
    val = load_split(args.rows, "val", None)
    hold = None
    if val is None:
        print("no val split rows; using train split as val (smoke / tiny extract)", flush=True)
        val = load_split(args.rows, "train", None)
    if val is None:
        raise SystemExit("no train or val rows")
    print(
        f"loaded val={len(val['chosen'])} "
        f"in {time.perf_counter() - t_load:.1f}s rss={_rss_mb():.0f}MB",
        flush=True,
    )

    args.out_dir.mkdir(parents=True, exist_ok=True)
    warm_json = args.out_dir / "oorder-refit-warm.json"
    warm_rep = train_one(
        name="warm_v59_both",
        v59=v59,
        train_dir=args.rows,
        train_archives=None,
        val=val,
        hold=hold,
        temperature=args.temperature,
        lr=args.lr,
        seed=args.seed,
        max_epochs=args.max_epochs,
        patience=args.patience,
        batch_decisions=args.batch_decisions,
        warm=True,
        out_json=warm_json,
        report_path=args.out_dir / "report-warm.json",
    )
    reports = [warm_rep]
    if not args.skip_fresh:
        val127 = load_split(args.rows, "val", ["data127"]) or val
        var_json = args.out_dir / "oorder-refit-data127.json"
        var_rep = train_one(
            name="warm_v59_data127",
            v59=v59,
            train_dir=args.rows,
            train_archives=["data127"],
            val=val127,
            hold=hold,
            temperature=args.temperature,
            lr=args.lr,
            seed=args.seed,
            max_epochs=args.max_epochs,
            patience=args.patience,
            batch_decisions=args.batch_decisions,
            warm=True,
            out_json=var_json,
            report_path=args.out_dir / "report-data127.json",
        )
        reports.append(var_rep)

    # Choose on validation log-loss of the refit, never on holdout.
    chosen = min(reports, key=lambda r: r["best_val_logloss"])
    chosen_path = Path(chosen["out"])
    final = args.out_dir / "oorder-refit1.json"
    final.write_bytes(chosen_path.read_bytes())
    summary = {
        "chosen": chosen["name"],
        "chosen_val_logloss": chosen["best_val_logloss"],
        "candidates": [
            {"name": r["name"], "val_logloss": r["best_val_logloss"], "epoch": r["best_epoch"]}
            for r in reports
        ],
        "model": str(final),
    }
    (args.out_dir / "choice.json").write_text(json.dumps(summary, indent=2), encoding="utf-8")
    print(json.dumps(summary, indent=2), flush=True)

    hold = load_split(args.rows, "holdout", ["data127"])
    if hold is not None:
        import torch

        v59_net = ResidualModule(v59, torch)
        chosen_model = load_model(final)
        index = build_id_index(v59["vocab"])
        hold_metrics = {
            "v59": metrics_for(
                torch_scores(v59_net, hold, index, torch), hold, args.temperature
            ),
            "refit": metrics_for(
                torch_scores(ResidualModule(chosen_model, torch), hold, index, torch),
                hold,
                args.temperature,
            ),
        }
        (args.out_dir / "holdout_metrics.json").write_text(
            json.dumps(hold_metrics, indent=2), encoding="utf-8"
        )
        print("holdout", json.dumps({k: {kk: vv for kk, vv in v.items() if kk != "per_list"} for k, v in hold_metrics.items()}, indent=2), flush=True)
    return 0


if __name__ == "__main__":
    raise SystemExit(main())

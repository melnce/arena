#!/usr/bin/env python3
"""Compare a freshly probed shard 0 against run128's reply128.s0.jsonl."""

from __future__ import annotations

import argparse
import json
import math
import sys
from pathlib import Path
from typing import Any


def load_jsonl(path: Path) -> list[dict[str, Any]]:
    rows = []
    with path.open(encoding="utf-8") as f:
        for line in f:
            line = line.strip()
            if line:
                rows.append(json.loads(line))
    return rows


def model_triple(row: dict[str, Any], name: str) -> tuple[float, float, float]:
    payload = row["models"][name]
    if isinstance(payload, dict):
        t = payload["v"]
    else:
        t = payload
    return float(t[0]), float(t[1]), float(t[2])


def rms(rows: list[dict[str, Any]], name: str) -> float:
    ds = []
    for r in rows:
        if r.get("terminal"):
            continue
        mean, _, _ = model_triple(r, name)
        ds.append((float(r["actual"]) - mean) ** 2)
    return math.sqrt(sum(ds) / len(ds)) if ds else float("nan")


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("--ref", type=Path, required=True)
    ap.add_argument("--got", type=Path, required=True)
    ap.add_argument("--spec", default="mprime (served)")
    ap.add_argument("--out", type=Path)
    args = ap.parse_args()

    ref = load_jsonl(args.ref)
    got = load_jsonl(args.got)
    by_ref = {(r.get("game_id"), r.get("seat"), r.get("start_ply"), r.get("boundary_id")): r for r in ref}
    # boundary_id is the sampled index; match on that first
    by_id = {int(r["boundary_id"]): r for r in ref}

    n = 0
    matched = 0
    actual_diffs = []
    mean_diffs = []
    min_diffs = []
    max_diffs = []
    missing = 0
    for g in got:
        n += 1
        r = by_id.get(int(g["boundary_id"]))
        if r is None:
            missing += 1
            continue
        matched += 1
        actual_diffs.append(abs(float(g["actual"]) - float(r["actual"])))
        gm = model_triple(g, args.spec)
        rm = model_triple(r, args.spec)
        mean_diffs.append(abs(gm[0] - rm[0]))
        min_diffs.append(abs(gm[1] - rm[1]))
        max_diffs.append(abs(gm[2] - rm[2]))

    def dist(xs: list[float]) -> dict[str, float]:
        if not xs:
            return {"n": 0}
        a = sorted(xs)
        return {
            "n": len(a),
            "max": a[-1],
            "mean": sum(a) / len(a),
            "p50": a[len(a) // 2],
            "p90": a[int(0.9 * (len(a) - 1))],
            "p99": a[int(0.99 * (len(a) - 1))],
            "eq0": sum(1 for x in a if x == 0.0),
            "gt_1e-6": sum(1 for x in a if x > 1e-6),
            "gt_1e-3": sum(1 for x in a if x > 1e-3),
            "gt_0.1": sum(1 for x in a if x > 0.1),
        }

    ref_nt = [r for r in ref if not r.get("terminal")]
    got_nt = [r for r in got if not r.get("terminal")]
    rms_ref = rms(ref, args.spec)
    rms_got = rms(got, args.spec)
    report = {
        "n_ref": len(ref),
        "n_got": len(got),
        "n_ref_nonterminal": len(ref_nt),
        "n_got_nonterminal": len(got_nt),
        "matched": matched,
        "missing_in_ref": missing,
        "rms_ref": rms_ref,
        "rms_got": rms_got,
        "rms_abs_diff": abs(rms_got - rms_ref),
        "actual": dist(actual_diffs),
        "model_mean": dist(mean_diffs),
        "model_min": dist(min_diffs),
        "model_max": dist(max_diffs),
        "stop": abs(rms_got - rms_ref) > 0.10,
    }
    text = json.dumps(report, indent=2)
    print(text)
    if args.out:
        args.out.write_text(text, encoding="utf-8")
    if report["stop"]:
        print(
            f"STOP: shard RMS {rms_got:.4f} vs ref {rms_ref:.4f} (|d|={report['rms_abs_diff']:.4f} > 0.10)",
            file=sys.stderr,
        )
        return 2
    return 0


if __name__ == "__main__":
    raise SystemExit(main())

#!/usr/bin/env python3
"""Analyze Forest Combo outcome-probe JSONL.

Reports win rate of arm (a) M' unrestricted vs arm (b) M' + rule, as a paired
difference in P(decider wins). Split-sample is the even/odd-seed mean of the
same paired diffs (a robustness check; the two named arms are not selected
from the samples).
"""

from __future__ import annotations

import argparse
import json
import sys
from collections import defaultdict
from pathlib import Path
from typing import Any

from common import ELO_PER_PWIN, load_jsonl_many, mean, mean_se_ci


def parse_args(argv: list[str] | None = None) -> argparse.Namespace:
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("inputs", nargs="+", type=Path, help="JSONL files or a directory")
    p.add_argument("--json-out", type=Path, default=None)
    p.add_argument(
        "--positions",
        type=int,
        default=100,
        help="sizing: positions (default 100)",
    )
    p.add_argument("--seeds", type=int, default=24, help="sizing: seeds per position")
    p.add_argument("--threads", type=int, default=28, help="sizing: owner-box shards")
    return p.parse_args(argv)


def split_sample_diff(diffs: list[float]) -> float:
    """Mean of even-index diffs and odd-index diffs, averaged.

    Unbiased for a pre-named comparison: equals the full mean when the two
    halves have the same expectation. Used as a split-sample check, matching
    the mulligan probe's even/odd habit.
    """
    if not diffs:
        return float("nan")
    even = diffs[0::2]
    odd = diffs[1::2]
    if not odd:
        return mean(even)
    return 0.5 * (mean(even) + mean(odd))


def pack_diffs(diffs: list[float], seconds: list[float] | None = None) -> dict[str, Any]:
    m, se, lo, hi = mean_se_ci(diffs)
    return {
        "n": len(diffs),
        "mean_diff": m,
        "se": se,
        "ci95": [lo, hi],
        "elo": m * ELO_PER_PWIN,
        "elo_ci95": [lo * ELO_PER_PWIN, hi * ELO_PER_PWIN],
        "split_sample_diff": split_sample_diff(diffs),
        "mean_seconds": mean(seconds or []),
    }


def summarize(rows: list[dict[str, Any]]) -> dict[str, Any]:
    per_pos = []
    pooled: list[float] = []
    by_seat: dict[str, list[float]] = defaultdict(list)
    seconds: list[float] = []
    for row in rows:
        diffs = [float(x) for x in (row.get("diffs") or [])]
        if not diffs:
            continue
        a = [float(x) for x in row.get("outcomes_a") or []]
        b = [float(x) for x in row.get("outcomes_b") or []]
        pos = {
            "key": row.get("key"),
            "game_id": row.get("game_id"),
            "turn": row.get("turn"),
            "seat": row.get("seat"),
            "seat_role": row.get("seat_role"),
            "rule": row.get("rule"),
            "n_seeds": len(diffs),
            "mean_a": mean(a),
            "mean_b": mean(b),
            "rewritten_first": row.get("rewritten_first"),
            **pack_diffs(diffs, [float(row["seconds"])] if row.get("seconds") else None),
        }
        per_pos.append(pos)
        pooled.extend(diffs)
        role = str(row.get("seat_role") or row.get("seat") or "?")
        by_seat[role].extend(diffs)
        if row.get("seconds") is not None:
            seconds.append(float(row["seconds"]))
    sizing = None
    if seconds:
        per_pos_s = mean(seconds)
        n_seeds = int(rows[0].get("n_seeds") or 0) if rows else 0
        per_seed = per_pos_s / n_seeds if n_seeds else per_pos_s
        sizing = {
            "mean_s_per_position": per_pos_s,
            "mean_s_per_seed": per_seed,
            "n_timed": len(seconds),
        }
    by_rule: dict[str, list[float]] = defaultdict(list)
    r5_explored: list[float] = []
    r5_p_out: list[float] = []
    for row in rows:
        diffs = [float(x) for x in (row.get("diffs") or [])]
        if diffs:
            by_rule[str(row.get("rule") or "?")].extend(diffs)
        if row.get("r5_draw_explored_frac") is not None:
            r5_explored.append(float(row["r5_draw_explored_frac"]))
        if row.get("r5_mean_p_out") is not None:
            r5_p_out.append(float(row["r5_mean_p_out"]))
    extra = {}
    if r5_explored:
        extra["r5"] = {
            "draw_explored_frac": mean(r5_explored),
            "mean_p_out": mean(r5_p_out),
            "n": len(r5_explored),
        }
    return {
        "n_positions": len(per_pos),
        "n_pairs": len(pooled),
        "pooled": pack_diffs(pooled, seconds),
        "by_seat": {k: pack_diffs(v) for k, v in sorted(by_seat.items())},
        "by_rule": {k: pack_diffs(v) for k, v in sorted(by_rule.items())},
        "per_position": per_pos,
        "cost": sizing,
        "elo_per_pwin": ELO_PER_PWIN,
        **extra,
        "note": (
            "mean_diff is P(win | arm a) − P(win | arm b) for the Forest "
            "decider, paired on the same determinized world. Positive means "
            "unrestricted M' scored more wins than the ruled arm."
        ),
    }


def print_summary(s: dict[str, Any], *, positions: int, seeds: int, threads: int) -> None:
    print(s["note"])
    p = s["pooled"]
    print(
        f"positions={s['n_positions']} pairs={s['n_pairs']} "
        f"mean_diff={p['mean_diff']:+.4f} "
        f"ci95=[{p['ci95'][0]:+.4f}, {p['ci95'][1]:+.4f}] "
        f"elo={p['elo']:+.1f} split-sample={p['split_sample_diff']:+.4f}"
    )
    for role, pack in s.get("by_seat", {}).items():
        print(
            f"  seat {role}: n={pack['n']} mean_diff={pack['mean_diff']:+.4f} "
            f"ci95=[{pack['ci95'][0]:+.4f}, {pack['ci95'][1]:+.4f}]"
        )
    for name, pack in (s.get("by_rule") or {}).items():
        print(
            f"  rule {name}: n={pack['n']} mean_diff={pack['mean_diff']:+.4f} "
            f"ci95=[{pack['ci95'][0]:+.4f}, {pack['ci95'][1]:+.4f}]"
        )
    if s.get("r5"):
        r5 = s["r5"]
        print(
            f"  R5 search: draw_explored={r5['draw_explored_frac']:.2%} "
            f"mean_p_out={r5['mean_p_out']:.3f} n={r5['n']}"
        )
    print("per position:")
    for row in s.get("per_position") or []:
        print(
            f"  {row['key']} a={row['mean_a']:.3f} b={row['mean_b']:.3f} "
            f"diff={row['mean_diff']:+.3f} ci95=[{row['ci95'][0]:+.3f}, {row['ci95'][1]:+.3f}] "
            f"rewritten={row.get('rewritten_first')}"
        )
    cost = s.get("cost") or {}
    if cost:
        per_seed = float(cost["mean_s_per_seed"])
        wall = (positions / threads) * seeds * per_seed
        print(
            f"cost: {cost['mean_s_per_position']:.1f} s/position "
            f"({cost['mean_s_per_seed']:.2f} s/seed). "
            f"{positions} positions × {seeds} seeds on {threads} threads "
            f"≈ {wall/3600:.2f} h wall."
        )


def main(argv: list[str] | None = None) -> int:
    args = parse_args(argv)
    paths = []
    for p in args.inputs:
        paths.append(p)
    rows = load_jsonl_many(paths)
    if not rows:
        print("no rows", file=sys.stderr)
        return 1
    summary = summarize(rows)
    print_summary(
        summary, positions=args.positions, seeds=args.seeds, threads=args.threads
    )
    if args.json_out:
        args.json_out.parent.mkdir(parents=True, exist_ok=True)
        args.json_out.write_text(json.dumps(summary, indent=2) + "\n", encoding="utf-8")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())

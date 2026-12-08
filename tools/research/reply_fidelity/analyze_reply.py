#!/usr/bin/env python3
"""Summarize ``probe_reply.py`` JSONL output."""

from __future__ import annotations

import argparse
import json
import math
import sys
from collections import defaultdict
from pathlib import Path
from typing import Any


def load_rows(path: Path) -> list[dict[str, Any]]:
    rows: list[dict[str, Any]] = []
    with path.open(encoding="utf-8") as f:
        for line in f:
            line = line.strip()
            if line:
                rows.append(json.loads(line))
    return rows


def summarize(rows: list[dict[str, Any]], *, wv: float = 80.0) -> dict[str, Any]:
    by_spec: dict[str, list[float]] = defaultdict(list)
    by_spec_ms: dict[str, list[float]] = defaultdict(list)
    kill_seen: dict[str, int] = defaultdict(int)
    false_alarm: dict[str, int] = defaultdict(int)
    by_deck_spec: dict[tuple[str, str], list[float]] = defaultdict(list)

    spec_names: set[str] = set()
    for row in rows:
        actual = float(row["actual"])
        deck = str(row.get("deck_x") or "unknown")
        for name, payload in (row.get("models") or {}).items():
            spec_names.add(name)
            if isinstance(payload, dict):
                triple = payload.get("v") or payload.get("mean_min_max")
                ms = float(payload.get("ms") or payload.get("ms_per_call") or 0.0)
            elif isinstance(payload, list) and len(payload) == 3:
                triple = payload
                ms = 0.0
            else:
                continue
            model_mean = float(triple[0])
            d = actual - model_mean
            by_spec[name].append(d)
            by_spec_ms[name].append(ms)
            by_deck_spec[(deck, name)].append(d)
            vmin = float(triple[1])
            if vmin <= -wv + 1e-6:
                kill_seen[name] += 1
            if vmin <= -wv + 1e-6 and not row.get("kill"):
                false_alarm[name] += 1

    def table_for(ds: dict[str, list[float]], ms_map: dict[str, list[float]], kills: dict[str, int], false: dict[str, int]) -> list[dict[str, Any]]:
        out: list[dict[str, Any]] = []
        for name in sorted(spec_names):
            diffs = ds.get(name) or []
            if not diffs:
                continue
            n = len(diffs)
            mean_d = sum(diffs) / n
            rms = math.sqrt(sum(d * d for d in diffs) / n)
            big = sum(1 for d in diffs if abs(d) > 10.0) / n
            ms_vals = ms_map.get(name) or [0.0]
            out.append(
                {
                    "spec": name,
                    "n": n,
                    "mean_d": mean_d,
                    "rms": rms,
                    "share_abs_d_gt_10": big,
                    "kill_turns_seen": kills.get(name, 0),
                    "false_alarms": false.get(name, 0),
                    "ms_per_call": sum(ms_vals) / len(ms_vals),
                }
            )
        return out

    overall = table_for(by_spec, by_spec_ms, kill_seen, false_alarm)
    by_deck: dict[str, list[dict[str, Any]]] = {}
    deck_names = sorted({k[0] for k in by_deck_spec})
    for deck in deck_names:
        sub = {spec: by_deck_spec[(deck, spec)] for spec in spec_names if (deck, spec) in by_deck_spec}
        sub_ms = {spec: by_spec_ms[spec] for spec in spec_names if spec in sub}
        by_deck[deck] = table_for(sub, sub_ms, kill_seen, false_alarm)

    return {"overall": overall, "by_deck": by_deck}


def print_table(table: list[dict[str, Any]], title: str) -> None:
    print(title)
    if not table:
        print("  (empty)")
        return
    hdr = f"{'spec':<24} {'n':>6} {'mean_d':>8} {'rms':>8} {'|d|>10':>8} {'kill':>6} {'false':>6} {'ms':>8}"
    print(hdr)
    for row in table:
        print(
            f"{row['spec']:<24} {row['n']:>6} {row['mean_d']:>8.2f} {row['rms']:>8.2f} "
            f"{row['share_abs_d_gt_10']:>8.1%} {row['kill_turns_seen']:>6} {row['false_alarms']:>6} "
            f"{row['ms_per_call']:>8.2f}"
        )


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("probe_jsonl", type=Path)
    ap.add_argument("--json-out", type=Path)
    args = ap.parse_args()
    rows = load_rows(args.probe_jsonl)
    summary = summarize(rows)
    print_table(summary["overall"], "Overall")
    for deck, table in sorted(summary["by_deck"].items()):
        print()
        print_table(table, f"Deck {deck}")
    if args.json_out:
        args.json_out.write_text(json.dumps(summary, indent=2) + "\n", encoding="utf-8")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
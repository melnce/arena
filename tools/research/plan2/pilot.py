#!/usr/bin/env python3
"""Part D pilot: Forest Combo plan2 vs bestof=2 against the 16-list field."""

from __future__ import annotations

import argparse
import json
import sys
import time
from pathlib import Path

_HERE = Path(__file__).resolve().parent
ROOT = _HERE.parents[2]
_PY = ROOT / "py"
if str(_PY) not in sys.path:
    sys.path.insert(0, str(_PY))
if str(_HERE) not in sys.path:
    sys.path.insert(0, str(_HERE))

from matchup import load_deck_files, load_pools  # noqa: E402
from stats import wilson  # noqa: E402

from replay import FOREST, bestof_spec, plan2_spec  # noqa: E402


def cell_stats(pair: dict) -> dict:
    a = int(pair.get("a_wins") or 0)
    b = int(pair.get("b_wins") or 0)
    n = a + b
    wr = a / n if n else 0.0
    lo, hi = wilson(a, n)
    return {
        "games": int(pair.get("games") or 0),
        "a_wins": a,
        "b_wins": b,
        "decisive": n,
        "a_wr": wr,
        "wilson95": [lo, hi],
        "illegal": int((pair.get("end") or {}).get("illegal") or 0),
    }


def main() -> int:
    p = argparse.ArgumentParser()
    p.add_argument("--games", type=int, default=8, help="games per ordered pair")
    p.add_argument("--threads-search", type=int, default=4)
    p.add_argument("--threads-games", type=int, default=1)
    p.add_argument("--seed", type=int, default=151)
    p.add_argument("--out", type=Path, default=_HERE / "out" / "pilot.json")
    p.add_argument(
        "--opponents",
        nargs="*",
        default=None,
        help="field stems (default: full meta 16-list)",
    )
    args = p.parse_args()

    import arena

    db = arena.load_cards(str(ROOT / "cards"))
    decks_dir = ROOT / "oracle" / "decks"
    field = (
        args.opponents
        if args.opponents is not None
        else load_pools(decks_dir)["meta"]
    )
    all_stems = list(dict.fromkeys([FOREST, *field]))
    decks = load_deck_files(decks_dir, all_stems)
    spec_a = plan2_spec(threads=args.threads_search)
    spec_b = bestof_spec(threads=args.threads_search)
    print(f"policy_a (plan2)={spec_a}", flush=True)
    print(f"policy_b (bestof)={spec_b}", flush=True)
    print(f"stems={all_stems} games/pair={args.games}", flush=True)

    t0 = time.perf_counter()
    result = arena.matchup(
        db,
        decks,
        args.games,
        args.seed,
        policy_a=spec_a,
        policy_b=spec_b,
        threads=args.threads_games,
        first="alternate",
        records=True,
    )
    secs = time.perf_counter() - t0
    matrix = result["matrix"]
    forest_cells = {}
    a_wins = b_wins = games = illegal = 0
    # Forest as A (plan2) vs each opponent (bestof), and reverse.
    for opp in all_stems:
        forest_cells[f"{FOREST}_vs_{opp}"] = cell_stats(matrix[FOREST][opp])
        forest_cells[f"{opp}_vs_{FOREST}"] = cell_stats(matrix[opp][FOREST])
        for key in (matrix[FOREST][opp], matrix[opp][FOREST]):
            st = cell_stats(key)
            a_wins += st["a_wins"]
            b_wins += st["b_wins"]
            games += st["games"]
            illegal += st["illegal"]
    # The two Forest-vs-Forest cells are the same pair counted twice above
    # when opp == FOREST; leave the raw cells and also report a focused
    # Forest-involved slice without double-counting the mirror.
    focused_a = focused_b = focused_n = 0
    seen = set()
    for opp in all_stems:
        for a, b in ((FOREST, opp), (opp, FOREST)):
            tag = (a, b)
            if tag in seen:
                continue
            seen.add(tag)
            st = cell_stats(matrix[a][b])
            focused_a += st["a_wins"]
            focused_b += st["b_wins"]
            focused_n += st["decisive"]
    wr = focused_a / focused_n if focused_n else 0.0
    lo, hi = wilson(focused_a, focused_n)
    summary = {
        "spec_a": spec_a,
        "spec_b": spec_b,
        "seconds": secs,
        "games_requested_per_pair": args.games,
        "stems": all_stems,
        "forest_cells": forest_cells,
        "plan2_as_A_win_rate_forest_involved": wr,
        "wilson95": [lo, hi],
        "decisive": focused_n,
        "plan2_wins": focused_a,
        "bestof_wins": focused_b,
        "illegal": illegal,
        "matrix_summary_games": games,
    }
    args.out.parent.mkdir(parents=True, exist_ok=True)
    args.out.write_text(json.dumps(summary, indent=2) + "\n", encoding="utf-8")
    print(json.dumps(summary, indent=2), flush=True)
    return 0


if __name__ == "__main__":
    raise SystemExit(main())

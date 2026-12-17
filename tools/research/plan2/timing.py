#!/usr/bin/env python3
"""Part D: native time per turn, plan2 vs bestof=2, on Forest Combo turns."""

from __future__ import annotations

import argparse
import json
import statistics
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

from matchup import load_deck_files  # noqa: E402

from replay import FOREST, bestof_spec, plan2_spec  # noqa: E402


def collect_forest_turns(db, deck: dict, n: int, seed0: int = 7) -> list:
    import arena

    out = []
    gseed = seed0
    while len(out) < n and gseed < seed0 + 200:
        game = arena.Game(db, gseed, deck, deck, "a")
        steps = 0
        while (
            not game.terminal
            and game.winner is None
            and steps < 400
            and len(out) < n
        ):
            if game.phase == "main" and game.turn >= 3:
                out.append(game.clone())
                if len(out) >= n:
                    break
            act = game.bot_action("first-legal", gseed * 1000 + steps)
            game.apply(act)
            steps += 1
        gseed += 1
    return out


def main() -> int:
    p = argparse.ArgumentParser()
    p.add_argument("--n", type=int, default=30)
    p.add_argument("--threads", type=int, default=4)
    p.add_argument("--out", type=Path, default=_HERE / "out" / "timing.json")
    args = p.parse_args()

    import arena

    db = arena.load_cards(str(ROOT / "cards"))
    decks = load_deck_files(ROOT / "oracle" / "decks", [FOREST])
    forest = decks[FOREST]
    turns = collect_forest_turns(db, forest, args.n)
    spec_a = bestof_spec(threads=args.threads)
    spec_b = plan2_spec(threads=args.threads)
    print(f"positions={len(turns)}", flush=True)
    print(f"a={spec_a}", flush=True)
    print(f"b={spec_b}", flush=True)

    rows = []
    for i, pos in enumerate(turns):
        seed = 10_000 + i
        ga = pos.clone()
        t0 = time.perf_counter()
        oa = ga.bot_turn(spec_a, seed)
        ms_a = (time.perf_counter() - t0) * 1000.0
        gb = pos.clone()
        t0 = time.perf_counter()
        ob = gb.bot_turn(spec_b, seed)
        ms_b = (time.perf_counter() - t0) * 1000.0
        row = {
            "i": i,
            "turn": pos.turn,
            "ms_bestof": ms_a,
            "ms_plan2": ms_b,
            "followed_a": oa.get("followed"),
            "followed_b": ob.get("followed"),
            "candidates_b": ob.get("candidates"),
            "holds_b": ob.get("holds"),
        }
        rows.append(row)
        print(
            f"[{i}] T{pos.turn} bestof={ms_a:.0f}ms plan2={ms_b:.0f}ms "
            f"ratio={ms_b / max(ms_a, 1):.2f} holds={ob.get('holds')}",
            flush=True,
        )

    def pct(xs: list[float], p: float) -> float:
        if not xs:
            return 0.0
        s = sorted(xs)
        if len(s) == 1:
            return s[0]
        i = min(len(s) - 1, max(0, int(round((p / 100.0) * (len(s) - 1)))))
        return s[i]

    def stats(xs: list[float]) -> dict:
        return {
            "n": len(xs),
            "mean": statistics.mean(xs) if xs else 0.0,
            "median": statistics.median(xs) if xs else 0.0,
            "p50": pct(xs, 50),
            "p90": pct(xs, 90),
            "p95": pct(xs, 95),
            "max": max(xs) if xs else 0.0,
        }

    summary = {
        "spec_a": spec_a,
        "spec_b": spec_b,
        "threads": args.threads,
        "bestof_ms": stats([r["ms_bestof"] for r in rows]),
        "plan2_ms": stats([r["ms_plan2"] for r in rows]),
        "rows": rows,
    }
    if summary["bestof_ms"]["mean"]:
        summary["plan2_over_bestof"] = (
            summary["plan2_ms"]["mean"] / summary["bestof_ms"]["mean"]
        )
    args.out.parent.mkdir(parents=True, exist_ok=True)
    args.out.write_text(json.dumps(summary, indent=2) + "\n", encoding="utf-8")
    print(json.dumps({k: v for k, v in summary.items() if k != "rows"}, indent=2))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())

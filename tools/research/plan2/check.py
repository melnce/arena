#!/usr/bin/env python3
"""Part C: bestof=2 vs plan2 on run149b hold_thestae / hold_wog positions."""

from __future__ import annotations

import argparse
import csv
import hashlib
import json
import sys
import time
from collections import defaultdict
from pathlib import Path

_HERE = Path(__file__).resolve().parent
ROOT = _HERE.parents[2]
_PY = ROOT / "py"
if str(_PY) not in sys.path:
    sys.path.insert(0, str(_PY))
if str(_HERE) not in sys.path:
    sys.path.insert(0, str(_HERE))

from matchup import load_deck_files  # noqa: E402

from replay import (  # noqa: E402
    THESTAE,
    WORLD_OF_GAMES,
    bestof_spec,
    load_archive_index,
    plan2_spec,
    replay_to,
    turn_plays_card,
)

DEFAULT_ARCHIVES = Path("/tmp/arena-archives")


def seed_for(game_id: str, ply: int, extra: int = 0) -> int:
    blob = f"{game_id}:{ply}:{extra}".encode("utf-8")
    return int.from_bytes(hashlib.sha256(blob).digest()[:8], "little")


def load_positions(path: Path) -> list[dict]:
    rows = []
    with path.open(encoding="utf-8") as f:
        reader = csv.DictReader(f, delimiter="\t")
        for row in reader:
            rows.append(
                {
                    "rule": row["rule"],
                    "archive": row["archive"],
                    "game_id": row["game_id"],
                    "ply": int(row["ply"]),
                    "turn": int(row["turn"]),
                    "seat": row["seat"],
                    "seat_role": row["seat_role"],
                    "thestae_copies": int(row["thestae_copies"]),
                    "mean_diff": float(row["mean_diff"]),
                }
            )
    return rows


def decide_turn(game, spec: str, seed: int) -> dict:
    g = game.clone()
    t0 = time.perf_counter()
    out = g.bot_turn(spec, seed)
    ms = (time.perf_counter() - t0) * 1000.0
    actions = out.get("actions") or []
    return {
        "plays_thestae": turn_plays_card(actions, THESTAE),
        "plays_wog": turn_plays_card(actions, WORLD_OF_GAMES),
        "n_actions": len(actions),
        "followed": int(out.get("followed") or 0),
        "plans": int(out.get("plans") or 0),
        "kept": int(out.get("kept") or 0),
        "holds": int(out.get("holds") or 0),
        "candidates": int(out.get("candidates") or 0),
        "ms": ms,
        "actions": actions,
    }


def summarize(rows: list[dict]) -> dict:
    buckets: dict[tuple, dict[str, int]] = defaultdict(
        lambda: {
            "n": 0,
            "a_play": 0,
            "b_play": 0,
            "a_hold": 0,
            "b_hold": 0,
        }
    )
    for r in rows:
        if r.get("error"):
            continue
        key = (r["rule"], int(r["thestae_copies"]))
        b = buckets[key]
        b["n"] += 1
        play_key = "plays_thestae" if r["rule"] == "hold_thestae" else "plays_wog"
        if r["a"][play_key]:
            b["a_play"] += 1
        else:
            b["a_hold"] += 1
        if r["b"][play_key]:
            b["b_play"] += 1
        else:
            b["b_hold"] += 1
    return {f"{k[0]}|copies={k[1]}": v for k, v in sorted(buckets.items())}


def main() -> int:
    p = argparse.ArgumentParser()
    p.add_argument("--archives", type=Path, default=DEFAULT_ARCHIVES)
    p.add_argument("--positions", type=Path, default=_HERE / "positions.tsv")
    p.add_argument("--out", type=Path, default=_HERE / "out" / "check.jsonl")
    p.add_argument("--summary", type=Path, default=_HERE / "out" / "check-summary.json")
    p.add_argument("--threads", type=int, default=4)
    p.add_argument("--limit", type=int, default=0)
    p.add_argument("--offset", type=int, default=0)
    args = p.parse_args()

    import arena

    db = arena.load_cards(str(ROOT / "cards"))
    decks = load_deck_files(ROOT / "oracle" / "decks", None)
    idxs = {}
    for name in ("data127.games.jsonl.gz", "data143.games.jsonl.gz"):
        path = args.archives / name
        if not path.is_file():
            raise SystemExit(f"missing archive {path}")
        idxs[name] = load_archive_index(path, decks)

    positions = load_positions(args.positions)
    if args.offset:
        positions = positions[args.offset :]
    if args.limit:
        positions = positions[: args.limit]

    spec_a = bestof_spec(threads=args.threads)
    spec_b = plan2_spec(threads=args.threads)
    print(f"a={spec_a}", flush=True)
    print(f"b={spec_b}", flush=True)
    print(f"n={len(positions)}", flush=True)

    args.out.parent.mkdir(parents=True, exist_ok=True)
    results = []
    with args.out.open("w", encoding="utf-8") as f:
        for i, pos in enumerate(positions):
            rec = idxs[pos["archive"]].get(pos["game_id"])
            row = dict(pos)
            if rec is None:
                row["error"] = "missing_game"
                results.append(row)
                f.write(json.dumps(row) + "\n")
                f.flush()
                print(f"[{i}] MISSING {pos['game_id']}", flush=True)
                continue
            t0 = time.perf_counter()
            try:
                game = replay_to(db, rec, pos["ply"])
            except Exception as exc:  # noqa: BLE001
                row["error"] = f"replay:{type(exc).__name__}:{exc}"
                results.append(row)
                f.write(json.dumps(row) + "\n")
                f.flush()
                print(f"[{i}] REPLAY FAIL {pos['game_id']}: {exc}", flush=True)
                continue
            if game.active != pos["seat"]:
                row["error"] = f"seat mismatch active={game.active} want={pos['seat']}"
                results.append(row)
                f.write(json.dumps(row) + "\n")
                f.flush()
                print(f"[{i}] SEAT {row['error']}", flush=True)
                continue
            seed = seed_for(pos["game_id"], pos["ply"])
            try:
                row["a"] = decide_turn(game, spec_a, seed)
                row["b"] = decide_turn(game, spec_b, seed)
            except Exception as exc:  # noqa: BLE001
                row["error"] = f"decide:{type(exc).__name__}:{exc}"
                results.append(row)
                f.write(json.dumps(row) + "\n")
                f.flush()
                print(f"[{i}] DECIDE FAIL {pos['game_id']}: {exc}", flush=True)
                continue
            row["secs"] = time.perf_counter() - t0
            results.append(row)
            f.write(json.dumps(row) + "\n")
            f.flush()
            play_key = "plays_thestae" if pos["rule"] == "hold_thestae" else "plays_wog"
            print(
                f"[{i}/{len(positions)}] {pos['rule']} copies={pos['thestae_copies']} "
                f"a={'PLAY' if row['a'][play_key] else 'HOLD'} "
                f"b={'PLAY' if row['b'][play_key] else 'HOLD'} "
                f"followed_a={row['a']['followed']} followed_b={row['b']['followed']} "
                f"{row['secs']:.1f}s",
                flush=True,
            )

    summary = {
        "spec_a": spec_a,
        "spec_b": spec_b,
        "n": len(results),
        "errors": sum(1 for r in results if r.get("error")),
        "buckets": summarize(results),
    }
    args.summary.write_text(json.dumps(summary, indent=2) + "\n", encoding="utf-8")
    print(json.dumps(summary, indent=2), flush=True)
    return 0


if __name__ == "__main__":
    raise SystemExit(main())

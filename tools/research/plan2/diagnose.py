#!/usr/bin/env python3
"""Pre-fix diagnosis: variant vs base on Part C positions; Bonus PP / evolve waste."""

from __future__ import annotations

import argparse
import json
import sys
import time
from pathlib import Path

_HERE = Path(__file__).resolve().parent
ROOT = _HERE.parents[2]
_PY = ROOT / "py"
for _p in (_PY, _HERE):
    if str(_p) not in sys.path:
        sys.path.insert(0, str(_p))

from matchup import load_deck_files  # noqa: E402

from check import load_positions, seed_for  # noqa: E402
from replay import load_archive_index, m_prime, plan2_spec, replay_to  # noqa: E402

DEFAULT_ARCHIVES = Path("/tmp/arena-archives")


def action_kind_counts(actions: list) -> dict[str, int]:
    bonus = evo = play = end = 0
    for a in actions or []:
        if not isinstance(a, dict):
            continue
        if "bonus_pp" in a:
            bonus += 1
        if "evolve" in a or "super_evolve" in a:
            evo += 1
        if "play" in a:
            play += 1
        if "end_turn" in a:
            end += 1
    return {"bonus_pp": bonus, "evolve": evo, "play": play, "end_turn": end}


def main() -> int:
    p = argparse.ArgumentParser()
    p.add_argument("--archives", type=Path, default=DEFAULT_ARCHIVES)
    p.add_argument("--positions", type=Path, default=_HERE / "positions.tsv")
    p.add_argument("--out", type=Path, default=_HERE / "out" / "diagnose.jsonl")
    p.add_argument("--summary", type=Path, default=_HERE / "out" / "diagnose-summary.json")
    p.add_argument("--threads", type=int, default=4)
    p.add_argument("--limit", type=int, default=0)
    args = p.parse_args()

    import arena

    db = arena.load_cards(str(ROOT / "cards"))
    decks = load_deck_files(ROOT / "oracle" / "decks", None)
    idxs = {}
    for name in ("data127.games.jsonl.gz", "data143.games.jsonl.gz"):
        path = args.archives / name
        idxs[name] = load_archive_index(path, decks)

    positions = load_positions(args.positions)
    if args.limit:
        positions = positions[: args.limit]

    spec_var = plan2_spec(threads=args.threads)
    spec_base = spec_var.replace("plan2v=2", "plan2v=0")
    spec_plain = m_prime(threads=args.threads)
    print(f"var={spec_var}", flush=True)
    print(f"v0={spec_base}", flush=True)
    print(f"plain={spec_plain}", flush=True)

    args.out.parent.mkdir(parents=True, exist_ok=True)
    rows = []
    n_var = n_kept = 0
    gap_sum = 0.0
    bonus_waste = evo_waste = 0
    with args.out.open("w", encoding="utf-8") as f:
        for i, pos in enumerate(positions):
            rec = idxs[pos["archive"]].get(pos["game_id"])
            if rec is None:
                continue
            game = replay_to(db, rec, pos["ply"])
            seed = seed_for(pos["game_id"], pos["ply"])
            t0 = time.perf_counter()
            g1 = game.clone()
            out_var = g1.bot_turn(spec_var, seed)
            g0 = game.clone()
            out_v0 = g0.bot_turn(spec_base, seed)
            secs = time.perf_counter() - t0
            values = [float(x) for x in (out_var.get("values") or [])]
            kept = int(out_var.get("kept") or 0)
            n_var += 1
            beat = False
            gap = None
            if len(values) >= 2:
                base_v = values[0]
                best_other = max(values[1:])
                gap = best_other - base_v
                beat = best_other > base_v
                gap_sum += gap
                if kept != 0:
                    n_kept += 1
            cv = action_kind_counts(out_var.get("actions") or [])
            c0 = action_kind_counts(out_v0.get("actions") or [])
            if kept != 0 and c0["bonus_pp"] > cv["bonus_pp"]:
                bonus_waste += 1
            if kept != 0 and c0["evolve"] > cv["evolve"]:
                evo_waste += 1
            row = {
                "i": i,
                "rule": pos["rule"],
                "game_id": pos["game_id"],
                "turn": pos["turn"],
                "copies": pos["thestae_copies"],
                "values": values,
                "kept": kept,
                "holds": int(out_var.get("holds") or 0),
                "candidates": int(out_var.get("candidates") or 0),
                "beat_base": beat,
                "gap": gap,
                "var_counts": cv,
                "v0_counts": c0,
                "followed_var": int(out_var.get("followed") or 0),
                "followed_v0": int(out_v0.get("followed") or 0),
                "secs": secs,
            }
            rows.append(row)
            f.write(json.dumps(row) + "\n")
            f.flush()
            print(
                f"[{i}] kept={kept} beat={beat} gap={gap} "
                f"bonus {c0['bonus_pp']}->{cv['bonus_pp']} "
                f"evo {c0['evolve']}->{cv['evolve']} {secs:.1f}s",
                flush=True,
            )

    gaps = [r["gap"] for r in rows if r["gap"] is not None]
    summary = {
        "n": n_var,
        "variant_kept": n_kept,
        "variant_beat_base": sum(1 for r in rows if r["beat_base"]),
        "mean_gap": (sum(gaps) / len(gaps)) if gaps else None,
        "bonus_pp_wasted_vs_v0": bonus_waste,
        "evolve_wasted_vs_v0": evo_waste,
        "spec_var": spec_var,
        "spec_v0": spec_base,
    }
    args.summary.write_text(json.dumps(summary, indent=2) + "\n")
    print(json.dumps(summary, indent=2), flush=True)
    return 0


if __name__ == "__main__":
    raise SystemExit(main())

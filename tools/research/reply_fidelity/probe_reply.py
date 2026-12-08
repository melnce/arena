#!/usr/bin/env python3
"""Probe opponent-reply model vs post-turn leaf at turn boundaries."""

from __future__ import annotations

import argparse
import json
import random
import sys
import time
from pathlib import Path
from typing import Any

_HERE = Path(__file__).resolve().parent
_ROOT = _HERE.parents[2]
_PY = _ROOT / "py"
if str(_HERE) not in sys.path:
    sys.path.insert(0, str(_HERE))
if str(_PY) not in sys.path:
    sys.path.insert(0, str(_PY))

from games import (  # noqa: E402
    _action_player,
    _strip_meta,
    deck_name_for,
    iter_capture_games,
    iter_games_archive,
)


def parse_wv(spec: str, default: float = 80.0) -> float:
    for token in spec.split(","):
        token = token.strip()
        if token.startswith("wv="):
            try:
                return float(token.split("=", 1)[1])
            except ValueError:
                return default
    return default


def clip(v: float, wv: float) -> float:
    return max(-wv, min(wv, v))


def new_game(db: Any, rec: dict[str, Any]) -> Any:
    import arena

    return arena.Game(
        db,
        int(rec["seed"]),
        rec["deckA"],
        rec["deckB"],
        rec.get("first") or "coin",
        crest_order=rec.get("crest_order") or "rulebook",
    )


def apply_action(game: Any, step: Any, *, mode: str) -> None:
    if mode == "indices":
        legal = game.legal_engine()
        game.apply(legal[int(step)])
        return
    if not isinstance(step, dict):
        raise ValueError("bad action step")
    if "reseed" in step:
        game.reseed(int(step["reseed"]))
        return
    game.apply(_strip_meta(step))


def is_end_turn(step: Any, *, mode: str) -> bool:
    if mode == "indices":
        return False
    return isinstance(step, dict) and "end_turn" in step


def iter_turn_boundaries(
    db: Any,
    rec: dict[str, Any],
    *,
    seat: str,
) -> list[dict[str, int]]:
    mode = rec.get("actions_mode") or "capture"
    actions = rec["actions"]
    bounds: list[dict[str, int]] = []

    if mode == "indices":
        game = new_game(db, rec)
        in_turn = False
        turn_start = 0
        for ply, step in enumerate(actions):
            active_before = str(game.active)
            if active_before == seat and not in_turn:
                turn_start = ply
                in_turn = True
            apply_action(game, step, mode=mode)
            if in_turn and str(game.active) != seat:
                bounds.append({"start_ply": turn_start, "end_turn_ply": ply - 1})
                in_turn = False
        return bounds

    in_turn = False
    turn_start = 0
    for ply, step in enumerate(actions):
        p = _action_player(step)
        if p == seat and not in_turn:
            turn_start = ply
            in_turn = True
        if in_turn and is_end_turn(step, mode=mode) and p == seat:
            bounds.append({"start_ply": turn_start, "end_turn_ply": ply})
            in_turn = False
    return bounds


def replay_to(db: Any, rec: dict[str, Any], ply: int) -> Any:
    mode = rec.get("actions_mode") or "capture"
    actions = rec["actions"]
    g = new_game(db, rec)
    for k in range(ply):
        apply_action(g, actions[k], mode=mode)
    return g


def probe_boundary(
    db: Any,
    rec: dict[str, Any],
    bound: dict[str, int],
    *,
    seat: str,
    specs: dict[str, str],
    leaf_spec: str,
    k: int,
    boundary_id: int,
    wv: float,
) -> dict[str, Any]:
    mode = rec.get("actions_mode") or "capture"
    actions = rec["actions"]
    opp = "b" if seat == "a" else "a"
    start = int(bound["start_ply"])
    end_turn_ply = int(bound["end_turn_ply"])

    g_start = replay_to(db, rec, start)

    models: dict[str, Any] = {}
    for name, spec in specs.items():
        vals: list[float] = []
        t0 = time.perf_counter()
        for i in range(k):
            g = g_start.clone()
            g.reseed(770_000 + 104_729 * boundary_id + i)
            vals.append(clip(float(g.opponent_value(spec, opp)), wv))
        ms = (time.perf_counter() - t0) * 1000.0 / max(k, 1)
        models[name] = [sum(vals) / len(vals), min(vals), max(vals)]
        models[f"__ms_{name}"] = ms

    g_pre_end = replay_to(db, rec, end_turn_ply)
    actual_vals: list[float] = []
    kill = False
    for i in range(k):
        g = g_pre_end.clone()
        g.reseed(910_000 + 7_919 * boundary_id + i)
        apply_action(g, actions[end_turn_ply], mode=mode)
        if g.terminal:
            w = g.winner
            if w == opp:
                kill = True
                v = wv
            elif w == seat:
                v = -wv
            else:
                v = 0.0
        else:
            v = float(g.evaluate(leaf_spec, opp))
        actual_vals.append(clip(v, wv))
    actual = sum(actual_vals) / len(actual_vals)

    model_out = {
        name: {"v": models[name], "ms": models[f"__ms_{name}"]}
        for name in specs
    }

    return {
        "boundary_id": boundary_id,
        "game_id": rec.get("game_id"),
        "seed": rec["seed"],
        "seat": seat,
        "deck_x": deck_name_for(rec, seat),
        "start_ply": start,
        "end_turn_ply": end_turn_ply,
        "actual": actual,
        "kill": kill,
        "models": model_out,
    }


def value_net_era(rec: dict[str, Any]) -> bool:
    pol = rec.get("policy") or ""
    return "net=h0-value-v" in pol


def pick_seat(rec: dict[str, Any], seat_arg: str) -> str:
    if seat_arg in ("a", "b"):
        return seat_arg
    if seat_arg == "bot":
        return str(rec.get("bot_side") or "b")
    if seat_arg == "both":
        return "both"
    return "b"


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("--cards", type=Path, required=True)
    ap.add_argument("--captures", type=Path, help="Captures directory")
    ap.add_argument("--archive", type=Path, help="*.games.jsonl.gz archive")
    ap.add_argument("--decks-dir", type=Path, help="Deck json dir for archives")
    ap.add_argument("--specs", type=Path, required=True, help="JSON name→spec")
    ap.add_argument("--leaf", required=True, help="Leaf spec for actual")
    ap.add_argument("--out", type=Path, required=True)
    ap.add_argument("-k", type=int, default=8)
    ap.add_argument("--sample", type=int, help="Random sample of boundaries")
    ap.add_argument("--sample-seed", type=int, default=0)
    ap.add_argument("--seat", default="bot", help="a, b, bot, or both")
    ap.add_argument("--value-net-era", action="store_true")
    args = ap.parse_args()

    import arena

    db = arena.load_cards(str(args.cards))
    specs: dict[str, str] = json.loads(args.specs.read_text(encoding="utf-8"))
    wv = parse_wv(args.leaf)
    if not args.specs and not specs:
        pass

    games: list[dict[str, Any]] = []
    if args.captures:
        games.extend(iter_capture_games(db, args.captures))
    if args.archive:
        if not args.decks_dir:
            ap.error("--decks-dir required with --archive")
        from matchup import load_deck_files  # noqa: E402

        decks = load_deck_files(args.decks_dir, None)
        games.extend(iter_games_archive(db, args.archive, decks))

    work: list[tuple[dict[str, Any], str, dict[str, int]]] = []
    for rec in games:
        if args.value_net_era and rec.get("source") == "capture" and not value_net_era(rec):
            continue
        seat = pick_seat(rec, args.seat)
        seats = ("a", "b") if seat == "both" else (seat,)
        for s in seats:
            for bound in iter_turn_boundaries(db, rec, seat=s):
                work.append((rec, s, bound))

    if args.sample is not None and args.sample < len(work):
        rng = random.Random(args.sample_seed)
        work = rng.sample(work, args.sample)

    args.out.parent.mkdir(parents=True, exist_ok=True)
    t0 = time.perf_counter()
    with args.out.open("w", encoding="utf-8") as out_f:
        for bid, (rec, seat, bound) in enumerate(work):
            row = probe_boundary(
                db,
                rec,
                bound,
                seat=seat,
                specs=specs,
                leaf_spec=args.leaf,
                k=args.k,
                boundary_id=bid,
                wv=wv,
            )
            out_f.write(json.dumps(row, separators=(",", ":")) + "\n")
    elapsed = time.perf_counter() - t0
    print(f"wrote {len(work)} boundaries to {args.out} in {elapsed:.1f}s", file=sys.stderr)
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
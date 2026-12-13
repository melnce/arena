#!/usr/bin/env python3
"""Native timing for Max-level budget candidates on tablet capture positions."""

from __future__ import annotations

import importlib.util
import json
import re
import sys
import time
from pathlib import Path

import arena

REPO = Path(__file__).resolve().parents[2]


def capture_json_paths() -> list[Path]:
    out: list[Path] = []
    base = REPO / "captures"
    if not base.is_dir():
        return out
    for month in sorted(base.iterdir()):
        if month.is_dir():
            out.extend(sorted(month.glob("*.json")))
    return out
sys.path.insert(0, str(REPO / "py"))
import review as arena_review  # noqa: E402


def _load_serve():
    path = REPO / "py" / "serve.py"
    spec = importlib.util.spec_from_file_location("arena_serve", path)
    assert spec and spec.loader
    mod = importlib.util.module_from_spec(spec)
    sys.modules["arena_serve"] = mod
    spec.loader.exec_module(mod)
    return mod


serve = _load_serve()
DEFAULT_STRONG = serve.DEFAULT_STRONG
DEFAULT_MAX = serve.DEFAULT_MAX
# Served Max before this brief (`oopen=2,hres=1200`); used as the timing baseline.
PREV_MAX = (
    "h0:nodes=64000,horizon=3,k=16,tkill=10000,tkroll=8,hbcheck=2000,fuseguard=1,okill=15,"
    "hbk=16,alloc=world,threads=8,lostrank=4000,order=h0-order-v59,oorder=h0-order-v59,"
    "oopen=2,onext=0,osteps=12,deal=block,net=h0-value-v106,mull=leaf,mulls=256,hres=1200"
)


def spec_threads(spec: str, threads: int) -> str:
    return re.sub(r"threads=\d+", f"threads={threads}", spec)


def spec_deeper_reply(spec: str, oopen: int = 3, hres: int = 1600) -> str:
    out: list[str] = []
    saw_oopen = False
    saw_hres = False
    for token in spec.split(","):
        if token.startswith("oopen="):
            out.append(f"oopen={oopen}")
            saw_oopen = True
        elif token.startswith("hres="):
            out.append(f"hres={hres}")
            saw_hres = True
        else:
            out.append(token)
    if not saw_hres:
        out.append(f"hres={hres}")
    return ",".join(out)


STRONG_T4 = spec_threads(DEFAULT_STRONG, 4)
MAX_T4 = spec_threads(PREV_MAX, 4)
CANDIDATE_T4 = spec_threads(DEFAULT_MAX, 4)

CANDIDATES: dict[str, str] = {
    "strong": STRONG_T4,
    "max_today": MAX_T4,
    "candidate": CANDIDATE_T4,
}


def pct(sorted_vals: list[float], p: float) -> float:
    if not sorted_vals:
        return 0.0
    if len(sorted_vals) == 1:
        return sorted_vals[0]
    k = (len(sorted_vals) - 1) * p / 100
    f = int(k)
    c = min(f + 1, len(sorted_vals) - 1)
    if f == c:
        return sorted_vals[f]
    return sorted_vals[f] + (sorted_vals[c] - sorted_vals[f]) * (k - f)


def summarize_ms(times_ms: list[float]) -> dict[str, float]:
    s = sorted(times_ms)
    return {
        "n": float(len(s)),
        "p50": pct(s, 50),
        "p90": pct(s, 90),
        "p95": pct(s, 95),
        "max": max(s) if s else 0.0,
    }


def crest_order_for(cap: dict) -> str | None:
    if cap.get("source") == "browser":
        return "as_recorded"
    return None


def new_game(db, cap: dict) -> arena.Game:
    kw: dict = {}
    co = crest_order_for(cap)
    if co:
        kw["crest_order"] = co
    return arena.Game(
        db,
        int(cap["seed"]),
        cap["deckA"],
        cap["deckB"],
        str(cap.get("first") or "coin"),
        **kw,
    )


def replay_ok(db, cap: dict) -> bool:
    try:
        game = new_game(db, cap)
        for step in cap.get("actions") or []:
            arena_review.apply_step(game, step)
        return True
    except arena.Illegal:
        return False


def extract_bot_turn_slices(db, cap: dict) -> list[dict]:
    human = cap.get("humanSide")
    if human not in ("a", "b"):
        return []
    if not replay_ok(db, cap):
        return []
    bot = "b" if human == "a" else "a"
    actions = cap["actions"]
    slices: list[dict] = []
    current_plies: list[int] = []
    turn_no = 0
    bot_seq = 0
    bot_seq_at_turn_start = 0

    game = new_game(db, cap)

    for ply, step in enumerate(actions):
        if game.phase == "main" and arena_review.acting_of(game) == bot:
            if not current_plies:
                turn_no += 1
                bot_seq_at_turn_start = bot_seq
            current_plies.append(ply)

        arena_review.apply_step(game, step)

        if isinstance(step, dict) and "end_turn" in step and step["end_turn"].get("player") == bot:
            if current_plies:
                slices.append(
                    {
                        "game_id": cap.get("game_id", "?"),
                        "turn": turn_no,
                        "plies": list(current_plies),
                        "bot_seq_at_start": bot_seq_at_turn_start,
                    }
                )
            current_plies = []

        if isinstance(step, dict):
            who = arena_review.action_player(step)
            if who == bot:
                bot_seq += 1

    return slices


def time_decision(db, cap: dict, ply: int, bot_seq: int, spec: str) -> float:
    game = new_game(db, cap)
    for step in cap["actions"][:ply]:
        arena_review.apply_step(game, step)
    bot_seed = int(cap["seed"]) + bot_seq
    t0 = time.perf_counter()
    game.bot_action(spec, bot_seed)
    return (time.perf_counter() - t0) * 1000


def pick_turns(all_slices: list[tuple[dict, dict]], target: int = 40) -> list[tuple[dict, dict]]:
    """~13 turns each from early (≤3), mid (4–7), and late (≥8) bot turns."""

    def bucket_index(sl: dict) -> int:
        t = sl["turn"]
        if t <= 3:
            return 0
        if t <= 7:
            return 1
        return 2

    pools: list[list[tuple[dict, dict]]] = [[], [], []]
    for item in all_slices:
        pools[bucket_index(item[1])].append(item)
    for pool in pools:
        pool.sort(key=lambda x: (x[1]["turn"], x[1]["game_id"]))

    chosen: list[tuple[dict, dict]] = []
    seen_games: set[str] = set()
    per = (target + 2) // 3
    for pool in pools:
        n = 0
        for cap, sl in pool:
            if sl["game_id"] in seen_games:
                continue
            chosen.append((cap, sl))
            seen_games.add(sl["game_id"])
            n += 1
            if n >= per or len(chosen) >= target:
                break
    for cap, sl in sorted(all_slices, key=lambda x: (x[1]["turn"], x[1]["game_id"])):
        if len(chosen) >= target:
            break
        if (cap, sl) not in chosen:
            chosen.append((cap, sl))
    return chosen[:target]


def main() -> None:
    db = arena.load_cards(str(REPO / "cards"))
    caps = capture_json_paths()
    all_slices: list[tuple[dict, dict]] = []
    skipped = 0
    for path in caps:
        cap = json.loads(path.read_text(encoding="utf-8"))
        if not replay_ok(db, cap):
            skipped += 1
            continue
        for sl in extract_bot_turn_slices(db, cap):
            all_slices.append((cap, sl))

    picked = pick_turns(all_slices, 40)
    print(f"captures={len(caps)} skipped_replay={skipped} bot_turn_slices={len(all_slices)} picked_turns={len(picked)}")
    games_used = sorted({sl["game_id"] for _, sl in picked})
    turns_used = [sl["turn"] for _, sl in picked]
    early = sum(1 for t in turns_used if t <= 3)
    mid = sum(1 for t in turns_used if 4 <= t <= 7)
    late = sum(1 for t in turns_used if t >= 8)
    n_decisions = sum(len(sl["plies"]) for _, sl in picked)
    print(
        f"games_used={len(games_used)} turn_numbers min={min(turns_used)} max={max(turns_used)} "
        f"bands(early/mid/late)={early}/{mid}/{late} decisions={n_decisions}"
    )

    per_decision: dict[str, list[float]] = {k: [] for k in CANDIDATES}
    per_turn: dict[str, list[float]] = {k: [] for k in CANDIDATES}

    for cap, sl in picked:
        turn_ms: dict[str, float] = {k: 0.0 for k in CANDIDATES}
        for i, ply in enumerate(sl["plies"]):
            bot_seq = sl["bot_seq_at_start"] + i
            for name, spec in CANDIDATES.items():
                ms = time_decision(db, cap, ply, bot_seq, spec)
                per_decision[name].append(ms)
                turn_ms[name] += ms
        for name in CANDIDATES:
            per_turn[name].append(turn_ms[name])

    print("\n=== per-decision (ms) ===")
    for name in CANDIDATES:
        print(name, summarize_ms(per_decision[name]))

    print("\n=== per-turn (sum decision ms, native threads=4) ===")
    for name in CANDIDATES:
        print(name, summarize_ms(per_turn[name]))

    out = {
        "picked_turns": len(picked),
        "games_used": games_used,
        "per_decision": {k: summarize_ms(per_decision[k]) for k in CANDIDATES},
        "per_turn": {k: summarize_ms(per_turn[k]) for k in CANDIDATES},
        "specs": CANDIDATES,
    }
    out_path = REPO / "tools" / "research" / "max_deeper_native_timing.json"
    out_path.write_text(json.dumps(out, indent=2), encoding="utf-8")
    print(f"\nwrote {out_path}")


if __name__ == "__main__":
    main()
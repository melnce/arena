#!/usr/bin/env python3
"""Monte Carlo operating characteristics for class vs futility early stop.

Simulates the standard chunk schedule (16 + 8 games per pair, 256 pairs,
chunk 2, γ=0.02, min games 1024) with Bernoulli arms at fixed candidate rate.

Usage:
  python tools/research/futility_operating_characteristics.py [--runs 2000]
"""

from __future__ import annotations

import argparse
import random
import sys
from concurrent.futures import ProcessPoolExecutor
from pathlib import Path

_REPO = Path(__file__).resolve().parents[2]
_PY = _REPO / "py"
if str(_PY) not in sys.path:
    sys.path.insert(0, str(_PY))

from runlib import chunk_arm_schedule, class_probabilities, decision_class  # noqa: E402


def simulate_run(
    true_rate: float,
    *,
    seed: int,
    pairs: int = 256,
    final_games: int = 16,
    final_reverse: int = 8,
    chunk: int = 2,
    gamma: float = 0.02,
    threshold: float = 0.51,
    min_games: int = 1024,
    stop_futility: float | None = None,
) -> tuple[bool, int]:
    rng = random.Random(seed)
    planned_main = final_games * pairs
    planned_rev = final_reverse * pairs
    schedule = chunk_arm_schedule(final_games, final_reverse, chunk)
    thresholds = [threshold]
    serving_cls = (True, len(thresholds))
    gamma_cut = 1.0 - gamma

    w_main = n_main = w_rev = n_rev = 0
    games_played = 0

    for arm, _j in schedule:
        n_chunk = chunk * pairs
        wins = sum(1 for _ in range(n_chunk) if rng.random() < true_rate)
        if arm == "main":
            w_main += wins
            n_main += n_chunk
        else:
            w_rev += wins
            n_rev += n_chunk
        games_played += n_chunk

        r_main = planned_main - n_main
        r_rev = planned_rev - n_rev
        probs = class_probabilities(
            w_main, n_main, r_main, w_rev, n_rev, r_rev, thresholds
        )
        best_cls = max(probs, key=lambda k: probs[k])
        best_p = probs[best_cls]
        serving_p = probs.get(serving_cls, 0.0)
        if games_played < min_games:
            continue
        if not (n_rev > 0 or planned_rev == 0):
            continue
        if best_p >= gamma_cut:
            return best_cls == serving_cls, games_played
        if stop_futility is not None and serving_p < stop_futility:
            return False, games_played

    cls = decision_class(w_main, n_main, w_rev, n_rev, thresholds)
    return cls == serving_cls, games_played


def _batch(task: tuple[float, float | None, int, int]) -> tuple[float, float]:
    rate, futility, runs, seed_base = task
    served_n = 0
    game_sum = 0
    for i in range(runs):
        served, games = simulate_run(rate, seed=seed_base + i, stop_futility=futility)
        served_n += int(served)
        game_sum += games
    return served_n / runs, game_sum / runs


def main() -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument("--runs", type=int, default=2000)
    args = parser.parse_args()
    rates = [0.49, 0.50, 0.505, 0.51, 0.52, 0.53, 0.54]
    futility_modes: list[tuple[str, float | None]] = [
        ("off", None),
        ("0.02", 0.02),
        ("0.05", 0.05),
    ]

    print(
        f"Monte Carlo: {args.runs} runs per p, 256 pairs, chunk 2, "
        "γ=0.02, min games 1024"
    )
    print("| p | served: off | 0.02 | 0.05 | mean games: off | 0.02 | 0.05 |")
    print("|---|---:|---:|---:|---:|---:|---:|")
    tasks = [
        (rate, futility, args.runs, 100_000 + int(rate * 10_000))
        for rate in rates
        for _label, futility in futility_modes
    ]
    with ProcessPoolExecutor() as pool:
        results = list(pool.map(_batch, tasks))
    idx = 0
    for rate in rates:
        served_cols: list[float] = []
        mean_cols: list[float] = []
        for _ in futility_modes:
            served_rate, mean_games = results[idx]
            idx += 1
            served_cols.append(served_rate)
            mean_cols.append(mean_games)
        print(
            f"| {rate:.3f} | {served_cols[0]:.3f} | {served_cols[1]:.3f} | "
            f"{served_cols[2]:.3f} | {mean_cols[0]:.0f} | {mean_cols[1]:.0f} | "
            f"{mean_cols[2]:.0f} |"
        )


if __name__ == "__main__":
    main()
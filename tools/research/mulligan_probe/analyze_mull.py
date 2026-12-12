#!/usr/bin/env python3
"""Summarize `probe_mull.py` JSONL: leaf vs played-out mulligan disagreement.

Split-sample regret: on each opening, pick the best mask on half the
playouts and score it against the bot's choice on the other half, both
ways, so noise does not count as regret.
"""

from __future__ import annotations

import argparse
import json
import math
import sys
from collections import defaultdict
from pathlib import Path
from typing import Any, Iterable

# d(Elo)/dP at P=0.5 for logistic Elo: 400 * log10(e) * 4 = 1600 / ln(10).
ELO_PER_PWIN = 1600.0 / math.log(10.0)


def load_rows(paths: list[Path]) -> list[dict[str, Any]]:
    rows: list[dict[str, Any]] = []
    seen: set[tuple[Any, ...]] = set()
    for path in paths:
        with path.open(encoding="utf-8") as f:
            for line in f:
                line = line.strip()
                if not line:
                    continue
                row = json.loads(line)
                key = (row.get("seed"), row.get("deck_a"), row.get("deck_b"), row.get("seat"))
                if key in seen:
                    continue
                seen.add(key)
                rows.append(row)
    return rows


def _mean(xs: list[float]) -> float:
    return sum(xs) / len(xs) if xs else float("nan")


def mean_se_ci(
    xs: list[float], z: float = 1.96
) -> tuple[float | None, float | None, float | None, float | None]:
    n = len(xs)
    if n == 0:
        return None, None, None, None
    m = sum(xs) / n
    if n == 1:
        return m, 0.0, m, m
    var = sum((x - m) ** 2 for x in xs) / (n - 1)
    se = math.sqrt(var / n)
    return m, se, m - z * se, m + z * se


def pearson(xs: list[float], ys: list[float]) -> float | None:
    n = len(xs)
    if n != len(ys) or n < 2:
        return None
    mx = sum(xs) / n
    my = sum(ys) / n
    vx = sum((x - mx) ** 2 for x in xs)
    vy = sum((y - my) ** 2 for y in ys)
    if vx <= 0.0 or vy <= 0.0:
        return None
    c = sum((x - mx) * (y - my) for x, y in zip(xs, ys))
    return c / math.sqrt(vx * vy)


def argmax_mean(items: Iterable[tuple[int, float]]) -> int | None:
    best_i: int | None = None
    best_v = float("-inf")
    for i, v in items:
        if not math.isfinite(v):
            continue
        if v > best_v or (v == best_v and (best_i is None or i < best_i)):
            best_v = v
            best_i = i
    return best_i


def split_sample_regret(
    values_by_mask: dict[int, list[float]],
    bot_index: int,
) -> float:
    """Unbiased regret of `bot_index` vs the played-out-best mask.

    Train on even playouts, test on odd, then swap, and average. When every
    mask is equal the regret is 0. When one mask is better by d (no noise)
    the regret is d.
    """
    if bot_index not in values_by_mask:
        return float("nan")
    n = len(values_by_mask[bot_index])
    if n < 2:
        return float("nan")
    if any(len(vs) != n for vs in values_by_mask.values()):
        raise ValueError("mask playout lists must be the same length")

    def means_on(idxs: list[int]) -> dict[int, float]:
        out: dict[int, float] = {}
        for i, vs in values_by_mask.items():
            if not idxs:
                continue
            out[i] = sum(vs[j] for j in idxs) / len(idxs)
        return out

    def one_way(train: list[int], test: list[int]) -> float:
        train_means = means_on(train)
        best = argmax_mean(train_means.items())
        if best is None:
            return float("nan")
        test_means = means_on(test)
        return test_means[best] - test_means[bot_index]

    even = list(range(0, n, 2))
    odd = list(range(1, n, 2))
    if not even or not odd:
        return float("nan")
    a = one_way(even, odd)
    b = one_way(odd, even)
    return 0.5 * (a + b)


def _playout_map(row: dict[str, Any]) -> dict[int, list[float]]:
    out: dict[int, list[float]] = {}
    for m in row.get("playout", {}).get("masks") or []:
        idx = int(m["index"])
        vals = [float(v) for v in m.get("values") or []]
        out[idx] = vals
    return out


def _leaf_map(row: dict[str, Any]) -> dict[int, float]:
    out: dict[int, float] = {}
    for m in row.get("leaf", {}).get("masks") or []:
        if m.get("mean") is None:
            continue
        out[int(m["index"])] = float(m["mean"])
    return out


def _bot_index(row: dict[str, Any]) -> int | None:
    idx = (row.get("bot_choice") or {}).get("index")
    return None if idx is None else int(idx)


def opening_stats(row: dict[str, Any]) -> dict[str, Any]:
    bot = _bot_index(row)
    played = _playout_map(row)
    leaf = _leaf_map(row)
    naive_best = None
    if played:
        naive_best = argmax_mean(
            (i, _mean(vs)) for i, vs in played.items() if vs
        )
    regret = (
        split_sample_regret(played, bot)
        if bot is not None and played and bot in played
        else float("nan")
    )
    leaf_match = bool((row.get("leaf") or {}).get("argmax_matches_bot"))
    return {
        "leaf_matches_bot": leaf_match,
        "naive_best": naive_best,
        "naive_differs": naive_best is not None and bot is not None and naive_best != bot,
        "regret": regret,
        "bot": bot,
        "played": played,
        "leaf": leaf,
    }


def _pack(regrets: list[float], n_diff: int, n: int) -> dict[str, Any]:
    finite = [r for r in regrets if math.isfinite(r)]
    m, se, lo, hi = mean_se_ci(finite)
    elo = None if m is None else m * ELO_PER_PWIN
    elo_lo = None if lo is None else lo * ELO_PER_PWIN
    elo_hi = None if hi is None else hi * ELO_PER_PWIN
    return {
        "n": n,
        "n_regret": len(finite),
        "naive_disagreement": n_diff,
        "naive_disagreement_rate": (n_diff / n) if n else None,
        "regret_pwin": m,
        "regret_pwin_se": se,
        "regret_pwin_ci95": [lo, hi] if lo is not None and hi is not None else None,
        "regret_elo": elo,
        "regret_elo_ci95": [elo_lo, elo_hi] if elo_lo is not None and elo_hi is not None else None,
    }


def summarize_group(rows: list[dict[str, Any]]) -> dict[str, Any]:
    stats = [opening_stats(r) for r in rows]
    n = len(stats)
    n_diff = sum(1 for s in stats if s["naive_differs"])
    regrets = [float(s["regret"]) for s in stats]
    leaf_n = sum(1 for s in stats if s["leaf_matches_bot"])
    packed = _pack(regrets, n_diff, n)
    packed["leaf_argmax_matches_bot"] = leaf_n
    packed["leaf_argmax_match_rate"] = (leaf_n / n) if n else None
    return packed


def leaf_playout_correlation(rows: list[dict[str, Any]]) -> dict[str, Any]:
    xs: list[float] = []
    ys: list[float] = []
    per_opening: list[float] = []
    for row in rows:
        leaf = _leaf_map(row)
        played = _playout_map(row)
        lx: list[float] = []
        ly: list[float] = []
        for idx, vals in played.items():
            if idx not in leaf or not vals:
                continue
            xs.append(leaf[idx])
            ys.append(_mean(vals))
            lx.append(leaf[idx])
            ly.append(_mean(vals))
        r = pearson(lx, ly)
        if r is not None:
            per_opening.append(r)
    return {
        "pearson_all_pairs": pearson(xs, ys),
        "n_pairs": len(xs),
        "mean_pearson_per_opening": _mean(per_opening) if per_opening else None,
        "n_openings_with_r": len(per_opening),
    }


def summarize(rows: list[dict[str, Any]]) -> dict[str, Any]:
    overall = summarize_group(rows)
    by_list: dict[str, dict[str, Any]] = {}
    by_seat: dict[str, dict[str, Any]] = {}
    groups_list: dict[str, list[dict[str, Any]]] = defaultdict(list)
    groups_seat: dict[str, list[dict[str, Any]]] = defaultdict(list)
    high: list[dict[str, Any]] = []
    for row in rows:
        groups_list[str(row.get("deck_bot") or "unknown")].append(row)
        groups_seat[str(row.get("seat_role") or "unknown")].append(row)
        if row.get("has_cost_ge_5"):
            high.append(row)
    for name, grp in sorted(groups_list.items()):
        by_list[name] = summarize_group(grp)
    for name, grp in sorted(groups_seat.items()):
        by_seat[name] = summarize_group(grp)
    timings = [float((r.get("timings") or {}).get("total_s") or 0.0) for r in rows]
    return {
        "n": len(rows),
        "elo_per_pwin": ELO_PER_PWIN,
        "elo_note": (
            "400 * log10(e) * 4 = 1600 / ln(10) ≈ 694.84 Elo per unit of P(win) near 0.5"
        ),
        "overall": overall,
        "by_list": by_list,
        "by_seat": by_seat,
        "cost_ge_5": summarize_group(high),
        "leaf_vs_playout": leaf_playout_correlation(rows),
        "mean_s_per_opening": _mean(timings) if timings else None,
    }


def _fmt_ci(pair: list[float] | None, digits: int = 4) -> str:
    if not pair or pair[0] is None or pair[1] is None:
        return "n/a"
    return f"[{pair[0]:.{digits}f}, {pair[1]:.{digits}f}]"


def _fmt_rate(k: int | None, n: int | None) -> str:
    if not n:
        return "n/a"
    return f"{k}/{n} ({(k or 0) / n:.1%})"


def print_block(title: str, block: dict[str, Any]) -> None:
    n = int(block.get("n") or 0)
    print(title)
    if n == 0:
        print("  (empty)")
        return
    print(
        f"  leaf argmax == bot: {_fmt_rate(block.get('leaf_argmax_matches_bot'), n)}"
    )
    print(
        f"  played-out best != bot (naive): "
        f"{_fmt_rate(block.get('naive_disagreement'), n)}"
    )
    rp = block.get("regret_pwin")
    re = block.get("regret_elo")
    if rp is None:
        print("  split-sample regret: n/a")
        return
    print(
        f"  split-sample regret P(win): {rp:.4f}  95% CI {_fmt_ci(block.get('regret_pwin_ci95'))}"
    )
    print(
        f"  split-sample regret Elo:    {re:.1f}    95% CI {_fmt_ci(block.get('regret_elo_ci95'), 1)}"
    )


def print_summary(summary: dict[str, Any]) -> None:
    print(f"openings: {summary['n']}")
    print(f"Elo factor: {summary['elo_per_pwin']:.4f}  ({summary['elo_note']})")
    if summary.get("mean_s_per_opening") is not None:
        print(f"mean seconds / opening: {summary['mean_s_per_opening']:.2f}")
    print()
    print_block("Overall", summary["overall"])
    print()
    print("By list (bot deck)")
    for name, block in summary["by_list"].items():
        print_block(f"  {name}", block)
    print()
    print("By seat")
    for name, block in summary["by_seat"].items():
        print_block(f"  {name}", block)
    print()
    print_block("Hands holding a card of cost ≥ 5", summary["cost_ge_5"])
    print()
    corr = summary["leaf_vs_playout"]
    print("Leaf vs playout correlation of mask values")
    print(
        f"  Pearson (all opening×mask pairs): {corr['pearson_all_pairs']}  "
        f"n={corr['n_pairs']}"
    )
    print(
        f"  mean Pearson per opening: {corr['mean_pearson_per_opening']}  "
        f"n={corr['n_openings_with_r']}"
    )


def parse_args(argv: list[str] | None = None) -> argparse.Namespace:
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("probe_jsonl", type=Path, nargs="+")
    p.add_argument("--json-out", type=Path)
    return p.parse_args(argv)


def main(argv: list[str] | None = None) -> int:
    args = parse_args(argv)
    paths: list[Path] = []
    for p in args.probe_jsonl:
        if p.is_dir():
            paths.extend(sorted(p.glob("*.jsonl")))
        else:
            paths.append(p)
    missing = [p for p in paths if not p.is_file()]
    if missing:
        print(f"error: missing {missing[0]}", file=sys.stderr)
        return 2
    rows = load_rows(paths)
    if not rows:
        print("error: no rows", file=sys.stderr)
        return 1
    summary = summarize(rows)
    print_summary(summary)
    if args.json_out:
        args.json_out.parent.mkdir(parents=True, exist_ok=True)
        args.json_out.write_text(json.dumps(summary, indent=2) + "\n", encoding="utf-8")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())

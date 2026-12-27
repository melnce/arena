#!/usr/bin/env python3
"""Reply-fidelity gate: v59 vs refit on held-out data127 and on captures."""

from __future__ import annotations

import argparse
import gzip
import json
import math
import subprocess
import sys
import time
from collections import defaultdict
from pathlib import Path
from typing import Any

import numpy as np

_HERE = Path(__file__).resolve().parent
_ROOT = _HERE.parents[2]
_PY = _ROOT / "py"
_RF = _ROOT / "tools" / "research" / "reply_fidelity"
for p in (_HERE, _PY, _RF):
    if str(p) not in sys.path:
        sys.path.insert(0, str(p))

from splits import split_of  # noqa: E402

MPRIME = (
    "h0:nodes=32000,horizon=3,k=8,tkill=10000,tkroll=8,hbcheck=2000,fuseguard=1,"
    "okill=15,hbk=16,alloc=world,threads=1,lostrank=4000,order=h0-order-v59,"
    "oorder=h0-order-v59,oopen=1,onext=0,deal=block,"
    "net=results/run112/leaf112rq.json,mull=leaf,mulls=256,osteps=12"
)


def set_key(spec: str, key: str, value: str) -> str:
    """Replace ``key=`` even when it is the ``h0:nodes=`` prefix; last write wins if duplicated."""
    parts = spec.split(",")
    out = []
    found = False
    prefix = key + "="
    for p in parts:
        head, sep, rest = p.partition(":")
        if sep and (rest.startswith(prefix) or rest == key):
            out.append(f"{head}:{key}={value}")
            found = True
        elif p.startswith(prefix) or p == key:
            out.append(f"{key}={value}")
            found = True
        else:
            out.append(p)
    if not found:
        out.append(f"{key}={value}")
    return ",".join(out)


def specs_for(refit_path: Path) -> dict[str, str]:
    refit = str(refit_path)
    v59 = MPRIME
    r = set_key(MPRIME, "oorder", refit)
    return {
        "v59": v59,
        "refit": r,
        "v59_n200": set_key(v59, "nodes", "200"),
        "refit_n200": set_key(r, "nodes", "200"),
        "v59_oopen2": set_key(set_key(v59, "oopen", "2"), "hres", "1200"),
        "refit_oopen2": set_key(set_key(r, "oopen", "2"), "hres", "1200"),
    }


def write_holdout_archive(src: Path, dest: Path, archive: str = "data127") -> int:
    opener = gzip.open if str(src).endswith(".gz") else open
    dest.parent.mkdir(parents=True, exist_ok=True)
    n = 0
    with opener(src, "rt", encoding="utf-8") as inf, gzip.open(dest, "wt", encoding="utf-8") as out:
        header = inf.readline()
        out.write(header)
        for gi, line in enumerate(inf):
            if not line.strip():
                continue
            if split_of(archive, gi) != "holdout":
                continue
            out.write(line)
            n += 1
    return n


def run_probe(
    *,
    cards: Path,
    archive: Path | None,
    captures: Path | None,
    decks_dir: Path,
    specs_path: Path,
    leaf: str,
    out: Path,
    seat: str,
    k: int,
    shard: int | None,
    shards: int | None,
    extra: list[str],
) -> None:
    cmd = [
        sys.executable,
        str(_RF / "probe_reply.py"),
        "--cards",
        str(cards),
        "--specs",
        str(specs_path),
        "--leaf",
        leaf,
        "--seat",
        seat,
        "-k",
        str(k),
        "--out",
        str(out),
    ]
    if archive is not None:
        cmd += ["--archive", str(archive), "--decks-dir", str(decks_dir)]
    if captures is not None:
        cmd += ["--captures", str(captures)]
    if shard is not None and shards is not None:
        cmd += ["--shard", str(shard), "--shards", str(shards)]
    cmd += extra
    out.parent.mkdir(parents=True, exist_ok=True)
    print(" ".join(cmd), flush=True)
    subprocess.run(cmd, check=True, cwd=_ROOT)


def load_rows(paths: list[Path]) -> list[dict[str, Any]]:
    rows = []
    for path in paths:
        with path.open(encoding="utf-8") as f:
            for line in f:
                line = line.strip()
                if line:
                    rows.append(json.loads(line))
    return rows


def model_mean(row: dict[str, Any], name: str) -> float:
    payload = row["models"][name]
    if isinstance(payload, dict):
        return float(payload["v"][0])
    return float(payload[0])


def model_ms(row: dict[str, Any], name: str) -> float:
    payload = row["models"][name]
    if isinstance(payload, dict):
        return float(payload.get("ms") or 0.0)
    return 0.0


def bootstrap_mean_ci(values: np.ndarray, *, rng: np.random.Generator, n_boot: int = 2000) -> dict[str, float]:
    if values.size == 0:
        return {"mean": float("nan"), "lo": float("nan"), "hi": float("nan")}
    means = np.empty(n_boot, dtype=np.float64)
    n = values.size
    for i in range(n_boot):
        samp = values[rng.integers(0, n, n)]
        means[i] = samp.mean()
    lo, hi = np.quantile(means, [0.025, 0.975])
    return {"mean": float(values.mean()), "lo": float(lo), "hi": float(hi)}


def per_game_values(rows: list[dict[str, Any]], fn) -> np.ndarray:
    by: dict[Any, list[float]] = defaultdict(list)
    for row in rows:
        by[row.get("game_id")].append(float(fn(row)))
    return np.asarray([float(np.mean(v)) for v in by.values()], dtype=np.float64)


def summarize_pair(
    rows: list[dict[str, Any]],
    a: str,
    b: str,
    *,
    rng: np.random.Generator,
) -> dict[str, Any]:
    nt = [r for r in rows if not r.get("terminal")]
    se_a = np.asarray([(float(r["actual"]) - model_mean(r, a)) ** 2 for r in nt])
    se_b = np.asarray([(float(r["actual"]) - model_mean(r, b)) ** 2 for r in nt])
    paired = se_b - se_a
    game_paired = per_game_values(
        nt,
        lambda r: (float(r["actual"]) - model_mean(r, b)) ** 2
        - (float(r["actual"]) - model_mean(r, a)) ** 2,
    )
    ci = bootstrap_mean_ci(game_paired, rng=rng)
    by_deck: dict[str, dict[str, float]] = {}
    decks = sorted({str(r.get("deck_x") or "unknown") for r in nt})
    for deck in decks:
        sub = [r for r in nt if str(r.get("deck_x") or "unknown") == deck]
        sa = np.mean([(float(r["actual"]) - model_mean(r, a)) ** 2 for r in sub])
        sb = np.mean([(float(r["actual"]) - model_mean(r, b)) ** 2 for r in sub])
        by_deck[deck] = {
            "n": len(sub),
            "mse_a": float(sa),
            "mse_b": float(sb),
            "rms_a": float(math.sqrt(sa)),
            "rms_b": float(math.sqrt(sb)),
        }
    return {
        "n": len(nt),
        "mse_a": float(se_a.mean()) if len(se_a) else float("nan"),
        "mse_b": float(se_b.mean()) if len(se_b) else float("nan"),
        "rms_a": float(math.sqrt(se_a.mean())) if len(se_a) else float("nan"),
        "rms_b": float(math.sqrt(se_b.mean())) if len(se_b) else float("nan"),
        "paired_mse_b_minus_a": float(paired.mean()) if len(paired) else float("nan"),
        "game_bootstrap_95": ci,
        "ms_a": float(np.mean([model_ms(r, a) for r in nt])) if nt else float("nan"),
        "ms_b": float(np.mean([model_ms(r, b) for r in nt])) if nt else float("nan"),
        "per_list": by_deck,
    }


def long_reply_mse(
    rows: list[dict[str, Any]],
    complete_a: str,
    complete_b: str,
    n200_a: str,
    *,
    rng: np.random.Generator,
) -> dict[str, Any]:
    nt = [r for r in rows if not r.get("terminal")]
    long_rows = [
        r
        for r in nt
        if abs(model_mean(r, n200_a) - model_mean(r, complete_a)) > 1e-6
    ]
    if not long_rows:
        return {"n": 0, "mse_a": float("nan"), "mse_b": float("nan"), "pass": False}
    se_a = np.mean([(float(r["actual"]) - model_mean(r, complete_a)) ** 2 for r in long_rows])
    se_b = np.mean([(float(r["actual"]) - model_mean(r, complete_b)) ** 2 for r in long_rows])
    game_paired = per_game_values(
        long_rows,
        lambda r: (float(r["actual"]) - model_mean(r, complete_b)) ** 2
        - (float(r["actual"]) - model_mean(r, complete_a)) ** 2,
    )
    ci = bootstrap_mean_ci(game_paired, rng=rng)
    return {
        "n": len(long_rows),
        "mse_a": float(se_a),
        "mse_b": float(se_b),
        "rms_a": float(math.sqrt(se_a)),
        "rms_b": float(math.sqrt(se_b)),
        "paired_mse_b_minus_a": float(se_b - se_a),
        "game_bootstrap_95": ci,
        "pass": bool(se_b < se_a),
    }


def gate_result(complete: dict, n200: dict, longr: dict) -> dict[str, Any]:
    g1 = bool(complete["mse_b"] <= 0.85 * complete["mse_a"])
    g2 = bool(n200["mse_b"] <= n200["mse_a"] + 1e-12)
    g3 = bool(longr.get("pass"))
    return {
        "complete_15pct": g1,
        "nodes200_not_worse": g2,
        "long_replies": g3,
        "pass": bool(g1 and g2 and g3),
    }


def shard_probe(
    *,
    cards: Path,
    archive: Path | None,
    captures: Path | None,
    decks_dir: Path,
    specs_path: Path,
    leaf: str,
    out_dir: Path,
    seat: str,
    k: int,
    shards: int,
    extra: list[str],
    prefix: str,
) -> list[Path]:
    if shards <= 1:
        out = out_dir / f"{prefix}.jsonl"
        run_probe(
            cards=cards,
            archive=archive,
            captures=captures,
            decks_dir=decks_dir,
            specs_path=specs_path,
            leaf=leaf,
            out=out,
            seat=seat,
            k=k,
            shard=None,
            shards=None,
            extra=extra,
        )
        return [out]
    procs = []
    outs = []
    for i in range(shards):
        out = out_dir / f"{prefix}.s{i}.jsonl"
        outs.append(out)
        cmd = [
            sys.executable,
            str(_RF / "probe_reply.py"),
            "--cards",
            str(cards),
            "--specs",
            str(specs_path),
            "--leaf",
            leaf,
            "--seat",
            seat,
            "-k",
            str(k),
            "--out",
            str(out),
            "--shard",
            str(i),
            "--shards",
            str(shards),
            *extra,
        ]
        if archive is not None:
            cmd += ["--archive", str(archive), "--decks-dir", str(decks_dir)]
        if captures is not None:
            cmd += ["--captures", str(captures)]
        err = open(out_dir / f"{prefix}.s{i}.err", "w", encoding="utf-8")
        print(" ".join(cmd), flush=True)
        procs.append((subprocess.Popen(cmd, cwd=_ROOT, stdout=err, stderr=err), err, out))
    failed = False
    for p, err, out in procs:
        rc = p.wait()
        err.close()
        nonempty = out.is_file() and out.stat().st_size > 0
        # probe_reply.py returns 1 when replay failures exceed 1%. The JSONL is
        # still a complete shard of the games that replayed; that is expected
        # on captures and on a handful of data127 archives.
        if rc != 0 and not nonempty:
            failed = True
            print(f"shard failed rc={rc} out={out}", file=sys.stderr)
        elif rc != 0:
            print(f"shard rc={rc} (replay warnings) out={out}", file=sys.stderr)
    if failed:
        raise SystemExit("probe shard failed")
    return outs


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("--cards", type=Path, default=_ROOT / "cards")
    ap.add_argument("--decks-dir", type=Path, default=_ROOT / "oracle" / "decks")
    ap.add_argument("--data127", type=Path, default=Path("/tmp/reply-refit-data/data127/data127.games.jsonl.gz"))
    ap.add_argument("--captures", type=Path, default=Path("/tmp/tablet-captures/captures"))
    ap.add_argument("--refit", type=Path, required=True)
    ap.add_argument("--work", type=Path, default=Path("/tmp/reply-refit-work/gate"))
    ap.add_argument("--shards", type=int, default=4)
    ap.add_argument("--k", type=int, default=8)
    ap.add_argument("--skip-captures", action="store_true")
    ap.add_argument(
        "--report-only",
        action="store_true",
        help="Score existing holdout/captures JSONL in --work; do not probe.",
    )
    args = ap.parse_args()

    args.work.mkdir(parents=True, exist_ok=True)
    specs = specs_for(args.refit.resolve())
    specs_path = args.work / "gate_specs.json"
    specs_path.write_text(json.dumps(specs, indent=2), encoding="utf-8")
    hold_arch = args.work / "data127.holdout.games.jsonl.gz"
    n_hold = 0
    if hold_arch.is_file():
        import gzip as _gzip

        with _gzip.open(hold_arch, "rt", encoding="utf-8") as f:
            n_hold = max(0, sum(1 for ln in f if ln.strip()) - 1)
    if not args.report_only:
        n_hold = write_holdout_archive(args.data127, hold_arch)
    print(f"holdout games={n_hold}", flush=True)

    t0 = time.perf_counter()
    if args.report_only:
        hold_outs = sorted(args.work.glob("holdout.s*.jsonl")) or [args.work / "holdout.jsonl"]
        hold_outs = [p for p in hold_outs if p.is_file()]
        if not hold_outs:
            raise SystemExit(f"no holdout JSONL in {args.work}")
    else:
        hold_outs = shard_probe(
            cards=args.cards,
            archive=hold_arch,
            captures=None,
            decks_dir=args.decks_dir,
            specs_path=specs_path,
            leaf=MPRIME,
            out_dir=args.work,
            seat="both",
            k=args.k,
            shards=args.shards,
            extra=[],
            prefix="holdout",
        )
    rows = load_rows(hold_outs)
    rng = np.random.default_rng(128)
    complete = summarize_pair(rows, "v59", "refit", rng=rng)
    n200 = summarize_pair(rows, "v59_n200", "refit_n200", rng=rng)
    oopen2 = summarize_pair(rows, "v59_oopen2", "refit_oopen2", rng=rng)
    longr = long_reply_mse(rows, "v59", "refit", "v59_n200", rng=rng)
    gates = gate_result(complete, n200, longr)

    cap_summary = None
    cap_wanted = not args.skip_captures and args.captures.is_dir()
    if cap_wanted:
        cap_specs = {"v59": specs["v59"], "refit": specs["refit"]}
        cap_specs_path = args.work / "cap_specs.json"
        cap_specs_path.write_text(json.dumps(cap_specs, indent=2), encoding="utf-8")
        if args.report_only:
            cap_outs = sorted(args.work.glob("captures.s*.jsonl")) or [args.work / "captures.jsonl"]
            cap_outs = [p for p in cap_outs if p.is_file()]
        else:
            cap_outs = shard_probe(
                cards=args.cards,
                archive=None,
                captures=args.captures,
                decks_dir=args.decks_dir,
                specs_path=cap_specs_path,
                leaf=MPRIME,
                out_dir=args.work,
                seat="bot",
                k=args.k,
                shards=max(1, args.shards // 2),
                extra=["--value-net-era"],
                prefix="captures",
            )
        if cap_outs:
            cap_rows = load_rows(cap_outs)
            cap_summary = summarize_pair(cap_rows, "v59", "refit", rng=rng)
            cap_summary["flag_worse"] = bool(cap_summary["mse_b"] > cap_summary["mse_a"])
            cap_summary["n_files"] = len(cap_outs)

    report = {
        "holdout_games": n_hold,
        "holdout_boundaries": len(rows),
        "seconds": time.perf_counter() - t0,
        "complete": complete,
        "nodes200": n200,
        "oopen2": oopen2,
        "long_replies": longr,
        "gates": gates,
        "captures": cap_summary,
        "specs": specs,
    }
    def _json_default(o: Any) -> Any:
        if isinstance(o, np.generic):
            return o.item()
        raise TypeError(f"Object of type {type(o).__name__} is not JSON serializable")

    (args.work / "gate_report.json").write_text(
        json.dumps(report, indent=2, default=_json_default), encoding="utf-8"
    )
    print(json.dumps({
        "gates": gates,
        "complete_rms": [complete["rms_a"], complete["rms_b"]],
        "n200_rms": [n200["rms_a"], n200["rms_b"]],
        "long": longr,
        "captures_flag": None if cap_summary is None else cap_summary.get("flag_worse"),
    }, indent=2), flush=True)
    return 0 if gates["pass"] else 3


if __name__ == "__main__":
    raise SystemExit(main())

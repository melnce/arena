#!/usr/bin/env python3
"""Extract listwise training rows: afterstate encoding 3 of every in-turn legal.

Features match the engine's opponent-reply move-ordering path:

- afterstate after ``try_apply_legal`` of each ``legal_actions`` candidate
- encoded from the mover's perspective (``val_for`` in ``pick_value``)
- ``encode_with_vocab`` with the turn-start vocab (``H0::root_vocab`` at the
  ``opponent_value`` root), encoding 3, ``clip=5``, ``bppv=0``

See ``engine/src/policy/h0.rs`` ``Evaluator::pick_value`` / ``order_leaf``.
"""

from __future__ import annotations

import argparse
import gzip
import json
import sys
import time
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

from residual import CLIP_DEFAULT, FEATURE_LEN, IDS_LEN, V59_PATH, load_model, residual_value  # noqa: E402
from splits import split_of  # noqa: E402

ARCHIVES = {
    "data127": "data127/data127.games.jsonl.gz",
    "data143": "data143/data143.games.jsonl.gz",
}

EVAL_SPEC = f"h0:net={V59_PATH},clip=5"


def load_raw_archive(path: Path) -> tuple[dict[str, Any], list[dict[str, Any]]]:
    opener = gzip.open if str(path).endswith(".gz") else open
    with opener(path, "rt", encoding="utf-8") as f:
        lines = f.read().splitlines()
    header = json.loads(lines[0])
    rows = [json.loads(ln) for ln in lines[1:] if ln.strip()]
    return header, rows


def _mover(game: Any, legal: list) -> str | None:
    if game.phase == "mulligan":
        return None
    if not legal:
        return None
    act = legal[0]
    if isinstance(act, dict):
        if "mulligan" in act:
            return None
        ch = act.get("choose")
        if isinstance(ch, dict) and "player" in ch:
            return str(ch["player"])
    return str(game.active)


def extract_game(
    db: Any,
    decks: dict[str, dict[str, int]],
    row: dict[str, Any],
    *,
    archive: str,
    game_index: int,
    encode_vocab: str,
) -> tuple[list[dict[str, Any]], str | None]:
    """Replay one archive row; return decisions or an error reason."""
    import arena

    try:
        game = arena.Game(
            db,
            int(row["seed"]),
            decks[row["a"]],
            decks[row["b"]],
            row.get("first") or "coin",
        )
    except Exception as exc:
        return [], f"{type(exc).__name__}: {exc}"

    chosen_list = row["chosen"]
    turn_player: str | None = None
    root_vocab: list[int] | None = None
    decisions: list[dict[str, Any]] = []

    for ply, ch in enumerate(chosen_list):
        if game.terminal:
            break
        legal = game.legal_engine()
        mover = _mover(game, legal)
        phase = game.phase
        if mover is not None and phase != "mulligan":
            if mover != turn_player:
                turn_player = mover
                root_vocab = list(game.vocab())
            own_turn = mover == str(game.active)
            if own_turn and len(legal) >= 2 and root_vocab is not None:
                feats: list[np.ndarray] = []
                id_rows: list[np.ndarray] = []
                engine_scores: list[float] = []
                ok = True
                vocab = root_vocab if encode_vocab == "turn" else None
                for i, act in enumerate(legal):
                    g2 = game.clone()
                    try:
                        g2.apply(act)
                    except Exception:
                        ok = False
                        break
                    if vocab is None:
                        enc = g2.encode(mover, 3)
                    else:
                        enc = g2.encode(mover, 3, vocab=vocab)
                    feats.append(np.asarray(enc["features"], dtype=np.float32))
                    id_rows.append(np.asarray(enc["ids"], dtype=np.uint32))
                    engine_scores.append(float(g2.evaluate(EVAL_SPEC, mover)))
                if ok and 0 <= int(ch) < len(legal):
                    decisions.append(
                        {
                            "archive": archive,
                            "game_index": game_index,
                            "g": int(row.get("g", game_index)),
                            "seat": mover,
                            "ply": ply,
                            "chosen": int(ch),
                            "n_legal": len(legal),
                            "deck": row["a"] if mover == "a" else row["b"],
                            "opp_deck": row["b"] if mover == "a" else row["a"],
                            "split": split_of(archive, game_index),
                            "features": np.stack(feats, axis=0),
                            "ids": np.stack(id_rows, axis=0),
                            "engine_scores": np.asarray(engine_scores, dtype=np.float32),
                            "root_vocab": root_vocab,
                        }
                    )
        try:
            game.apply(legal[int(ch)])
        except Exception as exc:
            return decisions, f"apply:{type(exc).__name__}: {exc}"

    want_winner = row.get("winner")
    if game.winner != want_winner:
        return decisions, "winner_mismatch"
    fh = row.get("final_hash")
    if fh is not None and game.hash() != int(fh, 16):
        return decisions, "final_hash_mismatch"
    return decisions, None


def _flush_shard(path: Path, bucket: list[dict[str, Any]]) -> int:
    if not bucket:
        return 0
    feats = np.concatenate([d["features"] for d in bucket], axis=0)
    ids = np.concatenate([d["ids"] for d in bucket], axis=0)
    starts = []
    n_legal = []
    chosen = []
    engine = []
    meta = []
    off = 0
    for d in bucket:
        starts.append(off)
        n = int(d["n_legal"])
        n_legal.append(n)
        chosen.append(int(d["chosen"]))
        engine.append(d["engine_scores"])
        off += n
        meta.append(
            {
                "archive": d["archive"],
                "game_index": d["game_index"],
                "g": d["g"],
                "seat": d["seat"],
                "ply": d["ply"],
                "deck": d["deck"],
                "opp_deck": d["opp_deck"],
                "split": d["split"],
            }
        )
    path.parent.mkdir(parents=True, exist_ok=True)
    np.savez_compressed(
        path,
        features=feats.astype(np.float32, copy=False),
        ids=ids.astype(np.uint32, copy=False),
        starts=np.asarray(starts, dtype=np.int64),
        n_legal=np.asarray(n_legal, dtype=np.int32),
        chosen=np.asarray(chosen, dtype=np.int32),
        engine_scores=np.concatenate(engine, axis=0).astype(np.float32, copy=False),
        meta=np.asarray(meta, dtype=object),
    )
    return len(bucket)


def run_parity(
    decisions: list[dict[str, Any]],
    v59: dict,
    *,
    min_n: int,
    max_abs: float,
) -> dict[str, Any]:
    n_cand = 0
    n_dec = 0
    max_diff = 0.0
    diffs: list[float] = []
    for d in decisions:
        if n_dec >= min_n and n_cand >= min_n:
            break
        for i in range(int(d["n_legal"])):
            pred = residual_value(v59, d["features"][i], d["ids"][i], clip=CLIP_DEFAULT)
            eng = float(d["engine_scores"][i])
            diff = abs(pred - eng)
            diffs.append(diff)
            max_diff = max(max_diff, diff)
            n_cand += 1
        n_dec += 1
    ok = max_diff <= max_abs
    return {
        "decisions": n_dec,
        "candidates": n_cand,
        "max_abs_diff": max_diff,
        "mean_abs_diff": float(np.mean(diffs)) if diffs else 0.0,
        "ok": ok,
        "tol": max_abs,
    }


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("--cards", type=Path, default=_ROOT / "cards")
    ap.add_argument("--decks-dir", type=Path, default=_ROOT / "oracle" / "decks")
    ap.add_argument(
        "--data-root",
        type=Path,
        default=Path("/tmp/reply-refit-data"),
        help="Directory containing data127/ and data143/",
    )
    ap.add_argument("--out", type=Path, default=Path("/tmp/reply-refit-work/rows"))
    ap.add_argument("--encode-vocab", choices=("turn", "afterstate"), default="turn")
    ap.add_argument("--flush-every", type=int, default=800)
    ap.add_argument("--limit-games", type=int, default=0)
    ap.add_argument("--parity-min", type=int, default=1000)
    ap.add_argument("--shard", type=int, default=0)
    ap.add_argument("--shards", type=int, default=1)
    args = ap.parse_args()

    import arena
    from matchup import load_deck_files

    db = arena.load_cards(str(args.cards))
    decks = load_deck_files(args.decks_dir, None)
    v59 = load_model(V59_PATH)
    args.out.mkdir(parents=True, exist_ok=True)

    parity_pool: list[dict[str, Any]] = []
    counts = {
        "games": 0,
        "games_ok": 0,
        "decisions": 0,
        "actions": 0,
        "replay_fail": 0,
    }
    t0 = time.perf_counter()
    shard_i = 0

    for archive, rel in ARCHIVES.items():
        path = args.data_root / rel
        header, rows = load_raw_archive(path)
        print(f"{archive}: {len(rows)} games header.games={header.get('games')}", flush=True)
        bucket: list[dict[str, Any]] = []
        for gi, row in enumerate(rows):
            if gi % args.shards != args.shard:
                continue
            if args.limit_games and counts["games"] >= args.limit_games:
                break
            counts["games"] += 1
            decisions, err = extract_game(
                db,
                decks,
                row,
                archive=archive,
                game_index=gi,
                encode_vocab=args.encode_vocab,
            )
            if err:
                counts["replay_fail"] += 1
                continue
            counts["games_ok"] += 1
            for d in decisions:
                counts["decisions"] += 1
                counts["actions"] += int(d["n_legal"])
                if len(parity_pool) < args.parity_min + 50:
                    parity_pool.append(d)
                bucket.append(d)
                if len(bucket) >= args.flush_every:
                    outp = args.out / f"{archive}.{args.shard}.{shard_i:04d}.npz"
                    n = _flush_shard(outp, bucket)
                    print(f"  wrote {outp.name} decisions={n}", flush=True)
                    bucket.clear()
                    shard_i += 1
        if bucket:
            outp = args.out / f"{archive}.{args.shard}.{shard_i:04d}.npz"
            _flush_shard(outp, bucket)
            print(f"  wrote {outp.name} decisions={len(bucket)}", flush=True)
            bucket.clear()
            shard_i += 1

    elapsed = time.perf_counter() - t0
    parity = run_parity(parity_pool, v59, min_n=min(args.parity_min, len(parity_pool)), max_abs=1e-4)
    report = {
        "counts": counts,
        "seconds": elapsed,
        "encode_vocab": args.encode_vocab,
        "parity_vs_evaluate": parity,
        "parity_note": (
            "evaluate() re-encodes with afterstate vocab; oorder uses turn-start "
            "root_vocab. Afterstate rows should be ≤1e-4; turn-start rows may differ."
        ),
        "shard": args.shard,
        "shards": args.shards,
    }
    (args.out / f"extract_report.{args.shard}.json").write_text(
        json.dumps(report, indent=2), encoding="utf-8"
    )
    print(json.dumps(report, indent=2), flush=True)
    if args.encode_vocab == "afterstate" and not parity["ok"] and len(parity_pool) >= 20:
        print(
            f"PARITY FAIL max_abs_diff={parity['max_abs_diff']:.6g} (encode_vocab={args.encode_vocab})",
            file=sys.stderr,
        )
        return 2
    return 0


if __name__ == "__main__":
    raise SystemExit(main())

#!/usr/bin/env python3
"""Load replay-verified games from tablet captures or ``matchup.py`` archives."""

from __future__ import annotations

import gzip
import json
from collections import Counter
from collections.abc import Iterator
from dataclasses import dataclass, field
from pathlib import Path
from typing import Any

def _strip_meta(step: dict[str, Any]) -> dict[str, Any]:
    return {k: v for k, v in step.items() if k not in ("value", "bot_value", "ply", "ms", "backend")}


RECORD_ACTION_KEYS = frozenset(
    {
        "mulligan",
        "play",
        "attack",
        "evolve",
        "engage",
        "fuse",
        "bonus_pp",
        "choose",
        "confirm",
        "end_turn",
        "reseed",
    }
)

_CREST_ORDER_SUPPORTED: bool | None = None


@dataclass
class ReplayStats:
    total: int = 0
    ok: int = 0
    failures: Counter[str] = field(default_factory=Counter)

    def note_fail(self, reason: str) -> None:
        self.total += 1
        self.failures[reason] += 1

    def note_ok(self) -> None:
        self.total += 1
        self.ok += 1

    def failure_rate(self) -> float:
        if self.total == 0:
            return 0.0
        return (self.total - self.ok) / self.total

    def summary_line(self) -> str:
        parts = [f"{k}={v}" for k, v in sorted(self.failures.items())]
        fail_n = self.total - self.ok
        tail = f"; failures: {', '.join(parts)}" if parts else ""
        return f"replayed {self.ok} of {self.total} games ({fail_n} failed){tail}"


def supports_crest_order(db: Any) -> bool:
    """Detect once whether ``arena.Game`` accepts ``crest_order=``."""
    global _CREST_ORDER_SUPPORTED
    if _CREST_ORDER_SUPPORTED is not None:
        return _CREST_ORDER_SUPPORTED
    import arena

    try:
        arena.Game(db, 0, {"10001110": 3}, {"10001110": 3}, "coin", crest_order="rulebook")
    except TypeError as exc:
        if "crest_order" in str(exc):
            _CREST_ORDER_SUPPORTED = False
        else:
            raise
    else:
        _CREST_ORDER_SUPPORTED = True
    return _CREST_ORDER_SUPPORTED


def _game(
    db: Any,
    seed: int,
    deck_a: dict[str, int],
    deck_b: dict[str, int],
    first: str,
    *,
    crest_order: str | None = None,
) -> Any:
    import arena

    if crest_order is not None and supports_crest_order(db):
        return arena.Game(
            db,
            seed,
            deck_a,
            deck_b,
            first,
            crest_order=crest_order,
        )
    return arena.Game(db, seed, deck_a, deck_b, first)


def _exc_reason(exc: BaseException) -> str:
    return f"{type(exc).__name__}: {exc}"


def _replay_capture(
    db: Any,
    rec: dict[str, Any],
    *,
    crest_order: str | None,
) -> tuple[Any | None, str | None]:
    try:
        g = _game(
            db,
            int(rec["seed"]),
            rec["deckA"],
            rec["deckB"],
            rec.get("first") or "coin",
            crest_order=crest_order,
        )
        for step in rec["actions"]:
            if not isinstance(step, dict):
                return None, "invalid_action_step"
            if "reseed" in step:
                g.reseed(int(step["reseed"]))
                continue
            g.apply(_strip_meta(step))
        if g.winner != rec.get("winner"):
            return None, "winner_mismatch"
        return g, None
    except Exception as exc:
        return None, _exc_reason(exc)


def _verify_capture(db: Any, raw: dict[str, Any]) -> tuple[dict[str, Any] | None, str | None]:
    last_reason = "crest_orders_exhausted"
    orders: tuple[str | None, ...]
    if supports_crest_order(db):
        orders = ("rulebook", "as_recorded")
    else:
        orders = (None,)
    for order in orders:
        _g, reason = _replay_capture(db, raw, crest_order=order)
        if _g is not None:
            human = (raw.get("humanSide") or raw.get("human") or "a").lower()
            bot = "b" if human == "a" else "a"
            return {
                "seed": int(raw["seed"]),
                "deckA": raw["deckA"],
                "deckB": raw["deckB"],
                "deck_a_name": raw.get("deckAId") or raw.get("deck_a_name") or "deckA",
                "deck_b_name": raw.get("deckBId") or raw.get("deck_b_name") or "deckB",
                "first": raw.get("first") or "coin",
                "actions": raw["actions"],
                "winner": raw.get("winner"),
                "source": "capture",
                "game_id": raw.get("game_id"),
                "policy": raw.get("policy"),
                "human_side": human,
                "bot_side": bot,
                "crest_order": order or "rulebook",
            }, None
        if reason:
            last_reason = reason
    return None, last_reason


def iter_capture_games(
    db: Any,
    root: Path,
    *,
    stats: ReplayStats | None = None,
) -> Iterator[dict[str, Any]]:
    """Yield verified games from a captures tree (``origin/captures`` layout)."""
    for path in sorted(root.rglob("*.json")):
        try:
            raw = json.loads(path.read_text(encoding="utf-8"))
        except (OSError, json.JSONDecodeError) as exc:
            if stats is not None:
                stats.note_fail(_exc_reason(exc))
            continue
        if raw.get("v") != 1 or not isinstance(raw.get("actions"), list):
            if stats is not None:
                stats.note_fail("invalid_capture_shape")
            continue
        rec, reason = _verify_capture(db, raw)
        if rec is not None:
            if stats is not None:
                stats.note_ok()
            rec["path"] = str(path)
            yield rec
        elif stats is not None:
            stats.note_fail(reason or "replay_failed")


def _replay_record(
    db: Any,
    decks: dict[str, dict[str, int]],
    row: dict[str, Any],
) -> tuple[Any | None, str | None]:
    try:
        g = _game(
            db,
            int(row["seed"]),
            decks[row["a"]],
            decks[row["b"]],
            row.get("first") or "coin",
            crest_order=None,
        )
        chosen = row["chosen"]
        for idx in chosen:
            legal = g.legal_engine()
            g.apply(legal[int(idx)])
        want_winner = row.get("winner")
        if g.winner != want_winner:
            return None, "winner_mismatch"
        fh = row.get("final_hash")
        if fh is not None and g.hash() != int(fh, 16):
            return None, "final_hash_mismatch"
        return g, None
    except Exception as exc:
        return None, _exc_reason(exc)


def iter_games_archive(
    db: Any,
    path: Path,
    decks: dict[str, dict[str, int]],
    *,
    stats: ReplayStats | None = None,
) -> Iterator[dict[str, Any]]:
    """Yield verified games from a ``*.games.jsonl.gz`` archive."""
    opener = gzip.open if str(path).endswith(".gz") else open
    with opener(path, "rt", encoding="utf-8") as f:
        lines = f.read().splitlines()
    if not lines:
        return
    header = json.loads(lines[0])
    for ln in lines[1:]:
        row = json.loads(ln)
        _g, reason = _replay_record(db, decks, row)
        if _g is None:
            if stats is not None:
                stats.note_fail(reason or "replay_failed")
            continue
        if stats is not None:
            stats.note_ok()
        yield {
            "seed": int(row["seed"]),
            "deckA": decks[row["a"]],
            "deckB": decks[row["b"]],
            "deck_a_name": row["a"],
            "deck_b_name": row["b"],
            "first": row.get("first") or "coin",
            "actions": row["chosen"],
            "actions_mode": "indices",
            "winner": row.get("winner"),
            "source": "archive",
            "game_id": f"{row['a']}-vs-{row['b']}-g{row['g']}",
            "archive_row": row,
            "header": header,
            "crest_order": "rulebook",
        }


def deck_name_for(rec: dict[str, Any], seat: str) -> str:
    if seat == "a":
        return str(rec.get("deck_a_name") or "deckA")
    return str(rec.get("deck_b_name") or "deckB")
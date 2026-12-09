#!/usr/bin/env python3
"""Load replay-verified games from tablet captures or ``matchup.py`` archives."""

from __future__ import annotations

import gzip
import json
from collections.abc import Iterator
from pathlib import Path
from typing import Any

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


def _action_player(step: dict[str, Any]) -> str | None:
    if "reseed" in step:
        return None
    for key in RECORD_ACTION_KEYS:
        if key == "reseed":
            continue
        inner = step.get(key)
        if isinstance(inner, dict) and inner.get("player") in ("a", "b"):
            return str(inner["player"])
    return None


def _strip_meta(step: dict[str, Any]) -> dict[str, Any]:
    return {k: v for k, v in step.items() if k not in ("value", "bot_value", "ply", "ms", "backend")}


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

    if crest_order is not None:
        try:
            return arena.Game(
                db,
                seed,
                deck_a,
                deck_b,
                first,
                crest_order=crest_order,
            )
        except TypeError:
            pass
    return arena.Game(db, seed, deck_a, deck_b, first)


def _replay_capture(db: Any, rec: dict[str, Any], *, crest_order: str) -> Any | None:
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
                return None
            if "reseed" in step:
                g.reseed(int(step["reseed"]))
                continue
            g.apply(_strip_meta(step))
        if g.winner != rec.get("winner"):
            return None
        return g
    except Exception:
        return None


def _verify_capture(db: Any, raw: dict[str, Any]) -> dict[str, Any] | None:
    for order in ("rulebook", "as_recorded"):
        if _replay_capture(db, raw, crest_order=order) is not None:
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
                "crest_order": order,
            }
    return None


def iter_capture_games(db: Any, root: Path) -> Iterator[dict[str, Any]]:
    """Yield verified games from a captures tree (``origin/captures`` layout)."""
    for path in sorted(root.rglob("*.json")):
        try:
            raw = json.loads(path.read_text(encoding="utf-8"))
        except (OSError, json.JSONDecodeError):
            continue
        if raw.get("v") != 1 or not isinstance(raw.get("actions"), list):
            continue
        rec = _verify_capture(db, raw)
        if rec is not None:
            rec["path"] = str(path)
            yield rec


def _replay_record(
    db: Any,
    decks: dict[str, dict[str, int]],
    row: dict[str, Any],
    *,
    crest_order: str = "rulebook",
) -> Any | None:
    try:
        g = _game(
            db,
            int(row["seed"]),
            decks[row["a"]],
            decks[row["b"]],
            row.get("first") or "coin",
            crest_order=crest_order,
        )
        chosen = row["chosen"]
        for idx in chosen:
            legal = g.legal_engine()
            g.apply(legal[int(idx)])
        want_winner = row.get("winner")
        if g.winner != want_winner:
            return None
        fh = row.get("final_hash")
        if fh is not None and g.hash() != int(fh, 16):
            return None
        return g
    except Exception:
        return None


def iter_games_archive(
    db: Any,
    path: Path,
    decks: dict[str, dict[str, int]],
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
        if _replay_record(db, decks, row) is None:
            continue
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
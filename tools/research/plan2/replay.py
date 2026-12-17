#!/usr/bin/env python3
"""Replay matchup archives (data127 / data143) to a ply. Adapted from forest_probe."""

from __future__ import annotations

import gzip
import json
import sys
from pathlib import Path
from typing import Any, Iterator

_HERE = Path(__file__).resolve().parent
ROOT = _HERE.parents[2]
_PY = ROOT / "py"
_RF = ROOT / "tools" / "research" / "reply_fidelity"
for _p in (_PY, _RF):
    if str(_p) not in sys.path:
        sys.path.insert(0, str(_p))

from games import _game, _strip_meta  # noqa: E402
from matchup import load_deck_files  # noqa: E402

THESTAE = "10714110"
WORLD_OF_GAMES = "10503210"
FOREST = "meta-forest-combo"

M_PRIME = (
    "h0:nodes=32000,horizon=3,k=8,tkill=10000,tkroll=8,hbcheck=2000,"
    "fuseguard=1,okill=15,hbk=16,alloc=world,threads=8,lostrank=4000,"
    "order=h0-order-v59,oorder=h0-order-v59,oopen=1,onext=0,deal=block,"
    "net=h0-value-v106,mull=leaf,mulls=256,osteps=12"
)

FOREST_XRULES = "thestae1+pp4+keep1+combo3"


def replace_key(spec: str, key: str, value: str) -> str:
    parts: list[str] = []
    found = False
    for tok in spec.split(","):
        if tok.startswith("h0:") and "=" in tok:
            prefix, rest = tok.split(":", 1)
            if rest.startswith(f"{key}="):
                parts.append(f"{prefix}:{key}={value}")
                found = True
                continue
            parts.append(tok)
            continue
        if tok.startswith(f"{key}="):
            parts.append(f"{key}={value}")
            found = True
        else:
            parts.append(tok)
    if not found:
        parts.append(f"{key}={value}")
    return ",".join(parts)


def m_prime(*, threads: int | None = None, xrules: str | None = FOREST_XRULES) -> str:
    spec = M_PRIME
    if threads is not None:
        spec = replace_key(spec, "threads", str(threads))
    if xrules:
        spec = replace_key(spec, "xrules", xrules)
    return spec


def bestof_spec(*, threads: int | None = None) -> str:
    return m_prime(threads=threads) + ",bestof=2"


def plan2_spec(*, threads: int | None = None, **keys: int | float) -> str:
    spec = m_prime(threads=threads) + ",plan2=1"
    for key, value in keys.items():
        spec = replace_key(spec, key, str(value))
    return spec


def new_game(db: Any, rec: dict[str, Any]) -> Any:
    import arena

    if rec.get("actions_mode") == "indices":
        order = None
    else:
        order = rec.get("crest_order") or "rulebook"
    hands = rec.get("opening_hands")
    first = rec.get("first") or "coin"
    if hands:
        try:
            return arena.Game(
                db,
                int(rec["seed"]),
                rec["deckA"],
                rec["deckB"],
                first,
                opening_hands=hands,
                crest_order=order,
            )
        except TypeError:
            return arena.Game(
                db,
                int(rec["seed"]),
                rec["deckA"],
                rec["deckB"],
                first,
                opening_hands=hands,
            )
    return _game(
        db,
        int(rec["seed"]),
        rec["deckA"],
        rec["deckB"],
        first,
        crest_order=order,
    )


def apply_step(game: Any, step: Any, *, mode: str) -> Any:
    if mode == "indices":
        legal = game.legal_engine()
        act = legal[int(step)]
        game.apply(act)
        return act
    if not isinstance(step, dict):
        raise ValueError("bad action step")
    if "reseed" in step:
        game.reseed(int(step["reseed"]))
        return step
    act = _strip_meta(step)
    game.apply(act)
    return act


def replay_to(db: Any, rec: dict[str, Any], ply: int) -> Any:
    game = new_game(db, rec)
    mode = rec.get("actions_mode") or "capture"
    for step in rec["actions"][:ply]:
        apply_step(game, step, mode=mode)
    return game


def iter_archive_rows(path: Path) -> Iterator[tuple[dict[str, Any], dict[str, Any]]]:
    opener = gzip.open if str(path).endswith(".gz") else open
    with opener(path, "rt", encoding="utf-8") as f:
        first = f.readline()
        if not first:
            return
        header = json.loads(first)
        for line in f:
            line = line.strip()
            if not line:
                continue
            yield header, json.loads(line)


def archive_rec(
    header: dict[str, Any],
    row: dict[str, Any],
    decks: dict[str, dict[str, int]],
    *,
    source: str,
) -> dict[str, Any]:
    return {
        "seed": int(row["seed"]),
        "deckA": decks[row["a"]],
        "deckB": decks[row["b"]],
        "deck_a_name": row["a"],
        "deck_b_name": row["b"],
        "first": row.get("first") or "coin",
        "actions": row["chosen"],
        "actions_mode": "indices",
        "winner": row.get("winner"),
        "source": source,
        "game_id": f"{row['a']}-vs-{row['b']}-g{row['g']}",
        "crest_order": "rulebook",
        "g": row.get("g"),
    }


def load_archive_index(
    path: Path, decks: dict[str, dict[str, int]]
) -> dict[str, dict[str, Any]]:
    source = path.name
    out: dict[str, dict[str, Any]] = {}
    for header, row in iter_archive_rows(path):
        rec = archive_rec(header, row, decks, source=source)
        out[rec["game_id"]] = rec
    return out


def action_plays_card(act: Any, card_id: str) -> bool:
    if not isinstance(act, dict):
        return False
    play = act.get("play")
    if isinstance(play, dict) and str(play.get("card")) == card_id:
        return True
    return False


def turn_plays_card(actions: list[Any], card_id: str) -> bool:
    return any(action_plays_card(a, card_id) for a in actions)


def hand_copies(game: Any, seat: str, card_id: str) -> int:
    full = game.full()
    players = full.get("players") or full.get("player") or []
    idx = 0 if seat == "a" else 1
    if isinstance(players, list) and len(players) > idx:
        hand = players[idx].get("hand") or []
        return sum(1 for c in hand if str(c.get("card") or c.get("id")) == card_id)
    return 0

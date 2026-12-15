"""plan2 whole-turn planning stays legal and follows a plan."""

from __future__ import annotations

import json
from pathlib import Path

import pytest

arena = pytest.importorskip("arena")


def _two_decks(root: Path) -> dict[str, dict[str, int]]:
    names = ("meta-abyss-aggro.json", "meta-portal-cutthroat.json")
    out = {}
    for n in names:
        path = root / "oracle" / "decks" / n
        raw = json.loads(path.read_text())
        deck = raw.get("deck", raw)
        out[n.rsplit(".", 1)[0]] = {str(k): int(v) for k, v in deck.items()}
    return out


def test_plan2_matchup_no_illegal(db, root: Path) -> None:
    decks = _two_decks(root)
    v4 = root / "engine" / "models" / "h0-linear-v4.json"
    spec = (
        f"h0:nodes=200,k=2,threads=1,plan2=1,plan2k=1,plan2v=2,plan2n=40,net={v4}"
    )
    r = arena.matchup(
        db,
        decks,
        games=2,
        seed=91,
        policy_a=spec,
        policy_b="first-legal",
        threads=1,
        records=True,
    )
    for row in r.get("records", []):
        assert row.get("end") != "illegal", row


def test_bot_turn_follows_plan(db, root: Path) -> None:
    path = root / "oracle" / "decks" / "meta-abyss-aggro.json"
    raw = json.loads(path.read_text())
    deck = {str(k): int(v) for k, v in raw.get("deck", raw).items()}
    v4 = root / "engine" / "models" / "h0-linear-v4.json"
    spec = f"h0:nodes=120,k=2,threads=1,plan2=1,plan2k=1,plan2v=2,plan2n=40,tt=0,net={v4}"
    game = arena.Game(db, 4242, deck, deck, "a")
    # Skip mulligan with first-legal so we reach a main-phase turn.
    while game.phase == "mulligan":
        game.apply(game.bot_action("first-legal", 1))
    out = game.bot_turn(spec, 99)
    assert out["plans"] >= 1
    assert out["followed"] > 0
    assert len(out["actions"]) >= 1
    assert len(out["values"]) >= 1

"""Persistent `arena.Bot` keeps `plans` turn state; `Game.bot_action` does not."""

import json
from pathlib import Path

import pytest

arena = pytest.importorskip("arena")


def _deck(root: Path, stem: str) -> dict[str, int]:
    with (root / "oracle" / "decks" / f"{stem}.json").open() as f:
        raw = json.load(f)
    return {str(k): int(v) for k, v in raw.items()}


def _game(db, root: Path):
    da = _deck(root, "meta-rune-test-subject")
    g = arena.Game(db, 11, da, da, first="a")
    while g.phase == "mulligan" and g.winner is None:
        g.apply(g.legal()[0])
    return g


def test_bot_class_persists_and_game_does_not(db, root: Path):
    spec = "h0:nodes=200,k=1,alloc=world,threads=1,plans=4,planw=4"
    g = _game(db, root)
    bot = arena.Bot(spec)
    a1 = bot.act(g, 1)
    a2 = g.bot_action(spec, 1)
    assert a1 == a2
    exp = bot.explain(g, 2)
    assert "chosen" in exp
    assert exp.get("path")


def test_parse_plans_keys(db, root: Path):
    with pytest.raises(Exception):
        arena.Bot("h0:plans=8,bestof=2,alloc=world")
    with pytest.raises(Exception):
        arena.Bot("h0:plans=8")
    bot = arena.Bot("h0:nodes=80,alloc=world,plans=8,planw=8")
    g = _game(db, root)
    bot.act(g, 3)

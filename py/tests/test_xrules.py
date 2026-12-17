"""Parse checks for `xrules=thestae1` (engine + Python binding)."""

from __future__ import annotations

import json
from pathlib import Path

import pytest

arena = pytest.importorskip("arena")


def test_unknown_xrules_is_parse_error(db, root: Path) -> None:
    deck = json.loads((root / "oracle" / "decks" / "basic-forest.json").read_text())
    game = arena.Game(db, 1, deck, deck, "a")
    game.apply(game.bot_action("first-legal", 1))
    game.apply(game.bot_action("first-legal", 2))
    with pytest.raises(ValueError, match="unknown xrules"):
        game.bot_action_explain("h0:xrules=nope", 1)


def test_unknown_xsoft_is_parse_error(db, root: Path) -> None:
    deck = json.loads((root / "oracle" / "decks" / "basic-forest.json").read_text())
    game = arena.Game(db, 1, deck, deck, "a")
    game.apply(game.bot_action("first-legal", 1))
    game.apply(game.bot_action("first-legal", 2))
    with pytest.raises(ValueError, match="bad xsoft"):
        game.bot_action_explain("h0:xsoft=nope", 1)

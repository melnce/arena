"""Parse and served-spec pins for `xrules=thestae1+pp4+keep1+combo3`."""

from __future__ import annotations

import importlib.util
import json
import sys
from pathlib import Path

import pytest

arena = pytest.importorskip("arena")


def _repo_root() -> Path:
    here = Path(__file__).resolve()
    for d in here.parents:
        if (d / "cards").is_dir() and (d / "engine").is_dir():
            return d
    return Path.cwd()


def _load_serve():
    root = _repo_root()
    path = root / "py" / "serve.py"
    spec = importlib.util.spec_from_file_location("arena_serve_xrules", path)
    assert spec and spec.loader
    mod = importlib.util.module_from_spec(spec)
    sys.modules["arena_serve_xrules"] = mod
    spec.loader.exec_module(mod)
    return mod


serve = _load_serve()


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


def test_served_specs_include_forest_combo_xrules() -> None:
    assert serve.DEFAULT_STRONG.endswith(",xrules=thestae1+pp4+keep1+combo3")
    assert serve.DEFAULT_MAX.endswith(",xrules=thestae1+pp4+keep1+combo3")
    assert serve.DEFAULT_STRONG.count("xrules=") == 1
    assert serve.DEFAULT_MAX.count("xrules=") == 1

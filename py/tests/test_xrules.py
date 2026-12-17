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


THESTAE = "10714110"
# 1-cost Forest spell (`SPELL1` in `engine/tests/h0_xrules.rs`).
CHEAP = "10712310"


def _keep_mulligan(game) -> None:
    for a in game.legal_engine():
        if "mulligan" in a:
            game.apply(
                {
                    "mulligan": {
                        "player": a["mulligan"]["player"],
                        "swap": [False, False, False, False],
                    }
                }
            )
            return
    raise AssertionError(f"expected mulligan, got {game.legal_engine()}")


def _skip_end_turn(game) -> None:
    for a in game.legal_engine():
        if "end_turn" in a:
            game.apply(a)
            return
    legal = game.legal_engine()
    assert legal, "no legal actions"
    game.apply(legal[0])


def _thestae1_position(db, _root: Path):
    """First-player turn-4 board: lone Thestae is playable, evolve still locked.

    Same setup as `setup_thestae` in `engine/tests/h0_xsoft.rs` (skip to turn 4,
    Thestae in hand, enough PP), built through `Game` instead of engine helpers.
    """
    deck = {THESTAE: 1, CHEAP: 39}
    opening = {
        "a": [THESTAE, CHEAP, CHEAP, CHEAP],
        "b": [CHEAP, CHEAP, CHEAP, CHEAP],
    }
    game = arena.Game(db, 7, deck, deck, "a", opening_hands=opening)
    _keep_mulligan(game)
    _keep_mulligan(game)
    for _ in range(40):
        snap = game.snapshot()
        hand = [c["card"] for c in snap["players"]["a"]["hand"]]
        if (
            game.phase == "main"
            and game.active == "a"
            and snap["players"]["a"]["pp_max"] >= 4
            and THESTAE in hand
        ):
            return game
        _skip_end_turn(game)
    raise AssertionError("never reached a thestae1 board")


def test_xrules_marks_thestae1_play_and_end_turn(db, root: Path) -> None:
    game = _thestae1_position(db, root)
    legal = game.legal_engine()
    before = game.hash()
    marks = game.xrules_marks("thestae1+pp4+keep1+combo3")
    assert game.hash() == before
    assert len(marks) == len(legal)
    thestae_i = [
        i
        for i, a in enumerate(legal)
        if isinstance(a, dict) and a.get("play", {}).get("card") == THESTAE
    ]
    end_i = [i for i, a in enumerate(legal) if isinstance(a, dict) and "end_turn" in a]
    assert thestae_i, f"no Thestae play in {legal}"
    assert end_i, f"no EndTurn in {legal}"
    for i in thestae_i:
        assert marks[i] == ["thestae1"], (i, legal[i], marks[i])
    for i in end_i:
        assert marks[i] == [], (i, legal[i], marks[i])


def test_xrules_marks_unknown_name_raises(db, root: Path) -> None:
    deck = json.loads((root / "oracle" / "decks" / "basic-forest.json").read_text())
    game = arena.Game(db, 1, deck, deck, "a")
    with pytest.raises(ValueError, match=r"unknown xrules 'nope'"):
        game.xrules_marks("nope")


def test_served_specs_include_forest_combo_xrules() -> None:
    assert serve.DEFAULT_STRONG.endswith(",xrules=thestae1+pp4+keep1+combo3")
    assert serve.DEFAULT_MAX.endswith(",xrules=thestae1+pp4+keep1+combo3")
    assert serve.DEFAULT_STRONG.count("xrules=") == 1
    assert serve.DEFAULT_MAX.count("xrules=") == 1

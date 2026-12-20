"""`hand=` weighted opponent-hand deal on the Python binding."""

from __future__ import annotations

import json
from pathlib import Path

import pytest

from tests.conftest import load_deck

pytest.importorskip("arena")

HAND = "h0:info=draws,hand=h0-hand-v1,nodes=40,k=2,value=v0,olethal=0"


def _meta(root: Path, stem: str) -> dict[str, int]:
    return load_deck(root / "oracle" / "decks" / f"{stem}.json")


def _skip_mull(game) -> None:
    while game.phase == "mulligan" and game.winner is None:
        game.apply(game.legal()[0])


def test_hand_refused_with_default_open(db, root: Path) -> None:
    import arena

    da = _meta(root, "meta-rune-test-subject")
    g = arena.Game(db, 1, da, da, first="a")
    _skip_mull(g)
    with pytest.raises(ValueError, match="info=open"):
        g.determinize("h0:hand=h0-hand-v1", 1)
    with pytest.raises(ValueError, match="hread"):
        g.determinize("h0:hread=on,info=draws,hand=h0-hand-v1", 1)


def test_hand_determinize_and_explain(db, root: Path) -> None:
    import arena

    da = _meta(root, "meta-rune-test-subject")
    dbk = _meta(root, "meta-sword-rally")
    g = arena.Game(db, 11, da, dbk, first="a")
    _skip_mull(g)
    det = g.determinize(HAND, 4242)
    assert det.turn == g.turn
    assert det.active == g.active
    expl = g.bot_action_explain(HAND, 7)
    assert expl["hand"] == "h0-hand-v1"
    all_spec = "h0:info=all,hand=h0-hand-v1,nodes=40,k=1,value=v0,olethal=0"
    g.determinize(all_spec, 3)


def test_hand_info_all_matches_without(db, root: Path) -> None:
    import arena

    da = _meta(root, "meta-forest-combo")
    g = arena.Game(db, 5, da, da, first="a")
    _skip_mull(g)
    a = g.determinize("h0:info=all,hand=h0-hand-v1", 9)
    b = g.determinize("h0:info=all", 9)
    assert json.dumps(a.full(), sort_keys=True) == json.dumps(b.full(), sort_keys=True)

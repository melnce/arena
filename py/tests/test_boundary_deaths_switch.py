"""Python `boundary_deaths` switch: getter, clone, determinize, crest implication."""

from __future__ import annotations

import json
from pathlib import Path

import pytest

pytest.importorskip("arena")

ROOT = Path(__file__).resolve().parents[2]
DECK = json.loads(
    (ROOT / "engine" / "tests" / "fixtures" / "decks" / "basic-neutral-forest.json").read_text()
)


@pytest.fixture(scope="module")
def db():
    import arena

    return arena.load_cards(str(ROOT / "cards"))


def test_default_and_getter_and_invalid(db):
    import arena

    g = arena.Game(db, 1, DECK, DECK, first="a")
    assert g.boundary_deaths == "rulebook"
    assert g.crest_order == "rulebook"

    rec = arena.Game(db, 1, DECK, DECK, first="a", boundary_deaths="as_recorded")
    assert rec.boundary_deaths == "as_recorded"
    assert rec.crest_order == "rulebook"

    with pytest.raises(ValueError):
        arena.Game(db, 1, DECK, DECK, first="a", boundary_deaths="legacy")


def test_crest_order_as_recorded_implies_old_boundary_order(db):
    import arena

    g = arena.Game(db, 1, DECK, DECK, first="a", crest_order="as_recorded")
    assert g.crest_order == "as_recorded"
    assert g.boundary_deaths == "as_recorded"

    both = arena.Game(
        db, 1, DECK, DECK, first="a", crest_order="as_recorded", boundary_deaths="rulebook"
    )
    assert both.boundary_deaths == "as_recorded"


def test_clone_and_determinize_keep_switch(db):
    import arena

    g = arena.Game(db, 1, DECK, DECK, first="a", boundary_deaths="as_recorded")
    c = g.clone()
    assert c.boundary_deaths == "as_recorded"
    d = g.determinize("h0:nodes=8,horizon=1,k=1", 1)
    assert d.boundary_deaths == "as_recorded"
    g_def = arena.Game(db, 1, DECK, DECK, first="a")
    assert g_def.clone().boundary_deaths == "rulebook"
    assert g_def.determinize("h0:nodes=8,horizon=1,k=1", 1).boundary_deaths == "rulebook"

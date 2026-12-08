"""`Game.opponent_value` binding."""

from __future__ import annotations

import json
import math
from pathlib import Path

import pytest

pytest.importorskip("arena")


BASE = "h0:nodes=300,horizon=2,k=4,wv=80"


def _basic_deck(root: Path) -> dict[str, int]:
    raw = json.loads(
        (root / "engine/tests/fixtures/decks/basic-neutral-forest.json").read_text(encoding="utf-8")
    )
    return {str(k): int(v) for k, v in raw.items()}


def test_opponent_value_h0_finite_in_wv(db, root: Path) -> None:
    import arena

    deck = _basic_deck(root)
    g = arena.Game(db, 42, deck, deck, first="a")
    v = g.opponent_value(BASE, "a")
    assert math.isfinite(v)
    assert -80.0 <= v <= 80.0


def test_opponent_value_rejects_non_h0(db, root: Path) -> None:
    import arena

    deck = _basic_deck(root)
    g = arena.Game(db, 1, deck, deck, first="a")
    with pytest.raises(ValueError, match="opponent_value requires an h0"):
        g.opponent_value("random", "a")
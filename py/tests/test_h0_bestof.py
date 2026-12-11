"""Full games with bestof=2 stay legal."""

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


def test_bestof2_matchup_no_illegal(db, root: Path) -> None:
    decks = _two_decks(root)
    v4 = root / "engine" / "models" / "h0-linear-v4.json"
    spec = f"h0:nodes=400,k=2,threads=1,bestof=2,bestofk=4,bestofre=1,net={v4}"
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
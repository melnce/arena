"""`net=A+B+…` leaf averaging (default off)."""

from __future__ import annotations

import json
from pathlib import Path

import pytest

arena = pytest.importorskip("arena")

CHEAP = "h0:nodes=2000,horizon=3,k=2,net=h0-value-v106"
V97 = "h0-value-v97"
V92 = "h0-value-v92"
V106 = "h0-value-v106"


def _load_deck(stem: str) -> dict[str, int]:
    path = Path(__file__).resolve().parents[2] / "oracle/decks" / f"{stem}.json"
    return {str(k): int(v) for k, v in json.loads(path.read_text(encoding="utf-8")).items()}


META_PAIRS = (
    ("meta-rune-test-subject", "meta-sword-rally"),
    ("meta-forest-combo", "meta-dragon-aggro"),
)


def _one_midgame(db, seed: int, deck_a: str, deck_b: str):
    g = arena.Game(db, seed, _load_deck(deck_a), _load_deck(deck_b), first="coin")
    bot_seed = seed + 5000
    for _ in range(120):
        if g.terminal:
            return None
        if g.phase == "main" and g.turn >= 3:
            return g.clone()
        g.apply(g.bot_action(CHEAP, bot_seed))
        bot_seed += 1
    return None


def _collect_midgame(db, n: int = 10):
    out = []
    seed = 7700
    while len(out) < n and seed < 7850:
        pair = META_PAIRS[seed % len(META_PAIRS)]
        g = _one_midgame(db, seed, pair[0], pair[1])
        if g is not None:
            out.append(g)
        seed += 1
    return out


def test_single_net_evaluate_and_bot_action_stable(db):
    states = _collect_midgame(db, 8)
    assert len(states) >= 4
    for i, g in enumerate(states):
        for player in ("a", "b"):
            v = g.evaluate(CHEAP, player)
            assert v == g.evaluate(CHEAP, player)
        assert g.bot_action(CHEAP, 900 + i) == g.bot_action(CHEAP, 900 + i)


def test_duplicate_member_equals_single(db):
    states = _collect_midgame(db, 6)
    single = f"h0:net={V106}"
    dup = f"h0:net={V106}+{V106}"
    for g in states:
        for player in ("a", "b"):
            assert g.evaluate(single, player) == g.evaluate(dup, player)


def test_two_member_mean(db):
    states = _collect_midgame(db, 8)
    pair = f"h0:net={V97}+{V106}"
    for g in states:
        for player in ("a", "b"):
            vx = g.evaluate(f"h0:net={V97}", player)
            vy = g.evaluate(f"h0:net={V106}", player)
            got = g.evaluate(pair, player)
            assert got == pytest.approx((vx + vy) * 0.5, rel=0, abs=1e-5)


def test_triple_member_mean_and_search(db):
    states = _collect_midgame(db, 4)
    triple = f"h0:net={V97}+{V92}+{V106}"
    for g in states:
        for player in ("a", "b"):
            parts = [g.evaluate(f"h0:net={n}", player) for n in (V97, V92, V106)]
            got = g.evaluate(triple, player)
            assert got == pytest.approx(sum(parts) / 3.0, rel=0, abs=1e-5)
    da = _load_deck("meta-forest-combo")
    dbk = _load_deck("meta-sword-rally")
    spec = f"h0:nodes=800,horizon=2,k=2,net={V97}+{V92}+{V106}"
    g = arena.Game(db, 42, da, dbk, first="a")
    for step in range(80):
        if g.winner is not None:
            break
        legal = g.legal()
        if not legal:
            break
        g.bot_action(spec, 42 + step)


def test_bad_net_errors(db):
    da = _load_deck("basic-forest")
    g = arena.Game(db, 1, da, da, first="a")
    while g.phase == "mulligan":
        g.apply(g.legal()[0])
    for bad in (
        "h0:net=+h0-value-v106",
        "h0:net=h0-value-v106+",
        "h0:net=h0-value-v97++h0-value-v106",
        "h0:net=not-a-real-net-name",
    ):
        with pytest.raises(Exception):
            g.evaluate(bad, g.active)
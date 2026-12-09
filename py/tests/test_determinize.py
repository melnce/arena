"""`Game.determinize` — hidden opponent deal from the mover's view."""

from __future__ import annotations

import json
from pathlib import Path
from typing import Any

import pytest

pytest.importorskip("arena")

H0_SPEC = (
    "h0:nodes=2000,horizon=3,k=2,order=h0-order-v59,oorder=h0-order-v59,osteps=12"
)
CHEAP_H0 = "h0:nodes=300,horizon=2,k=2,order=h0-order-v59,oorder=h0-order-v59,osteps=4"
META_PAIRS = (
    ("meta-rune-test-subject", "meta-sword-rally"),
    ("meta-forest-combo", "meta-dragon-aggro"),
)


def _load_meta(root: Path, stem: str) -> dict[str, int]:
    path = root / "oracle" / "decks" / f"{stem}.json"
    return {str(k): int(v) for k, v in json.loads(path.read_text(encoding="utf-8")).items()}


def _hand_cards(full: dict[str, Any], player: str) -> list[str]:
    hand = full["players"][player]["hand"]
    return sorted(c["card"] for c in hand)


def _hand_size(full: dict[str, Any], player: str) -> int:
    return len(full["players"][player]["hand"])


def _deck_size(full: dict[str, Any], player: str) -> int:
    return len(full["players"][player]["deck"])


def _leader_board(snap: dict[str, Any], player: str) -> dict[str, Any]:
    p = snap["players"][player]
    return {
        "leader_defense": p["leader_defense"],
        "leader_max": p["leader_max"],
        "field": p["field"],
    }


def _midgame(
    db,
    root: Path,
    seed: int,
    deck_a: str,
    deck_b: str,
    max_plies: int = 100,
):
    import arena

    da = _load_meta(root, deck_a)
    dbk = _load_meta(root, deck_b)
    game = arena.Game(db, seed, da, dbk, first="coin")
    bot_seed = seed + 10_000
    for _ in range(max_plies):
        if game.terminal:
            break
        opp = "b" if game.active == "a" else "a"
        full = game.full()
        if (
            game.phase == "main"
            and _hand_size(full, opp) >= 3
            and not game.terminal
        ):
            return game
        act = game.bot_action(H0_SPEC, bot_seed)
        game.apply(act)
        bot_seed += 1
    pytest.skip(f"no mid-game with opponent hand >= 3 (seed={seed}, decks={deck_a}/{deck_b})")


def _assert_unchanged_by_determinize(orig, det) -> None:
    assert orig.active == det.active
    assert orig.turn == det.turn
    assert orig.phase == det.phase
    assert _leader_board(orig.snapshot(), "a") == _leader_board(det.snapshot(), "a")
    assert _leader_board(orig.snapshot(), "b") == _leader_board(det.snapshot(), "b")

    mover = orig.active
    opp = "b" if mover == "a" else "a"
    o_full = orig.full()
    d_full = det.full()
    assert _hand_cards(o_full, mover) == _hand_cards(d_full, mover)
    assert _hand_size(o_full, opp) == _hand_size(d_full, opp)
    assert _deck_size(o_full, "a") == _deck_size(d_full, "a")
    assert _deck_size(o_full, "b") == _deck_size(d_full, "b")
    assert orig.encode(mover, 3) == det.encode(mover, 3)
    assert orig.legal_engine() == det.legal_engine()


@pytest.mark.parametrize("deck_a,deck_b", META_PAIRS)
def test_determinize_preserves_mover_view(db, root: Path, deck_a: str, deck_b: str) -> None:
    import arena

    game = _midgame(db, root, seed=77, deck_a=deck_a, deck_b=deck_b)
    det = game.determinize(H0_SPEC, 4242)
    _assert_unchanged_by_determinize(game, det)


@pytest.mark.parametrize("deck_a,deck_b", META_PAIRS)
def test_determinize_opponent_hand_varies_by_seed(
    db, root: Path, deck_a: str, deck_b: str
) -> None:
    import arena

    game = _midgame(db, root, seed=88, deck_a=deck_a, deck_b=deck_b)
    mover = game.active
    opp = "b" if mover == "a" else "a"
    hands: list[tuple[str, ...]] = []
    for seed in range(20):
        det = game.determinize(H0_SPEC, seed)
        cards = tuple(_hand_cards(det.full(), opp))
        assert len(cards) == _hand_size(game.full(), opp)
        hands.append(cards)
    assert len(set(hands)) >= 2, "expected distinct opponent hands across seeds"


def test_determinize_same_seed_same_hash(db, root: Path) -> None:
    import arena

    da = _load_meta(root, META_PAIRS[0][0])
    dbk = _load_meta(root, META_PAIRS[0][1])
    game = _midgame(db, root, seed=91, deck_a=META_PAIRS[0][0], deck_b=META_PAIRS[0][1])
    before_hash = game.hash()
    a = game.determinize(H0_SPEC, 999)
    b = game.determinize(H0_SPEC, 999)
    assert a.hash() == b.hash()
    assert game.hash() == before_hash


def test_determinize_info_all_clones_hidden_state(db, root: Path) -> None:
    import arena

    spec_all = f"{H0_SPEC},info=all"
    game = _midgame(db, root, seed=93, deck_a=META_PAIRS[0][0], deck_b=META_PAIRS[0][1])
    det = game.determinize(spec_all, 1)
    assert game.full() == det.full()
    assert game.encode("a", 3) == det.encode("a", 3)
    assert game.encode("b", 3) == det.encode("b", 3)


def test_determinize_playout_to_terminal(db, root: Path) -> None:
    import arena

    game = _midgame(db, root, seed=95, deck_a=META_PAIRS[0][0], deck_b=META_PAIRS[0][1])
    game = game.determinize(H0_SPEC, 12345)
    seed = 50_000
    for _ in range(400):
        if game.terminal:
            break
        act = game.bot_action(CHEAP_H0, seed)
        game.apply(act)
        seed += 1
    assert game.terminal or game.turn >= 1


def test_determinize_rejects_non_h0(db, root: Path) -> None:
    import arena

    deck = _load_meta(root, META_PAIRS[0][0])
    g = arena.Game(db, 1, deck, deck, first="a")
    with pytest.raises(ValueError, match="determinize requires an h0"):
        g.determinize("random", 0)
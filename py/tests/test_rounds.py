"""`rounds` keys parse through the Python binding; `rounds=0` stays off."""

import pytest

arena = pytest.importorskip("arena")


def test_parse_rounds_keys(root):
    bot_path = root / "engine" / "tests" / "fixtures" / "roundbot-quick.txt"
    with pytest.raises(Exception, match="plans"):
        arena.Bot("h0:rounds=2,alloc=world")
    with pytest.raises(Exception, match="roundbot"):
        arena.Bot("h0:plans=8,alloc=world,rounds=2")
    spec = (
        "h0:nodes=80,alloc=world,plans=8,planw=8,rounds=2,"
        f"roundbot={bot_path}"
    )
    bot = arena.Bot(spec)
    assert bot is not None
    named = arena.Bot(
        "h0:nodes=80,alloc=world,plans=8,planw=8,rounds=2,roundbot=h0-quick-v1"
    )
    assert named is not None


def test_rounds_zero_omits_stage(db, root):
    from pathlib import Path

    da = {}
    with (root / "oracle" / "decks" / "meta-rune-test-subject.json").open() as f:
        import json

        raw = json.load(f)
        da = {str(k): int(v) for k, v in raw.items()}
    g = arena.Game(db, 11, da, da, first="a")
    while g.phase == "mulligan" and g.winner is None:
        g.apply(g.legal()[0])
    bot = arena.Bot("h0:nodes=80,alloc=world,threads=1,plans=4,planw=4")
    exp = bot.explain(g, 3)
    plans = exp.get("plans")
    if plans:
        assert plans.get("rounds") in (None, {})
        for c in plans.get("candidates") or []:
            assert "round_mean" not in c
            assert "score" not in c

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
    with pytest.raises(Exception, match="rounds"):
        arena.Bot("h0:roundown=0.4")
    with pytest.raises(Exception, match="endpts"):
        arena.Bot(
            "h0:alloc=world,plans=8,planw=8,rounds=2,"
            f"roundbot={bot_path},roundown=0.4"
        )
    with pytest.raises(Exception, match="own_net"):
        arena.Bot(
            "h0:alloc=world,plans=8,planw=8,rounds=2,"
            f"roundbot={bot_path},endpts=h0-endpts-v1,roundown=0.4"
        )
    with pytest.raises(Exception, match="roundown"):
        arena.Bot("h0:roundown=1.2")
    own = arena.Bot(
        "h0:nodes=80,alloc=world,plans=8,planw=8,rounds=2,"
        "roundbot=h0-quick-v1,endpts=h0-endpts-v3,roundown=0.4"
    )
    assert own is not None
    with pytest.raises(Exception, match="plans"):
        arena.Bot("h0:planadapt=1")
    with pytest.raises(Exception, match="roundbot"):
        arena.Bot("h0:alloc=world,plans=8,planw=8,planadapt=1")
    with pytest.raises(Exception, match="planadapt"):
        arena.Bot("h0:planadapt=2")
    adapted = arena.Bot(
        "h0:nodes=80,alloc=world,plans=8,planw=8,rounds=2,"
        "roundbot=h0-quick-v1,planadapt=1"
    )
    assert adapted is not None
    with pytest.raises(Exception, match="roundbot"):
        arena.Bot("h0:roundline=1")
    with pytest.raises(Exception, match="roundline"):
        arena.Bot("h0:roundline=2")
    lined = arena.Bot(
        "h0:nodes=80,alloc=world,plans=8,planw=8,rounds=2,"
        "roundbot=h0-quick-v1,roundline=1"
    )
    assert lined is not None
    printed = lined.spec()
    assert "roundline=1" in printed
    assert arena.Bot(printed).spec() == printed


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

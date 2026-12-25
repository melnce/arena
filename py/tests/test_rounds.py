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
    adapted2 = arena.Bot(
        "h0:nodes=80,alloc=world,plans=8,planw=8,rounds=2,"
        "roundbot=h0-quick-v5,planadapt=2"
    )
    assert "planadapt=2" in adapted2.spec()
    with pytest.raises(Exception, match="endpk"):
        arena.Bot("h0:endpk=4")
    with pytest.raises(Exception, match="pnet"):
        arena.Bot(
            "h0:nodes=80,alloc=world,plans=8,planw=8,rounds=2,"
            "roundbot=h0-quick-v1,endpk=4"
        )
    with pytest.raises(Exception, match="endpk"):
        arena.Bot("h0:endpk=257")
    with_pk = arena.Bot(
        "h0:nodes=80,alloc=world,plans=8,planw=8,rounds=2,"
        "roundbot=h0-quick-v5,endpk=4"
    )
    assert "endpk=4" in with_pk.spec()
    with pytest.raises(Exception, match="rounds"):
        arena.Bot("h0:alloc=world,plans=8,planw=8,planfirst=1")
    with pytest.raises(Exception, match="roundbot"):
        arena.Bot("h0:alloc=world,plans=8,planw=8,rounds=2,planbonus=1")
    with pytest.raises(Exception, match="planvar"):
        arena.Bot("h0:planvar=5")
    with pytest.raises(Exception, match="planfirst"):
        arena.Bot(
            "h0:nodes=80,alloc=world,plans=8,planw=8,rounds=2,"
            "roundbot=h0-quick-v1,planbot=h0-quick-v4"
        )
    lines = arena.Bot(
        "h0:nodes=80,alloc=world,plans=8,planw=8,rounds=2,"
        "roundbot=h0-quick-v1,planfirst=1,planbonus=1,planvar=1,"
        "planvarof=2,planvarp=8,planvarin=6,planrace=1,planbot=h0-quick-v4"
    )
    printed = lines.spec()
    assert "planfirst=1" in printed
    assert "planbonus=1" in printed
    assert "planvar=1" in printed
    assert "planvarof=2" in printed
    assert "planvarp=8" in printed
    assert "planvarin=6" in printed
    assert "planrace=1" in printed
    assert "planbot=h0-quick-v4" in printed
    off = arena.Bot(
        "h0:nodes=80,alloc=world,plans=8,planw=8,rounds=2,roundbot=h0-quick-v1"
    )
    off_spec = off.spec()
    assert "planfirst=" not in off_spec
    assert "planbonus=" not in off_spec
    assert "planvar=" not in off_spec
    assert "planrace=" not in off_spec
    assert "planbot=" not in off_spec
    assert "planpol=" not in off_spec
    with pytest.raises(Exception, match="planvar"):
        arena.Bot(
            "h0:nodes=80,alloc=world,plans=8,planw=8,rounds=2,"
            "roundbot=h0-quick-v1,planrace=1"
        )
    with pytest.raises(Exception, match="planpol"):
        arena.Bot("h0:planpol=33")
    with pytest.raises(Exception, match="pnet"):
        arena.Bot(
            "h0:nodes=80,alloc=world,plans=8,planw=8,rounds=2,"
            "roundbot=h0-quick-v1,planpol=2"
        )
    with pytest.raises(Exception, match="rounds"):
        arena.Bot("h0:roundk=2.2")
    with pytest.raises(Exception, match="roundk"):
        arena.Bot("h0:roundk=0.4")
    with pytest.raises(Exception, match="roundk"):
        arena.Bot("h0:roundk=6.1")
    k16 = arena.Bot(
        "h0:nodes=80,alloc=world,plans=8,planw=8,rounds=2,"
        "roundbot=h0-quick-v1,roundk=1.6"
    )
    assert "roundk=" not in k16.spec()
    k22 = arena.Bot(
        "h0:nodes=80,alloc=world,plans=8,planw=8,rounds=2,"
        "roundbot=h0-quick-v1,roundk=2.2"
    )
    printed_k = k22.spec()
    assert "roundk=2.2" in printed_k
    assert arena.Bot(printed_k).spec() == printed_k
    with pytest.raises(Exception, match="roundbot"):
        arena.Bot("h0:roundline=1")
    with pytest.raises(Exception, match="roundline"):
        arena.Bot("h0:roundline=2")
    lined = arena.Bot(
        "h0:nodes=80,alloc=world,plans=8,planw=8,rounds=2,"
        "roundbot=h0-quick-v1,roundline=1"
    )
    assert lined is not None
    printed_line = lined.spec()
    assert "roundline=1" in printed_line
    assert arena.Bot(printed_line).spec() == printed_line
    with pytest.raises(Exception, match="rounds|plans"):
        arena.Bot("h0:roundeps=0.3")
    with pytest.raises(Exception, match="roundeps"):
        arena.Bot("h0:roundeps=11")
    with pytest.raises(Exception, match="rounddrop"):
        arena.Bot("h0:rounddrop=11")
    with pytest.raises(Exception, match="rounds|plans"):
        arena.Bot("h0:rounddrop=0.1")
    with pytest.raises(Exception, match="roundsd"):
        arena.Bot("h0:roundsd=61")
    with pytest.raises(Exception, match="roundsd"):
        arena.Bot("h0:roundsd=0")
    with pytest.raises(Exception, match="roundgrow"):
        arena.Bot("h0:roundgrow=2")
    with pytest.raises(Exception, match="rounds|plans"):
        arena.Bot("h0:roundgrow=1")
    stopped = arena.Bot(
        "h0:nodes=80,alloc=world,plans=8,planw=8,rounds=2,"
        "roundbot=h0-quick-v1,rounddrop=0.1,roundeps=0.3,roundsd=6,roundgrow=1"
    )
    printed_stop = stopped.spec()
    assert "rounddrop=0.1" in printed_stop
    assert "roundeps=0.3" in printed_stop
    assert "roundsd=6" in printed_stop
    assert "roundgrow=1" in printed_stop
    assert arena.Bot(printed_stop).spec() == printed_stop
    off_stop = arena.Bot(
        "h0:nodes=80,alloc=world,plans=8,planw=8,rounds=2,"
        "roundbot=h0-quick-v1,rounddrop=0,roundeps=0,roundsd=18,roundgrow=0"
    )
    off_stop_spec = off_stop.spec()
    assert "rounddrop=" not in off_stop_spec
    assert "roundeps=" not in off_stop_spec
    assert "roundsd=" not in off_stop_spec
    assert "roundgrow=" not in off_stop_spec
    with pytest.raises(Exception, match="rounds|plans"):
        arena.Bot("h0:roundavg=3-4")
    with pytest.raises(Exception, match="roundavg"):
        arena.Bot("h0:roundavg=4-3")
    with pytest.raises(Exception, match="rounds|plans"):
        arena.Bot("h0:okcheck=32")
    with pytest.raises(Exception, match="okcheck needs a roundbot with pnet="):
        arena.Bot(
            "h0:nodes=80,alloc=world,plans=8,planw=8,rounds=2,"
            "roundbot=h0-quick-v1,okcheck=32"
        )
    with pytest.raises(Exception, match="okcheck"):
        arena.Bot("h0:okcheck=4097")
    with pytest.raises(Exception, match="rounds|plans"):
        arena.Bot("h0:endw=64")
    with pytest.raises(Exception, match="endw"):
        arena.Bot("h0:endw=4097")
    with pytest.raises(Exception, match="endcap"):
        arena.Bot("h0:endcap=2")
    ended = arena.Bot(
        "h0:nodes=80,alloc=world,plans=8,planw=8,rounds=2,"
        "roundbot=h0-quick-v1,roundavg=3-4,endw=64,endp=4,endcost=0.002,"
        "endsys=0.3,endsd=40,endnodes=100,endcap=12"
    )
    printed_end = ended.spec()
    assert "roundavg=3-4" in printed_end
    assert "endw=64" in printed_end
    assert "endp=4" in printed_end
    assert "endcost=0.002" in printed_end
    assert "endsys=0.3" in printed_end
    assert "endsd=40" in printed_end
    assert "endnodes=100" in printed_end
    assert "endcap=12" in printed_end
    assert arena.Bot(printed_end).spec() == printed_end
    off_end = arena.Bot(
        "h0:nodes=80,alloc=world,plans=8,planw=8,rounds=2,"
        "roundbot=h0-quick-v1,endw=0,endp=8,endcost=0.003,endsys=0.2,"
        "endsd=50,endnodes=0,endcap=40"
    )
    off_end_spec = off_end.spec()
    assert "roundavg=" not in off_end_spec
    assert "endw=" not in off_end_spec
    assert "endp=" not in off_end_spec
    assert "endcost=" not in off_end_spec
    assert "endsys=" not in off_end_spec
    assert "endsd=" not in off_end_spec
    assert "endnodes=" not in off_end_spec
    assert "endcap=" not in off_end_spec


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

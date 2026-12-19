"""`replypts=`: opponent-turn points key."""

from __future__ import annotations

import json
import os
from pathlib import Path

import pytest

from tests.conftest import load_deck, repo_root

arena = pytest.importorskip("arena")


def table() -> dict:
    path = repo_root() / "engine/models/h0-endpts-v1.json"
    return json.loads(path.read_text(encoding="utf-8"))


def write_reply_table(tag: str, static=(1, 1, 1, 1, 1), value=(0, 0, 0, 0, 0)) -> Path:
    tbl = table()
    tbl["mix"] = {"value": list(value), "static": list(static)}
    path = Path("/tmp") / f"arena-replypts-py-{tag}-{os.getpid()}.json"
    path.write_text(json.dumps(tbl), encoding="utf-8")
    return path


def game(db, root: Path):
    da = load_deck(root / "oracle/decks/meta-sword-rally.json")
    dbk = load_deck(root / "oracle/decks/meta-rune-spell.json")
    return arena.Game(db, 3, da, dbk, first="a")


def test_replypts_spec_accepted(db, root: Path) -> None:
    path = write_reply_table("spec")
    g = game(db, root)
    spec = f"h0:nodes=80,replypts={path}"
    rec = g.bot_action_explain(spec, 1)
    assert rec.get("spec") is None or "replypts" in json.dumps(rec)
    worlds = []
    for c in rec.get("candidates") or []:
        worlds.extend(c.get("worlds") or [])
    if worlds:
        # searched is present on modelled replies; omitted on tt / static.
        assert any("searched" in w or w.get("end") in ("tt", "static", None) for w in worlds)
    path.unlink(missing_ok=True)


def test_replypts_refuses_nonzero_value(db, root: Path) -> None:
    path = write_reply_table("bad", value=(0, 0, 0.2, 0, 0))
    g = game(db, root)
    with pytest.raises(Exception) as ei:
        g.endpts(f"h0:replypts={path}", "a")
    assert "value 0" in str(ei.value)
    path.unlink(missing_ok=True)


def test_replypts_requires_net(db, root: Path) -> None:
    path = write_reply_table("net")
    g = game(db, root)
    with pytest.raises(Exception) as ei:
        g.endpts(f"h0:value=v0,replypts={path}", "a")
    assert "replypts requires net=" in str(ei.value)
    path.unlink(missing_ok=True)


def test_builtin_endpts_is_not_replypts(db, root: Path) -> None:
    g = game(db, root)
    with pytest.raises(Exception) as ei:
        g.endpts("h0:replypts=h0-endpts-v1", "a")
    assert "value 0" in str(ei.value)


def test_replypts_refuses_nonzero_own(db, root: Path) -> None:
    tbl = table()
    tbl["mix"] = {
        "value": [0, 0, 0, 0, 0],
        "static": [1, 1, 1, 1, 1],
        "own": [0.2, 0, 0, 0, 0],
        "own_net": "h0-value-v65",
    }
    path = Path("/tmp") / f"arena-replypts-own-{os.getpid()}.json"
    path.write_text(json.dumps(tbl), encoding="utf-8")
    g = game(db, root)
    with pytest.raises(Exception) as ei:
        g.endpts(f"h0:replypts={path}", "a")
    assert "own" in str(ei.value)
    path.unlink(missing_ok=True)

"""Thread-local parsed-policy cache on `Game` methods."""

from __future__ import annotations

import json
import os
import subprocess
import sys
import time
from pathlib import Path

import pytest

from tests.conftest import load_deck, repo_root

arena = pytest.importorskip("arena")

CHEAP = "h0:nodes=80,k=1"
A = "h0:nodes=50,k=1"
B = "h0:nodes=51,k=1"
BOT = "h0:nodes=300,k=1"


def _decks(root: Path) -> tuple[dict, dict]:
    da = load_deck(root / "oracle/decks/meta-sword-rally.json")
    dbk = load_deck(root / "oracle/decks/meta-rune-spell.json")
    return da, dbk


def _net_spec(root: Path) -> str:
    path = root / "engine/models/h0-linear-v4.json"
    return f"h0:value=net,net={path}"


def _dump(obj) -> str:
    return json.dumps(obj, sort_keys=True, separators=(",", ":"), default=str)


def _play_explains(game, spec: str, n: int) -> list:
    recs = []
    while not game.terminal and len(recs) < n:
        if not game.legal():
            break
        rec = game.bot_action_explain(spec, 1000 + len(recs))
        recs.append(rec)
        game.apply(rec["chosen"])
    return recs


def _middle_games(db, root: Path, n: int) -> list:
    da, dbk = _decks(root)
    out = []
    seed = 11
    while len(out) < n and seed < 5_000:
        game = arena.Game(db, seed, da, dbk, first="a")
        while not game.terminal and len(out) < n:
            if game.turn >= 3 and game.phase == "main":
                out.append(game.clone())
            legal = game.legal()
            if not legal:
                break
            game.apply(legal[0])
        seed += 1
    return out


def test_a_explain_matches_cache_off_subprocess(db, root: Path) -> None:
    da, dbk = _decks(root)
    game = arena.Game(db, 7, da, dbk, first="a")
    recs = _play_explains(game, CHEAP, 60)
    assert len(recs) == 60
    payload = _dump(recs)

    script = r"""
import json, sys
import arena
cards, deck_a, deck_b, spec, n = sys.argv[1:6]
db = arena.load_cards(cards)
da = json.loads(deck_a)
dbk = json.loads(deck_b)
g = arena.Game(db, 7, da, dbk, first="a")
recs = []
while not g.terminal and len(recs) < int(n):
    if not g.legal():
        break
    rec = g.bot_action_explain(spec, 1000 + len(recs))
    recs.append(rec)
    g.apply(rec["chosen"])
print(json.dumps(recs, sort_keys=True, separators=(",", ":"), default=str))
"""
    env = {**os.environ, "ARENA_POLICY_CACHE": "0"}
    proc = subprocess.run(
        [
            sys.executable,
            "-c",
            script,
            str(root / "cards"),
            json.dumps(da),
            json.dumps(dbk),
            CHEAP,
            "60",
        ],
        cwd=str(root),
        env=env,
        capture_output=True,
        text=True,
        check=False,
    )
    assert proc.returncode == 0, proc.stderr
    assert proc.stdout.strip() == payload


def test_b_two_policies_interleaved_match_alone(db, root: Path) -> None:
    states = _middle_games(db, root, 8)
    assert states
    seed = 20261219
    alone_a = [s.bot_action_explain(A, seed) for s in states]
    alone_b = [s.bot_action_explain(B, seed) for s in states]
    inter_a = []
    inter_b = []
    for s in states:
        inter_a.append(s.bot_action_explain(A, seed))
        inter_b.append(s.bot_action_explain(B, seed))
    assert [_dump(x) for x in inter_a] == [_dump(x) for x in alone_a]
    assert [_dump(x) for x in inter_b] == [_dump(x) for x in alone_b]


def test_c_same_policy_twice_same_record(db, root: Path) -> None:
    states = _middle_games(db, root, 1)
    assert states
    g = states[0]
    r1 = g.bot_action_explain(CHEAP, 99)
    r2 = g.bot_action_explain(CHEAP, 99)
    assert _dump(r1) == _dump(r2)
    assert r1.get("nodes") == r2.get("nodes")


def test_d_cache_caps_at_16_and_errors_are_not_stored(db, root: Path) -> None:
    da, dbk = _decks(root)
    g = arena.Game(db, 3, da, dbk, first="a")
    before = arena._policy_cache_len()
    with pytest.raises(Exception):
        g.evaluate("h0:notakey=1", "a")
    assert arena._policy_cache_len() == before
    for i in range(20):
        g.evaluate(f"h0:nodes={200 + i},k=1", "a")
    assert arena._policy_cache_len() == 16


def test_e_evaluate_and_bot_action_timing(db, root: Path) -> None:
    states = _middle_games(db, root, 40)
    assert len(states) == 40
    net = _net_spec(root)
    g = states[0]
    t0 = time.perf_counter()
    for _ in range(200):
        g.evaluate(net, g.active)
    eval_on = time.perf_counter() - t0

    t0 = time.perf_counter()
    for i, s in enumerate(states):
        s.bot_action(BOT, 3000 + i)
    bot_on = time.perf_counter() - t0

    script = r"""
import json, sys, time
import arena
cards, deck_json, net, bot, n_eval, n_bot = sys.argv[1:7]
n_eval, n_bot = int(n_eval), int(n_bot)
db = arena.load_cards(cards)
decks = json.loads(deck_json)
da, dbk = decks
states = []
seed = 11
while len(states) < n_bot and seed < 5000:
    g = arena.Game(db, seed, da, dbk, first="a")
    while not g.terminal and len(states) < n_bot:
        if g.turn >= 3 and g.phase == "main":
            states.append(g.clone())
        legal = g.legal()
        if not legal:
            break
        g.apply(legal[0])
    seed += 1
g = states[0]
t0 = time.perf_counter()
for _ in range(n_eval):
    g.evaluate(net, g.active)
eval_off = time.perf_counter() - t0
t0 = time.perf_counter()
for i, s in enumerate(states):
    s.bot_action(bot, 3000 + i)
bot_off = time.perf_counter() - t0
print(json.dumps({"eval_off": eval_off, "bot_off": bot_off}))
"""
    env = {**os.environ, "ARENA_POLICY_CACHE": "0"}
    da, dbk = _decks(root)
    proc = subprocess.run(
        [
            sys.executable,
            "-c",
            script,
            str(root / "cards"),
            json.dumps([da, dbk]),
            net,
            BOT,
            "200",
            "40",
        ],
        cwd=str(root),
        env=env,
        capture_output=True,
        text=True,
        check=False,
    )
    assert proc.returncode == 0, proc.stderr
    off = json.loads(proc.stdout.strip().splitlines()[-1])
    print(
        f"evaluate x200 cache-on={eval_on:.4f}s cache-off={off['eval_off']:.4f}s; "
        f"bot_action nodes=300,k=1 x40 cache-on={bot_on:.4f}s cache-off={off['bot_off']:.4f}s"
    )
    out = repo_root() / "target" / "policy-cache-timing.json"
    out.parent.mkdir(parents=True, exist_ok=True)
    out.write_text(
        json.dumps(
            {
                "evaluate_200_on_s": eval_on,
                "evaluate_200_off_s": off["eval_off"],
                "bot_action_40_on_s": bot_on,
                "bot_action_40_off_s": off["bot_off"],
            },
            indent=2,
        )
        + "\n"
    )


def test_f_seeded_game_actions_and_values_match_cache_off(db, root: Path) -> None:
    da, dbk = _decks(root)
    game = arena.Game(db, 42, da, dbk, first="a")
    recs = []
    while not game.terminal:
        if not game.legal():
            break
        rec = game.bot_action_value(CHEAP, 2000 + len(recs))
        recs.append(rec)
        game.apply(rec["action"])
    assert recs
    payload = _dump(recs)

    script = r"""
import json, sys
import arena
cards, deck_a, deck_b, spec = sys.argv[1:5]
db = arena.load_cards(cards)
da = json.loads(deck_a)
dbk = json.loads(deck_b)
g = arena.Game(db, 42, da, dbk, first="a")
recs = []
while not g.terminal:
    if not g.legal():
        break
    rec = g.bot_action_value(spec, 2000 + len(recs))
    recs.append(rec)
    g.apply(rec["action"])
print(json.dumps(recs, sort_keys=True, separators=(",", ":"), default=str))
"""
    env = {**os.environ, "ARENA_POLICY_CACHE": "0"}
    proc = subprocess.run(
        [
            sys.executable,
            "-c",
            script,
            str(root / "cards"),
            json.dumps(da),
            json.dumps(dbk),
            CHEAP,
        ],
        cwd=str(root),
        env=env,
        capture_output=True,
        text=True,
        check=False,
    )
    assert proc.returncode == 0, proc.stderr
    assert proc.stdout.strip() == payload

"""Forest Combo probe: hold-Thestae rule hook, shard split, split-sample."""

from __future__ import annotations

import importlib.util
import json
import subprocess
import sys
from pathlib import Path

import pytest

pytest.importorskip("arena")

ROOT = Path(__file__).resolve().parents[2]
CARDS = str(ROOT / "cards")
DECKS = ROOT / "oracle" / "decks"
_PROBE = ROOT / "tools" / "research" / "forest_probe"
_PY = ROOT / "py"

TINY = (
    "h0:nodes=200,horizon=2,k=4,threads=1,mull=leaf,mulls=4,net=h0-value-v106,"
    "order=h0-order-v59,oorder=h0-order-v59,osteps=4"
)
THESTAE = "10714110"
MOELLE = "10811130"
WORLD_OF_GAMES = "10503210"
GRACE = "10513310"
SATHANID = "10614120"
SPROUTING = "10911110"
VIRID = "10913110"
ONE_DROPS = ["10911110", "10614120", "10503210", "10912110"]


def _load(name: str, path: Path):
    if str(_PROBE) not in sys.path:
        sys.path.insert(0, str(_PROBE))
    if str(_PY) not in sys.path:
        sys.path.insert(0, str(_PY))
    spec = importlib.util.spec_from_file_location(name, path)
    assert spec and spec.loader
    mod = importlib.util.module_from_spec(spec)
    sys.modules[name] = mod
    spec.loader.exec_module(mod)
    return mod


@pytest.fixture(scope="module")
def common_mod():
    return _load("forest_common", _PROBE / "common.py")


@pytest.fixture(scope="module")
def rules_mod():
    _load("forest_common", _PROBE / "common.py")
    return _load("forest_rules", _PROBE / "rules.py")


@pytest.fixture(scope="module")
def analyze_mod():
    _load("forest_common", _PROBE / "common.py")
    return _load("forest_analyze", _PROBE / "analyze.py")


@pytest.fixture(scope="module")
def probe_mod():
    _load("forest_common", _PROBE / "common.py")
    _load("forest_rules", _PROBE / "rules.py")
    _load("forest_mine", _PROBE / "mine.py")
    return _load("forest_probe", _PROBE / "probe.py")


def _deck(stem: str) -> dict[str, int]:
    raw = json.loads((DECKS / f"{stem}.json").read_text(encoding="utf-8"))
    return {str(k): int(v) for k, v in raw.items()}


def _keep_all(legal):
    for a in legal:
        swap = (a.get("mulligan") or {}).get("swap")
        if isinstance(swap, list) and not any(swap):
            return a
    raise AssertionError("no keep-all mulligan")


def forest_at_turn(
    db,
    *,
    turn: int,
    hand_a: list[str],
    seed: int = 1,
    first: str = "a",
    hand_b: list[str] | None = None,
    wait_seat: str | None = None,
):
    """Keep-all, then end-turn until `turn` for `wait_seat` (default: first)."""
    import arena

    forest = _deck("meta-forest-combo")
    hand_b = list(hand_b) if hand_b is not None else list(ONE_DROPS)
    game = arena.Game(
        db,
        seed,
        forest,
        forest,
        first=first,
        opening_hands={"a": hand_a, "b": hand_b},
    )
    while str(game.phase) == "mulligan":
        game.apply(_keep_all(game.legal_engine()))
    seat = wait_seat or first
    while not game.terminal:
        if int(game.turn) == turn and str(game.active) == seat and str(game.phase) == "main":
            return game
        legal = game.legal()
        if not legal:
            break
        end = next((a for a in legal if "end_turn" in a), None)
        game.apply(end if end is not None else legal[0])
    raise AssertionError(f"never reached turn {turn} for {seat}")


def forest_turn4_thestae(db, *, seed: int = 1):
    """First-player turn 4, Thestae in hand, evolve still locked."""
    return forest_at_turn(
        db, turn=4, hand_a=[THESTAE, *ONE_DROPS[:3]], seed=seed
    )


def test_hold_thestae_forbids_play_when_evolve_next_turn(db, rules_mod) -> None:
    game = forest_turn4_thestae(db)
    rule = rules_mod.HOLD_THESTAE
    assert int(game.turn) == 4
    assert any(
        (a.get("play") or {}).get("card") == THESTAE for a in game.legal()
    )
    assert not any("evolve" in a for a in game.legal())
    assert rule.applies(game)
    plays = [a for a in game.legal_engine() if "play" in a]
    thestae = [a for a in plays if (a.get("play") or {}).get("card") == THESTAE]
    other = [a for a in plays if (a.get("play") or {}).get("card") != THESTAE]
    assert thestae
    assert other
    for a in thestae:
        assert rule.forbids(a, game)
    for a in other:
        assert not rule.forbids(a, game)
    remaining = rule.remaining_legal(game)
    assert remaining
    assert all(not rule.forbids(a, game) for a in remaining)


def test_decide_with_rule_skips_thestae(db, rules_mod) -> None:
    game = forest_turn4_thestae(db, seed=3)
    rule = rules_mod.HOLD_THESTAE
    act, exp, rewritten = rules_mod.decide_with_rule(game, TINY, 99, rule)
    assert (act.get("play") or {}).get("card") != THESTAE
    # Unrestricted search is allowed to dump Thestae; the mask must differ
    # whenever it does.
    raw = exp.get("chosen") or {}
    if (raw.get("play") or {}).get("card") == THESTAE:
        assert rewritten
    game2 = game.clone()
    game2.apply(act)
    assert not game2.terminal


def _play(game, card: str):
    act = next(
        (
            a
            for a in game.legal()
            if isinstance(a, dict) and (a.get("play") or {}).get("card") == card
        ),
        None,
    )
    assert act is not None, f"{card} not playable"
    game.apply(act)
    # Fanfare choose, if the engine is waiting.
    while str(game.phase) != "main" and not game.terminal:
        legal = game.legal()
        if not legal:
            break
        if any("end_turn" in a for a in legal):
            break
        game.apply(legal[0])
    return game


def test_combo3_is_one_cost_plus_thestae(db, common_mod) -> None:
    """Card text: play increments combo, then Thestae fanfare +1. Two plays = 3.

    The brief's bracket ('fanfare + 1-cost + one more play') is wrong; this test
    is the card/engine reading that the probe uses.
    """
    # First-player turn 5 has 5 PP: 1-cost + Thestae (4). Turn 4 cannot pay both.
    game = forest_at_turn(
        db, turn=5, hand_a=[THESTAE, SPROUTING, WORLD_OF_GAMES, SATHANID], seed=7
    )
    seat = "a"
    assert int((game.full()["players"][seat].get("combo") or 0)) == 0
    _play(game, SPROUTING)
    assert int(game.full()["players"][seat]["combo"]) == 1
    _play(game, THESTAE)
    assert int(game.full()["players"][seat]["combo"]) >= 3


def test_keep_partner_forbids_last_one_cost(db, rules_mod, common_mod) -> None:
    game = forest_turn4_thestae(db, seed=11)
    rule = rules_mod.KEEP_PARTNER
    assert rule.applies(game)
    while len(common_mod.one_cost_in_hand(game.full(), "a")) > 1:
        ones = [
            a
            for a in game.legal()
            if isinstance(a, dict)
            and (a.get("play") or {}).get("card") in common_mod.ONE_COST_IDS
        ]
        assert ones, "expected a 1-cost play while more than one remain"
        game.apply(ones[0])
    assert rule.applies(game)
    last = [
        a
        for a in game.legal_engine()
        if isinstance(a, dict)
        and (a.get("play") or {}).get("card") in common_mod.ONE_COST_IDS
    ]
    assert last
    for a in last:
        assert rule.forbids(a, game)
    thestae = [
        a
        for a in game.legal_engine()
        if isinstance(a, dict) and (a.get("play") or {}).get("card") == THESTAE
    ]
    for a in thestae:
        assert not rule.forbids(a, game)


def test_delay_draw_forbids_moelle_when_thestae_in_hand(db, rules_mod) -> None:
    game = forest_at_turn(
        db, turn=4, hand_a=[THESTAE, MOELLE, WORLD_OF_GAMES, SATHANID], seed=5
    )
    rule = rules_mod.DELAY_DRAW
    assert rule.applies(game)
    moelle = [
        a
        for a in game.legal()
        if isinstance(a, dict) and (a.get("play") or {}).get("card") == MOELLE
    ]
    assert moelle
    for a in moelle:
        assert rule.forbids(a, game)


def test_delay_draw_allows_dig_without_thestae(db, rules_mod) -> None:
    game = forest_at_turn(
        db, turn=4, hand_a=[MOELLE, GRACE, WORLD_OF_GAMES, SATHANID], seed=5
    )
    rule = rules_mod.DELAY_DRAW
    assert not any(
        (a.get("play") or {}).get("card") == THESTAE for a in game.legal() if isinstance(a, dict)
    )
    assert not rule.applies(game)


def test_wog_turn1_forces_without_thestae(db, rules_mod) -> None:
    game = forest_at_turn(
        db, turn=1, hand_a=[WORLD_OF_GAMES, SATHANID, SPROUTING, VIRID], seed=2
    )
    rule = rules_mod.WOG_TURN1
    assert int(game.turn) == 1
    assert rule.applies(game)
    wog = [
        a
        for a in game.legal()
        if isinstance(a, dict) and (a.get("play") or {}).get("card") == WORLD_OF_GAMES
    ]
    other = [
        a
        for a in game.legal()
        if isinstance(a, dict) and (a.get("play") or {}).get("card") != WORLD_OF_GAMES
    ]
    assert wog and other
    for a in wog:
        assert not rule.forbids(a, game)
        assert rule.matches(a, game)
    for a in other:
        assert rule.forbids(a, game)


def test_hold_wog_forbids_turn1_with_thestae(db, rules_mod) -> None:
    game = forest_at_turn(
        db, turn=1, hand_a=[THESTAE, WORLD_OF_GAMES, SATHANID, SPROUTING], seed=2
    )
    rule = rules_mod.HOLD_WOG
    assert rule.applies(game)
    wog = [
        a
        for a in game.legal()
        if isinstance(a, dict) and (a.get("play") or {}).get("card") == WORLD_OF_GAMES
    ]
    assert wog
    for a in wog:
        assert rule.forbids(a, game)
    # R4a must not also fire when Thestae is in hand.
    assert not rules_mod.WOG_TURN1.applies(game)


def test_hold_wog_allows_setup_on_pre_evolve_turn(db, rules_mod) -> None:
    game = forest_at_turn(
        db, turn=4, hand_a=[THESTAE, WORLD_OF_GAMES, SATHANID, SPROUTING], seed=3
    )
    rule = rules_mod.HOLD_WOG
    wog = [
        a
        for a in game.legal()
        if isinstance(a, dict) and (a.get("play") or {}).get("card") == WORLD_OF_GAMES
    ]
    assert wog
    # Countdown 5 cannot Last Words the same turn, so dropping it the turn
    # before evolve is the allowed "set up a bit earlier".
    for a in wog:
        assert not rule.forbids(a, game)


def test_dig_outs_force_and_threat_helpers(db, rules_mod, common_mod) -> None:
    full = {
        "players": {
            "a": {
                "leader_defense": 5,
                "field": [None] * 5,
                "hand": [],
                "deck": [
                    {"card": "10712110", "attack": 2},
                    {"card": "10914110", "attack": 2},
                ],
                "combo": 2,
            },
            "b": {
                "leader_defense": 6,
                "field": [{"card": "x", "attack": 8}],
            },
        }
    }
    assert common_mod.under_threat(full, "a")
    assert common_mod.close_to_lethal(full, "a")
    outs = common_mod.outs_in_deck(full, "a")
    assert outs["virewind"] == 1 and outs["magachiyo"] == 1
    game = forest_at_turn(
        db, turn=4, hand_a=[THESTAE, MOELLE, GRACE, WORLD_OF_GAMES], seed=9
    )
    rule = rules_mod.DIG_OUTS
    draws = [
        a
        for a in game.legal()
        if isinstance(a, dict) and common_mod.play_would_draw(game.full(), "a", a)
    ]
    assert draws
    for a in draws:
        assert rule.matches(a, game)
    report = rules_mod.r5_search_report(
        game, {"candidates": [{"action": draws[0]}], "chosen": draws[0], "k": 8}
    )
    assert report["draw_explored"]
    assert report["chosen_is_draw"]


def test_hold_early_pp_forbids_activate_before_second_evolve(
    db, rules_mod, common_mod
) -> None:
    game = forest_at_turn(
        db,
        turn=1,
        hand_a=list(ONE_DROPS),
        hand_b=[THESTAE, WORLD_OF_GAMES, SATHANID, SPROUTING],
        wait_seat="b",
        seed=4,
    )
    rule = rules_mod.HOLD_EARLY_PP
    full = game.full()
    seat = "b"
    assert full["players"][seat]["is_second"]
    assert int(full["players"][seat]["turns_taken"]) < 4
    bpp = [
        a for a in game.legal() if isinstance(a, dict) and "bonus_pp" in a
    ]
    assert bpp, "second player T1 should be able to activate early Bonus PP"
    assert rule.applies(game)
    for a in bpp:
        assert rule.forbids(a, game)
    plays = [a for a in game.legal() if isinstance(a, dict) and "play" in a]
    for a in plays:
        assert not rule.forbids(a, game)


def test_hold_early_pp_allows_bonus_on_second_t4(db, rules_mod) -> None:
    game = forest_at_turn(
        db,
        turn=4,
        hand_a=list(ONE_DROPS),
        hand_b=[THESTAE, WORLD_OF_GAMES, SATHANID, SPROUTING],
        wait_seat="b",
        seed=4,
    )
    rule = rules_mod.HOLD_EARLY_PP
    full = game.full()
    assert full["players"]["b"]["is_second"]
    assert int(full["players"]["b"]["turns_taken"]) >= 4
    assert not rule.applies(game)
    bpp = [a for a in game.legal() if isinstance(a, dict) and "bonus_pp" in a]
    for a in bpp:
        assert not rule.forbids(a, game)


def test_hold_early_pp_skips_first_player(db, rules_mod) -> None:
    game = forest_at_turn(
        db, turn=1, hand_a=[THESTAE, WORLD_OF_GAMES, SATHANID, SPROUTING], seed=2
    )
    assert not game.full()["players"]["a"]["is_second"]
    assert not rules_mod.HOLD_EARLY_PP.applies(game)


def test_split_sample_zero_when_arms_equal(analyze_mod) -> None:
    diffs = [0.0] * 12
    assert analyze_mod.split_sample_diff(diffs) == 0.0


def test_split_sample_recovers_constant_gap(analyze_mod) -> None:
    diffs = [0.15] * 16
    assert analyze_mod.split_sample_diff(diffs) == pytest.approx(0.15)


def test_shard_slice_partitions(probe_mod) -> None:
    items = [{"i": i} for i in range(8)]
    s0 = probe_mod.shard_slice(items, 0, 2)
    s1 = probe_mod.shard_slice(items, 1, 2)
    assert [x["i"] for x in s0] == [0, 2, 4, 6]
    assert [x["i"] for x in s1] == [1, 3, 5, 7]
    assert probe_mod.shard_slice(items, None, None) == items


def _record_actions(game) -> list[dict]:
    """Mulligan keep-all + end-turn until first-player turn 4, recording steps."""
    actions: list[dict] = []
    while str(game.phase) == "mulligan":
        act = _keep_all(game.legal_engine())
        actions.append(act)
        game.apply(act)
    while not game.terminal:
        if int(game.turn) == 4 and str(game.active) == "a" and str(game.phase) == "main":
            return actions
        legal = game.legal()
        end = next((a for a in legal if "end_turn" in a), None)
        act = end if end is not None else legal[0]
        actions.append(act)
        game.apply(act)
    raise AssertionError("did not reach turn 4")


def _write_positions(tmp: Path, db, n: int) -> Path:
    forest = _deck("meta-forest-combo")
    pos_path = tmp / "positions.jsonl"
    recs_dir = tmp / "recs"
    recs_dir.mkdir()
    rows = []
    for i in range(n):
        import arena

        seed = 1000 + i
        hand_a = [THESTAE, *ONE_DROPS[:3]]
        hand_b = list(ONE_DROPS)
        game = arena.Game(
            db,
            seed,
            forest,
            forest,
            first="a",
            opening_hands={"a": hand_a, "b": hand_b},
        )
        actions = _record_actions(game)
        rec = {
            "v": 1,
            "seed": seed,
            "deckA": forest,
            "deckB": forest,
            "deck_a_name": "meta-forest-combo",
            "deck_b_name": "meta-forest-combo",
            "first": "a",
            "opening_hands": {"a": hand_a, "b": hand_b},
            "actions": actions,
            "actions_mode": "capture",
            "source": "synth",
            "game_id": f"synth-{seed}",
            "path": str(recs_dir / f"{seed}.json"),
            "crest_order": "rulebook",
            "winner": None,
        }
        Path(rec["path"]).write_text(json.dumps(rec), encoding="utf-8")
        ply = len(actions)
        rows.append(
            {
                "key": f"synth-{seed}:T4:p{ply}",
                "source": "synth",
                "game_id": rec["game_id"],
                "seed": seed,
                "deck_a": "meta-forest-combo",
                "deck_b": "meta-forest-combo",
                "first": "a",
                "path": rec["path"],
                "ply": ply,
                "turn": 4,
                "seat": "a",
                "seat_role": "first",
                "rule": "hold_thestae",
                "n_legal": len(game.legal()),
            }
        )
    pos_path.write_text(
        "".join(json.dumps(r) + "\n" for r in rows), encoding="utf-8"
    )
    return pos_path


def _run_probe(tmp: Path, extra: list[str]) -> subprocess.CompletedProcess[str]:
    cmd = [
        sys.executable,
        str(_PROBE / "probe.py"),
        "--cards",
        CARDS,
        "--decks-dir",
        str(DECKS),
        "--policy",
        TINY,
        "--playout-policy",
        TINY,
        "--seeds",
        "2",
        "--max-actions",
        "40",
        *extra,
    ]
    return subprocess.run(cmd, cwd=ROOT, capture_output=True, text=True)


def _jsonl_rows(path: Path) -> list[dict]:
    if not path.is_file():
        return []
    return [
        json.loads(l) for l in path.read_text(encoding="utf-8").splitlines() if l.strip()
    ]


def test_resume_and_sharding(db, tmp_path: Path) -> None:
    pos = _write_positions(tmp_path, db, 4)
    shard0 = tmp_path / "p.0.jsonl"
    shard1 = tmp_path / "p.1.jsonl"
    r0 = _run_probe(
        tmp_path,
        ["--positions", str(pos), "--shard", "0", "--shards", "2", "--out", str(shard0)],
    )
    r1 = _run_probe(
        tmp_path,
        ["--positions", str(pos), "--shard", "1", "--shards", "2", "--out", str(shard1)],
    )
    assert r0.returncode == 0, r0.stderr
    assert r1.returncode == 0, r1.stderr
    rows0 = _jsonl_rows(shard0)
    rows1 = _jsonl_rows(shard1)
    assert len(rows0) == 2
    assert len(rows1) == 2
    keys0 = {r["key"] for r in rows0}
    keys1 = {r["key"] for r in rows1}
    assert keys0.isdisjoint(keys1)
    assert len(keys0 | keys1) == 4
    for row in rows0 + rows1:
        assert len(row["outcomes_a"]) == 2
        assert len(row["outcomes_b"]) == 2
        assert len(row["diffs"]) == 2

    again = _run_probe(
        tmp_path,
        ["--positions", str(pos), "--shard", "0", "--shards", "2", "--out", str(shard0)],
    )
    assert again.returncode == 0, again.stderr
    assert "todo=0" in again.stderr
    assert len(_jsonl_rows(shard0)) == 2


def test_tiny_end_to_end(db, tmp_path: Path, analyze_mod) -> None:
    pos = _write_positions(tmp_path, db, 2)
    out = tmp_path / "e2e.jsonl"
    proc = _run_probe(tmp_path, ["--positions", str(pos), "--out", str(out)])
    assert proc.returncode == 0, proc.stderr
    rows = _jsonl_rows(out)
    assert len(rows) == 2
    summary = analyze_mod.summarize(rows)
    assert summary["n_positions"] == 2
    an = subprocess.run(
        [sys.executable, str(_PROBE / "analyze.py"), str(out)],
        cwd=ROOT,
        capture_output=True,
        text=True,
    )
    assert an.returncode == 0, an.stderr
    assert "mean_diff" in an.stdout
    assert "split-sample" in an.stdout

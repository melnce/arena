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


def forest_turn4_thestae(db, *, seed: int = 1):
    """First-player turn 4, Thestae in hand, evolve still locked."""
    import arena

    forest = _deck("meta-forest-combo")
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
    while str(game.phase) == "mulligan":
        game.apply(_keep_all(game.legal_engine()))
    while not game.terminal:
        if int(game.turn) == 4 and str(game.active) == "a" and str(game.phase) == "main":
            return game
        legal = game.legal()
        if not legal:
            break
        end = next((a for a in legal if "end_turn" in a), None)
        game.apply(end if end is not None else legal[0])
    raise AssertionError("never reached first-player turn 4")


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

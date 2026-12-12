"""Mulligan probe: no-peeking, resume/shard, split-sample, tiny e2e."""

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
_PROBE = ROOT / "tools" / "research" / "mulligan_probe"
_PY = ROOT / "py"

TINY_POLICY = (
    "h0:nodes=200,horizon=2,k=2,threads=1,mull=leaf,mulls=4,net=h0-value-v106"
)
TINY_PLAYOUT = (
    "h0:nodes=120,horizon=2,k=2,threads=1,mull=leaf,mulls=2,net=h0-value-v106"
)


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
def probe_mod():
    return _load("probe_mull", _PROBE / "probe_mull.py")


@pytest.fixture(scope="module")
def analyze_mod():
    return _load("analyze_mull", _PROBE / "analyze_mull.py")


def _deck(stem: str) -> dict[str, int]:
    raw = json.loads((DECKS / f"{stem}.json").read_text(encoding="utf-8"))
    return {str(k): int(v) for k, v in raw.items()}


def _four(deck: dict[str, int], skip: int = 0) -> list[str]:
    bag: list[str] = []
    for cid, n in sorted(deck.items()):
        bag.extend([cid] * n)
    return bag[skip : skip + 4]


def test_split_sample_zero_when_masks_equal(analyze_mod) -> None:
    values = {0: [0.42] * 12, 1: [0.42] * 12, 2: [0.42] * 12}
    assert analyze_mod.split_sample_regret(values, 0) == 0.0
    assert analyze_mod.split_sample_regret(values, 1) == 0.0


def test_split_sample_recovers_constant_gap(analyze_mod) -> None:
    bot = [0.40] * 16
    better = [0.55] * 16
    values = {0: bot, 1: better, 2: [0.41] * 16}
    got = analyze_mod.split_sample_regret(values, 0)
    assert got == pytest.approx(0.15, abs=1e-12)


def test_no_peeking_first_player(db, probe_mod) -> None:
    import arena

    da = _deck("meta-rune-test-subject")
    dbk = _deck("meta-sword-rally")
    bot_hand = _four(da, 0)
    opp_a = _four(dbk, 0)
    opp_b = _four(dbk, 4)
    assert opp_a != opp_b
    g1 = arena.Game(
        db, 11, da, dbk, first="a", opening_hands={"a": bot_hand, "b": opp_a}
    )
    g2 = arena.Game(
        db, 22, da, dbk, first="a", opening_hands={"a": bot_hand, "b": opp_b}
    )
    assert g1.snapshot()["players"]["a"]["hand"] == g2.snapshot()["players"]["a"]["hand"]
    assert g1.snapshot()["players"]["b"]["hand"] != g2.snapshot()["players"]["b"]["hand"]
    legal = list(g1.legal_engine())
    assert [probe_mod.swap_of(a) for a in legal] == [
        probe_mod.swap_of(a) for a in g2.legal_engine()
    ]
    decks = {"a": da, "b": dbk}
    seeds = [101, 202, 303]
    leaf1 = probe_mod.leaf_mask_stats_with_se(
        g1, TINY_POLICY, "a", "a", legal, seeds, db=db, decks=decks, scale=60.0
    )
    leaf2 = probe_mod.leaf_mask_stats_with_se(
        g2, TINY_POLICY, "a", "a", legal, seeds, db=db, decks=decks, scale=60.0
    )
    assert [r["mean"] for r in leaf1] == [r["mean"] for r in leaf2]
    masks = [0, 15]
    played1 = probe_mod.playout_values(
        g1,
        TINY_POLICY,
        TINY_PLAYOUT,
        "a",
        "a",
        legal,
        masks,
        [7, 8],
        db=db,
        decks=decks,
        horizon=2,
        max_actions=80,
        scale=60.0,
    )
    played2 = probe_mod.playout_values(
        g2,
        TINY_POLICY,
        TINY_PLAYOUT,
        "a",
        "a",
        legal,
        masks,
        [7, 8],
        db=db,
        decks=decks,
        horizon=2,
        max_actions=80,
        scale=60.0,
    )
    assert played1 == played2


def test_no_peeking_second_player(db, probe_mod) -> None:
    import arena

    da = _deck("meta-rune-test-subject")
    dbk = _deck("meta-sword-rally")
    bot_hand = _four(da, 2)
    opp_a = _four(dbk, 0)
    opp_b = _four(dbk, 5)
    g1 = arena.Game(
        db, 31, da, dbk, first="b", opening_hands={"a": bot_hand, "b": opp_a}
    )
    g2 = arena.Game(
        db, 32, da, dbk, first="b", opening_hands={"a": bot_hand, "b": opp_b}
    )
    g1.apply(probe_mod.find_keep_all(g1.legal_engine()))
    g2.apply(probe_mod.find_keep_all(g2.legal_engine()))
    assert probe_mod.mulligan_player(g1) == "a"
    assert g1.active == "b"
    legal = list(g1.legal_engine())
    decks = {"a": da, "b": dbk}
    seeds = [9, 10]
    leaf1 = probe_mod.leaf_mask_stats_with_se(
        g1, TINY_POLICY, "a", "b", legal, seeds, db=db, decks=decks, scale=60.0
    )
    leaf2 = probe_mod.leaf_mask_stats_with_se(
        g2, TINY_POLICY, "a", "b", legal, seeds, db=db, decks=decks, scale=60.0
    )
    assert [r["mean"] for r in leaf1] == [r["mean"] for r in leaf2]


def _run_probe(tmp_path: Path, extra: list[str]) -> subprocess.CompletedProcess[str]:
    cmd = [
        sys.executable,
        str(_PROBE / "probe_mull.py"),
        "--cards",
        CARDS,
        "--decks-dir",
        str(DECKS),
        "--pool",
        "meta",
        "--policy",
        TINY_POLICY,
        "--playout-policy",
        TINY_PLAYOUT,
        "--leaf-samples",
        "2",
        "--playouts",
        "2",
        "--top",
        "2",
        "--horizon",
        "2",
        "--max-actions",
        "80",
        *extra,
    ]
    return subprocess.run(cmd, cwd=ROOT, capture_output=True, text=True)


def _jsonl_rows(path: Path) -> list[dict]:
    return [json.loads(l) for l in path.read_text(encoding="utf-8").splitlines() if l.strip()]


def test_resume_and_sharding(tmp_path: Path) -> None:
    shard0 = tmp_path / "p.0.jsonl"
    shard1 = tmp_path / "p.1.jsonl"
    r0 = _run_probe(
        tmp_path,
        ["--seed", "50", "--openings", "4", "--shard", "0", "--shards", "2", "--out", str(shard0)],
    )
    r1 = _run_probe(
        tmp_path,
        ["--seed", "50", "--openings", "4", "--shard", "1", "--shards", "2", "--out", str(shard1)],
    )
    assert r0.returncode == 0, r0.stderr
    assert r1.returncode == 0, r1.stderr
    rows0 = _jsonl_rows(shard0)
    rows1 = _jsonl_rows(shard1)
    assert len(rows0) == 2
    assert len(rows1) == 2
    seeds0 = {r["seed"] for r in rows0}
    seeds1 = {r["seed"] for r in rows1}
    assert seeds0.isdisjoint(seeds1)
    assert seeds0 | seeds1 == {50, 51, 52, 53}

    again = _run_probe(
        tmp_path,
        ["--seed", "50", "--openings", "4", "--shard", "0", "--shards", "2", "--out", str(shard0)],
    )
    assert again.returncode == 0, again.stderr
    assert "todo=0" in again.stderr
    assert len(_jsonl_rows(shard0)) == 2


def test_tiny_end_to_end(tmp_path: Path, analyze_mod) -> None:
    out = tmp_path / "e2e.jsonl"
    proc = _run_probe(tmp_path, ["--seed", "70", "--openings", "2", "--out", str(out)])
    assert proc.returncode == 0, proc.stderr
    rows = _jsonl_rows(out)
    assert len(rows) == 2
    for row in rows:
        assert "opening_hand" in row and len(row["opening_hand"]) == 4
        assert row["bot_choice"]["index"] is not None
        assert len(row["leaf"]["masks"]) == 16
        assert row["playout"]["masks"]
        assert "total_s" in row["timings"]
    summary = analyze_mod.summarize(rows)
    assert summary["n"] == 2
    assert summary["elo_per_pwin"] == pytest.approx(analyze_mod.ELO_PER_PWIN)
    an = subprocess.run(
        [sys.executable, str(_PROBE / "analyze_mull.py"), str(out)],
        cwd=ROOT,
        capture_output=True,
        text=True,
    )
    assert an.returncode == 0, an.stderr
    assert "split-sample regret" in an.stdout

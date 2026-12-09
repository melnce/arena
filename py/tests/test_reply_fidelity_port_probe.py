"""Port-branch smoke: record archive → probe_reply replays and emits boundaries."""

from __future__ import annotations

import json
import subprocess
import sys
from pathlib import Path

import pytest

pytest.importorskip("arena")

ROOT = Path(__file__).resolve().parents[2]
CARDS = str(ROOT / "cards")
DECKS = ROOT / "oracle" / "decks"
_RF = ROOT / "tools" / "research" / "reply_fidelity"
_PY = ROOT / "py"

BOX_SPEC = "h0:nodes=2000,horizon=3,k=2,order=h0-order-v59,oorder=h0-order-v59,osteps=12,threads=1"
LEAF = BOX_SPEC


def _meta_pair() -> tuple[str, str]:
    pools = json.loads((DECKS / "POOLS.json").read_text(encoding="utf-8"))
    meta = pools["meta"]
    return meta[0], meta[1]


def test_port_recorded_archive_probe_end_to_end(tmp_path: Path) -> None:
    games_path = tmp_path / "port.games.jsonl.gz"
    out_matchup = tmp_path / "matchup.json"
    specs_path = tmp_path / "specs.json"
    specs_path.write_text(json.dumps({"box": BOX_SPEC}), encoding="utf-8")
    probe_out = tmp_path / "probe.jsonl"
    a, _b = _meta_pair()
    subprocess.run(
        [
            sys.executable,
            str(_PY / "matchup.py"),
            "--cards",
            CARDS,
            "--decks",
            a,
            a,
            "--games",
            "2",
            "--seed",
            "127",
            "--policy-a",
            BOX_SPEC,
            "--policy-b",
            BOX_SPEC,
            "--threads",
            "1",
            "--record-games",
            str(games_path),
            "--out",
            str(out_matchup),
        ],
        check=True,
        cwd=ROOT,
    )
    proc = subprocess.run(
        [
            sys.executable,
            str(_RF / "probe_reply.py"),
            "--cards",
            CARDS,
            "--archive",
            str(games_path),
            "--decks-dir",
            str(DECKS),
            "--specs",
            str(specs_path),
            "--leaf",
            LEAF,
            "--seat",
            "both",
            "-k",
            "2",
            "--out",
            str(probe_out),
        ],
        cwd=ROOT,
        capture_output=True,
        text=True,
    )
    assert proc.returncode == 0, proc.stderr
    assert "replayed 2 of 2 games" in proc.stderr
    lines = [ln for ln in probe_out.read_text(encoding="utf-8").splitlines() if ln.strip()]
    assert len(lines) > 0
    sys.path.insert(0, str(_RF))
    from games import ReplayStats, iter_games_archive
    from matchup import load_deck_files

    import arena

    db = arena.load_cards(CARDS)
    decks = load_deck_files(DECKS, None)
    stats = ReplayStats()
    games = list(iter_games_archive(db, games_path, decks, stats=stats))
    assert stats.ok == 2 and stats.total == 2
    assert len(games) == 2

    import importlib.util

    spec = importlib.util.spec_from_file_location("probe_reply", _RF / "probe_reply.py")
    assert spec and spec.loader
    probe_mod = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(probe_mod)
    boundary_count = 0
    for rec in games:
        for seat in ("a", "b"):
            boundary_count += len(probe_mod.iter_turn_boundaries(db, rec, seat=seat))
    assert boundary_count > 0
    assert len(lines) == boundary_count
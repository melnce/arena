"""Reply-fidelity archive path: boundaries, parity with capture replay, kill flag."""

from __future__ import annotations

import importlib.util
import json
import subprocess
import sys
from pathlib import Path
from typing import Any

import pytest

pytest.importorskip("arena")

ROOT = Path(__file__).resolve().parents[2]
CARDS = str(ROOT / "cards")
DECKS = ROOT / "oracle" / "decks"
_RF = ROOT / "tools" / "research" / "reply_fidelity"
_PY = ROOT / "py"

LEAF = "h0:nodes=300,horizon=2,k=4,threads=1"
PROBE_SPEC = {"probe": LEAF}


def _load_probe_module():
    if str(_RF) not in sys.path:
        sys.path.insert(0, str(_RF))
    spec = importlib.util.spec_from_file_location("probe_reply", _RF / "probe_reply.py")
    assert spec and spec.loader
    mod = importlib.util.module_from_spec(spec)
    sys.modules["probe_reply"] = mod
    spec.loader.exec_module(mod)
    return mod


def _meta_pair() -> tuple[str, str]:
    pools = json.loads((DECKS / "POOLS.json").read_text(encoding="utf-8"))
    meta = pools["meta"]
    # Pinned: seed 1 on these decks yields a terminal seat-win on an end-turn boundary.
    return meta[2], meta[3]


@pytest.fixture(scope="module")
def probe_mod():
    return _load_probe_module()


@pytest.fixture(scope="module")
def recorded_archive(tmp_path_factory) -> Path:
    tmp = tmp_path_factory.mktemp("reply_arch")
    games_path = tmp / "meta.games.jsonl.gz"
    out_path = tmp / "out.json"
    a, b = _meta_pair()
    cmd = [
        sys.executable,
        str(_PY / "matchup.py"),
        "--cards",
        CARDS,
        "--decks",
        a,
        b,
        "--games",
        "16",
        "--seed",
        "1",
        "--policy-a",
        LEAF,
        "--policy-b",
        LEAF,
        "--threads",
        "1",
        "--record-games",
        str(games_path),
        "--out",
        str(out_path),
    ]
    subprocess.run(cmd, check=True, cwd=ROOT)
    return games_path


@pytest.fixture(scope="module")
def archive_game(db, recorded_archive, probe_mod):
    from matchup import load_deck_files

    from games import iter_games_archive

    decks = load_deck_files(DECKS, None)
    games = list(iter_games_archive(db, recorded_archive, decks))
    assert games, "expected at least one replay-verified archive game"
    return max(games, key=lambda g: len(g["actions"]))


def archive_to_capture_rec(db, rec: dict[str, Any], probe_mod) -> dict[str, Any]:
    g = probe_mod.new_game(db, rec)
    actions = []
    for idx in rec["actions"]:
        legal = g.legal_engine()
        act = legal[int(idx)]
        actions.append(act)
        g.apply(act)
    out = dict(rec)
    out["actions"] = actions
    out.pop("actions_mode", None)
    return out


def test_archive_end_turn_leaves_opponent_to_act(db, archive_game, probe_mod) -> None:
    rec = archive_game
    opp = "b"
    bounds = probe_mod.iter_turn_boundaries(db, rec, seat="a")
    assert bounds
    mode = rec["actions_mode"]
    actions = rec["actions"]
    for bound in bounds:
        end_ply = bound["end_turn_ply"]
        g = probe_mod.replay_to(db, rec, end_ply)
        probe_mod.apply_action(g, actions[end_ply], mode=mode)
        assert g.terminal or str(g.active) == opp


def test_archive_matches_capture_boundaries_and_probe(db, archive_game, probe_mod) -> None:
    rec = archive_game
    cap_rec = archive_to_capture_rec(db, rec, probe_mod)
    for seat in ("a", "b"):
        assert probe_mod.iter_turn_boundaries(db, rec, seat=seat) == probe_mod.iter_turn_boundaries(
            db, cap_rec, seat=seat
        )

    specs = PROBE_SPEC
    wv = probe_mod.parse_wv(LEAF)
    arch_rows: list[dict[str, Any]] = []
    cap_rows: list[dict[str, Any]] = []
    for seat in ("a", "b"):
        bounds = probe_mod.iter_turn_boundaries(db, rec, seat=seat)
        for bid, bound in enumerate(bounds):
            arch_rows.append(
                probe_mod.probe_boundary(
                    db, rec, bound, seat=seat, specs=specs, leaf_spec=LEAF, k=2, boundary_id=bid, wv=wv
                )
            )
            cap_rows.append(
                probe_mod.probe_boundary(
                    db,
                    cap_rec,
                    bound,
                    seat=seat,
                    specs=specs,
                    leaf_spec=LEAF,
                    k=2,
                    boundary_id=bid,
                    wv=wv,
                )
            )
    assert arch_rows
    for a_row, c_row in zip(arch_rows, cap_rows, strict=True):
        assert a_row["actual"] == pytest.approx(c_row["actual"], abs=1e-4)
        for name in specs:
            assert a_row["models"][name]["v"] == pytest.approx(
                c_row["models"][name]["v"], rel=0, abs=1e-4
            )


def test_kill_true_when_seat_wins(db, recorded_archive, probe_mod) -> None:
    from matchup import load_deck_files

    from games import iter_games_archive

    decks = load_deck_files(DECKS, None)
    specs = PROBE_SPEC
    wv = probe_mod.parse_wv(LEAF)
    for rec in iter_games_archive(db, recorded_archive, decks):
        for seat in ("a", "b"):
            for bid, bound in enumerate(probe_mod.iter_turn_boundaries(db, rec, seat=seat)):
                mode = rec["actions_mode"]
                end_ply = bound["end_turn_ply"]
                g = probe_mod.replay_to(db, rec, end_ply)
                probe_mod.apply_action(g, rec["actions"][end_ply], mode=mode)
                if not (g.terminal and g.winner == seat):
                    continue
                row = probe_mod.probe_boundary(
                    db,
                    rec,
                    bound,
                    seat=seat,
                    specs=specs,
                    leaf_spec=LEAF,
                    k=2,
                    boundary_id=bid,
                    wv=wv,
                )
                assert row["kill"] is True
                assert row["terminal"] is True
                return
    pytest.fail("no terminal seat-win end turn in recorded archive sample")
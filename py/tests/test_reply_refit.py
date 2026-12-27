"""Reply-refit: v59 parity on a small fixture, and oorder=path export round-trip."""

from __future__ import annotations

import json
import math
import sys
from pathlib import Path

import pytest

np = pytest.importorskip("numpy")
pytest.importorskip("arena")

ROOT = Path(__file__).resolve().parents[2]
REFIT = ROOT / "tools" / "research" / "reply_refit"
if str(REFIT) not in sys.path:
    sys.path.insert(0, str(REFIT))

from residual import (  # noqa: E402
    CLIP_DEFAULT,
    V59_PATH,
    assert_v59_shapes,
    export_residual_json,
    load_model,
    residual_value,
)

REVIEW_DIRS = [
    Path(__file__).resolve().parent / "fixtures" / "review13" / "games",
    Path(__file__).resolve().parent / "fixtures" / "review14" / "games",
]
TINY = Path(__file__).resolve().parent / "fixtures" / "order_residual" / "tiny-residual.json"
EVAL_SPEC = f"h0:net={V59_PATH},clip=5"


def _replay(db, cap: dict, n: int):
    import arena

    game = arena.Game(
        db,
        cap["seed"],
        cap["deckA"],
        cap["deckB"],
        cap.get("first") or "coin",
    )
    for step in cap["actions"][:n]:
        body = {k: v for k, v in step.items() if k not in ("value", "bot_value")}
        if "reseed" in body:
            game.reseed(int(body["reseed"]))
        else:
            game.apply(body)
    return game


def _collect_decisions(db, min_decisions: int = 40) -> list[tuple]:
    out = []
    for games_dir in REVIEW_DIRS:
        if not games_dir.is_dir():
            continue
        for path in sorted(games_dir.glob("*.json")):
            cap = json.loads(path.read_text())
            n_act = len(cap["actions"])
            turn_player = None
            root_vocab = None
            for ply in range(n_act):
                try:
                    g = _replay(db, cap, ply)
                except Exception:
                    continue
                if g.terminal or g.phase == "mulligan":
                    continue
                legal = g.legal_engine()
                if len(legal) < 2:
                    continue
                mover = g.active
                if mover != turn_player:
                    turn_player = mover
                    root_vocab = list(g.vocab())
                out.append((g, mover, legal, root_vocab))
                if len(out) >= min_decisions:
                    return out
    assert len(out) >= min_decisions, f"only {len(out)} decisions"
    return out


def test_v59_parity_on_review_afterstates(db) -> None:
    v59 = load_model(V59_PATH)
    max_turn = 0.0
    max_after = 0.0
    n_cand = 0
    n_dec = 0
    for game, mover, legal, root_vocab in _collect_decisions(db, 40):
        n_dec += 1
        for act in legal:
            g2 = game.clone()
            try:
                g2.apply(act)
            except Exception:
                continue
            eng = float(g2.evaluate(EVAL_SPEC, mover))
            enc_turn = g2.encode(mover, 3, vocab=root_vocab)
            enc_after = g2.encode(mover, 3)
            pred_turn = residual_value(
                v59,
                np.asarray(enc_turn["features"], dtype=np.float32),
                np.asarray(enc_turn["ids"], dtype=np.uint32),
                clip=CLIP_DEFAULT,
            )
            pred_after = residual_value(
                v59,
                np.asarray(enc_after["features"], dtype=np.float32),
                np.asarray(enc_after["ids"], dtype=np.uint32),
                clip=CLIP_DEFAULT,
            )
            max_turn = max(max_turn, abs(pred_turn - eng))
            max_after = max(max_after, abs(pred_after - eng))
            n_cand += 1
    assert n_cand >= 80
    # Afterstate vocab is what Game.evaluate encodes; that must match the trainer.
    assert max_after <= 1e-4, (max_after, n_dec, n_cand)
    print(
        f"reply_refit_parity n_dec={n_dec} n_cand={n_cand} "
        f"max_after={max_after:.6e} max_turn={max_turn:.6e}"
    )


def test_export_then_oorder_path_roundtrip(db, root: Path, tmp_path: Path) -> None:
    v59 = load_model(V59_PATH)
    lin = v59["linear"]
    mlp = v59["mlp"]
    out = tmp_path / "oorder-export.json"
    export_residual_json(
        v59,
        feat_mean=np.asarray(v59["feat_mean"]),
        feat_std=np.asarray(v59["feat_std"]),
        linear_w=np.asarray(lin["w"]),
        linear_b=float(lin["b"]),
        zone_w=np.asarray(lin["zone_w"]),
        emb=np.asarray(mlp["emb"]),
        w1=np.asarray(mlp["w1"]),
        b1=np.asarray(mlp["b1"]),
        w2=np.asarray(mlp["w2"]),
        b2=float(mlp["b2"]),
        trained_on={"test": "roundtrip"},
        path=out,
    )
    loaded = load_model(out)
    assert_v59_shapes(loaded, v59)
    assert loaded["trained_on"]["test"] == "roundtrip"

    games_dir = Path(__file__).resolve().parent / "fixtures" / "review14" / "games"
    cap = json.loads(next(games_dir.glob("*.json")).read_text())
    g = _replay(db, cap, min(12, len(cap["actions"])))
    spec = f"h0:nodes=80,horizon=2,k=1,threads=1,order=h0-order-v59,oorder={out},osteps=3"
    me = "b" if g.active == "a" else "a"
    v = float(g.opponent_value(spec, me))
    assert math.isfinite(v)


def test_set_key_replaces_h0_nodes_prefix() -> None:
    from gate import set_key, specs_for

    spec = "h0:nodes=32000,horizon=3,oorder=h0-order-v59"
    assert set_key(spec, "nodes", "200") == "h0:nodes=200,horizon=3,oorder=h0-order-v59"
    specs = specs_for(Path("/tmp/oorder-refit1.json"))
    assert "h0:nodes=200," in specs["v59_n200"]
    assert specs["v59_n200"].count("nodes=") == 1
    assert "oorder=/tmp/oorder-refit1.json" in specs["refit"]


def test_committed_refit_matches_v59_shapes() -> None:
    path = REFIT / "models" / "oorder-refit1.json"
    if not path.is_file():
        pytest.skip("oorder-refit1.json not committed")
    model = load_model(path)
    assert_v59_shapes(model)
    trained = model.get("trained_on") or {}
    assert trained.get("warm_start") == "h0-order-v59"
    assert model["arch"] == "residual"
    assert model["encoding"] == 3
    assert model["feature_len"] == 961

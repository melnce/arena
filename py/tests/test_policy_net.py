"""Policy network: engine logits match the numpy reference."""

from __future__ import annotations

import base64
import json
import tempfile
from pathlib import Path

import numpy as np
import pytest

from tests.conftest import load_deck
from tests import policy_ref as ref

arena = pytest.importorskip("arena")

KINDS = ref.KINDS
# Random play on POOLS.meta with these decks did not emit these kinds (320 positions).
EXPECTED_MISSING = {
    "confirm",
    "face",
    "fuse",
    "own",
}


def meta_stems(root: Path) -> list[str]:
    pools = json.loads((root / "oracle/decks/POOLS.json").read_text(encoding="utf-8"))
    return list(pools["meta"])


def collect_vocab(root: Path) -> list[int]:
    """Real card ids from the meta decks, sorted, 0 first — so count zones have names."""
    ids = {0}
    for s in meta_stems(root):
        for k in load_deck(root / "oracle/decks" / f"{s}.json"):
            ids.add(int(k))
    return sorted(ids)


def write_model(
    path: Path,
    seed: int,
    h: int,
    e: int,
    m: int,
    a: int,
    o: int,
    kdim: int,
    vocab: list[int],
) -> None:
    rng = np.random.RandomState(seed)

    def arr(*shape):
        x = rng.randn(*shape).astype(np.float32) * 0.05
        return {
            "shape": list(shape),
            "data": base64.b64encode(np.asarray(x, dtype="<f2").tobytes()).decode("ascii"),
        }

    feat = 961
    n_zones = 13
    act_in = kdim + 2 * e + 18
    vlen = len(vocab)
    assert vocab and vocab[0] == 0, vocab[:8]
    mean = (rng.randn(feat).astype(np.float32) * 0.1).tolist()
    std = (0.5 + np.abs(rng.randn(feat).astype(np.float32))).tolist()
    doc = {
        "version": "arena-policy-v1",
        "vocab": vocab,
        "feat_mean": mean,
        "feat_std": std,
        "dead_inputs": [7, 8],
        "zones": [
            {"name": "own_hand", "id_offset": 0, "count": 9, "hist_offset": None},
            {"name": "own_deck", "id_offset": 9, "count": 96, "hist_offset": 353},
            {"name": "opp_board", "id_offset": 105, "count": 5, "hist_offset": None},
            {"name": "own_board", "id_offset": 110, "count": 5, "hist_offset": None},
            {"name": "opp_pool", "id_offset": 115, "count": 96, "hist_offset": 449},
            {"name": "own_crests", "id_offset": 220, "count": 5, "hist_offset": None},
            {"name": "opp_crests", "id_offset": 225, "count": 5, "hist_offset": None},
            {"name": "own_amulet_soon", "id_offset": 110, "count": 5, "hist_offset": 567},
            {"name": "opp_amulet_soon", "id_offset": 105, "count": 5, "hist_offset": 572},
            {"name": "own_entered", "id_offset": 9, "count": 96, "hist_offset": 577},
            {"name": "opp_entered", "id_offset": 115, "count": 96, "hist_offset": 673},
            {"name": "own_cemetery", "id_offset": 9, "count": 96, "hist_offset": 769},
            {"name": "opp_cemetery", "id_offset": 115, "count": 96, "hist_offset": 865},
        ],
        "arrays": {
            "f": arr(feat, h),
            "b": arr(h),
            "C": arr(vlen, e),
            "M": arr(n_zones, e, h),
            "l2w": arr(m, h),
            "l2b": arr(m),
            "stw": arr(a, m),
            "stb": arr(a),
            "kind": arr(15, kdim),
            "actw": arr(a, act_in),
            "actb": arr(a),
            "o1w": arr(o, a),
            "o1b": arr(o),
            "o2w": arr(o),
            "o2b": arr(1),
        },
    }
    path.write_text(json.dumps(doc), encoding="utf-8")


def walk_positions(db, root: Path, n: int):
    stems = meta_stems(root)
    decks = [load_deck(root / "oracle/decks" / f"{s}.json") for s in stems]
    count = 0
    seed = 1
    while count < n and seed < 50_000:
        da = decks[seed % len(decks)]
        dbk = decks[(seed // 3) % len(decks)]
        g = arena.Game(db, seed, da, dbk, first="a")
        rng = np.random.RandomState(seed)
        nact = 0
        while not g.terminal and nact < 200 and count < n:
            legal = g.legal_engine()
            if not legal:
                break
            if g.phase in ("main", "combat", "choice"):
                yield g
                count += 1
                if count >= n:
                    break
            i = int(rng.randint(0, len(legal)))
            g.apply(legal[i])
            nact += 1
        seed += 1


def acting_player(g) -> str:
    legal = g.legal()
    if not legal:
        return g.active
    if g.phase == "mulligan":
        return legal[0]["mulligan"]["player"]
    if g.phase == "choice" and "choose" in legal[0]:
        return legal[0]["choose"]["player"]
    return g.active


def hist_has_named_card(m, g, who: str) -> bool:
    """True when a count-zone slot maps to a model card other than 0."""
    ids = g.encode(who, 3)["ids"]
    for slot in list(range(9, 9 + 96)) + list(range(115, 115 + 96)):
        if slot < len(ids) and ref.card_index(m, int(ids[slot])) != 0:
            return True
    return False


def run_match(path: Path, db, root: Path, n: int) -> set[str]:
    m = ref.load(path)
    seen: set[str] = set()
    got_n = 0
    named = 0
    for g in walk_positions(db, root, n):
        who = acting_player(g)
        last = 0
        got = np.array(g.policy_logits(str(path), last), dtype=np.float32)
        want = ref.logits(m, g, who, last)
        assert got.shape == want.shape, (got.shape, want.shape, g.phase)
        if got.size:
            err = float(np.max(np.abs(got - want)))
            assert err < 1e-3, (err, got[:8], want[:8], g.phase)
        if hist_has_named_card(m, g, who):
            named += 1
        enc = g.encode(who, 3)
        f = np.array(enc["features"], np.float32)
        ids = [ref.card_index(m, int(c)) for c in enc["ids"]]
        for a in g.legal_engine():
            k, _, _, _ = ref.row(m, a, who, f, ids, last)
            seen.add(KINDS[k])
        got_n += 1
    assert got_n >= min(n, 300), got_n
    assert named > 0, "mid-game count zones never named a real card; the vocab would hide the maps bug"
    return seen


def test_tiny_matches_reference(db, root: Path):
    tmp = Path(tempfile.mkdtemp(prefix="arena-pnet-"))
    tiny = tmp / "tiny.json"
    write_model(tiny, seed=1, h=16, e=8, m=12, a=10, o=6, kdim=4, vocab=collect_vocab(root))
    seen = run_match(tiny, db, root, 320)
    missing = set(KINDS) - seen
    unexpected = missing - EXPECTED_MISSING
    assert not unexpected, f"unlisted missing kinds {unexpected}; seen={sorted(seen)} missing={sorted(missing)}"
    print("tiny kinds seen", sorted(seen))
    print("tiny kinds not produced", sorted(missing))


def test_real_sizes_match_reference(db, root: Path):
    tmp = Path(tempfile.mkdtemp(prefix="arena-pnet-"))
    real = tmp / "real.json"
    write_model(real, seed=2, h=256, e=32, m=128, a=96, o=48, kdim=16, vocab=collect_vocab(root))
    seen = run_match(real, db, root, 80)
    print("real kinds seen", sorted(seen))


def test_parse_errors_and_search_explain(db, root: Path):
    import arena

    tmp = Path(tempfile.mkdtemp(prefix="arena-pnet-"))
    tiny = tmp / "tiny.json"
    write_model(tiny, seed=1, h=16, e=8, m=12, a=10, o=6, kdim=4, vocab=collect_vocab(root))
    with pytest.raises(Exception, match="k=1|pnet"):
        arena.Bot(f"h0:pnet={tiny}")
    with pytest.raises(Exception, match="endpts|mix"):
        arena.Bot(f"h0:k=1,pnet={tiny}")
    with pytest.raises(Exception, match="alloc"):
        arena.Bot(
            f"h0:k=1,pnet={tiny},endpts=h0-endpts-quick-v3,plans=2"
        )
    with pytest.raises(Exception, match="pnet"):
        arena.Bot(
            "h0:k=2,alloc=world,plans=2,rounds=1,"
            f"roundbot=h0-quick-v1,planpol=2,pnet={tiny},endpts=h0-endpts-quick-v3"
        )
    plans = arena.Bot(
        f"h0:k=2,alloc=world,pnet={tiny},endpts=h0-endpts-quick-v3,plans=2"
    )
    assert "pnet=" in plans.spec()
    assert "plans=2" in plans.spec()
    spec = f"h0:k=1,pnet={tiny},endpts=h0-endpts-quick-v3,pk=4"
    bot = arena.Bot(spec)
    assert "pnet=" in bot.spec()
    da = load_deck(root / "oracle/decks/meta-rune-test-subject.json")
    dbk = load_deck(root / "oracle/decks/meta-sword-rally.json")
    g = arena.Game(db, 11, da, dbk, first="a")
    while g.phase == "mulligan" and g.winner is None:
        g.apply(g.legal()[0])
    expl = g.bot_action_explain(spec, 7)
    assert expl.get("path") in ("drawn", "single_legal", "mulligan", "take_kill")
    if expl.get("path") == "drawn":
        d = expl["drawn"]
        assert d["n"] >= 1
        assert d["positions"] >= 1
        assert "line" in d
        assert "value" in d

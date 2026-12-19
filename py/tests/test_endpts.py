"""`endpts=`: measured points at the end of the bot's own turn."""

from __future__ import annotations

import json
import math
import os
import random
from pathlib import Path

import pytest

from tests.conftest import load_deck, repo_root
from tests import endpts_reference as ref

arena = pytest.importorskip("arena")

CHEAP_OFF = "h0:nodes=150,k=1,oopen=1,tt=0,info=all"
CHEAP_ON = CHEAP_OFF + ",endpts=h0-endpts-v1"
DEC_OFF = "h0:nodes=400,k=1,oopen=1,tt=0,info=all"
DEC_ON = DEC_OFF + ",endpts=h0-endpts-v1"
SEEDS = (11, 29, 47, 83)
WV = 80.0
MIX_VALUE = (0.70, 0.55, 0.40, 0.25, 0.10)
MIX_STATIC = (0.20, 0.35, 0.50, 0.65, 0.80)


def meta_stems(root: Path) -> list[str]:
    pools = json.loads((root / "oracle/decks/POOLS.json").read_text(encoding="utf-8"))
    return list(pools["meta"])


NO_MIX = repo_root() / "engine/tests/fixtures/endpts-no-mix.json"


def table() -> dict:
    path = repo_root() / "engine/models/h0-endpts-v1.json"
    return json.loads(path.read_text(encoding="utf-8"))


def write_mix_table(
    tag: str, value=MIX_VALUE, static=MIX_STATIC, cut=None, own=None, net=None, own_net=None
) -> Path:
    tbl = json.loads(NO_MIX.read_text(encoding="utf-8"))
    mix = {"value": list(value), "static": list(static)}
    if cut is not None:
        mix["cut"] = list(cut)
    if own is not None:
        mix["own"] = list(own)
    if net is not None:
        mix["net"] = net
    if own_net is not None:
        mix["own_net"] = own_net
    tbl["mix"] = mix
    path = Path("/tmp") / f"arena-endpts-mix-{tag}-{os.getpid()}.json"
    path.write_text(json.dumps(tbl), encoding="utf-8")
    return path


def clamp_open_wv(v: float, wv: float = WV) -> float:
    return min(max(v, math.nextafter(-wv, math.inf)), math.nextafter(wv, -math.inf))


def kinds_map(root: Path) -> dict[int, str]:
    return ref.card_kinds(root / "cards")


def weights_for(tbl: dict, own_fp: str, opp_fp: str, phase: int) -> list[float]:
    if own_fp in tbl["decks"]:
        w = list(tbl["decks"][own_fp]["points"][phase])
    else:
        w = list(tbl["other"][phase])
    against = tbl["decks"].get(opp_fp, {}).get("against")
    if against:
        w = [a + b for a, b in zip(w, against[phase])]
    return w


def fps(arena_mod, da: dict, dbk: dict) -> tuple[str, str]:
    return arena_mod.deck_fingerprint(da), arena_mod.deck_fingerprint(dbk)


def first_of(game) -> str:
    feat = game.encode("a", 3)["features"]
    return "a" if feat[8] >= 0.5 else "b"


def is_won_or_lost(v: float, wv: float = WV) -> bool:
    return v in (1.0e9, -1.0e9, wv, -wv)


def skip_mulligan(game, rng: random.Random) -> None:
    while game.phase == "mulligan" and game.winner is None:
        legal = game.legal_engine()
        if not legal:
            break
        game.apply(legal[rng.randrange(len(legal))])


def test_endpts_method_shape(db, root: Path) -> None:
    da = load_deck(root / "oracle/decks/meta-sword-rally.json")
    dbk = load_deck(root / "oracle/decks/meta-rune-spell.json")
    g = arena.Game(db, 3, da, dbk, first="a")
    skip_mulligan(g, random.Random(0))
    out = g.endpts(CHEAP_OFF + f",endpts={NO_MIX}", "a")
    assert set(out) >= {"phase", "list", "numbers", "points"}
    assert "static" not in out
    assert len(out["numbers"]) == 49
    for name in ref.NUMBERS:
        assert name in out["numbers"]
    assert isinstance(out["phase"], int)
    assert 0 <= out["phase"] <= 4


def test_numbers_and_points_random_games(db, root: Path) -> None:
    stems = meta_stems(root)
    assert len(stems) == 16
    tbl = table()
    kinds = kinds_map(root)
    states = 0
    after_end = 0
    games = 0
    for si, stem in enumerate(stems):
        da = load_deck(root / "oracle/decks" / f"{stem}.json")
        dbk = load_deck(root / "oracle/decks" / f"{stems[(si + 5) % 16]}.json")
        fp_a, fp_b = fps(arena, da, dbk)
        for gseed in range(4):
            game = arena.Game(db, 1000 + si * 17 + gseed, da, dbk, first="a")
            rng = random.Random(1000 + si * 17 + gseed)
            nact = 0
            games += 1
            while game.winner is None and nact < 400 and game.turn <= 16:
                if game.phase == "main":
                    states += 1
                    first = first_of(game)
                    for who, own_fp, opp_fp in (
                        ("a", fp_a, fp_b),
                        ("b", fp_b, fp_a),
                    ):
                        got = game.endpts(CHEAP_ON, who)
                        want_n = ref.numbers(game, who, kinds)
                        for name in ref.NUMBERS:
                            g = got["numbers"][name]
                            w = want_n[name]
                            assert g == pytest.approx(w, rel=0, abs=1e-5) or float(g) == float(w), (
                                f"{name}: {g} vs {w}"
                            )
                        t = ref.own_turn(game.turn, game.active, who, first)
                        assert got["phase"] == ref.phase(t, first == who)
                        wts = weights_for(tbl, own_fp, opp_fp, got["phase"])
                        want_p = ref.points(want_n, wts, tbl["terms"])
                        assert got["points"] == pytest.approx(want_p, abs=1e-3)
                legal = game.legal_engine()
                if not legal:
                    break
                idx = rng.randrange(len(legal))
                act = legal[idx]
                is_end = isinstance(act, dict) and "end_turn" in act
                before = None
                ender = None
                if is_end and game.phase == "main":
                    before = {who: game.endpts(CHEAP_ON, who) for who in ("a", "b")}
                    ender = game.active
                game.apply(act)
                if before is not None and game.phase == "main":
                    after_end += 1
                    first = first_of(game)
                    for who in ("a", "b"):
                        got = game.endpts(CHEAP_ON, who)
                        want_n = ref.numbers(game, who, kinds)
                        for name in ref.NUMBERS:
                            assert got["numbers"][name] == pytest.approx(
                                want_n[name], abs=1e-5
                            )
                        own_fp, opp_fp = (fp_a, fp_b) if who == "a" else (fp_b, fp_a)
                        wts = weights_for(tbl, own_fp, opp_fp, got["phase"])
                        assert got["points"] == pytest.approx(
                            ref.points(want_n, wts, tbl["terms"]), abs=1e-3
                        )
                        if who == ender:
                            assert got["phase"] == before[who]["phase"]
                nact += 1
    assert games == 64
    assert states > 100
    assert after_end > 20


def test_opponent_value_delta(db, root: Path) -> None:
    stems = meta_stems(root)
    cheap_on = CHEAP_OFF + f",endpts={NO_MIX}"
    n = 0
    si = 0
    seed = 7
    while n < 200:
        da = load_deck(root / "oracle/decks" / f"{stems[si % 16]}.json")
        dbk = load_deck(root / "oracle/decks" / f"{stems[(si + 3) % 16]}.json")
        fp_a, fp_b = fps(arena, da, dbk)
        si += 1
        seed += 31
        game = arena.Game(db, seed, da, dbk, first="a")
        rng = random.Random(seed)
        nact = 0
        while game.winner is None and nact < 300 and n < 200:
            legal = game.legal_engine()
            if not legal:
                break
            act = legal[rng.randrange(len(legal))]
            is_end = isinstance(act, dict) and "end_turn" in act
            ender = game.active if is_end and game.phase == "main" else None
            game.apply(act)
            if ender is not None and game.phase == "main" and game.active != ender:
                v_off = game.opponent_value(CHEAP_OFF, ender)
                v_on = game.opponent_value(cheap_on, ender)
                if is_won_or_lost(v_off):
                    assert v_on == pytest.approx(v_off, abs=1e-5)
                    n += 1
                else:
                    got = game.endpts(cheap_on, ender)
                    unclamped = v_off + got["points"]
                    if abs(unclamped) >= WV - 1e-2:
                        assert abs(v_on) < WV and not is_won_or_lost(v_on)
                    else:
                        assert v_on - v_off == pytest.approx(got["points"], abs=1e-3)
                        n += 1
            nact += 1
    assert n == 200


def test_mix_opponent_value(db, root: Path) -> None:
    stems = meta_stems(root)
    mix_path = write_mix_table("ov")
    mix_spec = CHEAP_OFF + f",endpts={mix_path}"
    n = 0
    si = 0
    seed = 7
    while n < 200:
        da = load_deck(root / "oracle/decks" / f"{stems[si % 16]}.json")
        dbk = load_deck(root / "oracle/decks" / f"{stems[(si + 3) % 16]}.json")
        si += 1
        seed += 31
        game = arena.Game(db, seed, da, dbk, first="a")
        rng = random.Random(seed)
        nact = 0
        while game.winner is None and nact < 300 and n < 200:
            legal = game.legal_engine()
            if not legal:
                break
            act = legal[rng.randrange(len(legal))]
            is_end = isinstance(act, dict) and "end_turn" in act
            ender = game.active if is_end and game.phase == "main" else None
            game.apply(act)
            if ender is not None and game.phase == "main" and game.active != ender:
                opp = "b" if ender == "a" else "a"
                v_off = game.opponent_value(CHEAP_OFF, ender)
                v_on = game.opponent_value(mix_spec, ender)
                got = game.endpts(mix_spec, ender)
                assert "static" in got
                s = -game.evaluate(mix_spec, opp)
                assert got["static"] == pytest.approx(s, abs=1e-3)
                if is_won_or_lost(v_off):
                    assert v_on == pytest.approx(v_off, abs=1e-5)
                    n += 1
                else:
                    p = got["phase"]
                    want = MIX_VALUE[p] * v_off + MIX_STATIC[p] * s + got["points"]
                    if abs(want) >= WV - 1e-2:
                        assert abs(v_on) < WV and not is_won_or_lost(v_on)
                    else:
                        assert v_on == pytest.approx(want, abs=1e-3)
                        n += 1
            nact += 1
    mix_path.unlink(missing_ok=True)
    assert n == 200


def test_mix_identity_decisions(db, root: Path) -> None:
    stems = meta_stems(root)
    mix_path = write_mix_table("id", value=(1.0,) * 5, static=(0.0,) * 5)
    mix_spec = DEC_OFF + f",endpts={mix_path}"
    plain_spec = DEC_OFF + f",endpts={NO_MIX}"
    compared = 0
    mismatch = 0
    for si, stem in enumerate(stems):
        if compared >= 40:
            break
        meta = load_deck(root / "oracle/decks" / f"{stem}.json")
        opp = load_deck(root / "oracle/decks" / f"{stems[(si + 7) % 16]}.json")
        for second in (False, True):
            if compared >= 40:
                break
            da, dbk, me = (opp, meta, "b") if second else (meta, opp, "a")
            for seed in SEEDS:
                if compared >= 40:
                    break
                game = arena.Game(db, seed, da, dbk, first="a")
                rng = random.Random(seed)
                skip_mulligan(game, rng)
                nact = 0
                while game.winner is None and nact < 200 and compared < 40:
                    off = 41 if me == "a" else 70
                    turns = game.encode(me, 3)["features"][off + 13]
                    legal = game.legal_engine()
                    if not legal:
                        break
                    bot = (
                        game.phase == "main"
                        and game.active == me
                        and 1 <= turns <= 8
                        and len(legal) > 1
                    )
                    if bot:
                        bot_seed = seed ^ 0xC0FFEE ^ nact
                        off_e = game.bot_action_explain(plain_spec, seed=bot_seed)
                        on_e = game.bot_action_explain(mix_spec, seed=bot_seed)
                        if on_e.get("path") == "search":
                            for c in on_e.get("candidates", []):
                                for w in c.get("worlds", []):
                                    if w.get("skipped"):
                                        continue
                                    if w.get("points") is not None:
                                        assert w.get("static") is None
                        compared += 1
                        if off_e["chosen"] != on_e["chosen"]:
                            mismatch += 1
                    game.apply(legal[rng.randrange(len(legal))])
                    nact += 1
                    if turns > 8 and game.active != me:
                        break
    mix_path.unlink(missing_ok=True)
    print(f"python mix identity: compared={compared} mismatch={mismatch}")
    assert compared >= 40
    assert mismatch == 0


def test_decisions_change_and_world_identity(db, root: Path) -> None:
    stems = meta_stems(root)
    total = 0
    multi = 0
    changed = 0
    for si, stem in enumerate(stems):
        meta = load_deck(root / "oracle/decks" / f"{stem}.json")
        opp = load_deck(root / "oracle/decks" / f"{stems[(si + 7) % 16]}.json")
        for second in (False, True):
            da, dbk, me = (opp, meta, "b") if second else (meta, opp, "a")
            for seed in SEEDS:
                game = arena.Game(db, seed, da, dbk, first="a")
                rng = random.Random(seed)
                skip_mulligan(game, rng)
                nact = 0
                while game.winner is None and nact < 200:
                    turns = game.encode(me, 3)["features"][54]  # own turns_taken at scalar +13
                    # player scalars: A at 41, turns_taken offset 13 → 54 for "a"; for "b" 70+13=83
                    off = 41 if me == "a" else 70
                    turns = game.encode(me, 3)["features"][off + 13]
                    legal = game.legal_engine()
                    if not legal:
                        break
                    bot = (
                        game.phase == "main"
                        and game.active == me
                        and 1 <= turns <= 8
                        and len(legal) > 1
                    )
                    if bot:
                        bot_seed = seed ^ 0xC0FFEE ^ nact
                        off_e = game.bot_action_explain(DEC_OFF, seed=bot_seed)
                        on_e = game.bot_action_explain(DEC_ON, seed=bot_seed)
                        assert on_e.get("endpts") is not None
                        assert off_e.get("endpts") is None
                        if on_e.get("path") == "search":
                            cands = on_e["candidates"]
                            best = max(cands, key=lambda c: (c["root_agg"], -c["legal_index"]))
                            chosen = on_e["chosen"]
                            # chosen is the action; index is chosen_index
                            assert on_e["chosen_index"] == best["legal_index"]
                            for c in cands:
                                worlds = [w for w in c.get("worlds", []) if not w.get("skipped")]
                                if not worlds:
                                    continue
                                w = max(worlds, key=lambda x: x["clamped"])
                                if w.get("points") is None:
                                    continue
                                assert "points" in w
                        total += 1
                        if len(legal) > 3:
                            multi += 1
                            if off_e["chosen"] != on_e["chosen"]:
                                changed += 1
                    game.apply(legal[rng.randrange(len(legal))])
                    nact += 1
                    if turns > 8 and game.active != me:
                        break
    share = 0.0 if multi == 0 else changed / multi
    print(f"python decisions: total={total} multi={multi} changed={changed} ({100*share:.1f}%)")
    assert multi > 10
    assert share >= 0.15


def test_phase_table() -> None:
    for first in (True, False):
        for t in range(1, 13):
            unlock = 5 if first else 4
            if t <= 2:
                want = 0
            elif t < unlock:
                want = 1
            elif t < unlock + 2:
                want = 2
            elif t <= 8:
                want = 3
            else:
                want = 4
            assert ref.phase(t, first) == want


def test_cards_against_encode(db, root: Path) -> None:
    da = load_deck(root / "oracle/decks/meta-sword-rally.json")
    card_id = next(iter(da))
    payload = {
        "version": 1,
        "kind": "endpts",
        "terms": [{"a": "life"}],
        "other": [[0.0], [0.0], [0.0], [0.0], [0.0]],
        "decks": {},
        "cards": {
            "hand": {card_id: [1.25, 0, 0, 0, 0]},
            "own": {card_id: [4.0, 0, 0, 0, 0]},
            "opp": {card_id: [9.0, 0, 0, 0, 0]},
        },
    }
    path = Path("/tmp/arena-endpts-cards-py.json")
    path.write_text(json.dumps(payload), encoding="utf-8")
    spec = f"h0:endpts={path}"
    g = arena.Game(db, 1, da, da, first="a")
    skip_mulligan(g, random.Random(1))
    # After mulligan the hand/field vary; sum encode ids as the brief says.
    e = g.encode("a", 3)
    ids = e["ids"]
    phase = g.endpts(spec, "a")["phase"]
    hand = sum(
        payload["cards"]["hand"].get(f"{int(i):08d}", [0] * 5)[phase]
        for i in ids[0:9]
        if i
    )
    opp = sum(
        payload["cards"]["opp"].get(f"{int(i):08d}", [0] * 5)[phase]
        for i in ids[105:110]
        if i
    )
    own = sum(
        payload["cards"]["own"].get(f"{int(i):08d}", [0] * 5)[phase]
        for i in ids[110:115]
        if i
    )
    got = g.endpts(spec, "a")
    assert got["list"] == "other"
    assert got["points"] == pytest.approx(hand + own + opp, abs=1e-6)


def test_explain_omits_endpts_when_off(db, root: Path) -> None:
    da = load_deck(root / "oracle/decks/meta-haven-evo.json")
    dbk = load_deck(root / "oracle/decks/meta-dragon-ramp.json")
    g = arena.Game(db, 5, da, dbk, first="a")
    skip_mulligan(g, random.Random(5))
    exp = g.bot_action_explain(CHEAP_OFF, seed=5)
    assert "endpts" not in exp or exp.get("endpts") is None
    raw = json.dumps(exp)
    # world points omitted
    assert '"endpts"' not in raw or exp.get("endpts") is None


def test_mix_zero_skips_reply_phase3(db, root: Path) -> None:
    skip_path = write_mix_table("p3z", value=(1.0, 1.0, 1.0, 0.0, 1.0), static=MIX_STATIC)
    full_path = write_mix_table("p3f", value=(1.0,) * 5, static=MIX_STATIC)
    skip_spec = CHEAP_OFF + f",olethal=0,endpts={skip_path}"
    full_spec = CHEAP_OFF + f",olethal=0,endpts={full_path}"
    n_p3 = 0
    n_other = 0
    stems = meta_stems(root)
    si = 0
    seed = 9
    while n_p3 < 20 or n_other < 20:
        da = load_deck(root / "oracle/decks" / f"{stems[si % 16]}.json")
        dbk = load_deck(root / "oracle/decks" / f"{stems[(si + 5) % 16]}.json")
        si += 1
        seed += 17
        game = arena.Game(db, seed, da, dbk, first="a")
        rng = random.Random(seed)
        nact = 0
        while game.winner is None and nact < 300 and (n_p3 < 20 or n_other < 20):
            legal = game.legal_engine()
            if not legal:
                break
            act = legal[rng.randrange(len(legal))]
            is_end = isinstance(act, dict) and "end_turn" in act
            ender = game.active if is_end and game.phase == "main" else None
            game.apply(act)
            if ender is not None and game.phase == "main" and game.active != ender:
                got = game.endpts(skip_spec, ender)
                p = got["phase"]
                v_skip = game.opponent_value(skip_spec, ender)
                if p == 3:
                    if n_p3 < 20:
                        s = got["static"]
                        want = MIX_STATIC[3] * s + got["points"]
                        if abs(want) >= WV - 1e-2:
                            assert abs(v_skip) < WV and not is_won_or_lost(v_skip)
                        else:
                            assert v_skip == pytest.approx(want, abs=1e-3)
                        n_p3 += 1
                elif n_other < 20:
                    v_full = game.opponent_value(full_spec, ender)
                    assert v_skip == pytest.approx(v_full, abs=1e-5)
                    n_other += 1
            nact += 1
        if seed > 80_000:
            break
    skip_path.unlink(missing_ok=True)
    full_path.unlink(missing_ok=True)
    assert n_p3 >= 20, n_p3
    assert n_other >= 20, n_other


def test_mix_zero_opponent_value_is_static(db, root: Path) -> None:
    mix_path = write_mix_table("zov", value=(0.0,) * 5, static=MIX_STATIC)
    mix_spec = CHEAP_OFF + f",endpts={mix_path}"
    n = 0
    stems = meta_stems(root)
    si = 0
    seed = 13
    while n < 100:
        da = load_deck(root / "oracle/decks" / f"{stems[si % 16]}.json")
        dbk = load_deck(root / "oracle/decks" / f"{stems[(si + 4) % 16]}.json")
        si += 1
        seed += 23
        game = arena.Game(db, seed, da, dbk, first="a")
        rng = random.Random(seed)
        nact = 0
        while game.winner is None and nact < 300 and n < 100:
            legal = game.legal_engine()
            if not legal:
                break
            act = legal[rng.randrange(len(legal))]
            is_end = isinstance(act, dict) and "end_turn" in act
            ender = game.active if is_end and game.phase == "main" else None
            game.apply(act)
            if ender is not None and game.phase == "main" and game.active != ender:
                v = game.opponent_value(mix_spec, ender)
                if is_won_or_lost(v):
                    nact += 1
                    continue
                got = game.endpts(mix_spec, ender)
                p = got["phase"]
                want = MIX_STATIC[p] * got["static"] + got["points"]
                if abs(want) >= WV - 1e-2:
                    assert abs(v) < WV and not is_won_or_lost(v)
                else:
                    assert v == pytest.approx(want, abs=1e-3)
                    n += 1
            nact += 1
        if seed > 80_000:
            break
    mix_path.unlink(missing_ok=True)
    assert n == 100, n


def test_mix_zero_lethal_still_lost(db, root: Path) -> None:
    mix_path = write_mix_table("zl", value=(0.0,) * 5, static=MIX_STATIC)
    mix_spec = CHEAP_OFF + f",endpts={mix_path}"
    no_lethal_spec = CHEAP_OFF + f",olethal=0,endpts={mix_path}"
    found = False
    stems = meta_stems(root)
    si = 0
    seed = 19
    while seed < 200_000 and not found:
        da = load_deck(root / "oracle/decks" / f"{stems[si % 16]}.json")
        dbk = load_deck(root / "oracle/decks" / f"{stems[(si + 6) % 16]}.json")
        si += 1
        seed += 29
        game = arena.Game(db, seed, da, dbk, first="a")
        rng = random.Random(seed)
        nact = 0
        while game.winner is None and nact < 300 and not found:
            legal = game.legal_engine()
            if not legal:
                break
            act = legal[rng.randrange(len(legal))]
            is_end = isinstance(act, dict) and "end_turn" in act
            ender = game.active if is_end and game.phase == "main" else None
            game.apply(act)
            if ender is not None and game.phase == "main" and game.active != ender:
                v_on = game.opponent_value(mix_spec, ender)
                if v_on != pytest.approx(-WV, abs=1e-5):
                    nact += 1
                    continue
                v_no_lethal = game.opponent_value(no_lethal_spec, ender)
                if v_no_lethal == pytest.approx(-WV, abs=1e-5):
                    nact += 1
                    continue
                found = True
            nact += 1
    mix_path.unlink(missing_ok=True)
    assert found, "no opponent-lethal after-own-turn state found"


def test_mix_cut_python_reference(db, root: Path) -> None:
    stems = meta_stems(root)
    mix_path = write_mix_table("cutref", value=(0.25,) * 5, static=MIX_STATIC, cut=(10.0,) * 5)
    mix_spec = CHEAP_OFF + f",endpts={mix_path}"
    n = 0
    below = 0
    si = 0
    seed = 7
    while n < 40 or below < 5:
        da = load_deck(root / "oracle/decks" / f"{stems[si % 16]}.json")
        dbk = load_deck(root / "oracle/decks" / f"{stems[(si + 3) % 16]}.json")
        si += 1
        seed += 31
        game = arena.Game(db, seed, da, dbk, first="a")
        rng = random.Random(seed)
        nact = 0
        while game.winner is None and nact < 300 and (n < 40 or below < 5):
            legal = game.legal_engine()
            if not legal:
                break
            act = legal[rng.randrange(len(legal))]
            is_end = isinstance(act, dict) and "end_turn" in act
            ender = game.active if is_end and game.phase == "main" else None
            game.apply(act)
            if ender is not None and game.phase == "main" and game.active != ender:
                opp = "b" if ender == "a" else "a"
                v_off = game.opponent_value(CHEAP_OFF, ender)
                v_on = game.opponent_value(mix_spec, ender)
                got = game.endpts(mix_spec, ender)
                s = -game.evaluate(mix_spec, opp)
                if is_won_or_lost(v_off):
                    if n < 40:
                        assert v_on == pytest.approx(v_off, abs=1e-5)
                        n += 1
                else:
                    p = got["phase"]
                    if v_off < s - 10.0:
                        below += 1
                    want = ref.mix(v_off, s, got["points"], 0.25, MIX_STATIC[p], cut=10.0)
                    if abs(want) >= WV - 1e-2:
                        if n < 40:
                            assert abs(v_on) < WV and not is_won_or_lost(v_on)
                    elif n < 40:
                        assert v_on == pytest.approx(clamp_open_wv(want), abs=1e-3)
                        n += 1
            nact += 1
        if seed > 80_000:
            break
    mix_path.unlink(missing_ok=True)
    assert n == 40, n
    assert below >= 5, below


def test_mix_cut_parse_errors(db, root: Path) -> None:
    g = arena.Game(
        db,
        1,
        load_deck(root / "oracle/decks/meta-sword-rally.json"),
        load_deck(root / "oracle/decks/meta-rune-spell.json"),
        first="a",
    )
    short = write_mix_table("cutshort", cut=(1, 2, 3, 4))
    with pytest.raises(Exception) as ei:
        g.endpts(f"h0:endpts={short}", "a")
    assert "mix.cut" in str(ei.value)
    short.unlink(missing_ok=True)
    neg = write_mix_table("cutneg", cut=(1, 2, -0.1, 4, 5))
    with pytest.raises(Exception) as ei:
        g.endpts(f"h0:endpts={neg}", "a")
    assert "mix.cut" in str(ei.value)
    neg.unlink(missing_ok=True)


OWN_NET = "h0-value-v65"
STATIC_NET = "h0-value-v64"


def test_mix_own_python_reference(db, root: Path) -> None:
    stems = meta_stems(root)
    mix_path = write_mix_table(
        "ownref",
        value=(0.3,) * 5,
        static=(0.2,) * 5,
        own=(0.5,) * 5,
        net=STATIC_NET,
        own_net=OWN_NET,
        cut=(10.0,) * 5,
    )
    mix_spec = CHEAP_OFF + f",endpts={mix_path}"
    n = 0
    si = 0
    seed = 7
    while n < 40:
        da = load_deck(root / "oracle/decks" / f"{stems[si % 16]}.json")
        dbk = load_deck(root / "oracle/decks" / f"{stems[(si + 3) % 16]}.json")
        si += 1
        seed += 31
        game = arena.Game(db, seed, da, dbk, first="a")
        rng = random.Random(seed)
        nact = 0
        while game.winner is None and nact < 300 and n < 40:
            legal = game.legal_engine()
            if not legal:
                break
            act = legal[rng.randrange(len(legal))]
            is_end = isinstance(act, dict) and "end_turn" in act
            ender = game.active if is_end and game.phase == "main" else None
            game.apply(act)
            if ender is not None and game.phase == "main" and game.active != ender:
                opp = "b" if ender == "a" else "a"
                v_off = game.opponent_value(CHEAP_OFF, ender)
                v_on = game.opponent_value(mix_spec, ender)
                got = game.endpts(mix_spec, ender)
                s = -game.evaluate(f"h0:net={STATIC_NET}", opp)
                u = game.evaluate(f"h0:net={OWN_NET}", ender)
                if is_won_or_lost(v_off):
                    assert v_on == pytest.approx(v_off, abs=1e-5)
                    n += 1
                else:
                    want = ref.mix(
                        v_off, s, got["points"], 0.3, 0.2, cut=10.0, own=0.5, u=u
                    )
                    if abs(want) >= WV - 1e-2:
                        assert abs(v_on) < WV and not is_won_or_lost(v_on)
                    else:
                        assert v_on == pytest.approx(clamp_open_wv(want), abs=1e-3)
                        n += 1
            nact += 1
        if seed > 80_000:
            break
    mix_path.unlink(missing_ok=True)
    assert n == 40, n


def test_mix_own_parse_errors(db, root: Path) -> None:
    g = arena.Game(
        db,
        1,
        load_deck(root / "oracle/decks/meta-sword-rally.json"),
        load_deck(root / "oracle/decks/meta-rune-spell.json"),
        first="a",
    )
    no_net = write_mix_table("ownnonet", own=(0.1, 0, 0, 0, 0))
    with pytest.raises(Exception) as ei:
        g.endpts(f"h0:endpts={no_net}", "a")
    assert "own_net" in str(ei.value)
    no_net.unlink(missing_ok=True)
    no_own = write_mix_table("ownnoown", own_net=OWN_NET)
    with pytest.raises(Exception) as ei:
        g.endpts(f"h0:endpts={no_own}", "a")
    assert "mix.own" in str(ei.value)
    no_own.unlink(missing_ok=True)
    short = write_mix_table("ownshort", own=(0.1, 0.2, 0.3, 0.4), own_net=OWN_NET)
    with pytest.raises(Exception) as ei:
        g.endpts(f"h0:endpts={short}", "a")
    assert "mix.own" in str(ei.value)
    short.unlink(missing_ok=True)

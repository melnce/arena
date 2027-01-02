"""Named deck pools: --pool resolution, POOLS.json integrity, meta decks."""

from __future__ import annotations

import importlib.util
import json
import sys
from pathlib import Path

import pytest

_PY = Path(__file__).resolve().parents[1]
_REPO = _PY.parent

_mspec = importlib.util.spec_from_file_location("arena_matchup", _PY / "matchup.py")
assert _mspec and _mspec.loader
matchup = importlib.util.module_from_spec(_mspec)
sys.modules["arena_matchup"] = matchup
_mspec.loader.exec_module(matchup)

_sspec = importlib.util.spec_from_file_location("arena_sweep", _PY / "sweep.py")
assert _sspec and _sspec.loader
sweep = importlib.util.module_from_spec(_sspec)
sys.modules.setdefault("arena_sweep", sweep)
_sspec.loader.exec_module(sweep)

SIDECARS = frozenset({"POOLS", "meta-pool"})
REAL = [
    "abyss-p8rfn",
    "afnm-minatodao",
    "elf-neanisu2",
    "ramp-37772",
    "ramp-claywies",
    "royal-nattui",
    "rune-mach15",
]
SYNTHETIC = [
    "abyss-pool",
    "basic-forest",
    "basic-portal",
    "basic-rune",
    "dragon-pool",
    "forest-pool",
    "portal-pool",
    "rune-pool",
    "sword-pool",
]
PRO = [
    "pro-forest-lind",
    "pro-portal-lind",
    "pro-sword-maya",
]
S11 = [
    "s11-sword-enhance",
    "s11-rune-spell",
    "s11-haven-elana",
    "s11-abyss-vania",
    "s11-dragon-fennie",
    "s11-portal-puppet-artifact",
    "s11-forest-tempo",
    "s11-portal-puppet",
    "s11-portal-fusion",
    "s11-portal-cutthroat",
    "s11-haven-bunny",
    "s11-forest-alice",
    "s11-abyss-midrange",
    "s11-haven-amulet",
    "s11-forest-combo",
    "s11-abyss-snow",
    "s11-dragon-aggro",
    "s11-forest-evolve",
    "s11-sword-clue",
    "s11-sword-pirate",
    "s11-rune-test-subject",
    "s11-sword-rally",
    "s11-rune-earth",
    "s11-dragon-discard",
]
S11NEW = [
    "s11-dragon-fennie-1229",
    "s11bot-forest-tempo-0102",
    "s11bot-haven-bunny-0102",
    "s11bot-haven-verdilia-0102",
    "s11bot-haven-verdilia-1230",
    "s11bot-portal-puppet-artifact-0102",
    "s11bot-sword-midrange-1230",
]
S11BOT = [
    "s11bot-portal-puppet-artifact",
    "s11bot-abyss-midrange",
    "s11bot-portal-extinction",
    "s11bot-abyss-vania",
    "s11bot-abyss-vania-0102",
    "s11bot-abyss-vania-aggro",
    "s11bot-forest-tempo",
    "s11bot-haven-bunny",
    "s11bot-sword-midrange",
    "s11bot-haven-verdilia",
    "s11bot-sword-clue",
    "s11bot-rune-test-subject",
    "s11bot-dragon-aggro",
    "s11bot-rune-spell",
]
S11_LABELS = {
    "s11-sword-enhance": "Enhance Sword",
    "s11-rune-spell": "Spell Rune",
    "s11-haven-elana": "Elana Haven",
    "s11-abyss-vania": "Aggro Vania Abyss",
    "s11-dragon-fennie": "Fennie Dragon",
    "s11-dragon-fennie-1229": "Fennie Dragon",
    "s11-portal-puppet-artifact": "Puppet Artifact Portal",
    "s11-forest-tempo": "Tempo Forest",
    "s11-portal-puppet": "Puppet Portal",
    "s11-portal-fusion": "Fusion Portal",
    "s11-portal-cutthroat": "Cutthroat Portal",
    "s11-haven-bunny": "Bunny Haven",
    "s11-forest-alice": "Alice Forest",
    "s11-abyss-midrange": "Midrange Abyss",
    "s11-haven-amulet": "Amulet Haven",
    "s11-forest-combo": "Combo Forest",
    "s11-abyss-snow": "Snow Abyss",
    "s11-dragon-aggro": "Aggro Dragon",
    "s11-forest-evolve": "Evolve Forest",
    "s11-sword-clue": "Clue Sword",
    "s11-sword-pirate": "Pirate Sword",
    "s11-rune-test-subject": "Test Subject Rune",
    "s11-sword-rally": "Rally Sword",
    "s11-rune-earth": "Earth Rune",
    "s11-dragon-discard": "Discard Dragon",
}
S11BOT_LABELS = {
    "s11bot-portal-puppet-artifact": "Puppet Artifact Portal (bot)",
    "s11bot-portal-puppet-artifact-0102": "Puppet Artifact Portal (bot)",
    "s11bot-abyss-midrange": "Midrange Abyss (bot)",
    "s11bot-portal-extinction": "Extinction Puppet Portal (bot)",
    "s11bot-abyss-vania": "Vania Abyss (bot)",
    "s11bot-abyss-vania-0102": "Vania Abyss (bot, new)",
    "s11bot-abyss-vania-aggro": "Aggro Vania Abyss (bot)",
    "s11bot-forest-tempo": "Tempo Forest (bot)",
    "s11bot-forest-tempo-0102": "Tempo Forest (bot)",
    "s11bot-haven-bunny": "Bunny Haven (bot)",
    "s11bot-haven-bunny-0102": "Bunny Haven (bot)",
    "s11bot-sword-midrange": "Midrange Sword (bot)",
    "s11bot-sword-midrange-1230": "Midrange Sword (bot)",
    "s11bot-haven-verdilia": "Verdilia Haven (bot)",
    "s11bot-haven-verdilia-1230": "Verdilia Haven (bot)",
    "s11bot-haven-verdilia-0102": "Verdilia Haven (bot)",
    "s11bot-sword-clue": "Clue Sword (bot)",
    "s11bot-rune-test-subject": "Test Subject Rune (bot)",
    "s11bot-dragon-aggro": "Aggro Dragon (bot)",
    "s11bot-rune-spell": "Spell Rune (bot)",
}
WGP = [
    "wgp-forest-combo",
    "wgp-rune-test-subject",
    "wgp-haven-bunny",
    "wgp-dragon-ramp",
    "wgp-portal-fusion",
    "wgp-rune-dawnblossom",
    "wgp-abyss-midrange",
    "wgp-sword-pirate",
    "wgp-rune-earth",
    "wgp-forest-tempo",
    "wgp-portal-artifact",
    "wgp-rune-chimera",
    "wgp-portal-highlander",
    "wgp-rune-spell",
]


def _decks_dir() -> Path:
    return _REPO / "oracle" / "decks"


def _pools() -> dict:
    return json.loads((_decks_dir() / "POOLS.json").read_text(encoding="utf-8"))


def _on_disk_stems() -> list[str]:
    return [
        p.stem
        for p in sorted(_decks_dir().glob("*.json"))
        if p.stem not in SIDECARS
    ]


def test_pools_json_every_stem_has_a_file() -> None:
    pools = _pools()
    assert set(pools) >= {
        "meta",
        "real",
        "synthetic",
        "pro",
        "wgp",
        "s11",
        "s11new",
        "s11bot",
        "all",
    }
    decks_dir = _decks_dir()
    for name, stems in pools.items():
        assert stems, f"pool {name} is empty"
        for stem in stems:
            path = decks_dir / f"{stem}.json"
            assert path.is_file(), f"pool {name}: missing {path.name}"


def test_pools_json_named_sets() -> None:
    pools = _pools()
    assert pools["real"] == REAL
    assert pools["synthetic"] == SYNTHETIC
    assert pools["pro"] == PRO
    assert pools["wgp"] == WGP
    assert pools["s11"] == S11
    assert pools["s11new"] == S11NEW
    assert pools["s11bot"] == S11BOT
    assert len(pools["all"]) == 32
    assert set(pools["all"]) == set(pools["meta"]) | set(REAL) | set(SYNTHETIC)
    assert set(S11).isdisjoint(pools["all"])
    assert set(S11NEW).isdisjoint(pools["all"])
    assert set(S11BOT).isdisjoint(pools["all"])
    assert set(pools["all"]) | set(pools["pro"]) | set(pools["wgp"]) | set(pools["s11"]) | set(
        pools["s11new"]
    ) | set(pools["s11bot"]) == set(_on_disk_stems())
    assert all(s.startswith("meta-") for s in pools["meta"])
    assert all(s.startswith("pro-") for s in pools["pro"])
    assert all(s.startswith("wgp-") for s in pools["wgp"])
    assert all(s.startswith("s11-") for s in pools["s11"])
    assert all(s.startswith("s11-") or s.startswith("s11bot-") for s in pools["s11new"])
    assert all(s.startswith("s11bot-") for s in pools["s11bot"])


def test_pool_resolution_default_is_meta() -> None:
    args = matchup.parse_args([])
    assert args.pool == "meta"
    assert args.decks is None
    name, decks = matchup.resolve_selected_decks(_decks_dir(), args.pool, args.decks)
    assert name == "meta"
    assert list(decks) == _pools()["meta"]


def test_pool_resolution_named() -> None:
    name, decks = matchup.resolve_selected_decks(_decks_dir(), "real", None)
    assert name == "real"
    assert list(decks) == REAL
    name, decks = matchup.resolve_selected_decks(_decks_dir(), "synthetic", None)
    assert name == "synthetic"
    assert list(decks) == SYNTHETIC
    name, decks = matchup.resolve_selected_decks(_decks_dir(), "pro", None)
    assert name == "pro"
    assert list(decks) == PRO
    name, decks = matchup.resolve_selected_decks(_decks_dir(), "wgp", None)
    assert name == "wgp"
    assert set(decks) == set(WGP)
    name, decks = matchup.resolve_selected_decks(_decks_dir(), "s11", None)
    assert name == "s11"
    assert set(decks) == set(S11)
    name, decks = matchup.resolve_selected_decks(_decks_dir(), "s11new", None)
    assert name == "s11new"
    assert list(decks) == S11NEW
    name, decks = matchup.resolve_selected_decks(_decks_dir(), "s11bot", None)
    assert name == "s11bot"
    assert set(decks) == set(S11BOT)
    stem_name, stems = matchup.resolve_deck_stems(_decks_dir(), "s11bot", None)
    assert stem_name == "s11bot"
    assert list(stems) == S11BOT
    stem_name, stems = matchup.resolve_deck_stems(_decks_dir(), "s11", None)
    assert stem_name == "s11"
    assert list(stems) == S11
    stem_name, stems = matchup.resolve_deck_stems(_decks_dir(), "wgp", None)
    assert stem_name == "wgp"
    assert list(stems) == WGP
    name, decks = matchup.resolve_selected_decks(_decks_dir(), "all", None)
    assert name == "all"
    assert set(decks) == set(_pools()["all"])


def test_pool_unknown() -> None:
    with pytest.raises(SystemExit) as exc:
        matchup.resolve_deck_stems(_decks_dir(), "no-such-pool", None)
    assert "no-such-pool" in str(exc.value)


def test_pool_and_decks_conflict_matchup() -> None:
    with pytest.raises(SystemExit) as exc:
        matchup.parse_args(["--pool", "meta", "--decks", "basic-forest"])
    assert "--pool" in str(exc.value)
    assert "--decks" in str(exc.value)


def test_pool_and_decks_conflict_sweep() -> None:
    with pytest.raises(SystemExit) as exc:
        sweep.parse_args(
            [
                "--tag",
                "t",
                "--candidates",
                "h0",
                "--pool",
                "meta",
                "--decks",
                "basic-forest",
            ]
        )
    assert "--pool" in str(exc.value)
    assert "--decks" in str(exc.value)


def test_sweep_default_pool_is_meta() -> None:
    args = sweep.parse_args(["--tag", "t", "--candidates", "h0"])
    assert args.pool == "meta"
    assert args.decks is None
    pool_name, decks = sweep.load_sweep_decks(_REPO, args.decks, args.pool)
    assert pool_name == "meta"
    assert list(decks) == _pools()["meta"]


def test_sweep_explicit_decks_skips_default_pool() -> None:
    args = sweep.parse_args(
        ["--tag", "t", "--candidates", "h0", "--decks", "basic-forest", "basic-rune"]
    )
    assert args.pool is None
    pool_name, decks = sweep.load_sweep_decks(_REPO, args.decks, args.pool)
    assert pool_name == "--decks"
    assert list(decks) == ["basic-forest", "basic-rune"]


def test_sweep_smoke_still_two_basic_decks() -> None:
    args = sweep.parse_args(["--tag", "t", "--candidates", "h0", "--smoke"])
    assert args.decks == ["basic-forest", "basic-rune"]
    assert args.pool is None


def test_matchup_sizing_block() -> None:
    block = matchup.format_matchup_sizing("meta", ["a", "b"], 200)
    assert "pool: meta" in block
    assert "decks: 2 (a, b)" in block
    assert "pairs: 4 (2 x 2, mirrors included)" in block
    assert "200 games/pair x 4 =   800" in block


def test_sweep_sizing_prints_pool() -> None:
    args = sweep.parse_args(["--tag", "t", "--candidates", "h0", "--allow-small"])
    pool_name, decks = sweep.load_sweep_decks(_REPO, None, "real")
    sizing = sweep.compute_sizing(args, len(decks), list(decks), pool_name)
    block = sweep.format_sizing_block(sizing)
    assert "pool: real" in block
    assert sizing.n_decks == 7
    assert sizing.pairs == 49


def test_meta_decks_sum_40_and_resolve_under_cards() -> None:
    files = {
        p.stem
        for p in (_REPO / "cards").rglob("*.json")
        if "official" not in p.parts
    }
    meta = sorted(_decks_dir().glob("meta-*.json"))
    meta = [p for p in meta if p.stem != "meta-pool"]
    assert meta, "no meta-*.json decks"
    for path in meta:
        raw = json.loads(path.read_text(encoding="utf-8"))
        assert isinstance(raw, dict), path.name
        total = 0
        for cid, n in raw.items():
            assert cid in files, f"{path.name}: {cid} has no file under cards/"
            total += int(n)
        assert total == 40, f"{path.name} sums to {total}"


def test_existing_sixteen_still_on_disk() -> None:
    for stem in REAL + SYNTHETIC:
        assert (_decks_dir() / f"{stem}.json").is_file()


def test_pro_decks_sum_40_and_resolve_under_cards() -> None:
    files = {
        p.stem
        for p in (_REPO / "cards").rglob("*.json")
        if "official" not in p.parts
    }
    decks_dir = _decks_dir()
    for stem in PRO:
        path = decks_dir / f"{stem}.json"
        raw = json.loads(path.read_text(encoding="utf-8"))
        assert isinstance(raw, dict), path.name
        total = 0
        for cid, n in raw.items():
            assert cid in files, f"{path.name}: {cid} has no file under cards/"
            total += int(n)
        assert total == 40, f"{path.name} sums to {total}"


def test_gen_ui_catalog_skips_sidecar_stems() -> None:
    """Deck menu copies oracle JSON except sidecars `py/meta_decks.py` knows."""
    src = (_REPO / "tools" / "gen-ui-catalog.mjs").read_text(encoding="utf-8")
    assert "SIDECAR_STEMS" in src
    for stem in SIDECARS:
        assert f'"{stem}"' in src
    decks_dir = _decks_dir()
    stems = [
        p.stem
        for p in sorted(decks_dir.glob("*.json"))
        if p.stem not in SIDECARS
    ]
    assert "POOLS" not in stems
    assert "meta-pool" not in stems
    assert "abyss-pool" in stems
    assert "pro-forest-lind" in stems
    assert "wgp-forest-combo" in stems
    assert set(stems) == set(_on_disk_stems())


def test_pro_decks_load_ready_in_engine(db) -> None:
    import arena

    from tests.conftest import load_deck

    decks_dir = _decks_dir()
    loaded = [load_deck(decks_dir / f"{stem}.json") for stem in PRO]
    assert len(loaded) == 3
    for deck in loaded:
        arena.deck_fingerprint(deck)
    g = arena.Game(db, 42, loaded[0], loaded[1], first="a")
    full = g.full()
    for side in ("a", "b"):
        p = full["players"][side]
        n = len(p["deck"]) + len(p["hand"])
        assert n == 40, f"side {side}: {n} cards in deck+hand"


def _catalog() -> dict:
    raw = json.loads((_REPO / "cards" / "official" / "catalog.json").read_text(encoding="utf-8"))
    return {
        cid: rec
        for cid, rec in raw.items()
        if isinstance(rec, dict) and rec.get("id")
    }


def _authored_card_ids() -> set[str]:
    return {
        p.stem
        for p in (_REPO / "cards").rglob("*.json")
        if "official" not in p.parts
    }


def test_wgp_decks_sum_40_rotation_legal_and_supported() -> None:
    from collections import Counter

    catalog = _catalog()
    files = _authored_card_ids()
    decks_dir = _decks_dir()
    for stem in WGP:
        path = decks_dir / f"{stem}.json"
        raw = json.loads(path.read_text(encoding="utf-8"))
        assert isinstance(raw, dict), path.name
        assert "10131320" not in raw, f"{path.name} must use reprint Stormy Blast 10831310"
        names: Counter[str] = Counter()
        classes: set[str] = set()
        total = 0
        for cid, n in raw.items():
            count = int(n)
            assert count > 0, f"{path.name}: {cid} count {count}"
            rec = catalog.get(cid)
            assert rec is not None, f"{path.name}: {cid} missing from committed catalogue"
            if stem == "wgp-haven-bunny":
                assert rec.get("rotation"), (
                    f"{path.name}: {cid} {rec.get('name')} is not Rotation-legal"
                )
            assert cid in files, f"{path.name}: {cid} has no file under cards/"
            names[str(rec.get("name") or cid)] += count
            classes.add(str(rec.get("class") or ""))
            total += count
        assert total == 40, f"{path.name} sums to {total}"
        over = {name: n for name, n in names.items() if n > 3}
        assert not over, f"{path.name} exceeds 3 copies of a name: {over}"
        non_neutral = {c for c in classes if c not in ("", "neutral")}
        assert len(non_neutral) == 1, f"{path.name} classes {classes}"


def test_wgp_decks_load_ready_in_engine(db) -> None:
    import arena

    from tests.conftest import load_deck

    decks_dir = _decks_dir()
    loaded = [load_deck(decks_dir / f"{stem}.json") for stem in WGP]
    assert len(loaded) == 14
    for deck in loaded:
        arena.deck_fingerprint(deck)
    g = arena.Game(db, 42, loaded[0], loaded[1], first="a")
    full = g.full()
    for side in ("a", "b"):
        p = full["players"][side]
        n = len(p["deck"]) + len(p["hand"])
        assert n == 40, f"side {side}: {n} cards in deck+hand"


def test_s11_decks_sum_40_rotation_legal_at_most_three() -> None:
    from collections import Counter

    catalog = _catalog()
    files = _authored_card_ids()
    decks_dir = _decks_dir()
    for stem in S11:
        path = decks_dir / f"{stem}.json"
        raw = json.loads(path.read_text(encoding="utf-8"))
        assert isinstance(raw, dict), path.name
        assert list(raw) == sorted(raw), f"{path.name} keys must be sorted by id"
        names: Counter[str] = Counter()
        total = 0
        for cid, n in raw.items():
            count = int(n)
            assert 1 <= count <= 3, f"{path.name}: {cid} count {count}"
            rec = catalog.get(cid)
            assert rec is not None, f"{path.name}: {cid} missing from committed catalogue"
            assert rec.get("rotation"), f"{path.name}: {cid} {rec.get('name')} is not Rotation-legal"
            assert cid in files, f"{path.name}: {cid} has no file under cards/"
            names[str(rec.get("name") or cid)] += count
            total += count
        assert total == 40, f"{path.name} sums to {total}"
        over = {name: n for name, n in names.items() if n > 3}
        assert not over, f"{path.name} exceeds 3 copies of a name: {over}"


def test_s11_decks_load_ready_in_engine(db) -> None:
    import arena

    from tests.conftest import load_deck

    decks_dir = _decks_dir()
    loaded = [load_deck(decks_dir / f"{stem}.json") for stem in S11]
    assert len(loaded) == 24
    for i, deck in enumerate(loaded):
        arena.deck_fingerprint(deck)
        opp = loaded[(i + 1) % len(loaded)]
        g = arena.Game(db, 11_000 + i, deck, opp, first="a")
        full = g.full()
        for side in ("a", "b"):
            p = full["players"][side]
            n = len(p["deck"]) + len(p["hand"])
            assert n == 40, f"{S11[i]} side {side}: {n} cards in deck+hand"


def test_s11bot_decks_sum_40_rotation_legal_at_most_three() -> None:
    from collections import Counter

    catalog = _catalog()
    files = _authored_card_ids()
    decks_dir = _decks_dir()
    for stem in S11BOT:
        path = decks_dir / f"{stem}.json"
        raw = json.loads(path.read_text(encoding="utf-8"))
        assert isinstance(raw, dict), path.name
        assert list(raw) == sorted(raw), f"{path.name} keys must be sorted by id"
        names: Counter[str] = Counter()
        classes: set[str] = set()
        total = 0
        for cid, n in raw.items():
            count = int(n)
            assert 1 <= count <= 3, f"{path.name}: {cid} count {count}"
            rec = catalog.get(cid)
            assert rec is not None, f"{path.name}: {cid} missing from committed catalogue"
            assert rec.get("rotation"), f"{path.name}: {cid} {rec.get('name')} is not Rotation-legal"
            assert cid in files, f"{path.name}: {cid} has no file under cards/"
            names[str(rec.get("name") or cid)] += count
            classes.add(str(rec.get("class") or ""))
            total += count
        assert total == 40, f"{path.name} sums to {total}"
        over = {name: n for name, n in names.items() if n > 3}
        assert not over, f"{path.name} exceeds 3 copies of a name: {over}"
        non_neutral = {c for c in classes if c not in ("", "neutral")}
        assert len(non_neutral) == 1, f"{path.name} classes {classes}"


def test_s11bot_decks_load_ready_in_engine(db) -> None:
    import arena

    from tests.conftest import load_deck

    decks_dir = _decks_dir()
    loaded = [load_deck(decks_dir / f"{stem}.json") for stem in S11BOT]
    assert len(loaded) == 14
    for i, deck in enumerate(loaded):
        arena.deck_fingerprint(deck)
        opp = loaded[(i + 1) % len(loaded)]
        g = arena.Game(db, 12_000 + i, deck, opp, first="a")
        full = g.full()
        for side in ("a", "b"):
            p = full["players"][side]
            n = len(p["deck"]) + len(p["hand"])
            assert n == 40, f"{S11BOT[i]} side {side}: {n} cards in deck+hand"


def test_s11new_decks_sum_40_rotation_legal_at_most_three() -> None:
    from collections import Counter

    catalog = _catalog()
    files = _authored_card_ids()
    decks_dir = _decks_dir()
    for stem in S11NEW:
        path = decks_dir / f"{stem}.json"
        raw = json.loads(path.read_text(encoding="utf-8"))
        assert isinstance(raw, dict), path.name
        assert list(raw) == sorted(raw), f"{path.name} keys must be sorted by id"
        names: Counter[str] = Counter()
        classes: set[str] = set()
        total = 0
        for cid, n in raw.items():
            count = int(n)
            assert 1 <= count <= 3, f"{path.name}: {cid} count {count}"
            rec = catalog.get(cid)
            assert rec is not None, f"{path.name}: {cid} missing from committed catalogue"
            assert rec.get("rotation"), f"{path.name}: {cid} {rec.get('name')} is not Rotation-legal"
            assert cid in files, f"{path.name}: {cid} has no file under cards/"
            names[str(rec.get("name") or cid)] += count
            classes.add(str(rec.get("class") or ""))
            total += count
        assert total == 40, f"{path.name} sums to {total}"
        over = {name: n for name, n in names.items() if n > 3}
        assert not over, f"{path.name} exceeds 3 copies of a name: {over}"
        non_neutral = {c for c in classes if c not in ("", "neutral")}
        assert len(non_neutral) == 1, f"{path.name} classes {classes}"


def test_s11new_decks_load_ready_in_engine(db) -> None:
    import arena

    from tests.conftest import load_deck

    decks_dir = _decks_dir()
    loaded = [load_deck(decks_dir / f"{stem}.json") for stem in S11NEW]
    assert len(loaded) == 7
    for i, deck in enumerate(loaded):
        arena.deck_fingerprint(deck)
        opp = load_deck(decks_dir / "s11-sword-enhance.json")
        g = arena.Game(db, 13_000 + i, deck, opp, first="a")
        full = g.full()
        for side in ("a", "b"):
            p = full["players"][side]
            n = len(p["deck"]) + len(p["hand"])
            assert n == 40, f"{S11NEW[i]} side {side}: {n} cards in deck+hand"


def test_ui_menu_stems_are_rotation_legal_s11_then_s11bot_then_wgp() -> None:
    """Menu rule: Rotation-legal lists only; s11, then s11bot, then wgp, then the rest."""
    catalog = _catalog()
    legal: list[str] = []
    for stem in _on_disk_stems():
        raw = json.loads((_decks_dir() / f"{stem}.json").read_text(encoding="utf-8"))
        if raw and all((catalog.get(cid) or {}).get("rotation") for cid in raw):
            legal.append(stem)
    s11_legal = [s for s in S11 if s in legal]
    s11bot_legal = [s for s in S11BOT if s in legal]
    wgp_legal = [s for s in WGP if s in legal]
    rest = sorted(
        s for s in legal if s not in S11 and s not in S11NEW and s not in S11BOT and s not in WGP
    )
    assert s11_legal == S11
    assert s11bot_legal == S11BOT
    assert [s for s in S11NEW if s in legal] == S11NEW
    assert wgp_legal == ["wgp-haven-bunny"]
    assert rest == [
        "basic-forest",
        "basic-portal",
        "basic-rune",
        "meta-dragon-aggro",
    ]
    assert set(legal) == {*S11, *S11NEW, *S11BOT, "wgp-haven-bunny", *rest}
    src = (_REPO / "tools" / "deck-menu.mjs").read_text(encoding="utf-8")
    assert "deckIsRotationLegal" in src
    assert "rec.rotation" in src
    assert "s11Order" in src
    assert "s11botOrder" in src
    assert "S11_NEWER" in src
    assert '"s11-dragon-fennie": "s11-dragon-fennie-1229"' in src
    assert '"s11bot-haven-verdilia": "s11bot-haven-verdilia-0102"' in src
    assert '"s11bot-haven-verdilia-1230": "s11bot-haven-verdilia-0102"' in src
    assert '"s11bot-portal-puppet-artifact": "s11bot-portal-puppet-artifact-0102"' in src
    assert '"s11bot-forest-tempo": "s11bot-forest-tempo-0102"' in src
    assert '"s11bot-haven-bunny": "s11bot-haven-bunny-0102"' in src
    assert '"s11bot-sword-midrange": "s11bot-sword-midrange-1230"' in src
    assert "s11-portal-fusion-1229" not in src
    for stem, label in S11_LABELS.items():
        assert f'"{stem}": "{label}"' in src, f"menu label for {stem}"
    for stem, label in S11BOT_LABELS.items():
        assert f'"{stem}": "{label}"' in src, f"menu label for {stem}"
    gen = (_REPO / "tools" / "gen-ui-catalog.mjs").read_text(encoding="utf-8")
    assert "buildMenuEntries" in gen
    assert "deck-menu.mjs" in gen


def test_wgp_ordered_pairs_one_seeded_random_game(db) -> None:
    """One random game for each of the 14 × 14 ordered pairs; no panic."""
    import arena

    from tests.conftest import load_deck

    decks_dir = _decks_dir()
    loaded = {stem: load_deck(decks_dir / f"{stem}.json") for stem in WGP}
    for i, a in enumerate(WGP):
        for j, b in enumerate(WGP):
            seed = 10_000 + i * len(WGP) + j
            r = arena.play_random(db, seed, loaded[a], loaded[b], first="a")
            assert r["winner"] in ("a", "b", None), f"{a} vs {b} seed={seed}: {r}"
            assert r["actions"] >= 0, f"{a} vs {b} seed={seed}: {r}"

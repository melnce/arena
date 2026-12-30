"""Crystal Rune probe: card ids, overflow, encoding, makers-then-Calge."""

from __future__ import annotations

import importlib.util
import json
import sys
from pathlib import Path

import pytest

pytest.importorskip("arena")

ROOT = Path(__file__).resolve().parents[2]
CARDS = ROOT / "cards"
DECKS = ROOT / "oracle" / "decks"
_PROBE = ROOT / "tools" / "research" / "crystal_probe"
_PY = ROOT / "py"

CALGE = "10634120"
SHYMM = "10634110"
CRYSTALSPAWN = "10631110"
ADVENT = "10631310"
BEWITCHING = "10633310"
WORLD_OF_GAMES = "10503210"
DEPTHS = "90034330"
FAITH = "faith:10634120"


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
    return _load("crystal_common", _PROBE / "common.py")


@pytest.fixture(scope="module")
def count_mod(common_mod):
    return _load("crystal_count", _PROBE / "count.py")


def _deck(stem: str) -> dict[str, int]:
    raw = json.loads((DECKS / f"{stem}.json").read_text(encoding="utf-8"))
    return {str(k): int(v) for k, v in raw.items()}


def _keep_all(legal):
    for a in legal:
        swap = (a.get("mulligan") or {}).get("swap")
        if isinstance(swap, list) and not any(swap):
            return a
    raise AssertionError("no keep-all mulligan")


def crystal_at_turn(
    db,
    *,
    turn: int,
    hand_a: list[str],
    seed: int = 1,
    first: str = "a",
    hand_b: list[str] | None = None,
    wait_seat: str | None = None,
):
    import arena

    crystal = _deck("meta-rune-crystal")
    hand_b = list(hand_b) if hand_b is not None else [WORLD_OF_GAMES, ADVENT, CRYSTALSPAWN, SHYMM]
    game = arena.Game(
        db,
        seed,
        crystal,
        crystal,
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


def _play(game, card: str):
    act = next(
        (
            a
            for a in game.legal()
            if isinstance(a, dict) and (a.get("play") or {}).get("card") == card
        ),
        None,
    )
    assert act is not None, f"{card} not playable; legal={[list(a)[0] for a in game.legal()]}"
    events = game.apply(act)
    while str(game.phase) == "choice" and not game.terminal:
        game.apply(game.legal()[0])
    return events


def test_card_ids_match_files(common_mod) -> None:
    def load(cid: str) -> dict:
        hits = list(CARDS.rglob(f"{cid}.json"))
        assert hits, cid
        return json.loads(hits[0].read_text(encoding="utf-8"))

    calge = load(CALGE)
    assert calge["name"] == "Calge-Danthla, Eld Crystals"
    assert calge["cost"] == 10
    assert "reduce the cost of this card by 1" in calge["text"]
    assert "Depths of the Eld Crystals" in calge["text"]
    shymm = load(SHYMM)
    assert shymm["name"] == "Shymm, Love Bewitched"
    assert "Super-Evolve: Gain Crest" in shymm["text"]
    depths = load(DEPTHS)
    assert depths["cost"] == 6
    faith = json.loads((CARDS / "crests" / "faith-10634120.json").read_text())
    assert faith["id"] == FAITH
    assert faith["faith"] is True
    crest = json.loads((CARDS / "crests" / "crest-10634110.json").read_text())
    assert "allied Crystalspawn attacks" in crest["text"]
    assert common_mod.CALGE == CALGE
    assert common_mod.FIELD_SIZE == 5


def test_starting_faith_crest_and_board_overflow(db, common_mod) -> None:
    """Faith is granted at game start; extra summons on a full board are dropped."""
    game = crystal_at_turn(
        db,
        turn=5,
        hand_a=[SHYMM, SHYMM, ADVENT, CRYSTALSPAWN],
        seed=3,
    )
    full0 = game.full()
    crests = [c.get("id") for c in full0["players"]["a"]["crests"]]
    assert FAITH in crests
    assert int(full0["players"]["a"]["faith"]) == 0

    # Turn 5, 5 PP: first Shymm (3) → Shymm + 2 Crystalspawn = 3 bodies.
    events = _play(game, SHYMM)
    spawns = common_mod.summon_events(events, seat="a", card=CRYSTALSPAWN)
    assert len(spawns) == 2
    assert common_mod.field_count(game.full(), "a") == 3

    def _end(g):
        end = next(a for a in g.legal() if "end_turn" in a)
        g.apply(end)

    _end(game)
    _end(game)
    assert int(game.turn) == 6 and str(game.active) == "a"
    # Second Shymm: 4th body + 2 wanted, 1 slot → 1 lost.
    events = _play(game, SHYMM)
    spawns = common_mod.summon_events(events, seat="a", card=CRYSTALSPAWN)
    field = common_mod.field_count(game.full(), "a")
    assert field == 5
    assert len(spawns) == 1
    assert 2 - len(spawns) == 1


def test_calge_cost_drops_on_spawn_and_encode_sees_it(db, common_mod, count_mod) -> None:
    game = crystal_at_turn(
        db,
        turn=5,
        hand_a=[CALGE, ADVENT, CRYSTALSPAWN, SHYMM],
        seed=5,
    )
    full = game.full()
    calges = common_mod.in_hand(full, "a", CALGE)
    assert calges
    assert int(calges[0]["cost"]) == 10
    _play(game, ADVENT)
    full = game.full()
    calges = common_mod.in_hand(full, "a", CALGE)
    assert int(calges[0]["cost"]) == 8
    assert int(full["players"]["a"]["faith"]) == 2

    enc = game.encode("a", 3)
    feats = enc["features"]
    ids = enc["ids"]
    assert abs(float(feats[common_mod.ENC_FAITH]) - 2.0) < 1e-6
    hand_ids = [int(x) for x in ids[0:9]]
    slot = hand_ids.index(int(CALGE))
    costs = [float(x) for x in feats[common_mod.ENC_OWN_HAND_COST : common_mod.ENC_OWN_HAND_COST + 9]]
    assert abs(costs[slot] - 8.0) < 1e-6
    assert float(feats[common_mod.ENC_OWN_HAND_COST_REDUCTION]) >= 2.0
    crest_ids = [int(x) for x in ids[common_mod.IDS_OWN_CRESTS : common_mod.IDS_OWN_CRESTS + 5]]
    assert 10634120 in crest_ids

    notes = count_mod.encode_notes(db)
    assert notes["sees_faith"]
    assert notes["sees_calge_cost"]


def test_makers_then_calge_line_advent(db, common_mod) -> None:
    game = crystal_at_turn(
        db,
        turn=10,
        hand_a=[CALGE, ADVENT, SHYMM, CRYSTALSPAWN],
        seed=9,
    )
    full = game.full()
    line = common_mod.makers_then_calge_line(full, "a")
    assert line["already_affordable"] is True
    assert line["start_cost"] == 10
    assert line["possible"] is True
    assert line["best"]["played_makers"] >= 1
    assert line["best"]["final_cost"] < 10


def test_follower_unplayable_on_full_board(db, common_mod) -> None:
    game = crystal_at_turn(
        db,
        turn=5,
        hand_a=[SHYMM, SHYMM, WORLD_OF_GAMES, CRYSTALSPAWN],
        seed=11,
    )
    _play(game, SHYMM)
    # Fill remaining two slots with Crystalspawn / WoG / second Shymm as PP allows.
    for card in (CRYSTALSPAWN, WORLD_OF_GAMES, SHYMM):
        act = next(
            (
                a
                for a in game.legal()
                if isinstance(a, dict) and (a.get("play") or {}).get("card") == card
            ),
            None,
        )
        if act is None:
            continue
        game.apply(act)
        while str(game.phase) == "choice":
            game.apply(game.legal()[0])
        if common_mod.field_count(game.full(), "a") >= 5:
            break
    if common_mod.field_count(game.full(), "a") < 5:
        pytest.skip("could not fill the board with this seed")
    follower_plays = [
        a
        for a in game.legal()
        if isinstance(a, dict)
        and (a.get("play") or {}).get("card") in {SHYMM, CRYSTALSPAWN, CALGE}
    ]
    assert follower_plays == []


def test_count_cli_defaults(count_mod) -> None:
    args = count_mod.parse_args([])
    assert args.archive == []
    assert str(args.cards).endswith("cards")


def test_depths_hold_exceptions(count_mod) -> None:
    """Hold unless danger, spare copy, stacked/late, or last chance."""
    lone_early = {
        "faith": 8,
        "hp": 20,
        "opp_hp": 18,
        "opp_board_atk": 4,
        "deck": 20,
        "turn": 7,
        "spare_copy": False,
        "board_lethal": False,
        "z_lethal": False,
        "y_save": True,
    }
    flags = count_mod._exceptions(lone_early, t=16, n=10, margin=3, deck_few=8)
    assert flags["release"] is False
    assert flags["a_danger"] is False
    assert flags["b_spare"] is False

    danger = dict(lone_early, hp=6, opp_board_atk=8, board_lethal=True)
    flags = count_mod._exceptions(danger, t=16, n=10, margin=3, deck_few=8)
    assert flags["a_danger"] is True
    assert flags["d_last"] is True
    assert flags["release"] is True

    spare = dict(lone_early, spare_copy=True)
    assert count_mod._exceptions(spare, t=16, n=10, margin=3, deck_few=8)["b_spare"]

    stacked = dict(lone_early, faith=16)
    assert count_mod._exceptions(stacked, t=16, n=10, margin=3, deck_few=8)["c_value"]

    win_now = dict(lone_early, opp_hp=5, own_face_atk=0)
    flags = count_mod._exceptions(win_now, t=16, n=10, margin=3, deck_few=8)
    assert flags["e_win"] is True
    assert flags["release"] is True

    already_dead_to_attacks = dict(lone_early, opp_hp=5, own_face_atk=8, faith=8)
    flags = count_mod._exceptions(
        already_dead_to_attacks, t=16, n=10, margin=3, deck_few=8
    )
    assert flags["e_win"] is False


def test_random_split_z_is_binomial_one_third(common_mod) -> None:
    """Each faith point independently lands on Z with probability 1/3."""
    assert abs(common_mod.p_z_at_least(3, 3) - 1 / 27) < 1e-9
    assert abs(common_mod.p_z_at_least(3, 1) - 19 / 27) < 1e-9
    assert common_mod.p_z_at_least(8, 9) == 0.0
    assert common_mod.p_z_at_least(8, 0) == 1.0


def test_analyze_depths_hold_defaults_and_flip(count_mod) -> None:
    plays = [
        {
            "faith": 12,
            "hp": 18,
            "opp_hp": 16,
            "opp_board_atk": 3,
            "deck": 20,
            "turn": 8,
            "spare_copy": False,
            "board_lethal": False,
        }
    ]
    # Board lethal, Y would save; Depths was legal.
    losses = [
        {
            "faith": 10,
            "hp": 6,
            "opp_hp": 18,
            "opp_board_atk": 9,
            "deck": 18,
            "turn": 8,
            "spare_copy": False,
            "board_lethal": True,
            "playable": True,
        }
    ]
    hold = count_mod.analyze_depths_hold(plays, losses)
    assert hold["params"] == {"T": 16, "N": 10, "margin": 3, "deck_few": 8}
    assert hold["plays"]["held"] == 1
    assert hold["lost_y_or_z_could_flip"] == 1
    assert hold["lost_flip_and_release"] == 1
    assert hold["lost_y_flip"] == 1


def test_can_make_another_depths_and_board_atk(db, common_mod) -> None:
    game = crystal_at_turn(
        db,
        turn=5,
        hand_a=[CALGE, ADVENT, SHYMM, CRYSTALSPAWN],
        seed=5,
    )
    full = game.full()
    assert common_mod.can_make_another_depths(full, "a") is True
    assert common_mod.evolve_point_left(full, "a") is True
    snap = common_mod.depths_snapshot(full, "a")
    assert snap["faith"] >= 0
    assert snap["hp"] == 20
    assert "opp_board_atk" in snap
    assert snap["depths_in_hand"] == 0
    atk = common_mod.board_attack(full, "b")
    assert atk >= 0

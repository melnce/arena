#!/usr/bin/env python3
"""Shared helpers for Crystal Rune replay counting."""

from __future__ import annotations

import gzip
import json
import math
import sys
from pathlib import Path
from typing import Any, Iterator

_HERE = Path(__file__).resolve().parent
ROOT = _HERE.parents[2]
_PY = ROOT / "py"
_RF = ROOT / "tools" / "research" / "reply_fidelity"
for _p in (_HERE, _PY, _RF):
    if str(_p) not in sys.path:
        sys.path.insert(0, str(_p))

from games import _game, _strip_meta  # noqa: E402
from matchup import load_deck_files  # noqa: E402

# Crystal package (card files under cards/).
CALGE = "10634120"
SHYMM = "10634110"
CRYSTALSPAWN = "10631110"
ADVENT = "10631310"
BEWITCHING = "10633310"
REAVED = "10632310"
DEPTHS = "90034330"
WORLD_OF_GAMES = "10503210"
AMETHYST_NAPTIME = "10833310"
ARA = "10534120"
FORESIGHT = "10031310"
WILLS_UNITED = "10803310"
STORMY_BLAST = "10831310"
SAMMY_MARIE = "10832110"
TICO = "10833110"
TETRA_LADICA = "10834110"

FAITH_CALGE = "faith:10634120"
CREST_SHYMM = "crest:10634110"

CRYSTAL = "meta-rune-crystal"
FIELD_SIZE = 5
HAND_LIMIT = 9
PRINTED_CALGE_COST = 10
PRINTED_DEPTHS_COST = 6

# Leaf v3 layout (engine/src/encode.rs).
ENC_ME_SCALARS = 41
ENC_FAITH = ENC_ME_SCALARS + 11  # p.faith
ENC_CREST_FAITH0 = ENC_ME_SCALARS + 23
ENC_OWN_HAND_COST = 99
ENC_IDS_OWN_HAND = 0
LEN_V1 = 353 + 2 * 96  # 545
ENC_OWN_HAND_COST_REDUCTION = LEN_V1 + 17
IDS_LEN = 9 + 2 * 96 + 2 * 5 + 9  # 220
IDS_OWN_CRESTS = IDS_LEN  # 220
CREST_CAP = 5

MAKER_IDS = frozenset({CRYSTALSPAWN, ADVENT, BEWITCHING, SHYMM, CALGE, DEPTHS})
SPAWN_SOURCE_IDS = frozenset({ADVENT, BEWITCHING, SHYMM, CALGE, DEPTHS})

ACTION_META = frozenset({"value", "bot_value", "ply", "ms", "backend"})


def dumps(obj: Any) -> str:
    return json.dumps(obj, separators=(",", ":"), sort_keys=True)


def action_kind(step: dict[str, Any]) -> str:
    for key in (
        "play",
        "attack",
        "evolve",
        "choose",
        "end_turn",
        "engage",
        "fuse",
        "bonus_pp",
        "confirm",
        "mulligan",
    ):
        if key in step:
            return key
    return "other"


def action_player(step: dict[str, Any]) -> str | None:
    if "reseed" in step:
        return None
    for key in (
        "mulligan",
        "play",
        "attack",
        "evolve",
        "engage",
        "fuse",
        "bonus_pp",
        "choose",
        "confirm",
        "end_turn",
    ):
        inner = step.get(key)
        if isinstance(inner, dict) and inner.get("player") in ("a", "b"):
            return str(inner["player"])
    return None


def card_of(step: dict[str, Any] | None) -> str | None:
    if not isinstance(step, dict):
        return None
    if "play" in step:
        card = (step.get("play") or {}).get("card")
        return str(card) if card else None
    if "choose" in step:
        opt = (step.get("choose") or {}).get("option")
        if isinstance(opt, dict) and opt.get("card"):
            return str(opt["card"])
    return None


def acting_of(game: Any) -> str:
    legal = game.legal()
    if legal:
        who = action_player(legal[0])
        if who:
            return who
    return str(game.active)


def load_card_names(cards_root: Path | None = None) -> dict[str, str]:
    root = cards_root or (ROOT / "cards")
    names: dict[str, str] = {}
    if not root.is_dir():
        return names
    for path in root.rglob("*.json"):
        if "official" in path.parts:
            continue
        try:
            data = json.loads(path.read_text(encoding="utf-8"))
        except (OSError, json.JSONDecodeError):
            continue
        if not isinstance(data, dict):
            continue
        name = data.get("name")
        if not isinstance(name, str) or not name:
            continue
        cid = str(data.get("id") or path.stem)
        names[cid] = name
    return names


def new_game(db: Any, rec: dict[str, Any]) -> Any:
    import arena

    if rec.get("actions_mode") == "indices":
        order = None
    else:
        order = rec.get("crest_order") or "rulebook"
    hands = rec.get("opening_hands")
    first = rec.get("first") or "coin"
    if hands:
        try:
            return arena.Game(
                db,
                int(rec["seed"]),
                rec["deckA"],
                rec["deckB"],
                first,
                opening_hands=hands,
                crest_order=order,
            )
        except TypeError:
            return arena.Game(
                db,
                int(rec["seed"]),
                rec["deckA"],
                rec["deckB"],
                first,
                opening_hands=hands,
            )
    return _game(
        db,
        int(rec["seed"]),
        rec["deckA"],
        rec["deckB"],
        first,
        crest_order=order,
    )


def apply_step(game: Any, step: Any, *, mode: str) -> Any:
    if mode == "indices":
        legal = game.legal_engine()
        act = legal[int(step)]
        events = game.apply(act)
        return act, events
    if not isinstance(step, dict):
        raise ValueError("bad action step")
    if "reseed" in step:
        game.reseed(int(step["reseed"]))
        return step, []
    act = _strip_meta(step)
    events = game.apply(act)
    return act, events


def player_of(full: dict[str, Any], seat: str) -> dict[str, Any]:
    return (full.get("players") or {}).get(seat) or {}


def instances(zone: Any) -> list[dict[str, Any]]:
    if not isinstance(zone, list):
        return []
    out: list[dict[str, Any]] = []
    for item in zone:
        if isinstance(item, dict):
            out.append(item)
    return out


def field_followers(full: dict[str, Any], seat: str) -> list[dict[str, Any]]:
    out: list[dict[str, Any]] = []
    for item in (player_of(full, seat).get("field") or []):
        if isinstance(item, dict):
            out.append(item)
    return out


def field_count(full: dict[str, Any], seat: str) -> int:
    return len(field_followers(full, seat))


def hand_cards(full: dict[str, Any], seat: str) -> list[dict[str, Any]]:
    return instances(player_of(full, seat).get("hand"))


def card_id_of(inst: dict[str, Any]) -> str:
    return str(inst.get("card") or "")


def in_hand(full: dict[str, Any], seat: str, card: str) -> list[dict[str, Any]]:
    return [c for c in hand_cards(full, seat) if card_id_of(c) == card]


def on_field(full: dict[str, Any], seat: str, card: str) -> list[dict[str, Any]]:
    return [c for c in field_followers(full, seat) if card_id_of(c) == card]


def has_crest(full: dict[str, Any], seat: str, crest_id: str) -> bool:
    for c in player_of(full, seat).get("crests") or []:
        if isinstance(c, dict) and c.get("id") == crest_id:
            return True
    return False


def faith_value(full: dict[str, Any], seat: str) -> int:
    return int(player_of(full, seat).get("faith") or 0)


def opp_seat(seat: str) -> str:
    return "b" if seat == "a" else "a"


def board_attack(full: dict[str, Any], seat: str) -> int:
    """Sum of follower attack on `seat`'s field (amulets skipped)."""
    total = 0
    for c in field_followers(full, seat):
        if str(c.get("kind") or "follower") == "amulet":
            continue
        try:
            total += int(c.get("attack") or 0)
        except (TypeError, ValueError):
            continue
    return total


def p_z_at_least(faith: int, need: int) -> float:
    """P(Z >= need) when Z ~ Binomial(faith, 1/3).

    Engine `random_split_counts`: each of `times` (faith) draws independently
    picks one of the keys uniformly. Depths keys are X, Y, Z, so each faith
    point lands on Z with probability 1/3.
    """
    n = int(faith)
    k = int(need)
    if k <= 0:
        return 1.0
    if n <= 0 or k > n:
        return 0.0
    p = 1.0 / 3.0
    q = 2.0 / 3.0
    total = 0.0
    for z in range(k, n + 1):
        total += math.comb(n, z) * (p**z) * (q ** (n - z))
    return total


def leader_damage_from_events(events: Any, seat: str) -> tuple[int, bool]:
    """(amount, any_lethal) dealt to `seat`'s leader in this event list."""
    amount = 0
    lethal = False
    if not isinstance(events, list):
        return 0, False
    for ev in events:
        if not isinstance(ev, dict):
            continue
        body = ev.get("damage")
        if not isinstance(body, dict):
            continue
        target = body.get("target")
        if not isinstance(target, dict) or target.get("leader") != seat:
            continue
        try:
            amount += int(body.get("amount") or 0)
        except (TypeError, ValueError):
            continue
        if body.get("lethal"):
            lethal = True
    return amount, lethal


def own_face_attack(full: dict[str, Any], seat: str, game: Any | None = None) -> int:
    """Attack that can legally hit the enemy leader this turn.

    Prefers `game.legal()` attack-to-leader actions (wards / rush / sick).
    Fallback walks the snapshot: storm, or can_attack without rush, and no
    enemy Ward.
    """
    field = player_of(full, seat).get("field") or []
    if game is not None:
        total = 0
        seen: set[Any] = set()
        try:
            legal = game.legal()
        except Exception:
            legal = []
        for a in legal:
            if not isinstance(a, dict):
                continue
            att = a.get("attack")
            if not isinstance(att, dict):
                continue
            if att.get("player") not in (None, seat):
                continue
            if att.get("target") != "leader":
                continue
            slot = att.get("attacker_slot")
            if slot in seen:
                continue
            seen.add(slot)
            if isinstance(slot, int) and 0 <= slot < len(field) and isinstance(field[slot], dict):
                try:
                    total += int(field[slot].get("attack") or 0)
                except (TypeError, ValueError):
                    continue
        return total
    if _enemy_has_ward(full, opp_seat(seat)):
        return 0
    total = 0
    for c in field_followers(full, seat):
        if str(c.get("kind") or "follower") == "amulet":
            continue
        try:
            if int(c.get("attacks_left") or 0) <= 0:
                continue
            atk = int(c.get("attack") or 0)
        except (TypeError, ValueError):
            continue
        traits = {str(t) for t in (c.get("traits") or [])}
        if "cantAttackLeader" in traits:
            continue
        storm = "storm" in traits
        rush = "rush" in traits
        if storm or (c.get("can_attack") and not rush):
            total += atk
    return total


def _enemy_has_ward(full: dict[str, Any], seat: str) -> bool:
    for c in field_followers(full, seat):
        traits = {str(t) for t in (c.get("traits") or [])}
        if "ward" in traits:
            return True
    return False


def usable_pp(full: dict[str, Any], seat: str) -> int:
    p = player_of(full, seat)
    return int(p.get("pp") or 0) + (1 if p.get("pp_bonus_active") else 0)


def evolve_point_left(full: dict[str, Any], seat: str) -> bool:
    """EP or SEP remaining. Super-evolving Calge still adds Depths."""
    p = player_of(full, seat)
    return int(p.get("ep") or 0) > 0 or int(p.get("sep") or 0) > 0


def can_make_another_depths(full: dict[str, Any], seat: str) -> bool:
    """Calge in hand or unevolved on the field, with an evolve point left."""
    if not evolve_point_left(full, seat):
        return False
    if in_hand(full, seat, CALGE):
        return True
    return any(not c.get("evolved") for c in on_field(full, seat, CALGE))


def depths_snapshot(
    full: dict[str, Any], seat: str, game: Any | None = None
) -> dict[str, Any]:
    """Faith / life / board / deck at a Crystal decision or turn start."""
    p = player_of(full, seat)
    opp = opp_seat(seat)
    po = player_of(full, opp)
    copies = in_hand(full, seat, DEPTHS)
    cost = min((int(c.get("cost") or PRINTED_DEPTHS_COST) for c in copies), default=PRINTED_DEPTHS_COST)
    pp = usable_pp(full, seat)
    hp = int(p.get("leader_defense") or 0)
    opp_hp = int(po.get("leader_defense") or 0)
    opp_atk = board_attack(full, opp)
    faith = faith_value(full, seat)
    n_depths = len(copies)
    another = can_make_another_depths(full, seat)
    face = own_face_attack(full, seat, game)
    need_z = max(0, opp_hp - face)
    return {
        "turn": int(full.get("turn") or 0),
        "faith": faith,
        "hp": hp,
        "opp_hp": opp_hp,
        "opp_board_atk": opp_atk,
        "own_face_atk": face,
        "need_z": need_z,
        "deck": len(p.get("deck") or []),
        "pp": pp,
        "depths_in_hand": n_depths,
        "depths_cost": cost,
        "playable": n_depths > 0 and pp >= cost,
        "second_in_hand": n_depths >= 2,
        "can_make_another": another,
        "spare_copy": n_depths >= 2 or another,
        "z_lethal": faith >= opp_hp,
        "e_win_now": face < opp_hp and faith + face >= opp_hp,
        "p_z_alone": round(p_z_at_least(faith, opp_hp), 6),
        "p_z_with_atk": round(p_z_at_least(faith, need_z), 6),
        "y_save": hp + faith > opp_atk,
        "board_lethal": opp_atk >= hp,
    }


def depths_legal(game: Any, seat: str) -> bool:
    for a in game.legal():
        if not isinstance(a, dict):
            continue
        play = a.get("play")
        if isinstance(play, dict) and str(play.get("card") or "") == DEPTHS:
            if play.get("player") in (None, seat):
                return True
    return False


def evolve_unlock_at(is_second: bool) -> int:
    return 4 if is_second else 5


def super_unlock_at(is_second: bool) -> int:
    return 6 if is_second else 7


def summon_events(events: Any, *, seat: str, card: str) -> list[dict[str, Any]]:
    out: list[dict[str, Any]] = []
    if not isinstance(events, list):
        return out
    for ev in events:
        if not isinstance(ev, dict):
            continue
        body = ev.get("summon")
        if isinstance(body, dict) and body.get("player") == seat and str(body.get("card") or "") == card:
            out.append(body)
    return out


def play_form_from_events(events: Any) -> Any:
    if not isinstance(events, list):
        return None
    for ev in events:
        if isinstance(ev, dict) and "play" in ev:
            return (ev.get("play") or {}).get("form")
    return None


def is_enhance_form(form: Any) -> bool:
    return isinstance(form, dict) and "enhance" in form


def choose_mode(action: dict[str, Any]) -> int | None:
    opt = (action.get("choose") or {}).get("option")
    if isinstance(opt, dict) and "mode" in opt:
        try:
            return int(opt["mode"])
        except (TypeError, ValueError):
            return None
    return None


def expected_spawns_for_play(card: str, form: Any) -> int | None:
    """Crystalspawn bodies a maker tries to put on the board. None = wait for choose."""
    if card == ADVENT:
        return 2
    if card == SHYMM:
        return 2
    if card == CALGE:
        return 2
    if card == DEPTHS:
        return 1
    if card == BEWITCHING:
        if is_enhance_form(form):
            return 3
        return None
    return 0


def expected_spawns_for_choose(pending_card: str, action: dict[str, Any]) -> int:
    if pending_card != BEWITCHING:
        return 0
    mode = choose_mode(action)
    if mode == 0:
        return 1
    if mode == 1:
        return 2
    return 0


def makers_then_calge_line(
    full: dict[str, Any],
    seat: str,
) -> dict[str, Any]:
    """Whether this main-phase state can play spawn-makers then Calge.

    Bewitching auto-enhances when usable PP ≥ 6 (engine play_form). Spawn
    count is capped by empty board slots: overflow does not reduce Calge.
    """
    p = player_of(full, seat)
    pp = int(p.get("pp") or 0) + (1 if p.get("pp_bonus_active") else 0)
    empty = FIELD_SIZE - field_count(full, seat)
    calges = in_hand(full, seat, CALGE)
    if not calges:
        return {"possible": False, "reason": "no_calge"}
    cost = min(int(c.get("cost") or PRINTED_CALGE_COST) for c in calges)
    hand = hand_cards(full, seat)
    makers: list[tuple[str, int]] = []
    for c in hand:
        cid = card_id_of(c)
        if cid in (CRYSTALSPAWN, ADVENT, SHYMM, BEWITCHING):
            makers.append((cid, int(c.get("cost") or 0)))
    already = cost <= pp and empty >= 1
    best = _search_maker_line(pp, cost, empty, makers)
    return {
        "possible": bool(best and best["played_makers"] > 0 and best["can_play_calge"]),
        "already_affordable": already,
        "start_cost": cost,
        "start_pp": pp,
        "empty": empty,
        "best": best,
    }


def _search_maker_line(
    pp: int,
    cost: int,
    empty: int,
    makers: list[tuple[str, int]],
) -> dict[str, Any] | None:
    """BFS over maker plays. Returns the line that plays Calge at the lowest cost."""
    from collections import deque

    start = (pp, cost, empty, tuple(sorted(makers)))
    seen: set[tuple[Any, ...]] = {start}
    best: dict[str, Any] | None = None
    q: deque[tuple[int, int, int, tuple[tuple[str, int], ...], int, list[str]]] = deque()
    q.append((pp, cost, empty, tuple(sorted(makers)), 0, []))

    def consider(pp_now: int, cost_now: int, empty_now: int, n_makers: int, seq: list[str]) -> None:
        nonlocal best
        if cost_now > pp_now or empty_now < 1:
            return
        rec = {
            "can_play_calge": True,
            "played_makers": n_makers,
            "final_cost": cost_now,
            "pp_left_after_makers": pp_now,
            "seq": list(seq),
        }
        if best is None:
            best = rec
            return
        if cost_now < best["final_cost"] or (
            cost_now == best["final_cost"] and n_makers > best["played_makers"]
        ):
            best = rec

    consider(pp, cost, empty, 0, [])
    while q:
        pp_n, cost_n, empty_n, bag, n_m, seq = q.popleft()
        if n_m >= 6:
            continue
        used: set[int] = set()
        for i, (cid, printed) in enumerate(bag):
            if i in used:
                continue
            paid, spawns, uses_slot = _maker_pay(cid, printed, pp_n)
            if paid is None or pp_n < paid:
                continue
            used.add(i)
            new_empty = empty_n
            if uses_slot:
                if new_empty < 1:
                    continue
                new_empty -= 1
            entered = min(spawns, max(0, new_empty))
            new_empty -= entered
            new_cost = max(0, cost_n - entered)
            new_pp = pp_n - paid
            rest = tuple(x for j, x in enumerate(bag) if j != i)
            key = (new_pp, new_cost, new_empty, rest)
            if key in seen:
                continue
            seen.add(key)
            new_seq = seq + [cid]
            consider(new_pp, new_cost, new_empty, n_m + 1, new_seq)
            q.append((new_pp, new_cost, new_empty, rest, n_m + 1, new_seq))
    return best


def _maker_pay(cid: str, printed_cost: int, pp: int) -> tuple[int | None, int, bool]:
    """(paid_pp, expected_spawns, uses_a_board_slot). None paid = not playable."""
    if cid == CRYSTALSPAWN:
        paid = printed_cost if printed_cost > 0 else 1
        return (paid if pp >= paid else None), 1, True
    if cid == ADVENT:
        paid = printed_cost if printed_cost > 0 else 2
        return (paid if pp >= paid else None), 2, False
    if cid == SHYMM:
        paid = printed_cost if printed_cost > 0 else 3
        return (paid if pp >= paid else None), 2, True
    if cid == BEWITCHING:
        base = printed_cost if printed_cost > 0 else 4
        if pp >= 6:
            return 6, 3, False
        if pp >= base:
            return base, 2, False
        return None, 0, False
    return None, 0, False


def deck_fingerprints(decks_dir: Path | None = None) -> dict[str, str]:
    import arena

    decks = load_deck_files(decks_dir or (ROOT / "oracle" / "decks"), None)
    return {stem: arena.deck_fingerprint(deck) for stem, deck in decks.items()}


def stem_for_deck(deck: dict[str, int], fps: dict[str, str]) -> str | None:
    import arena

    fp = arena.deck_fingerprint(deck)
    for stem, want in fps.items():
        if fp == want:
            return stem
    return None


def iter_archive_rows(
    path: Path,
    *,
    stems: set[str] | None = None,
) -> Iterator[tuple[dict[str, Any], dict[str, Any]]]:
    opener = gzip.open if str(path).endswith(".gz") else open
    with opener(path, "rt", encoding="utf-8") as f:
        first = f.readline()
        if not first:
            return
        header = json.loads(first)
        for line in f:
            line = line.strip()
            if not line:
                continue
            row = json.loads(line)
            if stems is not None and row.get("a") not in stems and row.get("b") not in stems:
                continue
            yield header, row


def archive_rec(
    header: dict[str, Any],
    row: dict[str, Any],
    decks: dict[str, dict[str, int]],
    *,
    source: str,
) -> dict[str, Any]:
    return {
        "seed": int(row["seed"]),
        "deckA": decks[row["a"]],
        "deckB": decks[row["b"]],
        "deck_a_name": row["a"],
        "deck_b_name": row["b"],
        "first": row.get("first") or "coin",
        "actions": row["chosen"],
        "actions_mode": "indices",
        "winner": row.get("winner"),
        "source": source,
        "game_id": f"{row['a']}-vs-{row['b']}-g{row['g']}",
        "archive_row": row,
        "header": header,
        "crest_order": "rulebook",
        "g": row.get("g"),
    }


def load_capture(path: Path, fps: dict[str, str] | None = None) -> dict[str, Any] | None:
    try:
        raw = json.loads(path.read_text(encoding="utf-8"))
    except (OSError, json.JSONDecodeError):
        return None
    if raw.get("v") != 1 or not isinstance(raw.get("actions"), list):
        return None
    rec: dict[str, Any] = {
        "seed": int(raw["seed"]),
        "deckA": raw["deckA"],
        "deckB": raw["deckB"],
        "first": raw.get("first") or "coin",
        "actions": raw["actions"],
        "actions_mode": raw.get("actions_mode") or "capture",
        "winner": raw.get("winner"),
        "source": raw.get("source") or "capture",
        "game_id": raw.get("game_id") or path.stem,
        "policy": raw.get("policy"),
        "human_side": (raw.get("humanSide") or raw.get("human") or "a").lower(),
        "crest_order": raw.get("crest_order") or "rulebook",
        "path": str(path),
        "created": raw.get("created"),
    }
    if raw.get("opening_hands"):
        rec["opening_hands"] = raw["opening_hands"]
    rec["bot_side"] = "b" if rec["human_side"] == "a" else "a"
    if fps:
        rec["deck_a_name"] = stem_for_deck(raw["deckA"], fps) or raw.get("deckAId") or "deckA"
        rec["deck_b_name"] = stem_for_deck(raw["deckB"], fps) or raw.get("deckBId") or "deckB"
    else:
        rec["deck_a_name"] = raw.get("deckAId") or raw.get("deck_a_name") or "deckA"
        rec["deck_b_name"] = raw.get("deckBId") or raw.get("deck_b_name") or "deckB"
    return rec


def crystal_seats(rec: dict[str, Any]) -> list[str]:
    seats: list[str] = []
    if rec.get("deck_a_name") == CRYSTAL:
        seats.append("a")
    if rec.get("deck_b_name") == CRYSTAL:
        seats.append("b")
    return seats

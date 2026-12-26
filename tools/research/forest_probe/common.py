#!/usr/bin/env python3
"""Shared helpers for Forest Combo mistake mining and the outcome probe."""

from __future__ import annotations

import gzip
import hashlib
import json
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

THESTAE = "10714110"
MOELLE = "10811130"
WORLD_OF_GAMES = "10503210"
CRIMSON_INCENSE = "10913310"
GRACE = "10513310"
MAGACHIYO = "10914110"
SATHANID = "10614120"
VIREWIND = "10712110"
SPROUTING = "10911110"
LEAFSHADOW = "10912110"
VIRID = "10913110"
SETUS = "10814110"
MIROKU = "10514120"
FAIRY = "90011110"
CREST_THESTAE = "crest:10714110"

# Printed cost 1 in this list + Fairy token. Used by R2 (keep a 1-cost partner).
ONE_COST_IDS = frozenset(
    {WORLD_OF_GAMES, SATHANID, MOELLE, SPROUTING, FAIRY}
)
# Grace always draws. Virid / Sprouting draw only at Combo 3 after the play increment.
DRAW_ALWAYS_IDS = frozenset({GRACE, MOELLE})
DRAW_COMBO3_IDS = frozenset({VIRID, SPROUTING})

_PRINTED: dict[str, dict[str, int]] = {}  # card_id -> {cost, attack, defense}


def _load_printed() -> dict[str, dict[str, int]]:
    global _PRINTED
    if _PRINTED:
        return _PRINTED
    root = ROOT / "cards"
    if not root.is_dir():
        return _PRINTED
    for path in root.rglob("*.json"):
        if "official" in path.parts:
            continue
        try:
            data = json.loads(path.read_text(encoding="utf-8"))
        except (OSError, json.JSONDecodeError):
            continue
        if not isinstance(data, dict) or not data.get("id"):
            continue
        cid = str(data["id"])
        rec: dict[str, int] = {}
        for key in ("cost", "attack", "defense"):
            if data.get(key) is not None:
                try:
                    rec[key] = int(data[key])
                except (TypeError, ValueError):
                    continue
        if rec:
            _PRINTED[cid] = rec
    return _PRINTED

FOREST = "meta-forest-combo"
ABYSS = "meta-abyss-midrange"
RUNE = "meta-rune-test-subject"
CONTROL_STEMS = (FOREST, ABYSS, RUNE)

LEAF_REL = Path("results/run112/leaf112rq.json")
BUILTIN_NET = "h0-value-v106"

# M' as in the brief. ``net=`` is rewritten to an absolute path when the leaf
# file is present; otherwise the built-in residual net of the same family.
M_PRIME_TEMPLATE = (
    "h0:nodes=32000,horizon=3,k=8,tkill=10000,tkroll=8,hbcheck=2000,"
    "fuseguard=1,okill=15,hbk=16,alloc=world,threads=1,lostrank=4000,"
    "order=h0-order-v59,oorder=h0-order-v59,oopen=1,onext=0,deal=block,"
    "net={net},mull=leaf,mulls=256,osteps=12"
)
REF_TEMPLATE = (
    "h0:nodes=128000,horizon=3,k=32,tkill=10000,tkroll=8,hbcheck=2000,"
    "fuseguard=1,okill=15,hbk=16,alloc=world,threads=1,lostrank=4000,"
    "order=h0-order-v59,oorder=h0-order-v59,oopen=3,onext=0,deal=block,"
    "net={net},mull=leaf,mulls=256,osteps=12,hres=1600"
)

KIND_LABEL = {
    "play": "play",
    "attack": "attack",
    "evolve": "evolve",
    "choose": "fanfare target",
    "end_turn": "end turn",
    "end-turn": "end turn",
}

OWNER_FOREST_HASH = "8a84d78f"  # 2026-12-11, human Forest vs Max Rune
BOT_FOREST_HASH = "4e478c99"  # 2026-12-13, bot Forest vs owner Abyss

ACTION_META = frozenset({"value", "bot_value", "ply", "ms", "backend"})
ELO_PER_PWIN = 1600.0 / 2.302585092994046  # 400 * log10(e) * 4 ≈ 694.87


def net_token(root: Path | None = None) -> str:
    root = root or ROOT
    path = root / LEAF_REL
    if path.is_file():
        return str(path.resolve())
    return BUILTIN_NET


def m_prime_spec(*, threads: int | None = None, root: Path | None = None) -> str:
    spec = M_PRIME_TEMPLATE.format(net=net_token(root))
    if threads is not None:
        spec = replace_key(spec, "threads", str(threads))
    return spec


def ref_spec(*, threads: int | None = None, root: Path | None = None) -> str:
    spec = REF_TEMPLATE.format(net=net_token(root))
    if threads is not None:
        spec = replace_key(spec, "threads", str(threads))
    return spec


def replace_key(spec: str, key: str, value: str) -> str:
    parts: list[str] = []
    found = False
    for tok in spec.split(","):
        raw = tok
        body = tok.split(":", 1)[-1] if tok.startswith("h0:") and "=" not in tok.split(":", 1)[0] else tok
        # ``h0:nodes=…`` first token
        if tok.startswith("h0:") and "=" in tok:
            prefix, rest = tok.split(":", 1)
            if rest.startswith(f"{key}="):
                parts.append(f"{prefix}:{key}={value}")
                found = True
                continue
            parts.append(tok)
            continue
        if raw.startswith(f"{key}=") or body.startswith(f"{key}="):
            parts.append(f"{key}={value}")
            found = True
        else:
            parts.append(tok)
    if not found:
        parts.append(f"{key}={value}")
    return ",".join(parts)


def mix_seed(*parts: int) -> int:
    x = 0x9E3779B97F4A7C15
    for p in parts:
        x ^= (int(p) + 0x9E3779B97F4A7C15) & 0xFFFFFFFFFFFFFFFF
        x = (x * 0xBF58476D1CE4E5B9) & 0xFFFFFFFFFFFFFFFF
        x ^= x >> 30
        x = (x * 0x94D049BB133111EB) & 0xFFFFFFFFFFFFFFFF
        x ^= x >> 31
    return x & 0xFFFFFFFFFFFFFFFF


def seed_for(game_id: str, ply: int, extra: int = 0) -> int:
    blob = f"{game_id}:{ply}:{extra}".encode("utf-8")
    return int.from_bytes(hashlib.sha256(blob).digest()[:8], "little")


def dumps(obj: Any) -> str:
    return json.dumps(obj, separators=(",", ":"), sort_keys=True)


def actions_equal(a: Any, b: Any) -> bool:
    return dumps(action_body(a)) == dumps(action_body(b))


def action_body(step: Any) -> Any:
    if not isinstance(step, dict):
        return step
    return {k: v for k, v in step.items() if k not in ACTION_META}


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


def kind_label(kind: str) -> str:
    return KIND_LABEL.get(kind, kind)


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


def render_action(action: Any, names: dict[str, str] | None = None) -> str:
    names = names or {}
    if not isinstance(action, dict):
        return str(action)
    if "play" in action:
        card = str((action["play"] or {}).get("card") or "")
        return f"play {names.get(card, card)}"
    if "attack" in action:
        att = action["attack"] or {}
        slot = att.get("attacker_slot")
        target = att.get("target")
        if target == "leader" or (isinstance(target, dict) and "leader" in target):
            tgt = "leader"
        elif isinstance(target, dict) and "slot" in target:
            tgt = f"slot {target['slot']}"
        else:
            tgt = str(target)
        return f"attack slot {slot} → {tgt}"
    if "evolve" in action:
        ev = action["evolve"] or {}
        kind = "super-evolve" if ev.get("super") else "evolve"
        return f"{kind} slot {ev.get('slot')}"
    if "end_turn" in action:
        return "end turn"
    if "choose" in action:
        opt = (action["choose"] or {}).get("option")
        if isinstance(opt, dict) and opt.get("card"):
            cid = str(opt["card"])
            return f"choose {names.get(cid, cid)}"
        return f"choose {opt}"
    if "bonus_pp" in action:
        return "bonus PP"
    if "engage" in action:
        return f"engage slot {(action['engage'] or {}).get('slot')}"
    if "fuse" in action:
        return f"fuse host {(action['fuse'] or {}).get('host_pos')}"
    if "confirm" in action:
        return "confirm"
    if "mulligan" in action:
        return f"mulligan {(action['mulligan'] or {}).get('swap')}"
    return dumps(action)


def evolve_unlock_at(is_second: bool) -> int:
    return 4 if is_second else 5


def player_evolve(full: dict[str, Any], seat: str) -> dict[str, Any]:
    p = (full.get("players") or {}).get(seat) or {}
    turns_taken = int(p.get("turns_taken") or 0)
    is_second = bool(p.get("is_second"))
    at = evolve_unlock_at(is_second)
    unlocked = turns_taken >= at
    next_unlocked = (turns_taken + 1) >= at
    ep = int(p.get("ep") or 0)
    legal_evolve = False
    return {
        "turns_taken": turns_taken,
        "is_second": is_second,
        "evolve_at": at,
        "evolve_unlocked": unlocked,
        "evolve_next_turn": (not unlocked) and next_unlocked and ep > 0,
        "ep": ep,
        "sep": int(p.get("sep") or 0),
        "evolved_this_turn": bool(p.get("evolved_this_turn")),
        "combo": int(p.get("combo") or 0),
        "legal_evolve": legal_evolve,
    }


def _player(full: dict[str, Any], seat: str) -> dict[str, Any]:
    return (full.get("players") or {}).get(seat) or {}


def hand_entries(full: dict[str, Any], seat: str) -> list[dict[str, Any]]:
    raw = _player(full, seat).get("hand") or []
    return [c for c in raw if isinstance(c, dict)]


def field_entries(full: dict[str, Any], seat: str) -> list[dict[str, Any]]:
    raw = _player(full, seat).get("field") or []
    return [c for c in raw if isinstance(c, dict) and c.get("card")]


def deck_entries(full: dict[str, Any], seat: str) -> list[dict[str, Any]]:
    raw = _player(full, seat).get("deck") or []
    if isinstance(raw, dict):
        return []
    return [c for c in raw if isinstance(c, dict)]


def card_id_of_instance(c: dict[str, Any]) -> str:
    return str(c.get("card") or c.get("id") or "")


def instance_cost(c: dict[str, Any]) -> int | None:
    # World of Games matches on *base* cost.
    for key in ("base_cost", "cost"):
        if c.get(key) is not None:
            try:
                return int(c[key])
            except (TypeError, ValueError):
                continue
    return None


def is_one_cost_card(c: dict[str, Any]) -> bool:
    cid = card_id_of_instance(c)
    if cid in ONE_COST_IDS:
        return True
    cost = instance_cost(c)
    return cost == 1


def one_cost_in_hand(full: dict[str, Any], seat: str) -> list[dict[str, Any]]:
    return [c for c in hand_entries(full, seat) if is_one_cost_card(c)]


def one_cost_in_deck(full: dict[str, Any], seat: str) -> list[dict[str, Any]]:
    return [c for c in deck_entries(full, seat) if is_one_cost_card(c)]


def one_cost_likely_by_evolve(full: dict[str, Any], seat: str) -> bool:
    """True if a 1-cost is in hand, or still in the deck with at least one
    draw left before/on the evolve turn (this list has twelve 1-drops)."""
    if one_cost_in_hand(full, seat):
        return True
    info = player_evolve(full, seat)
    draws_left = max(0, int(info["evolve_at"]) - int(info["turns_taken"]))
    return draws_left >= 1 and bool(one_cost_in_deck(full, seat))


def bonus_pp_early_charge(full: dict[str, Any], seat: str) -> bool:
    p = _player(full, seat)
    if p.get("pp_bonus_early") is not None:
        return bool(p["pp_bonus_early"])
    bpp = p.get("bonus_pp") or {}
    if isinstance(bpp, dict) and "early_charge" in bpp:
        return bool(bpp["early_charge"])
    return False


def bonus_pp_active(full: dict[str, Any], seat: str) -> bool:
    p = _player(full, seat)
    if p.get("pp_bonus_active") is not None:
        return bool(p["pp_bonus_active"])
    bpp = p.get("bonus_pp") or {}
    if isinstance(bpp, dict) and "active" in bpp:
        return bool(bpp["active"])
    return False


def bonus_pp_activate_legal(game: Any) -> bool:
    """True if BonusPp is legal and would *turn the orb on* (not cancel)."""
    seat = acting_of(game)
    full = game.full()
    if bonus_pp_active(full, seat):
        return False
    return any(
        isinstance(a, dict) and "bonus_pp" in a for a in game.legal()
    )


def thestae_in_hand(full: dict[str, Any], seat: str) -> bool:
    return any(card_id_of_instance(c) == THESTAE for c in hand_entries(full, seat))


def thestae_on_field(full: dict[str, Any], seat: str) -> bool:
    return any(card_id_of_instance(c) == THESTAE for c in field_entries(full, seat))


def crest_thestae_live(full: dict[str, Any], seat: str) -> bool:
    for c in _player(full, seat).get("crests") or []:
        if not isinstance(c, dict):
            continue
        cid = str(c.get("id") or "")
        if cid in (CREST_THESTAE, THESTAE) or cid.endswith("10714110"):
            return True
    return False


def deck_buffed(full: dict[str, Any], seat: str) -> bool:
    """True once Thestae's crest has +1/+1'd followers still in the deck."""
    for c in deck_entries(full, seat):
        cid = card_id_of_instance(c)
        atk = c.get("attack")
        printed = _load_printed().get(cid, {}).get("attack")
        if atk is None or printed is None:
            continue
        try:
            if int(atk) > int(printed):
                return True
        except (TypeError, ValueError):
            continue
    return False


def wog_on_field(full: dict[str, Any], seat: str) -> list[dict[str, Any]]:
    return [c for c in field_entries(full, seat) if card_id_of_instance(c) == WORLD_OF_GAMES]


def field_base_costs(full: dict[str, Any]) -> list[int]:
    costs: list[int] = []
    for seat in ("a", "b"):
        for c in field_entries(full, seat):
            cost = instance_cost(c)
            if cost is not None:
                costs.append(cost)
    return costs


def printed_cost(cid: str) -> int | None:
    rec = _load_printed().get(cid)
    if rec is None or "cost" not in rec:
        return None
    return rec["cost"]


def play_would_tick_wog(full: dict[str, Any], action: dict[str, Any]) -> bool:
    """World of Games: after you play another card, if any field card has the
    same *base* cost, every allied WoG countdown advances by 1."""
    if action_kind(action) != "play":
        return False
    cid = card_of(action)
    if not cid or cid == WORLD_OF_GAMES:
        return False
    cost = printed_cost(cid)
    if cost is None:
        return False
    return cost in field_base_costs(full)


def combo_after_play(combo_now: int) -> int:
    return combo_now + 1


def play_would_draw(full: dict[str, Any], seat: str, action: dict[str, Any]) -> bool:
    if action_kind(action) != "play":
        return False
    cid = card_of(action)
    if cid in DRAW_ALWAYS_IDS:
        return True
    if cid in DRAW_COMBO3_IDS:
        combo = int(_player(full, seat).get("combo") or 0)
        return combo_after_play(combo) >= 3
    return False


def draw_play_legal(game: Any, full: dict[str, Any], seat: str) -> bool:
    return any(
        play_would_draw(full, seat, a) for a in game.legal() if isinstance(a, dict)
    )


def outs_in_deck(full: dict[str, Any], seat: str) -> dict[str, int]:
    n_v = n_m = n = 0
    for c in deck_entries(full, seat):
        n += 1
        cid = card_id_of_instance(c)
        if cid == VIREWIND:
            n_v += 1
        elif cid == MAGACHIYO:
            n_m += 1
    return {"virewind": n_v, "magachiyo": n_m, "deck": n, "outs": n_v + n_m}


def under_threat(full: dict[str, Any], seat: str) -> bool:
    me = _player(full, seat)
    opp = _player(full, "b" if seat == "a" else "a")
    hp = int(me.get("leader_defense") or 0)
    opp_atk = 0
    for c in field_entries(full, "b" if seat == "a" else "a"):
        try:
            opp_atk += int(c.get("attack") or 0)
        except (TypeError, ValueError):
            continue
    return hp <= 8 or opp_atk >= hp


def close_to_lethal(full: dict[str, Any], seat: str) -> bool:
    opp = _player(full, "b" if seat == "a" else "a")
    opp_hp = int(opp.get("leader_defense") or 0)
    our_atk = 0
    for c in field_entries(full, seat):
        try:
            our_atk += int(c.get("attack") or 0)
        except (TypeError, ValueError):
            continue
    return opp_hp <= 8 or our_atk >= max(0, opp_hp - 4)


def evolve_legal_now(game: Any) -> bool:
    return any("evolve" in a for a in game.legal())


def thestae_playable(game: Any) -> bool:
    return any(
        (a.get("play") or {}).get("card") == THESTAE for a in game.legal() if isinstance(a, dict)
    )


def deck_fingerprints(decks_dir: Path | None = None) -> dict[str, str]:
    import arena

    decks = load_deck_files(decks_dir or (ROOT / "oracle" / "decks"), list(CONTROL_STEMS))
    return {stem: arena.deck_fingerprint(deck) for stem, deck in decks.items()}


def stem_for_deck(deck: dict[str, int], fps: dict[str, str]) -> str | None:
    import arena

    fp = arena.deck_fingerprint(deck)
    for stem, want in fps.items():
        if fp == want:
            return stem
    return None


def new_game(db: Any, rec: dict[str, Any]) -> Any:
    import arena

    # Matchup JSONL was recorded without an explicit crest_order (engine default).
    # Captures need rulebook / as_recorded. Passing rulebook on archives desyncs
    # legal_engine() vs chosen indices.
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
    """Apply one recorded step. Returns the NeutralAction that was applied."""
    if mode == "indices":
        legal = game.legal_engine()
        act = legal[int(step)]
        game.apply(act)
        return act
    if not isinstance(step, dict):
        raise ValueError("bad action step")
    if "reseed" in step:
        game.reseed(int(step["reseed"]))
        return step
    act = _strip_meta(step)
    game.apply(act)
    return act


def replay_to(db: Any, rec: dict[str, Any], ply: int) -> Any:
    game = new_game(db, rec)
    mode = rec.get("actions_mode") or "capture"
    for step in rec["actions"][:ply]:
        apply_step(game, step, mode=mode)
    return game


def played_at(game: Any, rec: dict[str, Any], ply: int) -> Any:
    mode = rec.get("actions_mode") or "capture"
    step = rec["actions"][ply]
    if mode == "indices":
        return game.legal_engine()[int(step)]
    if isinstance(step, dict):
        return _strip_meta(step)
    return step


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
    rec = {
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
    if raw.get("deck_a_name"):
        rec["deck_a_name"] = raw["deck_a_name"]
    if raw.get("deck_b_name"):
        rec["deck_b_name"] = raw["deck_b_name"]
    rec["bot_side"] = "b" if rec["human_side"] == "a" else "a"
    if fps:
        rec["deck_a_name"] = stem_for_deck(raw["deckA"], fps) or "deckA"
        rec["deck_b_name"] = stem_for_deck(raw["deckB"], fps) or "deckB"
    return rec


def capture_pair_hash(path: Path) -> str | None:
    name = path.name
    parts = name.split("-")
    if len(parts) >= 2:
        return parts[1]
    return None


def load_jsonl(path: Path) -> list[dict[str, Any]]:
    if not path.is_file():
        return []
    rows: list[dict[str, Any]] = []
    with path.open(encoding="utf-8") as f:
        for line in f:
            line = line.strip()
            if line:
                rows.append(json.loads(line))
    return rows


def load_jsonl_many(paths: list[Path]) -> list[dict[str, Any]]:
    rows: list[dict[str, Any]] = []
    seen: set[str] = set()
    for path in paths:
        if path.is_dir():
            files = sorted(path.glob("*.jsonl"))
        else:
            files = [path]
        for p in files:
            for row in load_jsonl(p):
                key = row.get("key") or dumps(row)
                if key in seen:
                    continue
                seen.add(key)
                rows.append(row)
    return rows


def append_jsonl(path: Path, row: dict[str, Any]) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    with path.open("a", encoding="utf-8") as f:
        f.write(json.dumps(row, separators=(",", ":")) + "\n")
        f.flush()


def load_done_keys(path: Path, field: str = "key") -> set[str]:
    keys: set[str] = set()
    if not path.is_file():
        return keys
    with path.open(encoding="utf-8") as f:
        for line in f:
            line = line.strip()
            if not line:
                continue
            try:
                row = json.loads(line)
            except json.JSONDecodeError:
                continue
            k = row.get(field)
            if k is not None:
                keys.add(str(k))
    return keys


def find_candidate(explain: dict[str, Any], action: Any) -> dict[str, Any] | None:
    for cand in explain.get("candidates") or []:
        if not isinstance(cand, dict):
            continue
        if actions_equal(cand.get("action"), action):
            return cand
    return None


def outcome_score(winner: str | None, seat: str) -> float:
    if winner == seat:
        return 1.0
    if winner is None:
        return 0.5
    return 0.0


def mean(xs: list[float]) -> float:
    if not xs:
        return 0.0
    return sum(xs) / len(xs)


def mean_se_ci(xs: list[float], z: float = 1.96) -> tuple[float, float, float, float]:
    n = len(xs)
    m = mean(xs)
    if n < 2:
        return m, 0.0, m, m
    var = sum((x - m) ** 2 for x in xs) / (n - 1)
    se = var**0.5 / (n**0.5)
    return m, se, m - z * se, m + z * se

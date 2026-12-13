#!/usr/bin/env python3
"""Mistake-mine Forest Combo (and Abyss / Rune controls) against a stronger H0.

The reference is the bot's own net family at a higher budget. Use it to find
candidates, not to settle them.
"""

from __future__ import annotations

import argparse
import json
import random
import sys
import time
from collections import Counter, defaultdict
from pathlib import Path
from typing import Any

from common import (
    CONTROL_STEMS,
    FOREST,
    MOELLE,
    OWNER_FOREST_HASH,
    ROOT,
    THESTAE,
    WORLD_OF_GAMES,
    CRIMSON_INCENSE,
    MAGACHIYO,
    GRACE,
    acting_of,
    action_kind,
    actions_equal,
    append_jsonl,
    apply_step,
    archive_rec,
    card_of,
    capture_pair_hash,
    deck_fingerprints,
    dumps,
    evolve_legal_now,
    find_candidate,
    iter_archive_rows,
    kind_label,
    load_card_names,
    load_capture,
    load_done_keys,
    load_jsonl,
    load_jsonl_many,
    m_prime_spec,
    mean,
    new_game,
    played_at,
    player_evolve,
    ref_spec,
    render_action,
    replay_to,
    seed_for,
    thestae_playable,
)
from matchup import load_deck_files
from rules import HOLD_THESTAE, RULE_ORDER, audit_rules


INTERESTING = {
    THESTAE: "Thestae",
    MOELLE: "Moelle",
    WORLD_OF_GAMES: "World of Games",
    CRIMSON_INCENSE: "Crimson Incense",
    MAGACHIYO: "Magachiyo",
    GRACE: "Grace of the Swarmpetal",
}


def parse_args(argv: list[str] | None = None) -> argparse.Namespace:
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("--cards", type=Path, default=ROOT / "cards")
    p.add_argument("--decks-dir", type=Path, default=ROOT / "oracle" / "decks")
    p.add_argument(
        "--archive",
        action="append",
        default=[],
        type=Path,
        help="matchup JSONL.gz (repeat). Tag = filename stem.",
    )
    p.add_argument("--captures", type=Path, default=None, help="captures tree")
    p.add_argument("--out", type=Path, required=True, help="decision JSONL (append/resume)")
    p.add_argument("--ref", default=None, help="reference spec (default: M' k=32/128k)")
    p.add_argument("--threads", type=int, default=1, help="H0 threads in the ref spec")
    p.add_argument(
        "--pilot",
        action="append",
        default=[],
        choices=list(CONTROL_STEMS),
        help="deck stem to mine (repeat). Default: forest + both controls.",
    )
    p.add_argument("--min-turn", type=int, default=3)
    p.add_argument("--min-legal", type=int, default=3)
    p.add_argument("--sample-games", type=int, default=0, help="0 = all matching games")
    p.add_argument("--sample-seed", type=int, default=1)
    p.add_argument("--score-limit", type=int, default=0, help="0 = score every collected row")
    p.add_argument(
        "--prefer-hold",
        action="store_true",
        help="when sampling, take hold-Thestae / Moelle-return rows first",
    )
    p.add_argument("--census-only", action="store_true", help="record decisions, do not search")
    p.add_argument("--shard", type=int, default=None)
    p.add_argument("--shards", type=int, default=None)
    p.add_argument("--owner", action="store_true", help="also write owner-vs-M' disagreements")
    p.add_argument("--owner-only", action="store_true", help="skip archive mining; only --owner")
    p.add_argument("--owner-out", type=Path, default=None)
    p.add_argument("--policy", default=None, help="M' spec for --owner")
    p.add_argument("--analyze", action="store_true", help="print tables from --out after the run")
    p.add_argument("--json-out", type=Path, default=None)
    p.add_argument(
        "--rule-audit",
        action="store_true",
        help="Forest-only, min-turn 1: count how often M' breaks R1–R5; no search",
    )
    return p.parse_args(argv)


def _check_shards(shard: int | None, shards: int | None) -> int | None:
    if (shard is None) ^ (shards is None):
        raise SystemExit("error: --shard and --shards must be given together")
    if shards is not None and (shards < 1 or shard < 0 or shard >= shards):
        raise SystemExit("error: require 0 <= --shard < --shards")
    return shards


def situation_flags(game: Any, played: dict[str, Any], prev: dict[str, Any] | None) -> dict[str, Any]:
    seat = acting_of(game)
    full = game.full()
    info = player_evolve(full, seat)
    info["evolve_unlocked"] = bool(info["evolve_unlocked"] or evolve_legal_now(game))
    # Keep evolve_next_turn as the *gate* (next turn unlocks), not "legal now".
    gate = player_evolve(full, seat)
    kind = action_kind(played)
    card = card_of(played)
    prev_card = card_of(prev) if prev else None
    flags = {
        **{k: gate[k] for k in ("turns_taken", "is_second", "evolve_at", "evolve_unlocked",
                                 "evolve_next_turn", "ep", "sep", "combo", "evolved_this_turn")},
        "thestae_playable": thestae_playable(game),
        "hold_thestae": HOLD_THESTAE.applies(game),
        "kind": kind,
        "card": card,
        "prev_card": prev_card,
        "moelle_return": kind == "choose" and prev_card == MOELLE,
        "thestae_dump": (
            kind == "play"
            and card == THESTAE
            and (not gate["evolve_unlocked"])
            and gate["evolve_next_turn"]
        ),
    }
    try:
        flags.update(audit_rules(game, played))
    except Exception:
        flags.setdefault("rules_apply", [])
        flags.setdefault("rules_broken", [])
    return flags


def pattern_id(flags: dict[str, Any], played: dict[str, Any]) -> str:
    kind = flags.get("kind") or action_kind(played)
    card = flags.get("card")
    if flags.get("moelle_return"):
        return f"moelle-return:{card or 'unknown'}"
    if flags.get("thestae_dump"):
        return "play:Thestae:evolve-locked-next-turn"
    if kind == "play" and card == THESTAE:
        lock = "evolve-locked" if not flags.get("evolve_unlocked") else "evolve-on"
        return f"play:Thestae:{lock}"
    if kind == "play" and card in INTERESTING:
        return f"play:{INTERESTING[card]}"
    if kind == "evolve":
        super_evo = bool((played.get("evolve") or {}).get("super"))
        return "super-evolve" if super_evo else "evolve"
    if kind == "attack":
        tgt = (played.get("attack") or {}).get("target")
        if tgt == "leader":
            return "attack:leader"
        return "attack:follower"
    if kind == "choose":
        return f"target:{card or dumps(played.get('choose'))}"
    if kind == "end_turn":
        return "end-turn"
    if card:
        return f"{kind}:{card}"
    return str(kind)


def pattern_title(pid: str, names: dict[str, str]) -> str:
    pretty = {
        "play:Thestae:evolve-locked-next-turn": (
            "play Thestae while evolve is locked (unlocks next turn)"
        ),
        "play:Thestae:evolve-locked": "play Thestae with evolve locked",
        "play:Thestae:evolve-on": "play Thestae with evolve available",
        "play:Moelle": "play Moelle",
        "play:World of Games": "play World of Games",
        "play:Crimson Incense": "play Crimson Incense",
        "play:Magachiyo": "play Magachiyo",
        "play:Grace of the Swarmpetal": "play Grace of the Swarmpetal",
        "attack:leader": "attack the enemy leader",
        "attack:follower": "attack an enemy follower",
        "end-turn": "end turn",
        "evolve": "evolve",
        "super-evolve": "super-evolve",
    }
    if pid in pretty:
        return pretty[pid]
    if pid.startswith("moelle-return:"):
        cid = pid.split(":", 1)[1]
        return f"Moelle fanfare returns {names.get(cid, cid)}"
    if pid.startswith("play:"):
        cid = pid.split(":", 1)[1]
        return f"play {names.get(cid, cid)}"
    if pid.startswith("target:"):
        cid = pid.split(":", 1)[1]
        return f"fanfare/spell target {names.get(cid, cid)}"
    return pid


def collect_game_decisions(
    db: Any,
    rec: dict[str, Any],
    *,
    pilots: dict[str, str],
    min_turn: int,
    min_legal: int,
) -> list[dict[str, Any]]:
    """Replay one game and emit decision rows (no search)."""
    game = new_game(db, rec)
    mode = rec.get("actions_mode") or "capture"
    actions = rec["actions"]
    rows: list[dict[str, Any]] = []
    prev: dict[str, Any] | None = None
    for ply, step in enumerate(actions):
        if game.terminal:
            break
        if str(game.phase) == "mulligan":
            apply_step(game, step, mode=mode)
            prev = None
            continue
        seat = acting_of(game)
        stem = pilots.get(seat)
        turn = int(game.turn)
        legal = game.legal()
        if (
            stem
            and turn >= min_turn
            and len(legal) >= min_legal
        ):
            try:
                played = played_at(game, rec, ply)
            except (IndexError, KeyError, TypeError, ValueError):
                break
            if isinstance(played, dict) and "reseed" not in played:
                flags = situation_flags(game, played, prev)
                opp = rec["deck_b_name"] if seat == "a" else rec["deck_a_name"]
                first = rec.get("first") or "coin"
                if first == "coin":
                    # realized first is whoever took turn 1; we only need seat_role
                    seat_role = "first" if not flags["is_second"] else "second"
                else:
                    seat_role = "first" if seat == first else "second"
                rows.append(
                    {
                        "key": f"{rec['source']}:{rec['game_id']}:{ply}",
                        "source": rec["source"],
                        "game_id": rec["game_id"],
                        "path": rec.get("path"),
                        "seed": rec["seed"],
                        "deck_a": rec.get("deck_a_name"),
                        "deck_b": rec.get("deck_b_name"),
                        "pilot": stem,
                        "opp": opp,
                        "seat": seat,
                        "seat_role": seat_role,
                        "ply": ply,
                        "turn": turn,
                        "phase": str(game.phase),
                        "n_legal": len(legal),
                        "played": played,
                        "pattern": pattern_id(flags, played),
                        **flags,
                    }
                )
                prev = played
            else:
                prev = None
        else:
            if not game.terminal:
                try:
                    played_skip = played_at(game, rec, ply)
                except Exception:
                    played_skip = None
                prev = played_skip if isinstance(played_skip, dict) else None
            else:
                prev = None
        try:
            apply_step(game, step, mode=mode)
        except Exception:
            break
    return rows


def score_row(
    db: Any,
    rec: dict[str, Any],
    row: dict[str, Any],
    ref: str,
    names: dict[str, str],
) -> dict[str, Any]:
    ply = int(row["ply"])
    game = replay_to(db, rec, ply)
    played = row["played"]
    t0 = time.perf_counter()
    exp = game.bot_action_explain(ref, seed_for(str(row["game_id"]), ply))
    ms = (time.perf_counter() - t0) * 1000.0
    best = exp.get("chosen")
    v_best = exp.get("value")
    played_c = find_candidate(exp, played)
    best_c = find_candidate(exp, best)
    same = actions_equal(played, best)
    if same:
        loss = 0.0
        v_played = float(v_best) if isinstance(v_best, (int, float)) else None
        scored = True
    elif played_c is not None and best_c is not None:
        v_played = float(played_c.get("root_agg") or 0.0)
        v_ref = float(best_c.get("root_agg") or 0.0)
        loss = max(0.0, v_ref - v_played)
        scored = True
        if isinstance(v_best, (int, float)):
            v_best = float(v_best)
        else:
            v_best = v_ref
    else:
        v_played = None
        loss = None
        scored = False
        if isinstance(v_best, (int, float)):
            v_best = float(v_best)
    out = dict(row)
    out.update(
        {
            "reference": best,
            "v_best": v_best,
            "v_played": v_played,
            "loss": loss,
            "same_as_ref": same,
            "scored": scored,
            "in_candidates": played_c is not None,
            "ms": ms,
            "played_s": render_action(played, names),
            "reference_s": render_action(best, names),
            "ref": ref,
        }
    )
    return out


def iter_jobs(
    db: Any,
    *,
    archives: list[Path],
    captures: Path | None,
    decks: dict[str, dict[str, int]],
    fps: dict[str, str],
    pilots: set[str],
    sample_games: int,
    sample_seed: int,
    shard: int | None,
    shards: int | None,
) -> list[tuple[dict[str, Any], dict[str, str]]]:
    """Return (rec, seat->stem) for matching games, sharded and sampled."""
    games: list[tuple[dict[str, Any], dict[str, str]]] = []
    for path in archives:
        source = path.name
        for header, row in iter_archive_rows(path, stems=set(CONTROL_STEMS)):
            seat_stems: dict[str, str] = {}
            if row["a"] in pilots:
                seat_stems["a"] = row["a"]
            if row["b"] in pilots:
                seat_stems["b"] = row["b"]
            if not seat_stems:
                continue
            rec = archive_rec(header, row, decks, source=source)
            games.append((rec, seat_stems))
    if captures is not None and captures.exists():
        for path in sorted(captures.rglob("*.json")):
            rec = load_capture(path, fps)
            if rec is None:
                continue
            seat_stems = {}
            for seat, key in (("a", "deck_a_name"), ("b", "deck_b_name")):
                stem = rec.get(key)
                if stem in pilots:
                    # 12-13 bot Forest: we want the bot's seat, not the human.
                    # Keep both seats when the stem is in pilots; later filters
                    # use the acting seat.
                    seat_stems[seat] = stem
            if not seat_stems:
                continue
            games.append((rec, seat_stems))
    if shards is not None:
        games = [g for i, g in enumerate(games) if (i % shards) == shard]
    if sample_games and sample_games < len(games):
        rng = random.Random(sample_seed)
        games = rng.sample(games, sample_games)
        games.sort(key=lambda g: str(g[0].get("game_id")))
    return games


def owner_compare(
    db: Any,
    captures: Path,
    fps: dict[str, str],
    policy: str,
    names: dict[str, str],
    out: Path,
    *,
    min_turn: int,
    min_legal: int,
) -> list[dict[str, Any]]:
    """At the owner's Forest decisions, what would M' play?"""
    rows: list[dict[str, Any]] = []
    done = load_done_keys(out)
    files = [
        p
        for p in sorted(captures.rglob("*.json"))
        if capture_pair_hash(p) == OWNER_FOREST_HASH
    ]
    for path in files:
        rec = load_capture(path, fps)
        if rec is None:
            continue
        human = rec.get("human_side") or "a"
        if rec.get("deck_a_name") != FOREST and rec.get("deck_b_name") != FOREST:
            continue
        # Owner piloted Forest on 12-11 (seat a).
        forest_seat = human if rec.get(f"deck_{human}_name") == FOREST else (
            "a" if rec.get("deck_a_name") == FOREST else "b"
        )
        game = new_game(db, rec)
        mode = rec.get("actions_mode") or "capture"
        prev = None
        for ply, step in enumerate(rec["actions"]):
            if game.terminal:
                break
            if str(game.phase) == "mulligan":
                apply_step(game, step, mode=mode)
                prev = None
                continue
            seat = acting_of(game)
            turn = int(game.turn)
            legal = game.legal()
            if seat == forest_seat and turn >= min_turn and len(legal) >= min_legal:
                key = f"owner:{rec['game_id']}:{ply}"
                played = played_at(game, rec, ply)
                if isinstance(played, dict) and key not in done:
                    t0 = time.perf_counter()
                    bot = game.bot_action(policy, seed_for(str(rec["game_id"]), ply, 7))
                    ms = (time.perf_counter() - t0) * 1000.0
                    flags = situation_flags(game, played, prev)
                    differ = not actions_equal(played, bot)
                    row = {
                        "key": key,
                        "game_id": rec["game_id"],
                        "path": rec.get("path"),
                        "ply": ply,
                        "turn": turn,
                        "seat": seat,
                        "n_legal": len(legal),
                        "played": played,
                        "bot": bot,
                        "differ": differ,
                        "played_s": render_action(played, names),
                        "bot_s": render_action(bot, names),
                        "pattern": pattern_id(flags, played),
                        "ms": ms,
                        **flags,
                    }
                    append_jsonl(out, row)
                    rows.append(row)
                    print(
                        f"owner {rec['game_id']} ply {ply} T{turn} "
                        f"{'DIFF' if differ else 'same'} "
                        f"human={row['played_s']} bot={row['bot_s']}",
                        file=sys.stderr,
                    )
                prev = played if isinstance(played, dict) else None
            else:
                try:
                    prev = played_at(game, rec, ply)
                except Exception:
                    prev = None
            apply_step(game, step, mode=mode)
    return rows


def summarize_decisions(rows: list[dict[str, Any]], names: dict[str, str]) -> dict[str, Any]:
    scored = [r for r in rows if r.get("scored") and isinstance(r.get("loss"), (int, float))]
    by_pilot: dict[str, list[dict[str, Any]]] = defaultdict(list)
    for r in scored:
        by_pilot[str(r.get("pilot") or "?")].append(r)

    def pack(group: list[dict[str, Any]]) -> dict[str, Any]:
        losses = [float(r["loss"]) for r in group]
        by_turn: dict[str, list[float]] = defaultdict(list)
        by_kind: dict[str, list[float]] = defaultdict(list)
        for r in group:
            by_turn[str(int(r["turn"]))].append(float(r["loss"]))
            by_kind[kind_label(str(r.get("kind") or action_kind(r.get("played") or {})))].append(
                float(r["loss"])
            )
        patterns: dict[str, list[dict[str, Any]]] = defaultdict(list)
        for r in group:
            patterns[str(r.get("pattern") or "?")].append(r)
        ranked = []
        for pid, items in patterns.items():
            ls = [float(x["loss"]) for x in items]
            examples = sorted(items, key=lambda x: -float(x["loss"]))[:3]
            ranked.append(
                {
                    "id": pid,
                    "title": pattern_title(pid, names),
                    "n": len(items),
                    "mean_loss": mean(ls),
                    "total_loss": sum(ls),
                    "max_loss": max(ls) if ls else 0.0,
                    "examples": [
                        {
                            "game_id": e.get("game_id"),
                            "turn": e.get("turn"),
                            "ply": e.get("ply"),
                            "loss": e.get("loss"),
                            "played": e.get("played_s"),
                            "reference": e.get("reference_s"),
                            "seat_role": e.get("seat_role"),
                            "opp": e.get("opp"),
                        }
                        for e in examples
                    ],
                }
            )
        ranked.sort(key=lambda x: (-x["total_loss"], -x["mean_loss"], -x["n"]))
        return {
            "n": len(group),
            "n_scored": len(group),
            "mean_loss": mean(losses),
            "total_loss": sum(losses),
            "n_loss_gt_0": sum(1 for x in losses if x > 0.01),
            "n_same_as_ref": sum(1 for r in group if r.get("same_as_ref")),
            "mean_ms": mean([float(r["ms"]) for r in group if isinstance(r.get("ms"), (int, float))]),
            "by_turn": {
                t: {"n": len(vs), "mean_loss": mean(vs), "total_loss": sum(vs)}
                for t, vs in sorted(by_turn.items(), key=lambda kv: int(kv[0]))
            },
            "by_kind": {
                k: {"n": len(vs), "mean_loss": mean(vs), "total_loss": sum(vs)}
                for k, vs in sorted(by_kind.items())
            },
            "patterns": ranked[:15],
        }

    census = Counter(r.get("pattern") for r in rows)
    hold = sum(1 for r in rows if r.get("hold_thestae") or r.get("thestae_dump"))
    return {
        "n_rows": len(rows),
        "n_scored": len(scored),
        "census_patterns": census.most_common(20),
        "hold_thestae_n": hold,
        "by_pilot": {k: pack(v) for k, v in sorted(by_pilot.items())},
        "caveat": (
            "The reference is the bot's own net family at a higher budget. "
            "Use these losses to find candidates, not to settle them."
        ),
    }


def summarize_owner(rows: list[dict[str, Any]], names: dict[str, str]) -> dict[str, Any]:
    diffs = [r for r in rows if r.get("differ")]
    by_pat: dict[str, list[dict[str, Any]]] = defaultdict(list)
    for r in diffs:
        by_pat[str(r.get("pattern") or "?")].append(r)
    themes = []
    for pid, items in sorted(by_pat.items(), key=lambda kv: -len(kv[1])):
        themes.append(
            {
                "id": pid,
                "title": pattern_title(pid, names),
                "n": len(items),
                "examples": [
                    {
                        "game_id": e.get("game_id"),
                        "turn": e.get("turn"),
                        "ply": e.get("ply"),
                        "human": e.get("played_s"),
                        "bot": e.get("bot_s"),
                    }
                    for e in items[:5]
                ],
            }
        )
    # Named systematic diffs the brief asked about.
    named = {
        "thestae_timing": [
            r
            for r in diffs
            if r.get("card") == THESTAE or (r.get("bot") and card_of(r["bot"]) == THESTAE)
        ],
        "moelle_return": [r for r in diffs if r.get("moelle_return")],
        "world_of_games": [
            r
            for r in diffs
            if r.get("card") == WORLD_OF_GAMES
            or (r.get("bot") and card_of(r["bot"]) == WORLD_OF_GAMES)
        ],
        "crimson_incense": [
            r
            for r in diffs
            if r.get("card") == CRIMSON_INCENSE
            or (r.get("bot") and card_of(r["bot"]) == CRIMSON_INCENSE)
        ],
    }
    return {
        "n": len(rows),
        "n_differ": len(diffs),
        "rate": (len(diffs) / len(rows)) if rows else 0.0,
        "themes": themes[:20],
        "named": {
            k: [
                {
                    "game_id": r.get("game_id"),
                    "turn": r.get("turn"),
                    "ply": r.get("ply"),
                    "human": r.get("played_s"),
                    "bot": r.get("bot_s"),
                    "hold_thestae": r.get("hold_thestae"),
                    "thestae_dump": r.get("thestae_dump"),
                }
                for r in v
            ]
            for k, v in named.items()
        },
    }


def summarize_rule_breaks(rows: list[dict[str, Any]]) -> dict[str, Any]:
    """How often recorded Forest plays break each owner principle."""
    forest = [r for r in rows if r.get("pilot") == FOREST]
    out: dict[str, Any] = {"n_forest": len(forest), "rules": {}}
    for rule in RULE_ORDER:
        applies = [r for r in forest if r.get(f"rule_{rule.name}_applies")]
        broken = [r for r in applies if r.get(f"rule_{rule.name}_broken")]
        constrains = [r for r in forest if r.get(f"rule_{rule.name}_constrains")]
        turns_a = {(r.get("source"), r.get("game_id"), r.get("turn")) for r in applies}
        turns_b = {(r.get("source"), r.get("game_id"), r.get("turn")) for r in broken}
        turns_c = {(r.get("source"), r.get("game_id"), r.get("turn")) for r in constrains}
        by_turn: dict[int, dict[str, int]] = defaultdict(lambda: {"applies": 0, "broken": 0})
        by_role: dict[str, dict[str, int]] = defaultdict(lambda: {"applies": 0, "broken": 0})
        by_pat: Counter[str] = Counter()
        by_card: Counter[str] = Counter()
        for r in applies:
            t = int(r.get("turn") or 0)
            role = str(r.get("seat_role") or "?")
            by_turn[t]["applies"] += 1
            by_role[role]["applies"] += 1
        for r in broken:
            t = int(r.get("turn") or 0)
            role = str(r.get("seat_role") or "?")
            by_turn[t]["broken"] += 1
            by_role[role]["broken"] += 1
            by_pat[str(r.get("pattern") or r.get("kind") or "?")] += 1
            if r.get("card"):
                by_card[str(r["card"])] += 1
        n_a, n_b = len(applies), len(broken)
        out["rules"][rule.name] = {
            "mode": rule.mode,
            "description": rule.description,
            "plies_apply": n_a,
            "plies_broken": n_b,
            "plies_constrain": len(constrains),
            "break_rate": (n_b / n_a) if n_a else 0.0,
            "turns_apply": len(turns_a),
            "turns_broken": len(turns_b),
            "turns_constrain": len(turns_c),
            "by_turn": {str(k): v for k, v in sorted(by_turn.items())},
            "by_seat_role": dict(by_role),
            "broken_patterns": by_pat.most_common(12),
            "broken_cards": by_card.most_common(12),
        }
    return out


def print_rule_audit(audit: dict[str, Any]) -> None:
    print(f"\n## rule audit  forest_plies={audit.get('n_forest')}")
    for name, pack in (audit.get("rules") or {}).items():
        print(
            f"  {name} ({pack['mode']}): applies={pack['plies_apply']} "
            f"broken={pack['plies_broken']} "
            f"rate={pack['break_rate']:.2%} "
            f"constrain_plies={pack.get('plies_constrain')} "
            f"turns_apply/broken/constrain="
            f"{pack['turns_apply']}/{pack['turns_broken']}/{pack.get('turns_constrain')}"
        )
        for t, s in (pack.get("by_turn") or {}).items():
            if s["applies"]:
                print(
                    f"    T{t}: {s['broken']}/{s['applies']} "
                    f"({(s['broken']/s['applies']):.0%})"
                )
        for role, s in (pack.get("by_seat_role") or {}).items():
            if s["applies"]:
                print(f"    {role}: {s['broken']}/{s['applies']}")
        for pid, n in pack.get("broken_patterns") or []:
            print(f"    break {pid} ×{n}")


def print_summary(summary: dict[str, Any]) -> None:
    print(summary.get("caveat") or "")
    print(f"rows={summary.get('n_rows')} scored={summary.get('n_scored')} "
          f"hold_thestae={summary.get('hold_thestae_n')}")
    for pilot, pack in (summary.get("by_pilot") or {}).items():
        print(f"\n## {pilot}")
        print(
            f"n={pack['n']} mean_loss={pack['mean_loss']:.3f} "
            f"total={pack['total_loss']:.2f} "
            f"same_as_ref={pack['n_same_as_ref']} mean_ms={pack['mean_ms']:.0f}"
        )
        print("by turn:")
        for t, s in pack["by_turn"].items():
            print(f"  T{t}: n={s['n']} mean={s['mean_loss']:.3f} total={s['total_loss']:.2f}")
        print("by kind:")
        for k, s in pack["by_kind"].items():
            print(f"  {k}: n={s['n']} mean={s['mean_loss']:.3f} total={s['total_loss']:.2f}")
        print("top patterns:")
        for i, pat in enumerate(pack["patterns"], 1):
            print(
                f"  {i:2d}. {pat['title']}  n={pat['n']} "
                f"mean={pat['mean_loss']:.3f} total={pat['total_loss']:.2f}"
            )
            for ex in pat["examples"][:2]:
                print(
                    f"      e.g. {ex['game_id']} T{ex['turn']} "
                    f"played={ex['played']} ref={ex['reference']} loss={ex['loss']}"
                )


def main(argv: list[str] | None = None) -> int:
    args = parse_args(argv)
    try:
        shards = _check_shards(args.shard, args.shards)
    except SystemExit as e:
        print(e, file=sys.stderr)
        return 2
    import arena

    db = arena.load_cards(str(args.cards))
    decks = load_deck_files(args.decks_dir, None)
    fps = deck_fingerprints(args.decks_dir)
    names = load_card_names(args.cards)
    pilots = set(args.pilot) if args.pilot else set(CONTROL_STEMS)
    ref = args.ref or ref_spec(threads=args.threads)
    policy = args.policy or m_prime_spec(threads=args.threads)

    if args.rule_audit:
        args.census_only = True
        args.min_turn = 1
        args.min_legal = 2
        if not args.pilot:
            pilots = {FOREST}

    if args.analyze and not args.archive and args.captures is None and not args.owner:
        rows = load_jsonl_many([args.out])
        summary = summarize_decisions(rows, names)
        print_summary(summary)
        if args.json_out:
            args.json_out.write_text(json.dumps(summary, indent=2) + "\n", encoding="utf-8")
        return 0

    if args.owner_only:
        jobs = []
    else:
        jobs = iter_jobs(
            db,
            archives=list(args.archive),
            captures=None if args.owner_only else args.captures,
            decks=decks,
            fps=fps,
            pilots=pilots,
            sample_games=args.sample_games,
            sample_seed=args.sample_seed,
            shard=args.shard,
            shards=shards,
        )
    print(f"games={len(jobs)} pilots={sorted(pilots)} ref={ref}", file=sys.stderr)

    collected: list[dict[str, Any]] = []
    rec_by_id: dict[str, dict[str, Any]] = {}
    for rec, seat_stems in jobs:
        rec_by_id[f"{rec['source']}:{rec['game_id']}"] = rec
        try:
            collected.extend(
                collect_game_decisions(
                    db,
                    rec,
                    pilots=seat_stems,
                    min_turn=args.min_turn,
                    min_legal=args.min_legal,
                )
            )
        except Exception as exc:
            print(f"skip {rec.get('game_id')}: {type(exc).__name__}: {exc}", file=sys.stderr)
    print(f"decisions={len(collected)}", file=sys.stderr)

    if args.rule_audit:
        audit = summarize_rule_breaks(collected)
        print_rule_audit(audit)
        if args.json_out:
            args.json_out.parent.mkdir(parents=True, exist_ok=True)
            args.json_out.write_text(json.dumps(audit, indent=2) + "\n", encoding="utf-8")
            print(f"rule-audit -> {args.json_out}", file=sys.stderr)
        if args.out:
            # Compact one-row-per-break so the huge census is not required.
            args.out.parent.mkdir(parents=True, exist_ok=True)
            n_br = 0
            with args.out.open("w", encoding="utf-8") as f:
                for r in collected:
                    broken = r.get("rules_broken") or []
                    if not broken and not (r.get("rules_apply") or []):
                        continue
                    slim = {
                        "key": r.get("key"),
                        "source": r.get("source"),
                        "game_id": r.get("game_id"),
                        "turn": r.get("turn"),
                        "ply": r.get("ply"),
                        "seat_role": r.get("seat_role"),
                        "pattern": r.get("pattern"),
                        "card": r.get("card"),
                        "rules_apply": r.get("rules_apply"),
                        "rules_broken": broken,
                        "rules_constrain": r.get("rules_constrain"),
                        "source_path": r.get("path"),
                        "seat": r.get("seat"),
                        "n_legal": r.get("n_legal"),
                        "seed": r.get("seed"),
                        "deck_a": r.get("deck_a"),
                        "deck_b": r.get("deck_b"),
                        "first": r.get("first"),
                    }
                    if broken or r.get("rules_apply"):
                        f.write(json.dumps(slim, separators=(",", ":")) + "\n")
                        n_br += 1
            print(f"wrote {n_br} apply/break rows -> {args.out}", file=sys.stderr)
        return 0

    todo = collected
    if args.score_limit and args.score_limit < len(todo):
        rng = random.Random(args.sample_seed + 99)
        prefer, rest = [], []
        if args.prefer_hold:
            for r in todo:
                if r.get("hold_thestae") or r.get("thestae_dump") or r.get("moelle_return"):
                    prefer.append(r)
                else:
                    rest.append(r)
        else:
            rest = list(todo)
        # One hold-Thestae ply per game so we do not spend the budget on one turn.
        if prefer:
            by_g: dict[str, list[dict[str, Any]]] = defaultdict(list)
            for r in prefer:
                by_g[f"{r.get('source')}:{r.get('game_id')}"].append(r)
            prefer_u = []
            for items in by_g.values():
                items.sort(key=lambda x: int(x.get("ply") or 0))
                prefer_u.append(items[0])
            rng.shuffle(prefer_u)
            prefer = prefer_u
        by_p: dict[str, list[dict[str, Any]]] = defaultdict(list)
        for r in rest:
            by_p[str(r.get("pilot"))].append(r)
        n_pref = min(len(prefer), max(1, args.score_limit // 3)) if prefer else 0
        picked = prefer[:n_pref]
        remain = args.score_limit - len(picked)
        share = max(1, remain // max(1, len(by_p))) if remain else 0
        for stem, items in by_p.items():
            n = min(len(items), share)
            if n:
                picked.extend(rng.sample(items, n) if n < len(items) else items)
        todo = picked[: args.score_limit]

    done = load_done_keys(args.out)
    n_write = 0
    t_all = time.perf_counter()
    for i, row in enumerate(todo):
        if row["key"] in done:
            continue
        rec = rec_by_id.get(f"{row['source']}:{row['game_id']}")
        if rec is None:
            continue
        if args.census_only:
            out = dict(row)
            out["scored"] = False
        else:
            out = score_row(db, rec, row, ref, names)
        append_jsonl(args.out, out)
        n_write += 1
        if not args.census_only:
            loss = out.get("loss")
            print(
                f"[{i+1}/{len(todo)}] {out['pilot']} T{out['turn']} "
                f"{out.get('played_s')} loss={loss} {out.get('ms', 0):.0f}ms",
                file=sys.stderr,
            )
    print(
        f"wrote {n_write} rows in {time.perf_counter() - t_all:.1f}s",
        file=sys.stderr,
    )

    owner_rows: list[dict[str, Any]] = []
    if args.owner:
        if args.captures is None:
            print("error: --owner needs --captures", file=sys.stderr)
            return 2
        owner_out = args.owner_out or args.out.with_name(args.out.stem + ".owner.jsonl")
        owner_rows = owner_compare(
            db,
            args.captures,
            fps,
            policy,
            names,
            owner_out,
            min_turn=args.min_turn,
            min_legal=args.min_legal,
        )
        print(f"owner rows={len(owner_rows)} -> {owner_out}", file=sys.stderr)

    if args.analyze:
        rows = load_jsonl_many([args.out])
        summary = summarize_decisions(rows, names)
        if owner_rows:
            summary["owner"] = summarize_owner(owner_rows, names)
        elif args.owner_out and args.owner_out.is_file():
            summary["owner"] = summarize_owner(load_jsonl(args.owner_out), names)
        print_summary(summary)
        if summary.get("owner"):
            own = summary["owner"]
            print(f"\n## owner vs M'  n={own['n']} differ={own['n_differ']} "
                  f"rate={own['rate']:.2f}")
        if args.json_out:
            args.json_out.write_text(json.dumps(summary, indent=2) + "\n", encoding="utf-8")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())

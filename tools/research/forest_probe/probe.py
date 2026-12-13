#!/usr/bin/env python3
"""Paired outcome probe: M' vs M' with a hypothesis rule on one arm.

For each archive position where a rule applies, two arms share a determinized
world: (a) M' unrestricted, (b) M' with the rule for the rest of that turn.
Then both seats play M' to the end. Same seeds across arms.
"""

from __future__ import annotations

import argparse
import json
import sys
import time
from pathlib import Path
from typing import Any

from common import (
    BOT_FOREST_HASH,
    CONTROL_STEMS,
    FOREST,
    OWNER_FOREST_HASH,
    ROOT,
    acting_of,
    append_jsonl,
    archive_rec,
    capture_pair_hash,
    deck_fingerprints,
    iter_archive_rows,
    load_capture,
    load_done_keys,
    load_jsonl,
    m_prime_spec,
    mix_seed,
    new_game,
    apply_step,
    outcome_score,
    replay_to,
)
from matchup import load_deck_files
from rules import RULE_ORDER, Rule, decide_with_rule, get_rule, r5_search_report


def parse_args(argv: list[str] | None = None) -> argparse.Namespace:
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("--cards", type=Path, default=ROOT / "cards")
    p.add_argument("--decks-dir", type=Path, default=ROOT / "oracle" / "decks")
    p.add_argument("--archive", action="append", default=[], type=Path)
    p.add_argument("--captures", type=Path, default=None)
    p.add_argument(
        "--positions",
        type=Path,
        default=None,
        help="JSONL of positions (from this script --collect). Else collect from archives.",
    )
    p.add_argument("--collect-out", type=Path, default=None, help="write collected positions")
    p.add_argument("--out", type=Path, default=None, help="probe JSONL (one row per position)")
    p.add_argument("--rule", default="hold_thestae")
    p.add_argument(
        "--rules",
        default=None,
        help="comma-separated rule names; used with --collect-only / --collect-all",
    )
    p.add_argument(
        "--collect-all",
        action="store_true",
        help="collect positions for every registered rule (R1–R6)",
    )
    p.add_argument("--policy", default=None, help="M' spec for both arms and playout")
    p.add_argument("--playout-policy", default=None, help="default: same as --policy")
    p.add_argument("--threads", type=int, default=1)
    p.add_argument("--seeds", type=int, default=24, dest="n_seeds")
    p.add_argument("--seed", type=int, default=1, help="base mix seed")
    p.add_argument("--max-actions", type=int, default=400)
    p.add_argument("--limit", type=int, default=0, help="max positions (0 = all)")
    p.add_argument("--turn-start-only", action="store_true", default=True)
    p.add_argument("--any-ply", action="store_true", help="keep every ply the rule applies")
    p.add_argument("--shard", type=int, default=None)
    p.add_argument("--shards", type=int, default=None)
    p.add_argument("--collect-only", action="store_true")
    p.add_argument(
        "--sizing",
        action="store_true",
        help="time one position × 2 seeds and print a 100×24 / 28-thread estimate",
    )
    return p.parse_args(argv)


def _check_shards(shard: int | None, shards: int | None) -> None:
    if (shard is None) ^ (shards is None):
        raise SystemExit("error: --shard and --shards must be given together")
    if shards is not None and (shards < 1 or shard < 0 or shard >= shards):
        raise SystemExit("error: require 0 <= --shard < --shards")


def collect_positions(
    db: Any,
    *,
    archives: list[Path],
    captures: Path | None,
    decks: dict[str, dict[str, int]],
    fps: dict[str, str],
    rule: Rule | None = None,
    rules: list[Rule] | None = None,
    turn_start_only: bool,
) -> list[dict[str, Any]]:
    positions: list[dict[str, Any]] = []
    seen_turn: set[tuple[str, str, int]] = set()
    rule_list = list(rules) if rules else ([rule] if rule is not None else list(RULE_ORDER))

    def consider(rec: dict[str, Any], seat_stems: dict[str, str]) -> None:
        game = new_game(db, rec)
        mode = rec.get("actions_mode") or "capture"
        actions = rec["actions"]
        first = rec.get("first") or "coin"
        for ply, step in enumerate(actions):
            if game.terminal:
                break
            if str(game.phase) == "mulligan":
                try:
                    apply_step(game, step, mode=mode)
                except Exception:
                    break
                continue
            seat = acting_of(game)
            if seat_stems.get(seat) == FOREST:
                turn = int(game.turn)
                legal = game.legal()
                if turn >= 1 and len(legal) >= 2:
                    for cr in rule_list:
                        try:
                            hits = cr.constrains(game)
                        except Exception:
                            hits = False
                        if not hits:
                            continue
                        key = (cr.name, str(rec["game_id"]), turn)
                        if turn_start_only and key in seen_turn:
                            continue
                        seen_turn.add(key)
                        info = ((game.full().get("players") or {}).get(seat) or {})
                        is_second = bool(info.get("is_second"))
                        if first == "coin":
                            seat_role = "second" if is_second else "first"
                        else:
                            seat_role = "first" if seat == first else "second"
                        positions.append(
                            {
                                "key": (
                                    f"{rec['source']}:{rec['game_id']}:"
                                    f"T{turn}:p{ply}:{cr.name}"
                                ),
                                "source": rec["source"],
                                "game_id": rec["game_id"],
                                "seed": rec["seed"],
                                "deck_a": rec.get("deck_a_name"),
                                "deck_b": rec.get("deck_b_name"),
                                "first": rec.get("first"),
                                "path": rec.get("path"),
                                "ply": ply,
                                "turn": turn,
                                "seat": seat,
                                "seat_role": seat_role,
                                "rule": cr.name,
                                "n_legal": len(legal),
                                "archive": rec.get("source"),
                            }
                        )
            try:
                apply_step(game, step, mode=mode)
            except Exception:
                break

    for path in archives:
        source = path.name
        for header, row in iter_archive_rows(path, stems={FOREST}):
            seat_stems: dict[str, str] = {}
            if row["a"] == FOREST:
                seat_stems["a"] = FOREST
            if row["b"] == FOREST:
                seat_stems["b"] = FOREST
            if not seat_stems:
                continue
            rec = archive_rec(header, row, decks, source=source)
            try:
                consider(rec, seat_stems)
            except Exception as exc:
                print(f"skip {rec.get('game_id')}: {type(exc).__name__}: {exc}", file=sys.stderr)
    if captures is not None and captures.exists():
        for path in sorted(captures.rglob("*.json")):
            rec = load_capture(path, fps)
            if rec is None:
                continue
            h = capture_pair_hash(path)
            if h == OWNER_FOREST_HASH:
                continue  # human Forest, not M'
            seat_stems = {}
            if h == BOT_FOREST_HASH:
                bot = rec.get("bot_side") or "b"
                if rec.get(f"deck_{bot}_name") == FOREST:
                    seat_stems[bot] = FOREST
            else:
                if rec.get("deck_a_name") == FOREST:
                    seat_stems["a"] = FOREST
                if rec.get("deck_b_name") == FOREST:
                    seat_stems["b"] = FOREST
            if seat_stems:
                try:
                    consider(rec, seat_stems)
                except Exception as exc:
                    print(f"skip {rec.get('game_id')}: {type(exc).__name__}: {exc}", file=sys.stderr)
    return positions


def rec_for_position(
    pos: dict[str, Any],
    *,
    archives: list[Path],
    captures: Path | None,
    decks: dict[str, dict[str, int]],
    fps: dict[str, str],
    cache: dict[str, dict[str, Any]],
) -> dict[str, Any] | None:
    gid = pos["game_id"]
    ck = f"{pos.get('source')}:{gid}"
    if ck in cache:
        return cache[ck]
    pth = pos.get("path")
    if pth:
        rec = load_capture(Path(pth), fps)
        if rec is not None:
            cache[ck] = rec
            return rec
    source = str(pos.get("source") or pos.get("archive") or "")
    ordered = list(archives)
    if source:
        ordered = sorted(archives, key=lambda p: 0 if p.name == source else 1)
    for path in ordered:
        for header, row in iter_archive_rows(path, stems=set(CONTROL_STEMS)):
            rec = archive_rec(header, row, decks, source=path.name)
            if rec["game_id"] == gid and (
                not pos.get("source") or path.name == pos.get("source")
            ):
                cache[ck] = rec
                return rec
    if captures is not None and captures.exists():
        for path in sorted(captures.rglob("*.json")):
            rec = load_capture(path, fps)
            if rec is not None and rec["game_id"] == gid:
                cache[ck] = rec
                return rec
    return None


def play_to_end(
    game: Any,
    policy: str,
    action_seed: int,
    *,
    rule: Rule | None,
    rule_seat: str | None,
    rule_turn: int | None,
    max_actions: int,
) -> None:
    n = 0
    while not game.terminal and n < max_actions:
        seat = acting_of(game)
        turn = int(game.turn)
        use_rule = (
            rule is not None
            and seat == rule_seat
            and turn == rule_turn
        )
        seed = mix_seed(action_seed, n)
        if use_rule:
            act, _, _ = decide_with_rule(game, policy, seed, rule)
        else:
            act = game.bot_action(policy, seed)
        game.apply(act)
        n += 1


def probe_position(
    db: Any,
    rec: dict[str, Any],
    pos: dict[str, Any],
    *,
    policy: str,
    playout: str,
    rule: Rule,
    n_seeds: int,
    seed0: int,
    max_actions: int,
) -> dict[str, Any]:
    game0 = replay_to(db, rec, int(pos["ply"]))
    seat = pos["seat"]
    turn = int(pos["turn"])
    outcomes_a: list[float] = []
    outcomes_b: list[float] = []
    winners_a: list[str | None] = []
    winners_b: list[str | None] = []
    rewritten = 0
    r5_rows: list[dict[str, Any]] = []
    t0 = time.perf_counter()
    for r in range(n_seeds):
        world_seed = mix_seed(int(seed0), int(pos["seed"]), int(pos["ply"]), r, 0xDE7)
        root = game0.determinize(policy, world_seed)
        # Arm a: unrestricted.
        ga = root.clone()
        if rule.name == "dig_outs":
            exp_a = ga.bot_action_explain(playout, mix_seed(world_seed, 0xA, 0))
            r5_rows.append(r5_search_report(ga, exp_a))
            ga.apply(exp_a.get("chosen") or exp_a.get("action"))
            if not ga.terminal:
                play_to_end(
                    ga,
                    playout,
                    mix_seed(world_seed, 0xA, 1),
                    rule=None,
                    rule_seat=None,
                    rule_turn=None,
                    max_actions=max_actions,
                )
        else:
            play_to_end(
                ga,
                playout,
                mix_seed(world_seed, 0xA),
                rule=None,
                rule_seat=None,
                rule_turn=None,
                max_actions=max_actions,
            )
        # Arm b: rule for the rest of this turn, then unrestricted.
        gb = root.clone()
        # Count whether the first decision is rewritten.
        first = decide_with_rule(gb, playout, mix_seed(world_seed, 0xB, 0), rule)
        if first[2]:
            rewritten += 1
        gb.apply(first[0])
        if not gb.terminal:
            play_to_end(
                gb,
                playout,
                mix_seed(world_seed, 0xB, 1),
                rule=rule,
                rule_seat=seat,
                rule_turn=turn,
                max_actions=max_actions,
            )
        wa = ga.winner
        wb = gb.winner
        winners_a.append(wa)
        winners_b.append(wb)
        outcomes_a.append(outcome_score(wa, seat))
        outcomes_b.append(outcome_score(wb, seat))
    elapsed = time.perf_counter() - t0
    diffs = [a - b for a, b in zip(outcomes_a, outcomes_b)]
    return {
        "key": pos["key"],
        "game_id": pos["game_id"],
        "source": pos.get("source"),
        "ply": pos["ply"],
        "turn": pos["turn"],
        "seat": seat,
        "seat_role": pos.get("seat_role"),
        "deck_a": pos.get("deck_a"),
        "deck_b": pos.get("deck_b"),
        "rule": rule.name,
        "n_seeds": n_seeds,
        "rewritten_first": rewritten,
        "outcomes_a": outcomes_a,
        "outcomes_b": outcomes_b,
        "diffs": diffs,
        "winners_a": winners_a,
        "winners_b": winners_b,
        "mean_a": sum(outcomes_a) / len(outcomes_a),
        "mean_b": sum(outcomes_b) / len(outcomes_b),
        "mean_diff": sum(diffs) / len(diffs),
        "seconds": elapsed,
        "seconds_per_seed": elapsed / n_seeds,
        "policy": policy,
        "playout_policy": playout,
        **(
            {
                "r5_draw_explored_frac": (
                    sum(1 for x in r5_rows if x.get("draw_explored")) / len(r5_rows)
                ),
                "r5_chosen_is_draw_frac": (
                    sum(1 for x in r5_rows if x.get("chosen_is_draw")) / len(r5_rows)
                ),
                "r5_mean_p_out": (
                    sum(float(x.get("p_out_in_one_draw") or 0.0) for x in r5_rows)
                    / len(r5_rows)
                ),
                "r5_mean_draw_candidates": (
                    sum(int(x.get("draw_candidates") or 0) for x in r5_rows) / len(r5_rows)
                ),
                "r5_mean_k_searched": (
                    sum(int(x.get("k_searched") or 0) for x in r5_rows) / len(r5_rows)
                ),
                "r5_mean_n_candidates": (
                    sum(int(x.get("n_candidates") or 0) for x in r5_rows) / len(r5_rows)
                ),
                "r5_mean_deck_outs": (
                    sum(
                        int(x.get("deck_virewind") or 0) + int(x.get("deck_magachiyo") or 0)
                        for x in r5_rows
                    )
                    / len(r5_rows)
                ),
            }
            if r5_rows
            else {}
        ),
    }


def shard_slice(
    items: list[Any], shard: int | None, shards: int | None
) -> list[Any]:
    if shards is None:
        return items
    return [x for i, x in enumerate(items) if (i % shards) == shard]


def main(argv: list[str] | None = None) -> int:
    args = parse_args(argv)
    try:
        _check_shards(args.shard, args.shards)
    except SystemExit as e:
        print(e, file=sys.stderr)
        return 2
    import arena

    db = arena.load_cards(str(args.cards))
    decks = load_deck_files(args.decks_dir, None)
    fps = deck_fingerprints(args.decks_dir)
    if args.collect_all:
        collect_rules = list(RULE_ORDER)
    elif args.rules:
        collect_rules = [get_rule(n.strip()) for n in args.rules.split(",") if n.strip()]
    else:
        collect_rules = [get_rule(args.rule)]
    rule = collect_rules[0]
    policy = args.policy or m_prime_spec(threads=args.threads)
    playout = args.playout_policy or policy
    turn_start_only = not args.any_ply

    if args.positions and args.positions.is_file():
        positions = load_jsonl(args.positions)
        want = {r.name for r in collect_rules}
        positions = [p for p in positions if p.get("rule", rule.name) in want]
        if not args.collect_all and not args.rules:
            positions = [p for p in positions if p.get("rule", rule.name) == rule.name]
    else:
        if not args.archive and args.captures is None:
            print("error: need --positions or --archive/--captures", file=sys.stderr)
            return 2
        positions = collect_positions(
            db,
            archives=list(args.archive),
            captures=args.captures,
            decks=decks,
            fps=fps,
            rules=collect_rules,
            turn_start_only=turn_start_only,
        )
        by: dict[str, int] = {}
        for p in positions:
            by[str(p.get("rule") or "?")] = by.get(str(p.get("rule") or "?"), 0) + 1
        for name, n in sorted(by.items()):
            print(f"collected {n} {name} positions", file=sys.stderr)
        if args.collect_out:
            args.collect_out.parent.mkdir(parents=True, exist_ok=True)
            with args.collect_out.open("w", encoding="utf-8") as f:
                for p in positions:
                    f.write(json.dumps(p, separators=(",", ":")) + "\n")
            print(f"collected {len(positions)} positions -> {args.collect_out}", file=sys.stderr)

    if args.collect_only:
        by = {}
        for p in positions:
            by[p.get("rule") or "?"] = by.get(p.get("rule") or "?", 0) + 1
        print("positions=" + " ".join(f"{k}={v}" for k, v in sorted(by.items())))
        print(f"positions_total={len(positions)}")
        return 0

    if args.out is None:
        print("error: --out is required unless --collect-only", file=sys.stderr)
        return 2

    positions = shard_slice(positions, args.shard, args.shards)
    if args.limit:
        positions = positions[: args.limit]
    if args.sizing and positions:
        positions = positions[:1]
        args.n_seeds = min(args.n_seeds, 2)

    done = load_done_keys(args.out)
    todo = [p for p in positions if str(p.get("key")) not in done]
    print(
        f"positions planned={len(positions)} todo={len(todo)} "
        f"seeds={args.n_seeds} rule={rule.name}",
        file=sys.stderr,
    )
    cache: dict[str, dict[str, Any]] = {}
    t_all = time.perf_counter()
    n_write = 0
    for pos in todo:
        rec = rec_for_position(
            pos,
            archives=list(args.archive),
            captures=args.captures,
            decks=decks,
            fps=fps,
            cache=cache,
        )
        if rec is None:
            print(f"skip missing rec {pos.get('key')}", file=sys.stderr)
            continue  # cannot reconstruct this position
        row_rule = get_rule(str(pos.get("rule") or rule.name))
        row = probe_position(
            db,
            rec,
            pos,
            policy=policy,
            playout=playout,
            rule=row_rule,
            n_seeds=args.n_seeds,
            seed0=args.seed,
            max_actions=args.max_actions,
        )
        append_jsonl(args.out, row)
        n_write += 1
        print(
            f"{row['key']} mean_a={row['mean_a']:.3f} mean_b={row['mean_b']:.3f} "
            f"diff={row['mean_diff']:+.3f} {row['seconds']:.1f}s",
            file=sys.stderr,
        )
    elapsed = time.perf_counter() - t_all
    print(f"wrote {n_write} positions in {elapsed:.1f}s", file=sys.stderr)
    if args.sizing and n_write:
        per = elapsed / max(1, args.n_seeds)
        # 100 positions × 24 seeds, 28 shards ≈ 4 positions/shard, sequential.
        pos, seeds, threads = 100, 24, 28
        wall = (pos / threads) * seeds * (per)
        print(
            f"sizing: {per:.2f} s/seed-arm-pair (2 arms, {args.n_seeds} seeds timed). "
            f"{pos} positions × {seeds} seeds on {threads} threads ≈ {wall/3600:.2f} h wall "
            f"(one process per shard, threads=1 in spec).",
            file=sys.stderr,
        )
    return 0


if __name__ == "__main__":
    raise SystemExit(main())

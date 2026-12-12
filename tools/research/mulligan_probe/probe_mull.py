#!/usr/bin/env python3
"""Probe the bot's opening mulligan: leaf scores vs played-out judgement.

No engine change. Uses only the `arena` Game API that exists on
`aace69ac` (the box's older build) as well as HEAD:

  load_cards, Game(db, seed, deck_a, deck_b, first, opening_hands),
  legal, legal_engine, apply, bot_action, determinize, evaluate, clone,
  reseed, phase, active, turn, terminal, winner

`Game.snapshot()` is used only to read the bot's own opening hand (card
ids and costs), which the bot can see at the mulligan. Deck order and
the opponent's hidden cards are never used for a decision; every leaf
sample and every playout starts from a determinized copy.

`Game.determinize` calls `determinize_block` with `me = state.active`.
During the second player's mulligan `active` is still the first player
(`apply_mulligan` does not update it), so a naive `determinize` would
reshuffle the bot's hand. That case is rebuilt with the bot's known
hand pinned — see `determinize_from_bot`.
"""

from __future__ import annotations

import argparse
import json
import math
import random
import sys
import time
from pathlib import Path
from typing import Any, Iterable

_HERE = Path(__file__).resolve().parent
_ROOT = _HERE.parents[2]
_PY = _ROOT / "py"
if str(_HERE) not in sys.path:
    sys.path.insert(0, str(_HERE))
if str(_PY) not in sys.path:
    sys.path.insert(0, str(_PY))

from matchup import (  # noqa: E402
    load_deck_files,
    resolve_deck_stems,
    repo_root,
)

# Served M' with threads=1 (the brief). The box may override `net=`.
DEFAULT_POLICY = (
    "h0:nodes=32000,horizon=3,k=8,tkill=10000,tkroll=8,hbcheck=2000,"
    "fuseguard=1,okill=15,hbk=16,alloc=world,threads=1,lostrank=4000,"
    "order=h0-order-v59,oorder=h0-order-v59,oopen=1,onext=0,deal=block,"
    "net=h0-value-v106,mull=leaf,mulls=256,osteps=12"
)
DEFAULT_PLAYOUT_K = 4
DEFAULT_PLAYOUT_NODES = 8000
VALUE_SCALE = 60.0
KEEP_ALL = (False, False, False, False)
RETURN_ALL = (True, True, True, True)
# Rust `mull_leaf_position_after_mask` walks at most 8 steps while
# `s.active != me` (pass the opponent's first turn / start-of-turn choices).
LEAF_PASS_STEPS = 8


def splitmix64(x: int) -> tuple[int, int]:
    x = (x + 0x9E3779B97F4A7C15) & 0xFFFFFFFFFFFFFFFF
    z = x
    z = (z ^ (z >> 30)) * 0xBF58476D1CE4E5B9 & 0xFFFFFFFFFFFFFFFF
    z = (z ^ (z >> 27)) * 0x94D049BB133111EB & 0xFFFFFFFFFFFFFFFF
    return x, (z ^ (z >> 31)) & 0xFFFFFFFFFFFFFFFF


def mix_seed(*parts: int) -> int:
    x = 0
    for p in parts:
        x, z = splitmix64(x ^ (int(p) & 0xFFFFFFFFFFFFFFFF))
        x = z
    return x if x else 1


def spec_parts(spec: str) -> tuple[str, list[tuple[str, str | None]]]:
    raw = spec.strip()
    if raw == "h0" or raw.startswith("h0:"):
        prefix = "h0"
        body = raw[2:]
        if body.startswith(":"):
            body = body[1:]
    else:
        return raw, []
    out: list[tuple[str, str | None]] = []
    if not body:
        return prefix, out
    for part in body.split(","):
        part = part.strip()
        if not part:
            continue
        if "=" in part:
            k, v = part.split("=", 1)
            out.append((k, v))
        else:
            out.append((part, None))
    return prefix, out


def spec_get(spec: str, key: str) -> str | None:
    _, parts = spec_parts(spec)
    found: str | None = None
    for k, v in parts:
        if k == key:
            found = v
    return found


def spec_override(spec: str, **kwargs: Any) -> str:
    prefix, parts = spec_parts(spec)
    if prefix != "h0" and not spec.startswith("h0"):
        return spec
    kv = dict(parts)
    order = [k for k, _ in parts]
    for k, v in kwargs.items():
        if k not in kv:
            order.append(k)
        kv[k] = None if v is None else str(v)
    bits: list[str] = []
    for k in order:
        v = kv[k]
        bits.append(k if v is None else f"{k}={v}")
    return "h0:" + ",".join(bits) if bits else "h0"


def default_playout_policy(policy: str) -> str:
    return spec_override(policy, k=DEFAULT_PLAYOUT_K, nodes=DEFAULT_PLAYOUT_NODES)


def leaf_scale(policy: str, repo: Path, default: float = VALUE_SCALE) -> float:
    """`evaluate` returns `scale * tanh(...)`. Builtin nets are scale=60."""
    net = spec_get(policy, "net")
    if not net:
        return default
    candidates = [Path(net), repo / net, repo / "engine" / "models" / f"{net}.json"]
    for path in candidates:
        if not path.is_file():
            continue
        try:
            data = json.loads(path.read_text(encoding="utf-8"))
        except (OSError, json.JSONDecodeError):
            continue
        if isinstance(data, dict) and "scale" in data:
            try:
                return float(data["scale"])
            except (TypeError, ValueError):
                pass
    return default


def p_win_from_value(v: float, scale: float = VALUE_SCALE) -> float:
    if scale <= 0:
        return 0.5
    clipped = max(-scale, min(scale, float(v)))
    return 0.5 * (1.0 + clipped / scale)


def terminal_p_win(game: Any, bot: str) -> float:
    w = game.winner
    if w == bot:
        return 1.0
    if w is None:
        return 0.5
    return 0.0


def swap_of(action: dict[str, Any] | None) -> tuple[bool, ...] | None:
    if not isinstance(action, dict):
        return None
    mull = action.get("mulligan")
    if not isinstance(mull, dict):
        return None
    swap = mull.get("swap")
    if not isinstance(swap, list) or len(swap) != 4:
        return None
    return tuple(bool(x) for x in swap)


def mulligan_player(game: Any) -> str | None:
    if game.phase != "mulligan":
        return None
    legal = game.legal_engine()
    if not legal:
        return None
    mull = legal[0].get("mulligan") if isinstance(legal[0], dict) else None
    if isinstance(mull, dict) and mull.get("player") in ("a", "b"):
        return str(mull["player"])
    return game.active


def find_keep_all(legal: list[dict[str, Any]]) -> dict[str, Any] | None:
    for act in legal:
        if swap_of(act) == KEEP_ALL:
            return act
    return legal[0] if legal else None


def find_end_turn(legal: list[dict[str, Any]]) -> dict[str, Any] | None:
    for act in legal:
        if isinstance(act, dict) and "end_turn" in act:
            return act
    return legal[0] if legal else None


def own_hand(game: Any, player: str) -> list[dict[str, Any]]:
    """Bot-visible opening hand: card id and cost, draw order."""
    snap = game.snapshot()
    hand = snap["players"][player]["hand"]
    out: list[dict[str, Any]] = []
    for card in hand:
        out.append({"card": str(card["card"]), "cost": int(card.get("cost") or 0)})
    return out


def sample_hand(deck: dict[str, int], rng: random.Random, n: int = 4) -> list[str]:
    bag: list[str] = []
    for cid, count in sorted(deck.items()):
        bag.extend([str(cid)] * int(count))
    if len(bag) < n:
        raise ValueError(f"deck has {len(bag)} cards, need {n}")
    rng.shuffle(bag)
    return bag[:n]


def pick_opening(seed: int, stems: list[str]) -> tuple[str, str, str]:
    """Deterministic meta-pool pair and bot seat from the opening seed."""
    x, z = splitmix64(int(seed) ^ 0xC0FFEE)
    deck_a = stems[z % len(stems)]
    x, z = splitmix64(x)
    deck_b = stems[z % len(stems)]
    x, z = splitmix64(x)
    seat = "a" if (z & 1) == 0 else "b"
    return deck_a, deck_b, seat


def opening_key(seed: int, deck_a: str, deck_b: str, seat: str) -> tuple[Any, ...]:
    return (int(seed), str(deck_a), str(deck_b), str(seat))


def row_key(row: dict[str, Any]) -> tuple[Any, ...]:
    return opening_key(row["seed"], row["deck_a"], row["deck_b"], row["seat"])


def load_done_keys(path: Path) -> set[tuple[Any, ...]]:
    done: set[tuple[Any, ...]] = set()
    if not path.is_file():
        return done
    with path.open(encoding="utf-8") as f:
        for line in f:
            line = line.strip()
            if not line:
                continue
            try:
                row = json.loads(line)
            except json.JSONDecodeError:
                continue
            if isinstance(row, dict) and "seed" in row:
                done.add(row_key(row))
    return done


def determinize_from_bot(
    game: Any,
    policy: str,
    seed: int,
    bot: str,
    *,
    db: Any,
    decks: dict[str, dict[str, int]],
    first: str,
) -> Any:
    """Resample hidden cards from the bot's view at its mulligan.

    When `game.active == bot` this is `Game.determinize(policy, seed)` —
    the same `determinize_block(..., me, sample_seed, 0, 0, h0.info, None,
    false, None)` the leaf uses.

    When the bot is second, `active` is still the first player, so
    `determinize` would treat the bot as the opponent and reshuffle the
    hand under test. Rebuild with that hand pinned and a seed-driven
    opponent deal; keep-all the opponent to reach the bot's mulligan.
    At opening, info=open/draws resampling 4 unknown cards from a 40-card
    pool is the same as dealing 4 and keeping them.
    """
    if game.phase != "mulligan":
        return game.determinize(policy, seed)
    actor = mulligan_player(game)
    if actor == game.active:
        return game.determinize(policy, seed)
    if actor != bot:
        return game.determinize(policy, seed)
    import arena

    bot_hand = [c["card"] for c in own_hand(game, bot)]
    opp = "b" if bot == "a" else "a"
    rng = random.Random(int(seed) & 0xFFFFFFFFFFFFFFFF)
    opp_hand = sample_hand(decks[opp], rng, 4)
    opening = {"a": bot_hand if bot == "a" else opp_hand, "b": bot_hand if bot == "b" else opp_hand}
    g = arena.Game(
        db,
        int(seed) & 0xFFFFFFFFFFFFFFFF,
        decks["a"],
        decks["b"],
        first=first,
        opening_hands=opening,
    )
    if mulligan_player(g) != bot:
        keep = find_keep_all(g.legal_engine())
        if keep is None:
            raise RuntimeError("reconstructed game has no keep-all mulligan")
        g.apply(keep)
    return g


def advance_after_mask(g: Any, mask_action: dict[str, Any], bot: str, first: str) -> Any | None:
    """Python of `mull_leaf_position_after_mask` after the determinize.

    Quoted from `engine/src/policy/h0.rs`:

        let mut s = determinize_block(state, me, sample_seed, 0, 0, h0.info, None, false, None);
        apply(db, &mut s, action.clone()).ok()?;
        let opp = me.opponent();
        if me == state.first {
            // opponent keep-all
            ...
        }
        if s.winner.is_some() || matches!(s.phase, Phase::Terminal) { return None; }
        let mut steps = 0;
        while s.active != me {
            if ... || steps >= 8 { return None; }
            let act = step_legal.iter().find(|a| matches!(a, Action::EndTurn))
                .unwrap_or(&step_legal[0]);
            apply(...)?;
            steps += 1;
        }
        if !matches!(s.phase, Phase::Main | Phase::Combat) { return None; }
        Some(s)
    """
    g.apply(mask_action)
    if bot == first:
        if g.phase != "mulligan" or mulligan_player(g) == bot:
            return None
        legal = g.legal_engine()
        keep = find_keep_all(legal)
        if keep is None:
            return None
        g.apply(keep)
    if g.terminal or g.winner is not None:
        return None
    steps = 0
    while g.active != bot:
        if g.terminal or g.phase in ("end", "terminal") or steps >= LEAF_PASS_STEPS:
            return None
        legal = g.legal_engine()
        if not legal:
            return None
        act = find_end_turn(legal)
        if act is None:
            return None
        g.apply(act)
        steps += 1
    # phase_str maps Main | Combat → "main"
    if g.phase != "main":
        return None
    return g


def mean_se(xs: list[float]) -> tuple[float | None, float | None, int]:
    n = len(xs)
    if n == 0:
        return None, None, 0
    m = sum(xs) / n
    if n == 1:
        return m, 0.0, 1
    var = sum((x - m) ** 2 for x in xs) / (n - 1)
    return m, math.sqrt(var / n), n


def argmax_mean(items: Iterable[tuple[int, float | None]]) -> int | None:
    best_i: int | None = None
    best_v = float("-inf")
    for i, v in items:
        if v is None or not math.isfinite(v):
            continue
        if v > best_v or (v == best_v and (best_i is None or i < best_i)):
            best_v = v
            best_i = i
    return best_i


def leaf_mask_stats_with_se(
    game: Any,
    policy: str,
    bot: str,
    first: str,
    legal: list[dict[str, Any]],
    sample_seeds: list[int],
    *,
    db: Any,
    decks: dict[str, dict[str, int]],
    scale: float,
) -> list[dict[str, Any]]:
    n = len(legal)
    samples: list[list[float]] = [[] for _ in range(n)]
    for s_i in sample_seeds:
        det = determinize_from_bot(
            game, policy, s_i, bot, db=db, decks=decks, first=first
        )
        for i, action in enumerate(legal):
            pos = advance_after_mask(det.clone(), action, bot, first)
            if pos is None:
                continue
            samples[i].append(float(pos.evaluate(policy, bot)))
    rows: list[dict[str, Any]] = []
    for i, action in enumerate(legal):
        mean, se, cnt = mean_se(samples[i])
        p_vals = [p_win_from_value(v, scale) for v in samples[i]]
        p_mean, p_se, _ = mean_se(p_vals)
        rows.append(
            {
                "index": i,
                "swap": list(swap_of(action) or ()),
                "mean": mean,
                "se": se,
                "n": cnt,
                "p_win": p_mean,
                "p_win_se": p_se,
            }
        )
    return rows


def select_playout_masks(
    legal: list[dict[str, Any]],
    leaf_rows: list[dict[str, Any]],
    top: int,
) -> list[int]:
    ranked = sorted(
        (r for r in leaf_rows if r["mean"] is not None and math.isfinite(r["mean"])),
        key=lambda r: (-float(r["mean"]), int(r["index"])),
    )
    chosen: list[int] = []
    seen: set[tuple[bool, ...]] = set()

    def add(idx: int) -> None:
        if idx < 0 or idx >= len(legal):
            return
        key = swap_of(legal[idx])
        if key is None or key in seen:
            return
        seen.add(key)
        chosen.append(idx)

    for row in ranked[: max(0, top)]:
        add(int(row["index"]))
    for want in (KEEP_ALL, RETURN_ALL):
        for i, act in enumerate(legal):
            if swap_of(act) == want:
                add(i)
                break
    return chosen


def at_bot_horizon(game: Any, bot: str, horizon: int) -> bool:
    if game.terminal:
        return True
    if horizon >= 99:
        return False
    if game.active != bot or game.phase != "main":
        return False
    return int(game.turn) >= int(horizon)


def play_until_horizon(
    game: Any,
    *,
    bot: str,
    policy: str,
    horizon: int,
    action_seed: int,
    max_actions: int,
) -> None:
    ply = 0
    while not at_bot_horizon(game, bot, horizon):
        if game.terminal:
            return
        if ply >= max_actions:
            return
        legal = game.legal_engine()
        if not legal:
            return
        seed = mix_seed(action_seed, ply)
        act = game.bot_action(policy, seed)
        game.apply(act)
        ply += 1


def score_position(game: Any, policy: str, bot: str, scale: float) -> float:
    if game.terminal or game.winner is not None:
        return terminal_p_win(game, bot)
    v = float(game.evaluate(policy, bot))
    return p_win_from_value(v, scale)


def playout_values(
    game: Any,
    policy: str,
    playout_policy: str,
    bot: str,
    first: str,
    legal: list[dict[str, Any]],
    mask_indices: list[int],
    playout_seeds: list[int],
    *,
    db: Any,
    decks: dict[str, dict[str, int]],
    horizon: int,
    max_actions: int,
    scale: float,
) -> dict[int, list[float]]:
    out: dict[int, list[float]] = {i: [] for i in mask_indices}
    for s_r in playout_seeds:
        root = determinize_from_bot(
            game, policy, s_r, bot, db=db, decks=decks, first=first
        )
        for idx in mask_indices:
            g = root.clone()
            g.apply(legal[idx])
            play_until_horizon(
                g,
                bot=bot,
                policy=playout_policy,
                horizon=horizon,
                action_seed=s_r,
                max_actions=max_actions,
            )
            out[idx].append(score_position(g, policy, bot, scale))
    return out


def walk_to_bot_mulligan(game: Any, bot: str, policy: str, seed: int) -> None:
    if game.phase != "mulligan":
        raise RuntimeError(f"expected mulligan, got {game.phase}")
    actor = mulligan_player(game)
    if actor is None:
        raise RuntimeError("mulligan with no actor")
    if actor != bot:
        act = game.bot_action(policy, seed)
        game.apply(act)
    if mulligan_player(game) != bot:
        raise RuntimeError(
            f"bot {bot} is not to mulligan (phase={game.phase} actor={mulligan_player(game)})"
        )


def probe_opening(
    db: Any,
    *,
    seed: int,
    decks: dict[str, dict[str, int]],
    deck_a: str,
    deck_b: str,
    seat: str,
    policy: str,
    playout_policy: str,
    leaf_samples: int,
    playouts: int,
    top: int,
    horizon: int,
    max_actions: int,
    scale: float,
    bot_action_seed: int | None = None,
) -> dict[str, Any]:
    import arena

    t_all = time.perf_counter()
    game = arena.Game(db, seed, decks[deck_a], decks[deck_b], first="coin")
    first = mulligan_player(game)
    if first not in ("a", "b"):
        raise RuntimeError("could not read first player from the opening mulligan")
    walk_to_bot_mulligan(game, seat, policy, mix_seed(seed, 0xA11))
    hand = own_hand(game, seat)
    legal = list(game.legal_engine())
    if not legal:
        raise RuntimeError("no legal mulligan masks")

    t0 = time.perf_counter()
    ba_seed = bot_action_seed if bot_action_seed is not None else mix_seed(seed, 0xB07)
    choice = game.bot_action(policy, ba_seed)
    bot_action_s = time.perf_counter() - t0
    choice_swap = swap_of(choice)
    choice_index = next(
        (i for i, a in enumerate(legal) if swap_of(a) == choice_swap), None
    )

    sample_seeds = [mix_seed(seed, 0x1EAF, i) for i in range(leaf_samples)]
    t0 = time.perf_counter()
    leaf_rows = leaf_mask_stats_with_se(
        game,
        policy,
        seat,
        first,
        legal,
        sample_seeds,
        db=db,
        decks={"a": decks[deck_a], "b": decks[deck_b]},
        scale=scale,
    )
    leaf_s = time.perf_counter() - t0
    leaf_argmax = argmax_mean((int(r["index"]), r["mean"]) for r in leaf_rows)

    mask_indices = select_playout_masks(legal, leaf_rows, top)
    playout_seeds = [mix_seed(seed, 0x91A, r) for r in range(playouts)]
    t0 = time.perf_counter()
    played = playout_values(
        game,
        policy,
        playout_policy,
        seat,
        first,
        legal,
        mask_indices,
        playout_seeds,
        db=db,
        decks={"a": decks[deck_a], "b": decks[deck_b]},
        horizon=horizon,
        max_actions=max_actions,
        scale=scale,
    )
    playout_s = time.perf_counter() - t0

    playout_rows = []
    for idx in mask_indices:
        vals = played[idx]
        mean, se, n = mean_se(vals)
        playout_rows.append(
            {
                "index": idx,
                "swap": list(swap_of(legal[idx]) or ()),
                "values": vals,
                "mean": mean,
                "se": se,
                "n": n,
            }
        )

    role = "first" if seat == first else "second"
    has_cost_ge_5 = any(int(c["cost"]) >= 5 for c in hand)
    return {
        "seed": seed,
        "deck_a": deck_a,
        "deck_b": deck_b,
        "seat": seat,
        "first": first,
        "seat_role": role,
        "deck_bot": deck_a if seat == "a" else deck_b,
        "deck_opp": deck_b if seat == "a" else deck_a,
        "opening_hand": hand,
        "has_cost_ge_5": has_cost_ge_5,
        "legal_masks": [
            {"index": i, "swap": list(swap_of(a) or ())} for i, a in enumerate(legal)
        ],
        "bot_choice": {
            "index": choice_index,
            "swap": list(choice_swap) if choice_swap is not None else None,
            "action": choice,
        },
        "leaf": {
            "samples": leaf_samples,
            "scale": scale,
            "masks": leaf_rows,
            "argmax_index": leaf_argmax,
            "argmax_matches_bot": leaf_argmax is not None
            and choice_index is not None
            and leaf_argmax == choice_index,
        },
        "playout": {
            "horizon": horizon,
            "playouts": playouts,
            "policy": playout_policy,
            "masks": playout_rows,
        },
        "timings": {
            "bot_action_s": bot_action_s,
            "leaf_s": leaf_s,
            "playout_s": playout_s,
            "total_s": time.perf_counter() - t_all,
        },
    }


def parse_args(argv: list[str] | None = None) -> argparse.Namespace:
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("--cards", type=Path, default=None)
    p.add_argument("--decks-dir", type=Path, default=None)
    p.add_argument("--pool", default="meta")
    p.add_argument("--seed", type=int, default=1, help="First opening seed (then +1, +2, …)")
    p.add_argument("--openings", "--n", dest="openings", type=int, default=20)
    p.add_argument("--policy", default=DEFAULT_POLICY)
    p.add_argument(
        "--playout-policy",
        default=None,
        help=f"Default: --policy with k={DEFAULT_PLAYOUT_K}, nodes={DEFAULT_PLAYOUT_NODES}",
    )
    p.add_argument("--leaf-samples", type=int, default=256)
    p.add_argument("--playouts", type=int, default=24)
    p.add_argument("--top", type=int, default=4)
    p.add_argument("--horizon", type=int, default=4)
    p.add_argument("--max-actions", type=int, default=800)
    p.add_argument("--value-scale", type=float, default=None)
    p.add_argument("--out", type=Path, required=True)
    p.add_argument("--shard", type=int, default=None)
    p.add_argument("--shards", type=int, default=None)
    return p.parse_args(argv)


def main(argv: list[str] | None = None) -> int:
    args = parse_args(argv)
    if (args.shard is None) ^ (args.shards is None):
        print("error: --shard and --shards must be given together", file=sys.stderr)
        return 2
    if args.shards is not None and (
        args.shards < 1 or args.shard < 0 or args.shard >= args.shards
    ):
        print("error: require 0 <= --shard < --shards", file=sys.stderr)
        return 2
    if args.openings < 1:
        print("error: --openings must be >= 1", file=sys.stderr)
        return 2

    import arena

    repo = repo_root()
    cards = args.cards or (repo / "cards")
    decks_dir = args.decks_dir or (repo / "oracle" / "decks")
    pool_name, stems = resolve_deck_stems(decks_dir, args.pool, None)
    decks = load_deck_files(decks_dir, stems)
    policy = args.policy
    playout_policy = args.playout_policy or default_playout_policy(policy)
    scale = (
        float(args.value_scale)
        if args.value_scale is not None
        else leaf_scale(policy, repo)
    )
    db = arena.load_cards(str(cards))

    planned: list[tuple[int, str, str, str]] = []
    for i in range(args.openings):
        if args.shards is not None and (i % args.shards) != args.shard:
            continue
        seed = int(args.seed) + i
        deck_a, deck_b, seat = pick_opening(seed, stems)
        planned.append((seed, deck_a, deck_b, seat))

    args.out.parent.mkdir(parents=True, exist_ok=True)
    done = load_done_keys(args.out)
    todo = [p for p in planned if opening_key(*p) not in done]
    print(
        f"pool={pool_name} stems={len(stems)} scale={scale} "
        f"planned={len(planned)} done={len(planned) - len(todo)} todo={len(todo)} "
        f"out={args.out}",
        file=sys.stderr,
        flush=True,
    )

    t0 = time.perf_counter()
    wrote = 0
    with args.out.open("a", encoding="utf-8") as f:
        for seed, deck_a, deck_b, seat in todo:
            row = probe_opening(
                db,
                seed=seed,
                decks=decks,
                deck_a=deck_a,
                deck_b=deck_b,
                seat=seat,
                policy=policy,
                playout_policy=playout_policy,
                leaf_samples=args.leaf_samples,
                playouts=args.playouts,
                top=args.top,
                horizon=args.horizon,
                max_actions=args.max_actions,
                scale=scale,
            )
            f.write(json.dumps(row, separators=(",", ":")) + "\n")
            f.flush()
            wrote += 1
            tot = row["timings"]["total_s"]
            print(
                f"opening seed={seed} {deck_a} vs {deck_b} seat={seat} "
                f"{tot:.1f}s (leaf {row['timings']['leaf_s']:.1f}s "
                f"playout {row['timings']['playout_s']:.1f}s)",
                file=sys.stderr,
                flush=True,
            )
    elapsed = time.perf_counter() - t0
    per = elapsed / wrote if wrote else 0.0
    print(
        f"wrote {wrote} openings in {elapsed:.1f}s ({per:.1f}s/opening)",
        file=sys.stderr,
        flush=True,
    )
    return 0


if __name__ == "__main__":
    raise SystemExit(main())

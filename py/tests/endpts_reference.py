"""Reference for the engine's `endpts`: the same numbers and points computed in Python from the encoded observation."""

import glob
import json

NUMBERS = (
    "life", "opp life", "hand", "EP", "SEP", "crests", "opp crests", "shadows", "earth", "faith", "rally",
    "own followers", "opp followers", "own amulets", "opp amulets", "own attack", "opp attack", "own defense", "opp defense",
    "own wards", "opp wards", "pp left", "orbs", "deck", "opp hand", "opp top attack", "cheap cards", "hand cost",
    "own evolved", "opp evolved", "own attack no ward", "hand followers", "hand spells", "spellboost", "hand discount",
    "hand attack bonus", "deck attack bonus", "own amulet soon", "opp amulet soon", "own guarded", "opp guarded",
    "own bane", "opp bane", "next pp use", "own top attack", "own small", "crest timer", "hand fused", "dead cards",
)


def card_kinds(cards_dir):
    """Card id -> "follower" / "spell" / "amulet", from the card files."""
    out = {}
    for path in glob.glob(str(cards_dir) + "/*/*.json"):
        with open(path, encoding="utf-8") as fh:
            d = json.load(fh)
        q = str(d.get("id", "")) if isinstance(d, dict) else ""
        if q.isdigit():
            out[int(q)] = d.get("kind")
    return out


def spendable(costs, cap):
    """The largest sum of a subset of `costs` that is at most `cap`."""
    bits = 1
    for c in costs:
        bits |= bits << int(c)
    bits &= (1 << (int(cap) + 1)) - 1
    return bits.bit_length() - 1


def numbers(game, who, kinds):
    """The 49 numbers of `game` seen by `who` ("a" or "b")."""
    e = game.encode(who, 3)
    f, ids = e["features"], e["ids"]
    own = [b for b in (f[153 + 20 * s:173 + 20 * s] for s in range(5) if ids[110 + s])]
    opp = [b for b in (f[253 + 20 * s:273 + 20 * s] for s in range(5) if ids[105 + s])]
    mine, his = [b for b in own if b[19] == 1.0], [b for b in opp if b[19] == 1.0]
    hand = [j for j in range(9) if ids[j]]
    cost, top = [f[99 + j] for j in hand], f[44] + 1
    kind = [kinds.get(int(ids[j])) for j in hand]

    def guarded(b):
        return b[10] > 0 or b[11] > 0 or b[12] > 0 or b[13] > 0

    values = (
        f[41], f[70], f[56], f[46], f[47], f[58], f[87], f[49], f[51], f[52], f[53],
        len(mine), len(his), len(own) - len(mine), len(opp) - len(his),
        sum(b[0] for b in mine), sum(b[0] for b in his), sum(b[1] for b in mine), sum(b[1] for b in his),
        sum(b[5] for b in mine), sum(b[5] for b in his), f[43], f[563] + f[564], f[57], f[85],
        max([b[0] for b in his] or [0.0]), sum(c <= top for c in cost), sum(cost),
        sum(b[3] for b in mine), sum(b[3] for b in his), sum(b[0] for b in mine if not b[5]),
        kind.count("follower"), kind.count("spell"), sum(f[108 + j] for j in hand), f[562],
        sum(f[554:557]), sum(f[545:548]), sum(f[567:572]), sum(f[572:577]),
        sum(map(guarded, mine)), sum(map(guarded, his)), sum(b[8] for b in mine), sum(b[8] for b in his),
        spendable(cost, min(10, top)), max([b[0] for b in mine] or [0.0]), sum(b[1] <= 2 for b in mine),
        sum(f[59:64]), sum(f[126 + j] for j in hand), sum(c > top + 1 for c in cost),
    )
    return dict(zip(NUMBERS, (float(v) for v in values)))


def phase(own_turn, goes_first):
    unlock = 5 if goes_first else 4
    if own_turn <= 2:
        return 0
    if own_turn < unlock:
        return 1
    if own_turn < unlock + 2:
        return 2
    return 3 if own_turn <= 8 else 4


def own_turn(turn, active, who, first):
    """The number of `who`'s turn that is running or has just ended."""
    return turn if active == who or first == who else turn - 1


def points(nums, weights, terms):
    total = 0.0
    for w, t in zip(weights, terms):
        x = nums[t["a"]]
        if "below" in t:
            x = max(0.0, t["below"] - x)
        if "b" in t:
            x *= nums[t["b"]]
        total += w * x
    return total


def mix(v, s, points, value, static, cut=None, base=0.0, own=0.0, u=0.0):
    """Same mixture as the engine: `value*v + static*s + own*u + (1-value)*min(v-s+cut, 0) + points − base`.

    `cut` is `None` when that phase has no cut (missing `mix.cut` or a `null` entry).
    Missing `own` is zeros. `u` is the bot-side `own_net` leaf, not negated.
    """
    extra = 0.0 if cut is None else (1.0 - value) * min(v - s + cut, 0.0)
    return value * v + static * s + own * u + extra + points - base

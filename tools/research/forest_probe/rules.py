#!/usr/bin/env python3
"""Owner Forest Combo principles as probe rules.

Each hypothesis is one ``Rule``. Mode ``forbid`` drops matching actions;
mode ``force`` drops every *other* action while a matching one is legal
(equivalent to forcing that class). The probe applies this as a post-search
mask on H0 explain candidates.

Card text in ``cards/`` wins over the brief's bracketed reading. Notes:

- Combo counts the played card, then Thestae's fanfare adds +1. A 1-cost
  play then Thestae already reaches Combo 3; a third play is not required.
- World of Games is Countdown (5), ticks on *your* other plays when any
  field card (either side) shares that card's base cost, Last Words: draw 2.
  It does not tick on the turn it is played unless you then play five more
  matching-cost cards.
- Moelle always draws (return a card, then draw). It counts as a draw effect.
- Virid / Sprouting draw only on Combo (3) after the play increment
  (combo was already ≥ 2).
- Magachiyo's Storm is Super-Evolve, not the fanfare.
- Second-player early Bonus PP (`Action::BonusPp`, ``early_charge`` while
  ``turns_taken < 6``) is a toggle. Activating and spending it before T4
  burns the charge; cancel of an unspent orb does not. R6 forbids activate
  only.
"""

from __future__ import annotations

from dataclasses import dataclass
from typing import Any, Callable

from common import (
    THESTAE,
    WORLD_OF_GAMES,
    acting_of,
    action_kind,
    bonus_pp_activate_legal,
    bonus_pp_active,
    bonus_pp_early_charge,
    card_of,
    close_to_lethal,
    crest_thestae_live,
    deck_buffed,
    draw_play_legal,
    evolve_legal_now,
    one_cost_in_hand,
    one_cost_likely_by_evolve,
    outs_in_deck,
    play_would_draw,
    play_would_tick_wog,
    player_evolve,
    thestae_in_hand,
    thestae_on_field,
    thestae_playable,
    under_threat,
    wog_on_field,
)


@dataclass(frozen=True)
class Rule:
    """Forbid or force a class of NeutralActions when ``applies`` is true."""

    name: str
    mode: str  # "forbid" | "force"
    card_id: str | None
    description: str
    applies_fn: Callable[[Any], bool]
    match_fn: Callable[[dict[str, Any], Any], bool]

    def applies(self, game: Any) -> bool:
        return bool(self.applies_fn(game))

    def matches(self, action: dict[str, Any], game: Any) -> bool:
        if not isinstance(action, dict):
            return False
        return bool(self.match_fn(action, game))

    def forbids(self, action: dict[str, Any], game: Any) -> bool:
        """True if this action is illegal under the rule at ``game``."""
        if not isinstance(action, dict) or not self.applies(game):
            return False
        if self.mode == "force":
            if self.matches(action, game):
                return False
            return any(
                self.matches(a, game) for a in game.legal_engine() if isinstance(a, dict)
            )
        return self.matches(action, game)

    def remaining_legal(self, game: Any) -> list[dict[str, Any]]:
        return [a for a in game.legal_engine() if not self.forbids(a, game)]

    def constrains(self, game: Any) -> bool:
        """True when the rule applies and actually drops at least one legal action."""
        if not self.applies(game):
            return False
        legal = [a for a in game.legal_engine() if isinstance(a, dict)]
        if not legal:
            return False
        n_forbid = sum(1 for a in legal if self.forbids(a, game))
        return 0 < n_forbid < len(legal)


def _hold_thestae_applies(game: Any) -> bool:
    if game.terminal or str(game.phase) == "mulligan":
        return False
    if not thestae_playable(game):
        return False
    if evolve_legal_now(game):
        return False
    seat = acting_of(game)
    info = player_evolve(game.full(), seat)
    return bool(info["evolve_next_turn"])


def _hold_thestae_match(action: dict[str, Any], game: Any) -> bool:
    del game
    return action_kind(action) == "play" and card_of(action) == THESTAE


def _keep_partner_applies(game: Any) -> bool:
    if game.terminal or str(game.phase) == "mulligan":
        return False
    seat = acting_of(game)
    full = game.full()
    info = player_evolve(full, seat)
    if not info["evolve_next_turn"]:
        return False
    if not thestae_in_hand(full, seat):
        return False
    ones = one_cost_in_hand(full, seat)
    return len(ones) >= 1


def _keep_partner_match(action: dict[str, Any], game: Any) -> bool:
    """Forbid playing the last 1-cost in hand."""
    if action_kind(action) != "play":
        return False
    seat = acting_of(game)
    full = game.full()
    ones = one_cost_in_hand(full, seat)
    if len(ones) != 1:
        return False
    last = ones[0]
    cid = card_of(action)
    last_id = str(last.get("card") or last.get("id") or "")
    return cid == last_id


def _delay_draw_applies(game: Any) -> bool:
    if game.terminal or str(game.phase) == "mulligan":
        return False
    seat = acting_of(game)
    full = game.full()
    if deck_buffed(full, seat):
        return False
    # Exception: Thestae neither in hand nor on the field — digging is allowed.
    if not thestae_in_hand(full, seat) and not thestae_on_field(full, seat):
        return False
    return draw_play_legal(game, full, seat)


def _delay_draw_match(action: dict[str, Any], game: Any) -> bool:
    seat = acting_of(game)
    return play_would_draw(game.full(), seat, action)


def _wog_turn1_applies(game: Any) -> bool:
    if game.terminal or str(game.phase) == "mulligan":
        return False
    if int(game.turn) != 1:
        return False
    seat = acting_of(game)
    full = game.full()
    if thestae_in_hand(full, seat):
        return False
    return any(
        (a.get("play") or {}).get("card") == WORLD_OF_GAMES
        for a in game.legal()
        if isinstance(a, dict)
    )


def _wog_play_match(action: dict[str, Any], game: Any) -> bool:
    del game
    return action_kind(action) == "play" and card_of(action) == WORLD_OF_GAMES


def _hold_wog_applies(game: Any) -> bool:
    if game.terminal or str(game.phase) == "mulligan":
        return False
    seat = acting_of(game)
    full = game.full()
    if deck_buffed(full, seat):
        return False
    if not thestae_in_hand(full, seat):
        # Still applies if a live WoG would Last-Words into an unbuffed deck.
        return bool(wog_on_field(full, seat))
    return True


def _hold_wog_match(action: dict[str, Any], game: Any) -> bool:
    """Hold WoG while Thestae is in hand and the deck is unbuffed, except a
    one-turn-early setup that cannot Last Words this turn. Also forbid the
    play that would pop a live WoG before the deck is buffed."""
    seat = acting_of(game)
    full = game.full()
    info = player_evolve(full, seat)
    setup_early = bool(info["evolve_next_turn"] or info["evolve_unlocked"] or crest_thestae_live(full, seat))
    if action_kind(action) == "play" and card_of(action) == WORLD_OF_GAMES:
        if not thestae_in_hand(full, seat):
            return False
        # T1 with Thestae: always hold. Later, allow drop from the turn before
        # evolve (countdown 5 will not pop this turn).
        if setup_early:
            return False
        return True
    # Popping an existing WoG into unbuffed cards.
    if deck_buffed(full, seat):
        return False
    wogs = wog_on_field(full, seat)
    if not wogs:
        return False
    if not play_would_tick_wog(full, action):
        return False
    for w in wogs:
        try:
            cd = int(w.get("countdown") if w.get("countdown") is not None else 99)
        except (TypeError, ValueError):
            continue
        if cd <= 1:
            return True
    return False


def _dig_outs_applies(game: Any) -> bool:
    if game.terminal or str(game.phase) == "mulligan":
        return False
    seat = acting_of(game)
    full = game.full()
    if not draw_play_legal(game, full, seat):
        return False
    if not (under_threat(full, seat) or close_to_lethal(full, seat)):
        return False
    outs = outs_in_deck(full, seat)
    return outs["outs"] > 0


def _dig_outs_match(action: dict[str, Any], game: Any) -> bool:
    seat = acting_of(game)
    return play_would_draw(game.full(), seat, action)


def _hold_early_pp_applies(game: Any) -> bool:
    """R6: second player, before the evolve turn, keep early Bonus PP for T4."""
    if game.terminal or str(game.phase) == "mulligan":
        return False
    seat = acting_of(game)
    full = game.full()
    info = player_evolve(full, seat)
    if not info["is_second"]:
        return False
    if info["evolve_unlocked"]:
        return False
    if not bonus_pp_early_charge(full, seat):
        return False
    if not thestae_in_hand(full, seat):
        return False
    if not one_cost_likely_by_evolve(full, seat):
        return False
    return bonus_pp_activate_legal(game)


def _hold_early_pp_match(action: dict[str, Any], game: Any) -> bool:
    # Toggle: only the activate is forbidden. Cancel of an unspent orb is fine.
    if action_kind(action) != "bonus_pp" and "bonus_pp" not in action:
        return False
    seat = acting_of(game)
    return not bonus_pp_active(game.full(), seat)


HOLD_THESTAE = Rule(
    name="hold_thestae",
    mode="forbid",
    card_id=THESTAE,
    description=(
        "R1: Thestae is castable, evolve is locked this turn but available "
        "next turn. Forbid playing Thestae."
    ),
    applies_fn=_hold_thestae_applies,
    match_fn=_hold_thestae_match,
)

KEEP_PARTNER = Rule(
    name="keep_partner",
    mode="forbid",
    card_id=None,
    description=(
        "R2: On the turn before Thestae can be played and evolved, keep one "
        "1-cost card in hand so the evolve turn can reach Combo 3 "
        "(1-cost then Thestae: play increment + fanfare = 3). First-player "
        "T5 has 5 PP for that pair; second-player T4 does not without bonus PP. "
        "Forbid spending the last 1-cost."
    ),
    applies_fn=_keep_partner_applies,
    match_fn=_keep_partner_match,
)

DELAY_DRAW = Rule(
    name="delay_draw",
    mode="forbid",
    card_id=None,
    description=(
        "R3: While the deck is unbuffed and Thestae is in hand or on the field, "
        "forbid draw effects (Grace; Virid/Sprouting at Combo 3; Moelle). "
        "Digging is allowed if Thestae is in neither zone."
    ),
    applies_fn=_delay_draw_applies,
    match_fn=_delay_draw_match,
)

WOG_TURN1 = Rule(
    name="wog_turn1",
    mode="force",
    card_id=WORLD_OF_GAMES,
    description=(
        "R4a: Turn 1, Thestae not in hand, World of Games playable. "
        "Force playing it (vs the bot's choice)."
    ),
    applies_fn=_wog_turn1_applies,
    match_fn=_wog_play_match,
)

HOLD_WOG = Rule(
    name="hold_wog",
    mode="forbid",
    card_id=WORLD_OF_GAMES,
    description=(
        "R4b: With Thestae in hand and the deck unbuffed, hold World of Games "
        "except a setup on/after the turn before evolve (Countdown 5 cannot "
        "Last Words the same turn). Also forbid popping a live WoG into "
        "unbuffed draws."
    ),
    applies_fn=_hold_wog_applies,
    match_fn=_hold_wog_match,
)

DIG_OUTS = Rule(
    name="dig_outs",
    mode="force",
    card_id=None,
    description=(
        "R5: Near lethal or under threat of dying next turn, with Virewind "
        "or Magachiyo still in the deck, force a draw play first."
    ),
    applies_fn=_dig_outs_applies,
    match_fn=_dig_outs_match,
)

HOLD_EARLY_PP = Rule(
    name="hold_early_pp",
    mode="forbid",
    card_id=None,
    description=(
        "R6: As second player, keep the early Bonus PP charge "
        "(usable while turns_taken < 6) for the Thestae evolve turn (T4). "
        "Then 4 + 1 PP plays Thestae and a 1-cost, Combo 3, crest ticks EOT. "
        "Forbid activating BonusPp before evolve while Thestae is in hand "
        "and a 1-cost is in hand or still in the deck with a draw left."
    ),
    applies_fn=_hold_early_pp_applies,
    match_fn=_hold_early_pp_match,
)

RULES: dict[str, Rule] = {
    HOLD_THESTAE.name: HOLD_THESTAE,
    KEEP_PARTNER.name: KEEP_PARTNER,
    DELAY_DRAW.name: DELAY_DRAW,
    WOG_TURN1.name: WOG_TURN1,
    HOLD_WOG.name: HOLD_WOG,
    DIG_OUTS.name: DIG_OUTS,
    HOLD_EARLY_PP.name: HOLD_EARLY_PP,
}

# Brief aliases R1–R6 (R4 has two rules).
RULE_ORDER = (
    HOLD_THESTAE,
    KEEP_PARTNER,
    DELAY_DRAW,
    WOG_TURN1,
    HOLD_WOG,
    DIG_OUTS,
    HOLD_EARLY_PP,
)


def get_rule(name: str) -> Rule:
    if name not in RULES:
        known = ", ".join(sorted(RULES))
        raise KeyError(f"unknown rule {name!r} (have {known})")
    return RULES[name]


def register_rule(rule: Rule) -> Rule:
    if rule.name in RULES:
        raise ValueError(f"rule {rule.name!r} already registered")
    RULES[rule.name] = rule
    return rule


def audit_rules(game: Any, played: dict[str, Any]) -> dict[str, Any]:
    """For mining: which rules apply here, and which the recorded play breaks."""
    out: dict[str, Any] = {}
    broken: list[str] = []
    applies: list[str] = []
    for rule in RULE_ORDER:
        ap = False
        br = False
        try:
            ap = rule.applies(game)
            br = bool(ap and rule.forbids(played, game))
        except Exception:
            ap = False
            br = False
        constrains = False
        if ap:
            try:
                constrains = rule.constrains(game)
            except Exception:
                constrains = False
        out[f"rule_{rule.name}_applies"] = ap
        out[f"rule_{rule.name}_broken"] = br
        out[f"rule_{rule.name}_constrains"] = constrains
        if ap:
            applies.append(rule.name)
        if br:
            broken.append(rule.name)
        if constrains:
            out.setdefault("rules_constrain", [])
            # filled below
    constrained = [
        rule.name for rule in RULE_ORDER if out.get(f"rule_{rule.name}_constrains")
    ]
    out["rules_apply"] = applies
    out["rules_broken"] = broken
    out["rules_constrain"] = constrained
    return out


def r5_search_report(game: Any, explain: dict[str, Any]) -> dict[str, Any]:
    """Whether draw lines were searched, and P(deck still holds an out)."""
    seat = acting_of(game)
    full = game.full()
    outs = outs_in_deck(full, seat)
    draw_cands = []
    for cand in explain.get("candidates") or []:
        if not isinstance(cand, dict):
            continue
        act = cand.get("action")
        if isinstance(act, dict) and play_would_draw(full, seat, act):
            draw_cands.append(cand)
    chosen = explain.get("chosen") or {}
    chosen_draw = isinstance(chosen, dict) and play_would_draw(full, seat, chosen)
    n_deck = max(1, int(outs["deck"]))
    n_outs = int(outs["outs"])
    # Grace as first play draws combo+1 = 1; Moelle draws 1; Virid 2; Sprouting 1.
    k = 1
    p_out = 0.0
    if n_outs > 0 and n_deck > 0:
        # P(at least one out in k draws) without replacement.
        miss = 1.0
        remain_deck, remain_outs = n_deck, n_outs
        for _ in range(min(k, n_deck)):
            miss *= max(0, remain_deck - remain_outs) / max(1, remain_deck)
            remain_deck -= 1
        p_out = 1.0 - miss
    return {
        "draw_candidates": len(draw_cands),
        "draw_explored": len(draw_cands) > 0,
        "chosen_is_draw": chosen_draw,
        "k_searched": explain.get("k"),
        "n_candidates": len(explain.get("candidates") or []),
        "deck_virewind": outs["virewind"],
        "deck_magachiyo": outs["magachiyo"],
        "deck_n": outs["deck"],
        "p_out_in_one_draw": p_out,
        "under_threat": under_threat(full, seat),
        "close_to_lethal": close_to_lethal(full, seat),
    }


def decide_with_rule(
    game: Any,
    policy: str,
    seed: int,
    rule: Rule | None,
) -> tuple[dict[str, Any], dict[str, Any], bool]:
    """Pick H0's action, rewriting it if the rule forbids the search winner.

    Returns ``(action, explain, rewritten)``. Rewrite picks the highest
    ``root_agg`` among non-forbidden *searched* candidates (min ``legal_index``
    on ties). If none of the searched candidates are allowed, the first
    remaining legal action in engine order is used. If nothing remains,
    the original choice is kept.
    """
    exp = game.bot_action_explain(policy, seed)
    chosen = exp.get("chosen") or exp.get("action")
    if not isinstance(chosen, dict):
        raise RuntimeError("h0 explain returned no chosen action")
    if rule is None or not rule.applies(game) or not rule.forbids(chosen, game):
        return chosen, exp, False
    allowed: list[dict[str, Any]] = []
    for cand in exp.get("candidates") or []:
        if not isinstance(cand, dict):
            continue
        act = cand.get("action")
        if isinstance(act, dict) and not rule.forbids(act, game):
            allowed.append(cand)
    if allowed:
        allowed.sort(
            key=lambda c: (-float(c.get("root_agg") or 0.0), int(c.get("legal_index") or 0))
        )
        act = allowed[0]["action"]
        if isinstance(act, dict):
            return act, exp, True
    for act in game.legal_engine():
        if isinstance(act, dict) and not rule.forbids(act, game):
            return act, exp, True
    return chosen, exp, False

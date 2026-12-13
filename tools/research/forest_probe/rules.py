#!/usr/bin/env python3
"""Hypothesis rules for the Forest Combo outcome probe.

A rule names an action class to forbid at a decision. The probe applies the
rule as a **post-search mask** on H0's explain candidates (the engine has no
Python hook to drop roots before search). New hypotheses are one ``Rule``
each, registered in ``RULES``.
"""

from __future__ import annotations

from dataclasses import dataclass
from typing import Any, Callable

from common import (
    THESTAE,
    acting_of,
    action_kind,
    card_of,
    evolve_legal_now,
    player_evolve,
    thestae_playable,
)


@dataclass(frozen=True)
class Rule:
    """Forbid a class of NeutralActions when ``applies`` is true."""

    name: str
    card_id: str | None
    description: str
    applies_fn: Callable[[Any], bool]
    forbids_fn: Callable[[dict[str, Any], Any], bool]

    def applies(self, game: Any) -> bool:
        return bool(self.applies_fn(game))

    def forbids(self, action: dict[str, Any], game: Any) -> bool:
        if not isinstance(action, dict):
            return False
        return bool(self.forbids_fn(action, game))

    def remaining_legal(self, game: Any) -> list[dict[str, Any]]:
        return [a for a in game.legal_engine() if not self.forbids(a, game)]


def _hold_thestae_applies(game: Any) -> bool:
    if game.terminal or str(game.phase) == "mulligan":
        return False
    if not thestae_playable(game):
        return False
    if evolve_legal_now(game):
        return False
    seat = acting_of(game)
    info = player_evolve(game.full(), seat)
    # Evolve not available this turn, but the turn-count gate opens next turn
    # and the player still has an EP to spend then.
    return bool(info["evolve_next_turn"])


def _hold_thestae_forbids(action: dict[str, Any], game: Any) -> bool:
    del game
    return action_kind(action) == "play" and card_of(action) == THESTAE


def _play_card_applies_factory(card_id: str) -> Callable[[Any], bool]:
    def applies(game: Any) -> bool:
        if game.terminal or str(game.phase) == "mulligan":
            return False
        return any(
            (a.get("play") or {}).get("card") == card_id
            for a in game.legal()
            if isinstance(a, dict)
        )

    return applies


def _play_card_forbids_factory(card_id: str) -> Callable[[dict[str, Any], Any], bool]:
    def forbids(action: dict[str, Any], game: Any) -> bool:
        del game
        return action_kind(action) == "play" and card_of(action) == card_id

    return forbids


def play_card_rule(name: str, card_id: str, description: str) -> Rule:
    """Forbid playing ``card_id`` whenever it is a legal play.

    Convenience constructor for later hypotheses (Moelle, World of Games,
    Crimson Incense, …). Conditions more specific than "card is castable"
    should be a dedicated ``Rule`` like ``hold_thestae``.
    """
    return Rule(
        name=name,
        card_id=card_id,
        description=description,
        applies_fn=_play_card_applies_factory(card_id),
        forbids_fn=_play_card_forbids_factory(card_id),
    )


HOLD_THESTAE = Rule(
    name="hold_thestae",
    card_id=THESTAE,
    description=(
        "Forest pilot, Thestae castable, evolve not available this turn "
        "but available next turn. Forbid playing Thestae this turn."
    ),
    applies_fn=_hold_thestae_applies,
    forbids_fn=_hold_thestae_forbids,
)

RULES: dict[str, Rule] = {
    HOLD_THESTAE.name: HOLD_THESTAE,
}


def get_rule(name: str) -> Rule:
    if name not in RULES:
        known = ", ".join(sorted(RULES))
        raise KeyError(f"unknown rule {name!r} (have {known})")
    return RULES[name]


def register_rule(rule: Rule) -> Rule:
    """Add a hypothesis. Later briefs should call this once per rule."""
    if rule.name in RULES:
        raise ValueError(f"rule {rule.name!r} already registered")
    RULES[rule.name] = rule
    return rule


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

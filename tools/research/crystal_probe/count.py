#!/usr/bin/env python3
"""Replay Crystal Rune games and count the owner's six suspicions."""

from __future__ import annotations

import argparse
import json
import sys
from collections import Counter
from pathlib import Path
from typing import Any

from common import (
    ADVENT,
    AMETHYST_NAPTIME,
    BEWITCHING,
    CALGE,
    CREST_SHYMM,
    CRYSTAL,
    CRYSTALSPAWN,
    DEPTHS,
    ENC_CREST_FAITH0,
    ENC_FAITH,
    ENC_IDS_OWN_HAND,
    ENC_OWN_HAND_COST,
    ENC_OWN_HAND_COST_REDUCTION,
    FAITH_CALGE,
    FIELD_SIZE,
    HAND_LIMIT,
    IDS_OWN_CRESTS,
    PRINTED_CALGE_COST,
    REAVED,
    ROOT,
    SHYMM,
    SPAWN_SOURCE_IDS,
    TICO,
    WILLS_UNITED,
    WORLD_OF_GAMES,
    action_kind,
    acting_of,
    apply_step,
    archive_rec,
    card_id_of,
    crystal_seats,
    deck_fingerprints,
    depths_legal,
    depths_snapshot,
    expected_spawns_for_choose,
    expected_spawns_for_play,
    faith_value,
    field_count,
    has_crest,
    in_hand,
    leader_damage_from_events,
    iter_archive_rows,
    load_capture,
    load_card_names,
    makers_then_calge_line,
    new_game,
    on_field,
    opp_seat,
    own_face_attack,
    p_z_at_least,
    play_form_from_events,
    player_of,
    summon_events,
    super_unlock_at,
    evolve_unlock_at,
)

from matchup import load_deck_files

EXAMPLE_CAP = 8


def _bump(counter: Counter[Any], key: Any, n: int = 1) -> None:
    counter[key] += n


def _ex(examples: dict[str, list], key: str, rec: dict[str, Any]) -> None:
    bucket = examples.setdefault(key, [])
    if len(bucket) < EXAMPLE_CAP:
        bucket.append(rec)


def _ex_rec(
    rec: dict[str, Any],
    *,
    seat: str,
    ply: int,
    turn: int,
    extra: dict[str, Any] | None = None,
) -> dict[str, Any]:
    out = {
        "game": rec.get("game_id"),
        "source": rec.get("source"),
        "seat": seat,
        "turn": turn,
        "ply": ply,
        "vs": rec.get("deck_b_name") if seat == "a" else rec.get("deck_a_name"),
    }
    if extra:
        out.update(extra)
    return out


class Cohort:
    """Counts for one population (archive M′, owner captures, …)."""

    def __init__(self, name: str) -> None:
        self.name = name
        self.games = 0
        self.replay_fail = Counter()
        self.wins = 0
        self.losses = 0
        self.draws = 0
        self.decisions = 0
        self.examples: dict[str, list] = {}

        # 1. Depths / faith
        self.calge_played = 0
        self.calge_evolved = 0
        self.calge_super_evolved = 0
        self.depths_drawn = 0
        self.depths_played = 0
        self.depths_faith: Counter[int] = Counter()
        self.depths_turn: Counter[int] = Counter()
        self.depths_low_faith_game_continued = 0
        self.spawns_after_low_depths: list[int] = []
        self.games_calge_evolved = 0
        self.games_depths_played = 0
        self.depths_gained = 0
        self.depths_play_rows: list[dict[str, Any]] = []
        self.lost_depths_rows: list[dict[str, Any]] = []
        self.depths_with_second = 0
        self.depths_with_another_available = 0
        self.depths_lone_copy = 0

        # 2. Evolve
        self.evolve_by_card: Counter[str] = Counter()
        self.super_by_card: Counter[str] = Counter()
        self.evo_other_while_calge_hand = 0
        self.evo_other_while_shymm_hand = 0
        self.se_other_while_shymm_hand = 0
        self.se_other_while_calge_hand = 0
        self.calge_later_no_ep = 0
        self.shymm_later_no_sep = 0
        self.shymm_normal_evolved = 0
        self.games_wasted_evo = 0

        # 3. Calge cost
        self.calge_paid: Counter[int] = Counter()
        self.calge_turn_start_cost: Counter[int] = Counter()
        self.calge_spawns_since_draw: list[int] = []
        self.turn_starts_with_calge = 0

        # 4. Reduce then play
        self.turns_line_exists = 0
        self.turns_makers_then_calge = 0
        self.turns_calge_first = 0
        self.turns_skipped_calge = 0
        self.turns_already_affordable = 0
        self.games_calge_first = 0
        self.games_skipped_line = 0

        # 5. Board
        self.maker_plays = 0
        self.maker_overflow_plays = 0
        self.spawns_expected = 0
        self.spawns_actual = 0
        self.spawns_lost = 0
        self.overflow_by_source: Counter[str] = Counter()
        self.lost_by_source: Counter[str] = Counter()
        self.filled_then_calge = 0
        self.filled_then_shymm = 0
        self.games_overflow = 0

        # 6. Shymm crest
        self.shymm_played = 0
        self.shymm_super_evolved = 0
        self.shymm_se_legal_unused_end_turn = 0
        self.spawn_attacks_with_crest = 0
        self.spawn_attacks_without_crest = 0
        self.games_shymm_se = 0
        self.crest_gain_chances = 0
        self.crest_gain_taken = 0

        # Extra
        self.plays: Counter[str] = Counter()
        self.reaved_plays = 0
        self.wog_plays = 0
        self.naptime_plays = 0
        self.tico_evolved = 0
        self.wills_plays = 0

    def note_game_result(self, winner: str | None, seat: str) -> None:
        self.games += 1
        if winner == seat:
            self.wins += 1
        elif winner in ("a", "b"):
            self.losses += 1
        else:
            self.draws += 1

    def as_dict(self, names: dict[str, str] | None = None) -> dict[str, Any]:
        names = names or {}
        g = max(self.games, 1)

        def named(counter: Counter[str]) -> dict[str, int]:
            return {
                f"{k}:{names.get(k, k)}": v
                for k, v in counter.most_common()
            }

        return {
            "name": self.name,
            "games": self.games,
            "wins": self.wins,
            "losses": self.losses,
            "draws": self.draws,
            "win_rate": self.wins / g,
            "replay_fail": dict(self.replay_fail),
            "decisions": self.decisions,
            "per_game": {
                "calge_played": self.calge_played / g,
                "calge_evolved": self.calge_evolved / g,
                "depths_played": self.depths_played / g,
                "shymm_played": self.shymm_played / g,
                "shymm_super_evolved": self.shymm_super_evolved / g,
                "overflow_plays": self.maker_overflow_plays / g,
                "spawns_lost": self.spawns_lost / g,
                "evo_other_while_calge_hand": self.evo_other_while_calge_hand / g,
                "se_other_while_shymm_hand": self.se_other_while_shymm_hand / g,
                "turns_line_exists": self.turns_line_exists / g,
                "turns_calge_first": self.turns_calge_first / g,
                "turns_skipped_calge": self.turns_skipped_calge / g,
                "reaved": self.reaved_plays / g,
                "world_of_games": self.wog_plays / g,
                "naptime": self.naptime_plays / g,
            },
            "games_with": {
                "calge_evolved": self.games_calge_evolved,
                "depths_played": self.games_depths_played,
                "shymm_super_evolved": self.games_shymm_se,
                "overflow": self.games_overflow,
                "wasted_evo": self.games_wasted_evo,
                "calge_first": self.games_calge_first,
                "skipped_line": self.games_skipped_line,
            },
            "depths": {
                "calge_played": self.calge_played,
                "calge_evolved": self.calge_evolved,
                "calge_super_evolved": self.calge_super_evolved,
                "depths_drawn": self.depths_drawn,
                "depths_gained": self.depths_gained,
                "depths_played": self.depths_played,
                "faith_when_played": dict(sorted(self.depths_faith.items())),
                "turn_when_played": dict(sorted(self.depths_turn.items())),
                "low_faith_then_2plus_turns": self.depths_low_faith_game_continued,
                "spawns_after_low_depths": _hist(self.spawns_after_low_depths),
                "plays_with_second_in_hand": self.depths_with_second,
                "plays_with_another_available": self.depths_with_another_available,
                "plays_lone_copy": self.depths_lone_copy,
                "lost_with_depths_in_hand": len(self.lost_depths_rows),
                "hold": analyze_depths_hold(self.depths_play_rows, self.lost_depths_rows),
            },
            "evolve": {
                "by_card": named(self.evolve_by_card),
                "super_by_card": named(self.super_by_card),
                "other_while_calge_in_hand": self.evo_other_while_calge_hand,
                "other_while_shymm_in_hand": self.evo_other_while_shymm_hand,
                "super_other_while_shymm_in_hand": self.se_other_while_shymm_hand,
                "super_other_while_calge_in_hand": self.se_other_while_calge_hand,
                "calge_later_no_ep": self.calge_later_no_ep,
                "shymm_later_no_sep": self.shymm_later_no_sep,
                "shymm_normal_evolved": self.shymm_normal_evolved,
            },
            "calge_cost": {
                "paid": dict(sorted(self.calge_paid.items())),
                "turn_start_cost": dict(sorted(self.calge_turn_start_cost.items())),
                "turn_starts_with_calge": self.turn_starts_with_calge,
                "spawns_since_draw": _hist(self.calge_spawns_since_draw),
            },
            "reduce_then_play": {
                "turns_line_exists": self.turns_line_exists,
                "turns_already_affordable": self.turns_already_affordable,
                "makers_then_calge": self.turns_makers_then_calge,
                "calge_first": self.turns_calge_first,
                "skipped_calge": self.turns_skipped_calge,
            },
            "board": {
                "maker_plays": self.maker_plays,
                "overflow_plays": self.maker_overflow_plays,
                "spawns_expected": self.spawns_expected,
                "spawns_actual": self.spawns_actual,
                "spawns_lost": self.spawns_lost,
                "overflow_plays_by_source": named(self.overflow_by_source),
                "lost_by_source": named(self.lost_by_source),
                "filled_then_calge": self.filled_then_calge,
                "filled_then_shymm": self.filled_then_shymm,
            },
            "shymm_crest": {
                "shymm_played": self.shymm_played,
                "shymm_super_evolved": self.shymm_super_evolved,
                "crest_gain_chances": self.crest_gain_chances,
                "crest_gain_taken": self.crest_gain_taken,
                "se_legal_unused_end_turn": self.shymm_se_legal_unused_end_turn,
                "spawn_attacks_with_crest": self.spawn_attacks_with_crest,
                "spawn_attacks_without_crest": self.spawn_attacks_without_crest,
            },
            "other_plays": named(self.plays),
            "reaved": self.reaved_plays,
            "world_of_games": self.wog_plays,
            "naptime": self.naptime_plays,
            "wills_united": self.wills_plays,
            "tico_evolved": self.tico_evolved,
            "examples": self.examples,
        }


def _hist(xs: list[int]) -> dict[str, Any]:
    c: Counter[int] = Counter(xs)
    if not xs:
        return {"n": 0, "mean": 0.0, "hist": {}}
    return {
        "n": len(xs),
        "mean": sum(xs) / len(xs),
        "hist": dict(sorted(c.items())),
    }


def _exc_a(row: dict[str, Any], margin: int) -> bool:
    return int(row.get("opp_board_atk") or 0) + margin >= int(row.get("hp") or 0)


def _exc_b(row: dict[str, Any]) -> bool:
    return bool(row.get("spare_copy"))


def _exc_c(row: dict[str, Any], t: int, n: int, deck_few: int) -> bool:
    return (
        int(row.get("faith") or 0) >= t
        or int(row.get("turn") or 0) >= n
        or int(row.get("deck") or 0) <= deck_few
    )


def _exc_d(row: dict[str, Any]) -> bool:
    """Last chance: empty deck, or the live board already kills."""
    return int(row.get("deck") or 0) <= 0 or bool(row.get("board_lethal"))


def _exc_e(row: dict[str, Any]) -> bool:
    """A chance to win now: Z, alone or with this-turn face attacks, can finish."""
    if "e_win_now" in row:
        return bool(row.get("e_win_now"))
    faith = int(row.get("faith") or 0)
    opp_hp = int(row.get("opp_hp") or 0)
    face = int(row.get("own_face_atk") or 0)
    return face < opp_hp and faith + face >= opp_hp


def _y_flip(row: dict[str, Any]) -> bool:
    """Max Y heal would survive the opponent's next board, and that board is lethal."""
    hp = int(row.get("hp") or 0)
    faith = int(row.get("faith") or 0)
    atk = int(row.get("opp_board_atk") or 0)
    return bool(row.get("board_lethal")) and hp + faith > atk


def _z_flip(row: dict[str, Any]) -> bool:
    return int(row.get("faith") or 0) >= int(row.get("opp_hp") or 0)


def _could_flip(row: dict[str, Any]) -> bool:
    """Playing Depths on that last turn as max Y or max Z could change the result."""
    return _y_flip(row) or _z_flip(row)


def _exceptions(
    row: dict[str, Any], *, t: int, n: int, margin: int, deck_few: int
) -> dict[str, bool]:
    a = _exc_a(row, margin)
    b = _exc_b(row)
    c = _exc_c(row, t, n, deck_few)
    d = _exc_d(row)
    e = _exc_e(row)
    return {
        "a_danger": a,
        "b_spare": b,
        "c_value": c,
        "d_last": d,
        "e_win": e,
        "release": a or b or c or d or e,
    }


def _rows_compact(rows: list[dict[str, Any]], keys: tuple[str, ...]) -> dict[str, Any]:
    out: dict[str, Any] = {"n": len(rows)}
    for key in keys:
        out[key] = _hist([int(r.get(key) or 0) for r in rows])
    return out


def analyze_depths_hold(
    plays: list[dict[str, Any]],
    losses: list[dict[str, Any]],
    *,
    t: int = 16,
    n: int = 10,
    margin: int = 3,
    deck_few: int = 8,
) -> dict[str, Any]:
    """Hold Depths unless danger / spare copy / stacked-or-late / last chance."""

    def tally(rows: list[dict[str, Any]], **kw: int) -> dict[str, Any]:
        n_rows = len(rows)
        flags = [_exceptions(r, **kw) for r in rows]
        def count(key: str) -> int:
            return sum(1 for f in flags if f[key])
        return {
            "n": n_rows,
            "a_danger": count("a_danger"),
            "b_spare": count("b_spare"),
            "c_value": count("c_value"),
            "d_last": count("d_last"),
            "e_win": count("e_win"),
            "release": count("release"),
            "held": n_rows - count("release"),
        }

    kw = {"t": t, "n": n, "margin": margin, "deck_few": deck_few}
    play_t = tally(plays, **kw)
    loss_t = tally(losses, **kw)
    playable_losses = [r for r in losses if r.get("playable") or r.get("legal_during_turn")]
    flip = [r for r in playable_losses if _could_flip(r)]
    release_and_flip = [r for r in flip if _exceptions(r, **kw)["release"]]
    danger_and_flip = [
        r
        for r in flip
        if _exceptions(r, **kw)["a_danger"] or _exceptions(r, **kw)["d_last"]
    ]

    grid: list[dict[str, Any]] = []
    for tt in (10, 12, 14, 16, 18):
        for nn in (8, 9, 10, 11, 12):
            for mm in (0, 3, 5, 8):
                gkw = {"t": tt, "n": nn, "margin": mm, "deck_few": deck_few}
                pt = tally(plays, **gkw)
                rel = [r for r in flip if _exceptions(r, **gkw)["release"]]
                ad = [
                    r
                    for r in flip
                    if _exceptions(r, **gkw)["a_danger"]
                    or _exceptions(r, **gkw)["d_last"]
                ]
                grid.append(
                    {
                        "T": tt,
                        "N": nn,
                        "margin": mm,
                        "plays_held": pt["held"],
                        "plays_release": pt["release"],
                        "plays_a": pt["a_danger"],
                        "plays_b": pt["b_spare"],
                        "plays_c": pt["c_value"],
                        "plays_d": pt["d_last"],
                        "plays_e": pt["e_win"],
                        "prevented_losses": len(rel),
                        "prevented_ad": len(ad),
                    }
                )

    e_plays = [r for r in plays if _exc_e(r)]
    e_only_plays = [
        r
        for r in e_plays
        if not (
            _exc_a(r, margin)
            or _exc_b(r)
            or _exc_c(r, t, n, deck_few)
            or _exc_d(r)
        )
    ]
    e_z_killed = sum(
        1
        for r in e_plays
        if r.get("z_actual") is not None
        and int(r.get("z_actual") or 0) >= int(r.get("opp_hp") or 0)
    )
    e_turn_kill = sum(
        1
        for r in e_plays
        if r.get("z_actual") is not None
        and int(r.get("z_actual") or 0) + int(r.get("own_face_atk") or 0)
        >= int(r.get("opp_hp") or 0)
    )
    e_won_on_play = sum(1 for r in e_plays if r.get("won_on_play"))
    expected_z = sum(float(r.get("p_z_alone") or 0) for r in e_plays)
    expected_turn = sum(float(r.get("p_z_with_atk") or 0) for r in e_plays)
    e_losses = [r for r in losses if _exc_e(r)]
    e_losses_playable = [
        r for r in e_losses if r.get("playable") or r.get("legal_during_turn")
    ]

    snap_keys = ("faith", "hp", "opp_board_atk", "opp_hp", "turn", "deck")
    return {
        "params": {"T": t, "N": n, "margin": margin, "deck_few": deck_few},
        "shape": "hold for value, release when needed",
        "plays": play_t,
        "at_play": _rows_compact(plays, snap_keys),
        "lost_with_hand": loss_t,
        "at_loss_turn_start": _rows_compact(losses, snap_keys),
        "lost_playable": len(playable_losses),
        "lost_y_flip": sum(1 for r in playable_losses if _y_flip(r)),
        "lost_z_flip": sum(1 for r in playable_losses if _z_flip(r)),
        "lost_y_or_z_could_flip": len(flip),
        "lost_flip_and_release": len(release_and_flip),
        "lost_flip_and_danger_or_last": len(danger_and_flip),
        "lost_zero_depths_at_turn_start": sum(
            1 for r in losses if int(r.get("depths_in_hand") or 0) == 0
        ),
        "e_win": {
            "plays": len(e_plays),
            "plays_only_e": len(e_only_plays),
            "plays_need_z_le_5": sum(
                1 for r in e_plays if int(r.get("need_z") or 0) <= 5
            ),
            "plays_p_ge_10": sum(
                1 for r in e_plays if float(r.get("p_z_with_atk") or 0) >= 0.10
            ),
            "z_alone_killed": e_z_killed,
            "z_plus_face_would_kill": e_turn_kill,
            "won_on_play": e_won_on_play,
            "won_on_play_need_z_le_5": sum(
                1
                for r in e_plays
                if r.get("won_on_play") and int(r.get("need_z") or 0) <= 5
            ),
            "expected_z_kills": round(expected_z, 3),
            "expected_turn_kills": round(expected_turn, 3),
            "losses_with_hand": len(e_losses),
            "losses_playable": len(e_losses_playable),
            "losses_playable_expected_z": round(
                sum(float(r.get("p_z_alone") or 0) for r in e_losses_playable), 3
            ),
            "losses_playable_expected_turn": round(
                sum(float(r.get("p_z_with_atk") or 0) for r in e_losses_playable), 3
            ),
        },
        "z_split": {
            "engine": (
                "random_split_counts: for each of n=faith draws, pick uniformly "
                "among keys [X,Y,Z]; Z ~ Binomial(n, 1/3)"
            ),
            "p_z_ge": _z_chance_table(),
        },
        "grid": grid,
    }


def _z_chance_table() -> dict[str, dict[str, float]]:
    """P(Z >= d) for faith values seen in Crystal games."""
    needs = (1, 3, 5, 8, 10, 12, 14, 16)
    faiths = (6, 8, 10, 12, 14, 16, 18, 20)
    out: dict[str, dict[str, float]] = {}
    for n in faiths:
        out[str(n)] = {
            str(d): round(p_z_at_least(n, d), 4) for d in needs if d <= n
        }
    return out


class Pilot:
    """Per-game, per-seat running state."""

    def __init__(self, seat: str, rec: dict[str, Any], cohort: Cohort) -> None:
        self.seat = seat
        self.rec = rec
        self.cohort = cohort
        self.turn_seen: set[int] = set()
        self.calge_drawn_faith: dict[int, int] = {}  # instance id -> faith at draw
        self.faith_at_draw_unknown: int = 0
        self.pending_bewitching = False
        self.this_turn_spawns_before_calge = 0
        self.this_turn_filled = False
        self.this_turn_maker = False
        self.this_turn_calge_played = False
        self.this_turn_calge_first = False
        self.this_turn_line: dict[str, Any] | None = None
        self.wasted_ep_while_calge = False
        self.wasted_sep_while_shymm = False
        self.noted_calge_no_ep = False
        self.noted_shymm_no_sep = False
        self.game_calge_evo = False
        self.game_depths = False
        self.game_shymm_se = False
        self.game_overflow = False
        self.game_wasted_evo = False
        self.game_calge_first = False
        self.game_skipped_line = False
        self.low_depths: list[dict[str, Any]] = []
        self.last_turn = 0
        self.crest_chance_this_turn = False
        self.last_turn_snap: dict[str, Any] | None = None
        self.depths_legal_this_turn = False
        self.depths_legal_last_turn = False
        self.pending_own_face_atk: int | None = None

    def on_turn_start(
        self, full: dict[str, Any], ply: int, turn: int, game: Any | None = None
    ) -> None:
        self._close_turn()
        self.this_turn_spawns_before_calge = 0
        self.this_turn_filled = False
        self.this_turn_maker = False
        self.this_turn_calge_played = False
        self.this_turn_calge_first = False
        self.this_turn_line = None
        self.crest_chance_this_turn = False
        self.depths_legal_last_turn = self.depths_legal_this_turn
        self.depths_legal_this_turn = False
        self.last_turn = turn
        self.last_turn_snap = depths_snapshot(full, self.seat, game)
        p = player_of(full, self.seat)
        line = makers_then_calge_line(full, self.seat)
        self.this_turn_line = line
        if line.get("possible"):
            self.cohort.turns_line_exists += 1
            if line.get("already_affordable"):
                self.cohort.turns_already_affordable += 1
            _ex(
                self.cohort.examples,
                "makers_then_calge_line",
                _ex_rec(
                    self.rec,
                    seat=self.seat,
                    ply=ply,
                    turn=turn,
                    extra={
                        "start_cost": line.get("start_cost"),
                        "start_pp": line.get("start_pp"),
                        "best": (line.get("best") or {}).get("seq"),
                        "final_cost": (line.get("best") or {}).get("final_cost"),
                    },
                ),
            )
        calges = in_hand(full, self.seat, CALGE)
        if calges:
            self.cohort.turn_starts_with_calge += 1
            faith_now = faith_value(full, self.seat)
            for c in calges:
                cost = int(c.get("cost") or PRINTED_CALGE_COST)
                _bump(self.cohort.calge_turn_start_cost, cost)
                iid = int(c.get("id") or 0)
                drawn_at = self.calge_drawn_faith.get(iid)
                if drawn_at is None:
                    since = max(0, PRINTED_CALGE_COST - cost)
                else:
                    since = max(0, faith_now - drawn_at)
                self.cohort.calge_spawns_since_draw.append(since)
                _ex(
                    self.cohort.examples,
                    "calge_turn_start",
                    _ex_rec(
                        self.rec,
                        seat=self.seat,
                        ply=ply,
                        turn=turn,
                        extra={"cost": cost, "spawns_since_draw": since, "faith": faith_now},
                    ),
                )

    def _close_turn(self) -> None:
        line = self.this_turn_line
        if not line or not line.get("possible"):
            return
        if self.this_turn_calge_played and not self.this_turn_calge_first:
            self.cohort.turns_makers_then_calge += 1
        elif self.this_turn_calge_first:
            self.cohort.turns_calge_first += 1
            self.game_calge_first = True
        elif not self.this_turn_calge_played:
            self.cohort.turns_skipped_calge += 1
            self.game_skipped_line = True
            _ex(
                self.cohort.examples,
                "skipped_makers_then_calge",
                _ex_rec(
                    self.rec,
                    seat=self.seat,
                    ply=-1,
                    turn=self.last_turn,
                    extra={"start_cost": line.get("start_cost"), "start_pp": line.get("start_pp")},
                ),
            )

    def observe_decision(
        self,
        game: Any,
        full: dict[str, Any],
        act: dict[str, Any],
        ply: int,
        turn: int,
    ) -> None:
        self.cohort.decisions += 1
        p = player_of(full, self.seat)
        kind = action_kind(act)
        card = (act.get("play") or {}).get("card") if kind == "play" else None
        if kind == "play" and card:
            _bump(self.cohort.plays, str(card))
        if depths_legal(game, self.seat):
            self.depths_legal_this_turn = True
        if kind == "play" and card == DEPTHS:
            self.pending_own_face_atk = own_face_attack(full, self.seat, game)

        # Unused Shymm super-evolve: SE is legal, end turn instead.
        if kind == "end_turn":
            if self._shymm_se_legal(game, full):
                self.cohort.shymm_se_legal_unused_end_turn += 1
                _ex(
                    self.cohort.examples,
                    "shymm_se_unused_end_turn",
                    _ex_rec(self.rec, seat=self.seat, ply=ply, turn=turn),
                )

        # Chance to gain the crest this turn (Shymm on field, SEP, unlocked).
        if self._shymm_se_legal(game, full):
            if not self.crest_chance_this_turn:
                self.crest_chance_this_turn = True
                self.cohort.crest_gain_chances += 1

        # Calge/Shymm on field, no points left.
        turns_taken = int(p.get("turns_taken") or 0)
        is_second = bool(p.get("is_second"))
        ep = int(p.get("ep") or 0)
        sep = int(p.get("sep") or 0)
        if (
            not self.noted_calge_no_ep
            and self.wasted_ep_while_calge
            and turns_taken >= evolve_unlock_at(is_second)
            and ep <= 0
        ):
            unevolved = [
                c
                for c in on_field(full, self.seat, CALGE)
                if not c.get("evolved")
            ]
            if unevolved:
                self.noted_calge_no_ep = True
                self.cohort.calge_later_no_ep += 1
                _ex(
                    self.cohort.examples,
                    "calge_no_ep",
                    _ex_rec(self.rec, seat=self.seat, ply=ply, turn=turn),
                )
        if (
            not self.noted_shymm_no_sep
            and self.wasted_sep_while_shymm
            and turns_taken >= super_unlock_at(is_second)
            and sep <= 0
        ):
            unevolved = [
                c
                for c in on_field(full, self.seat, SHYMM)
                if not c.get("evolved") and not c.get("super_evolved")
            ]
            if unevolved:
                self.noted_shymm_no_sep = True
                self.cohort.shymm_later_no_sep += 1
                _ex(
                    self.cohort.examples,
                    "shymm_no_sep",
                    _ex_rec(self.rec, seat=self.seat, ply=ply, turn=turn),
                )

    def after_action(
        self,
        full_before: dict[str, Any],
        act: dict[str, Any],
        events: Any,
        ply: int,
        turn: int,
        game: Any,
    ) -> None:
        kind = action_kind(act)
        seat = self.seat
        p0 = player_of(full_before, seat)

        # Draws: Calge / Depths into hand.
        if isinstance(events, list):
            for ev in events:
                if not isinstance(ev, dict):
                    continue
                dr = ev.get("draw")
                if isinstance(dr, dict) and dr.get("player") == seat:
                    cid = str(dr.get("card") or "")
                    if cid == DEPTHS:
                        self.cohort.depths_drawn += 1
                cg = ev.get("crest") or ev.get("crest_gain") or (
                    {"id": (ev.get("crestgain") or {}).get("id")}
                    if "crestgain" in ev
                    else None
                )
                if isinstance(ev.get("crest_gain") or ev.get("crestGain"), dict):
                    pass

        # Track Calge instance ids currently in hand after the action via game.full
        # is expensive; use before-state + play/draw. Draw events don't include
        # instance ids, so we snapshot hand ids that appeared.
        full_after = None

        if kind == "play":
            card = str((act.get("play") or {}).get("card") or "")
            hand_pos = (act.get("play") or {}).get("hand_pos")
            inst = None
            if isinstance(hand_pos, int):
                hand = list(p0.get("hand") or [])
                if 0 <= hand_pos < len(hand) and isinstance(hand[hand_pos], dict):
                    inst = hand[hand_pos]
            paid = int((inst or {}).get("cost") or 0) if inst else None
            form = play_form_from_events(events)
            if card == CALGE:
                self.cohort.calge_played += 1
                if paid is not None:
                    _bump(self.cohort.calge_paid, paid)
                self.this_turn_calge_played = True
                if self.this_turn_spawns_before_calge == 0:
                    self.this_turn_calge_first = True
                    _ex(
                        self.cohort.examples,
                        "calge_first",
                        _ex_rec(
                            self.rec,
                            seat=seat,
                            ply=ply,
                            turn=turn,
                            extra={"paid": paid, "line": self.this_turn_line},
                        ),
                    )
                if self.this_turn_filled or (
                    field_count(full_before, seat) >= FIELD_SIZE - 1 and self.this_turn_maker
                ):
                    self.cohort.filled_then_calge += 1
                    _ex(
                        self.cohort.examples,
                        "filled_then_calge",
                        _ex_rec(
                            self.rec,
                            seat=seat,
                            ply=ply,
                            turn=turn,
                            extra={"field": field_count(full_before, seat)},
                        ),
                    )
            if card == SHYMM:
                self.cohort.shymm_played += 1
                if self.this_turn_filled or (
                    field_count(full_before, seat) >= FIELD_SIZE - 1 and self.this_turn_maker
                ):
                    self.cohort.filled_then_shymm += 1
                    _ex(
                        self.cohort.examples,
                        "filled_then_shymm",
                        _ex_rec(
                            self.rec,
                            seat=seat,
                            ply=ply,
                            turn=turn,
                            extra={"field": field_count(full_before, seat)},
                        ),
                    )
            if card == DEPTHS:
                snap = depths_snapshot(full_before, seat)
                if self.pending_own_face_atk is not None:
                    snap["own_face_atk"] = self.pending_own_face_atk
                    snap["need_z"] = max(0, int(snap["opp_hp"]) - int(snap["own_face_atk"]))
                    snap["e_win_now"] = (
                        int(snap["own_face_atk"]) < int(snap["opp_hp"])
                        and int(snap["faith"]) + int(snap["own_face_atk"]) >= int(snap["opp_hp"])
                    )
                    snap["p_z_alone"] = round(p_z_at_least(int(snap["faith"]), int(snap["opp_hp"])), 6)
                    snap["p_z_with_atk"] = round(
                        p_z_at_least(int(snap["faith"]), int(snap["need_z"])), 6
                    )
                    self.pending_own_face_atk = None
                z_actual, z_lethal_hit = leader_damage_from_events(
                    events, opp_seat(seat)
                )
                won_on_play = bool(z_lethal_hit) or (
                    game.winner == seat if getattr(game, "winner", None) else False
                )
                faith = int(snap["faith"])
                self.cohort.depths_played += 1
                self.game_depths = True
                _bump(self.cohort.depths_faith, faith)
                _bump(self.cohort.depths_turn, turn)
                if snap["second_in_hand"]:
                    self.cohort.depths_with_second += 1
                if snap["can_make_another"]:
                    self.cohort.depths_with_another_available += 1
                if not snap["spare_copy"]:
                    self.cohort.depths_lone_copy += 1
                row = {
                    **_ex_rec(self.rec, seat=seat, ply=ply, turn=turn),
                    **snap,
                    "z_actual": z_actual,
                    "won_on_play": won_on_play,
                }
                self.cohort.depths_play_rows.append(row)
                _ex(self.cohort.examples, "depths_played", row)
                if faith < 8:
                    self.low_depths.append(
                        {"ply": ply, "turn": turn, "faith": faith, "spawns_then": faith}
                    )
            if card == REAVED:
                self.cohort.reaved_plays += 1
            if card == WORLD_OF_GAMES:
                self.cohort.wog_plays += 1
            if card == AMETHYST_NAPTIME:
                self.cohort.naptime_plays += 1
            if card == WILLS_UNITED:
                self.cohort.wills_plays += 1

            if card in SPAWN_SOURCE_IDS:
                expected = expected_spawns_for_play(card, form)
                if expected is None:
                    self.pending_bewitching = True
                else:
                    self._note_spawns(card, expected, events, full_before, ply, turn)
            elif card == BEWITCHING:
                expected = expected_spawns_for_play(card, form)
                if expected is None:
                    self.pending_bewitching = True
                else:
                    self._note_spawns(card, expected, events, full_before, ply, turn)

        if kind == "choose" and self.pending_bewitching:
            expected = expected_spawns_for_choose(BEWITCHING, act)
            self._note_spawns(BEWITCHING, expected, events, full_before, ply, turn)
            self.pending_bewitching = False

        if kind == "evolve":
            ev = act.get("evolve") or {}
            slot = ev.get("slot")
            supered = bool(ev.get("super"))
            inst = None
            field = list(p0.get("field") or [])
            if isinstance(slot, int) and 0 <= slot < len(field) and isinstance(field[slot], dict):
                inst = field[slot]
            cid = card_id_of(inst) if inst else "?"
            if supered:
                _bump(self.cohort.super_by_card, cid)
            else:
                _bump(self.cohort.evolve_by_card, cid)
            calge_hand = bool(in_hand(full_before, seat, CALGE))
            shymm_hand = bool(in_hand(full_before, seat, SHYMM))
            if cid == CALGE:
                self.cohort.calge_evolved += 1
                self.game_calge_evo = True
                if supered:
                    self.cohort.calge_super_evolved += 1
                after = game.full()
                gained = len(in_hand(after, seat, DEPTHS)) - len(
                    in_hand(full_before, seat, DEPTHS)
                )
                if gained > 0:
                    self.cohort.depths_gained += gained
            elif cid == SHYMM:
                if supered:
                    self.cohort.shymm_super_evolved += 1
                    self.cohort.crest_gain_taken += 1
                    self.game_shymm_se = True
                else:
                    self.cohort.shymm_normal_evolved += 1
                    _ex(
                        self.cohort.examples,
                        "shymm_normal_evolve",
                        _ex_rec(self.rec, seat=seat, ply=ply, turn=turn),
                    )
            else:
                if calge_hand:
                    self.cohort.evo_other_while_calge_hand += 1
                    self.wasted_ep_while_calge = True
                    self.game_wasted_evo = True
                    _ex(
                        self.cohort.examples,
                        "evo_other_while_calge_hand",
                        _ex_rec(
                            self.rec,
                            seat=seat,
                            ply=ply,
                            turn=turn,
                            extra={"card": cid, "super": supered},
                        ),
                    )
                if shymm_hand:
                    self.cohort.evo_other_while_shymm_hand += 1
                    if supered:
                        self.cohort.se_other_while_shymm_hand += 1
                        self.wasted_sep_while_shymm = True
                        self.game_wasted_evo = True
                    _ex(
                        self.cohort.examples,
                        "evo_other_while_shymm_hand",
                        _ex_rec(
                            self.rec,
                            seat=seat,
                            ply=ply,
                            turn=turn,
                            extra={"card": cid, "super": supered},
                        ),
                    )
                if calge_hand and supered:
                    self.cohort.se_other_while_calge_hand += 1
            if cid == TICO:
                self.cohort.tico_evolved += 1

        if kind == "attack":
            att = act.get("attack") or {}
            slot = att.get("attacker_slot")
            field = list(p0.get("field") or [])
            inst = None
            if isinstance(slot, int) and 0 <= slot < len(field) and isinstance(field[slot], dict):
                inst = field[slot]
            if inst and card_id_of(inst) == CRYSTALSPAWN:
                if has_crest(full_before, seat, CREST_SHYMM):
                    self.cohort.spawn_attacks_with_crest += 1
                else:
                    self.cohort.spawn_attacks_without_crest += 1

        # Spawns that entered (for Calge-first and faith-after-depths).
        n_enter = len(summon_events(events, seat=seat, card=CRYSTALSPAWN))
        if n_enter and not self.this_turn_calge_played:
            self.this_turn_spawns_before_calge += n_enter
        if field_count(full_before, seat) + n_enter >= FIELD_SIZE:
            self.this_turn_filled = True

        # Refresh Calge-in-hand instance map from a cheap after snapshot only
        # when draws happened.
        if isinstance(events, list) and any(
            isinstance(ev, dict) and "draw" in ev for ev in events
        ):
            full_after = game.full()
            faith_now = faith_value(full_after, seat)
            before_ids = {
                int(c.get("id") or 0) for c in in_hand(full_before, seat, CALGE)
            }
            for c in in_hand(full_after, seat, CALGE):
                iid = int(c.get("id") or 0)
                if iid and iid not in before_ids and iid not in self.calge_drawn_faith:
                    self.calge_drawn_faith[iid] = faith_now

        # Opening / already-in-hand Calge (mulligan keep).
        for c in in_hand(full_before, seat, CALGE):
            iid = int(c.get("id") or 0)
            if iid and iid not in self.calge_drawn_faith:
                self.calge_drawn_faith[iid] = faith_value(full_before, seat)

        # Crest gain event (Shymm SE).
        if isinstance(events, list):
            for ev in events:
                if not isinstance(ev, dict):
                    continue
                body = ev.get("crest_gain") or ev.get("crestGain")
                if isinstance(body, dict) and body.get("id") == CREST_SHYMM:
                    pass

    def _note_spawns(
        self,
        source: str,
        expected: int,
        events: Any,
        full_before: dict[str, Any],
        ply: int,
        turn: int,
    ) -> None:
        if expected <= 0:
            return
        actual = len(summon_events(events, seat=self.seat, card=CRYSTALSPAWN))
        lost = max(0, expected - actual)
        self.cohort.maker_plays += 1
        self.cohort.spawns_expected += expected
        self.cohort.spawns_actual += actual
        self.cohort.spawns_lost += lost
        self.this_turn_maker = True
        if lost:
            self.cohort.maker_overflow_plays += 1
            _bump(self.cohort.overflow_by_source, source)
            _bump(self.cohort.lost_by_source, source, lost)
            self.game_overflow = True
            _ex(
                self.cohort.examples,
                "overflow",
                _ex_rec(
                    self.rec,
                    seat=self.seat,
                    ply=ply,
                    turn=turn,
                    extra={
                        "maker": source,
                        "expected": expected,
                        "actual": actual,
                        "lost": lost,
                        "field": field_count(full_before, self.seat),
                    },
                ),
            )

    def _shymm_se_legal(self, game: Any, full: dict[str, Any]) -> bool:
        if has_crest(full, self.seat, CREST_SHYMM):
            return False
        shymms = [
            (i, c)
            for i, c in enumerate(player_of(full, self.seat).get("field") or [])
            if isinstance(c, dict)
            and card_id_of(c) == SHYMM
            and not c.get("evolved")
            and not c.get("super_evolved")
        ]
        if not shymms:
            return False
        p = player_of(full, self.seat)
        if int(p.get("sep") or 0) <= 0:
            return False
        turns_taken = int(p.get("turns_taken") or 0)
        if turns_taken < super_unlock_at(bool(p.get("is_second"))):
            return False
        if p.get("evolved_this_turn"):
            return False
        for a in game.legal():
            if not isinstance(a, dict) or "evolve" not in a:
                continue
            ev = a.get("evolve") or {}
            if ev.get("super") and any(ev.get("slot") == i for i, _ in shymms):
                return True
        return False

    def finish(self, full: dict[str, Any] | None, winner: str | None) -> None:
        self._close_turn()
        if self.game_calge_evo:
            self.cohort.games_calge_evolved += 1
        if self.game_depths:
            self.cohort.games_depths_played += 1
        if self.game_shymm_se:
            self.cohort.games_shymm_se += 1
        if self.game_overflow:
            self.cohort.games_overflow += 1
        if self.game_wasted_evo:
            self.cohort.games_wasted_evo += 1
        if self.game_calge_first:
            self.cohort.games_calge_first += 1
        if self.game_skipped_line:
            self.cohort.games_skipped_line += 1
        if full is not None:
            end_turn = int(full.get("turn") or 0)
            end_faith = faith_value(full, self.seat)
            for row in self.low_depths:
                if end_turn >= int(row["turn"]) + 2:
                    self.cohort.depths_low_faith_game_continued += 1
                    after = max(0, end_faith - int(row["faith"]))
                    self.cohort.spawns_after_low_depths.append(after)
                    _ex(
                        self.cohort.examples,
                        "depths_low_faith_continued",
                        _ex_rec(
                            self.rec,
                            seat=self.seat,
                            ply=int(row["ply"]),
                            turn=int(row["turn"]),
                            extra={
                                "faith": row["faith"],
                                "end_turn": end_turn,
                                "spawns_after": after,
                            },
                        ),
                    )
            lost = winner in ("a", "b") and winner != self.seat
            end_depths = in_hand(full, self.seat, DEPTHS)
            if lost and end_depths:
                snap = dict(self.last_turn_snap or depths_snapshot(full, self.seat))
                end_snap = depths_snapshot(full, self.seat)
                row = {
                    **_ex_rec(
                        self.rec,
                        seat=self.seat,
                        ply=-1,
                        turn=int(snap.get("turn") or end_turn),
                    ),
                    **snap,
                    "end_hp": end_snap["hp"],
                    "end_faith": end_snap["faith"],
                    "end_opp_hp": end_snap["opp_hp"],
                    "end_depths_in_hand": end_snap["depths_in_hand"],
                    "legal_during_turn": self.depths_legal_this_turn
                    or self.depths_legal_last_turn,
                    "z_lethal": snap["z_lethal"],
                    "y_save": snap["y_save"],
                    "board_lethal": snap["board_lethal"],
                }
                self.cohort.lost_depths_rows.append(row)
                _ex(self.cohort.examples, "lost_with_depths_in_hand", row)


def replay_crystal_game(
    db: Any,
    rec: dict[str, Any],
    cohorts: dict[str, Cohort],
    *,
    owner_human: bool,
) -> None:
    seats = crystal_seats(rec)
    if not seats:
        return
    try:
        game = new_game(db, rec)
    except Exception as exc:
        for seat in seats:
            cohorts[_cohort_name(rec, seat, owner_human)].replay_fail[type(exc).__name__] += 1
        return
    mode = rec.get("actions_mode") or "capture"
    pilots: dict[str, Pilot] = {}
    for seat in seats:
        name = _cohort_name(rec, seat, owner_human)
        pilots[seat] = Pilot(seat, rec, cohorts[name])
    last_full: dict[str, Any] | None = None
    try:
        for ply, step in enumerate(rec["actions"]):
            if game.terminal:
                break
            acting = acting_of(game)
            phase = str(game.phase)
            turn = int(game.turn)
            need = acting in pilots and phase != "mulligan"
            full = game.full() if need or phase == "main" else None
            if full is not None:
                last_full = full
            if need and full is not None:
                pilot = pilots[acting]
                tt = int(player_of(full, acting).get("turns_taken") or 0)
                if phase == "main" and tt not in pilot.turn_seen:
                    pilot.turn_seen.add(tt)
                    pilot.on_turn_start(full, ply, turn, game)
                act_preview = None
                if mode == "indices":
                    legal = game.legal_engine()
                    act_preview = legal[int(step)]
                elif isinstance(step, dict) and "reseed" not in step:
                    act_preview = {k: v for k, v in step.items() if k not in ("value", "bot_value", "ply", "ms", "backend")}
                if isinstance(act_preview, dict):
                    pilot.observe_decision(game, full, act_preview, ply, turn)
            act, events = apply_step(game, step, mode=mode)
            if acting in pilots and full is not None and isinstance(act, dict):
                pilots[acting].after_action(full, act, events, ply, turn, game)
        if not game.terminal and rec.get("actions"):
            # Apply leftover if any — already looped all.
            pass
    except Exception as exc:
        for seat, pilot in pilots.items():
            pilot.cohort.replay_fail[type(exc).__name__] += 1
        return
    winner = game.winner
    end_full = last_full
    try:
        end_full = game.full()
    except Exception:
        pass
    for seat, pilot in pilots.items():
        pilot.finish(end_full, winner)
        pilot.cohort.note_game_result(winner, seat)


def _cohort_name(rec: dict[str, Any], seat: str, owner_human: bool) -> str:
    if rec.get("source") == "archive":
        return "archive"
    if owner_human and rec.get("human_side") == seat:
        return "owner"
    if rec.get("source") == "capture":
        return "capture_bot"
    return "archive"


def ensure_cohorts() -> dict[str, Cohort]:
    return {
        "archive": Cohort("archive"),
        "owner": Cohort("owner"),
        "capture_bot": Cohort("capture_bot"),
    }


def run_archives(
    db: Any,
    paths: list[Path],
    decks: dict[str, dict[str, int]],
    cohorts: dict[str, Cohort],
    *,
    limit: int | None,
) -> None:
    seen = 0
    for path in paths:
        for header, row in iter_archive_rows(path, stems={CRYSTAL}):
            rec = archive_rec(header, row, decks, source=path.name)
            replay_crystal_game(db, rec, cohorts, owner_human=False)
            seen += 1
            if limit is not None and seen >= limit:
                return


def run_captures(
    db: Any,
    root: Path,
    fps: dict[str, str],
    cohorts: dict[str, Cohort],
    *,
    limit: int | None,
) -> int:
    n = 0
    crystal_fp = fps.get(CRYSTAL)
    for path in sorted(root.rglob("*.json")):
        rec = load_capture(path, fps)
        if rec is None:
            continue
        if CRYSTAL not in (rec.get("deck_a_name"), rec.get("deck_b_name")):
            continue
        replay_crystal_game(db, rec, cohorts, owner_human=True)
        n += 1
        if limit is not None and n >= limit:
            break
    return n


def encode_notes(db: Any) -> dict[str, Any]:
    """Confirm v3 encoding carries faith and Calge's reduced hand cost."""
    import arena

    crystal = json.loads((ROOT / "oracle" / "decks" / f"{CRYSTAL}.json").read_text())
    game = arena.Game(db, 1, crystal, crystal, "a", opening_hands={"a": [CALGE, ADVENT, SHYMM, CRYSTALSPAWN], "b": [CALGE, ADVENT, SHYMM, CRYSTALSPAWN]})
    while str(game.phase) == "mulligan":
        legal = game.legal_engine()
        keep = next(
            a
            for a in legal
            if isinstance((a.get("mulligan") or {}).get("swap"), list)
            and not any(a["mulligan"]["swap"])
        )
        game.apply(keep)
    # Play Crystalspawn then Advent on later turns so Calge discounts.
    while not game.terminal and int(game.turn) < 5:
        if str(game.phase) == "main" and str(game.active) == "a" and int(game.turn) >= 4:
            break
        legal = game.legal()
        end = next((a for a in legal if "end_turn" in a), None)
        game.apply(end if end is not None else legal[0])
    # Spend remaining PP on spawn makers if legal.
    for _ in range(8):
        if game.terminal or str(game.phase) != "main":
            break
        legal = game.legal()
        maker = next(
            (
                a
                for a in legal
                if (a.get("play") or {}).get("card") in (CRYSTALSPAWN, ADVENT, SHYMM)
            ),
            None,
        )
        if maker is None:
            break
        game.apply(maker)
        while str(game.phase) == "choice":
            game.apply(game.legal()[0])
    full = game.full()
    enc = game.encode("a", 3)
    feats = enc["features"]
    ids = enc["ids"]
    faith = faith_value(full, "a")
    calges = in_hand(full, "a", CALGE)
    calge_cost = int(calges[0]["cost"]) if calges else None
    hand_ids = [int(x) for x in ids[ENC_IDS_OWN_HAND : ENC_IDS_OWN_HAND + HAND_LIMIT]]
    hand_costs = [float(x) for x in feats[ENC_OWN_HAND_COST : ENC_OWN_HAND_COST + HAND_LIMIT]]
    calge_int = int(CALGE)
    slot = next((i for i, x in enumerate(hand_ids) if x == calge_int), None)
    crest_ids = [int(x) for x in ids[IDS_OWN_CRESTS : IDS_OWN_CRESTS + 5]]
    return {
        "faith_state": faith,
        "faith_feature": float(feats[ENC_FAITH]),
        "faith_feature_name": "me_scalars[11] (offset 52)",
        "crest_faith_flags": [float(feats[ENC_CREST_FAITH0 + i]) for i in range(5)],
        "crest_ids_v3": crest_ids,
        "calge_cost_state": calge_cost,
        "calge_hand_slot": slot,
        "own_hand_cost_at_slot": None if slot is None else hand_costs[slot],
        "own_hand_cost_reduction": float(feats[ENC_OWN_HAND_COST_REDUCTION]),
        "own_hand_cost_reduction_offset": ENC_OWN_HAND_COST_REDUCTION,
        "sees_faith": abs(float(feats[ENC_FAITH]) - float(faith)) < 1e-6,
        "sees_calge_cost": slot is not None
        and calge_cost is not None
        and abs(hand_costs[slot] - float(calge_cost)) < 1e-6,
        "faith_crest_id_in_v3": 10634120 in crest_ids,
    }


def parse_args(argv: list[str] | None = None) -> argparse.Namespace:
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("--cards", type=Path, default=ROOT / "cards")
    p.add_argument("--decks-dir", type=Path, default=ROOT / "oracle" / "decks")
    p.add_argument("--archive", type=Path, action="append", default=[])
    p.add_argument("--captures", type=Path, default=None)
    p.add_argument("--json-out", type=Path, default=None)
    p.add_argument("--limit", type=int, default=None, help="Max archive games (debug).")
    p.add_argument("--limit-captures", type=int, default=None)
    return p.parse_args(argv)


def main(argv: list[str] | None = None) -> int:
    args = parse_args(argv)
    import arena

    db = arena.load_cards(str(args.cards))
    decks = load_deck_files(args.decks_dir, None)
    names = load_card_names(args.cards)
    cohorts = ensure_cohorts()
    fps = deck_fingerprints(args.decks_dir)
    if args.archive:
        run_archives(db, args.archive, decks, cohorts, limit=args.limit)
    n_cap = 0
    if args.captures:
        n_cap = run_captures(
            db, args.captures, fps, cohorts, limit=args.limit_captures
        )
    notes = encode_notes(db)
    out = {
        "cohorts": {k: v.as_dict(names) for k, v in cohorts.items() if v.games or v.replay_fail},
        "encode": notes,
        "captures_scanned": n_cap,
        "card_ids": {
            "calge": CALGE,
            "shymm": SHYMM,
            "crystalspawn": CRYSTALSPAWN,
            "advent": ADVENT,
            "bewitching": BEWITCHING,
            "reaved": REAVED,
            "depths": DEPTHS,
            "faith": FAITH_CALGE,
            "crest_shymm": CREST_SHYMM,
            "world_of_games": WORLD_OF_GAMES,
            "naptime": AMETHYST_NAPTIME,
        },
    }
    text = json.dumps(out, indent=2, sort_keys=False)
    if args.json_out:
        args.json_out.parent.mkdir(parents=True, exist_ok=True)
        args.json_out.write_text(text + "\n", encoding="utf-8")
        print(f"wrote {args.json_out}", file=sys.stderr)
    else:
        print(text)
    for name, coh in cohorts.items():
        if not coh.games and not coh.replay_fail:
            continue
        print(
            f"{name}: games={coh.games} wr={coh.wins / max(coh.games, 1):.3f} "
            f"depths={coh.depths_played} overflow={coh.maker_overflow_plays} "
            f"calge_first={coh.turns_calge_first} fail={dict(coh.replay_fail)}",
            file=sys.stderr,
        )
    return 0


if __name__ == "__main__":
    raise SystemExit(main())

/** A match that is over, turn by turn. Positions are counted in steps of its log: 0 is before the first. */
import type { HistStep } from "../../../src/session.ts";
import type { PlayerId } from "../../../src/types.ts";
import { MULLIGAN } from "./review.ts";

export type TurnSpan = {
  /** Null for the opening hands, which belong to both. */
  seat: PlayerId | null;
  /** That player's own count. */
  turn: number;
  /** The position it begins with, and the one the next turn begins with, or the match ends. */
  from: number;
  to: number;
};

export function turnsOf(steps: ReadonlyArray<Pick<HistStep, "events" | "reseeds">>): TurnSpan[] {
  const turns: TurnSpan[] = [{ seat: null, turn: MULLIGAN, from: 0, to: 0 }];
  let at = 0;
  for (const { events, reseeds = [] } of steps) {
    at += reseeds.length + 1;
    turns.at(-1)!.to = at;
    const next = events.find((e) => "turn_start" in e)?.turn_start as { player: PlayerId; turn: number } | undefined;
    if (next) turns.push({ seat: next.player, turn: next.turn, from: at, to: at });
  }
  return turns;
}

/** The turn a position belongs to, by its place in the list. Where one ends, the next has begun. */
export function turnAt(turns: TurnSpan[], at: number): number {
  return turns.filter(({ from }) => from <= at).length - 1;
}

/** One turn back or on. In the middle of a turn, back is to its beginning, and after the last there is only the end. */
export function nextTurn(turns: TurnSpan[], at: number, by: 1 | -1): number {
  const i = turnAt(turns, at);
  const { from, to } = turns[i]!;
  if (by > 0) return to;
  return at > from ? from : (turns[i - 1]?.from ?? 0);
}

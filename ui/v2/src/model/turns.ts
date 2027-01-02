/** A match that is over, turn by turn. Positions are counted in steps of its log: 0 is before the first. */
import type { HistStep } from "../../../src/session.ts";
import { isReseedStep, type LogStep, type PlayerId } from "../../../src/types.ts";
import { MULLIGAN, type Compared } from "./review.ts";

/** The position something begins with, and the one the next begins with, or the match ends. */
export type Span = { from: number; to: number };

export type TurnSpan = Span & {
  /** Null for the opening hands, which belong to both. */
  seat: PlayerId | null;
  /** That player's own count. */
  turn: number;
};

/** The steps that only pick its targets belong to it, and new luck right before it. */
export type MoveSpan = Span & { move: Compared };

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

/** The number of the turn in which a step is made, by the log alone. */
export function turnOfStep(actions: LogStep[], at: number): number {
  return Math.floor(actions.slice(0, at).filter((step) => "end_turn" in step).length / 2) + 1;
}

/** One turn back or on. In the middle of a turn, back is to its beginning, and after the last there is only the end. */
export function nextTurn(turns: TurnSpan[], at: number, by: 1 | -1): number {
  const i = turnAt(turns, at);
  const { from, to } = turns[i]!;
  if (by > 0) return to;
  return at > from ? from : (turns[i - 1]?.from ?? from);
}

/** One turn move by move, as far as it goes. `steps`: what it is made of. */
export function movesOf(moves: Compared[], steps: LogStep[], { from, to }: Span): MoveSpan[] {
  const begin = (key: number): number => (key > 0 && isReseedStep(steps[key - 1]!) ? begin(key - 1) : key);
  const starts = moves.map(({ key }) => from + begin(key));
  return moves.map((move, i) => ({ move, from: starts[i]!, to: Math.min(starts[i + 1] ?? to, to) })).filter((m) => m.from < m.to);
}

/** The move that led to a position, by its place in the list; -1 at the beginning. In the middle of one it is that one. */
export function moveAt(moves: MoveSpan[], at: number): number {
  return moves.filter(({ from }) => from < at).length - 1;
}

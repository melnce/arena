/** Costs in the game record that have been judged again since (docs/ui-v2.md, "The review"). */
import type { GameCapture } from "../../../src/captures.ts";
import { keyOf } from "./history.ts";

/** By match, and by where the decision begins in it: the cost that was recorded, and what is said now. */
export type Rejudged = Record<string, Record<string, [was: number, cost: number, error: number, deals: number]>>;

/** The match with the new numbers in its review, wherever that still has the old ones. */
export function judgedAgain(capture: GameCapture, all: Rejudged): GameCapture {
  const { review } = capture;
  const found = all[keyOf(capture)];
  if (!review || !found) return capture;
  const turns = review.turns.map((turn) => {
    const [was = NaN, cost = 0, error = 0, deals = 0] = found[turn.at] ?? [];
    return Math.abs(turn.cost - was) < 0.001 ? { ...turn, cost, error, deals } : turn;
  });
  return { ...capture, review: { ...review, turns } };
}

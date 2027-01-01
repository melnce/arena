/** The opening hand in the review: your swap beside the bot's. */
import type { Session } from "../../../src/session.ts";
import type { NeutralAction } from "../../../src/types.ts";
import { keptBy } from "../model/opening.ts";
import { alignSwap, type MulliganReview } from "../model/review.ts";
import { DealtHand, swapOf, type Effort } from "./opening-hand.ts";

/** First what was swapped, then, a few seconds later, the same with its cost. `mayHoldUp`: see `startReview`. */
export async function* reviewMulligan(
  { cfg, actions }: Pick<Session, "cfg" | "actions">,
  effort: Effort,
  mayHoldUp: () => boolean,
): AsyncGenerator<MulliganReview> {
  const startAt = actions.findIndex((a) => "mulligan" in a && a.mulligan.player === cfg.humanSide);
  const yours = swapOf(actions[startAt] as NeutralAction);
  const hand = await DealtHand.open({ ...cfg, seat: cfg.humanSide }, effort, mayHoldUp);
  try {
    const { cards } = hand;
    const bots = alignSwap(cards, await hand.bots(), yours);
    const same = keptBy(cards, bots) === keptBy(cards, yours);
    const review = { startAt, cards, yours, bots, cost: same ? 0 : null };
    yield review;
    if (!same) yield { ...review, cost: await hand.cost(yours, bots) };
  } finally {
    hand.free();
  }
}

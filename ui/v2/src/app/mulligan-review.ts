/** The opening hand in the review: your swap and the bot's, both played on in the same deals. */
import { configuredBotCores, makeReviewBenchPool } from "../../../src/bot-client.ts";
import { makeGameFromLog, reviewBotSeed, reviewValueSeed } from "../../../src/review-driver.ts";
import { REVIEW_SPEC } from "../../../src/review-spec.ts";
import { mean, standardError, turnCost } from "../../../src/review-values.ts";
import type { Session } from "../../../src/session.ts";
import type { FullState, NeutralAction } from "../../../src/types.ts";
import { alignSwap, MULLIGAN, type MulliganReview, type Swap } from "../model/review.ts";

/**
 * Each deal is played on to your fourth turn before the position is valued. By then it shows what a
 * card in the opening hand was worth, and the value agrees with games played to the end. The points
 * the bot chooses its swap by do not: they rank swaps, but as a cost they are far too large.
 */
const LOOK = REVIEW_SPEC.replace(/,roundavg=[^,]+/, "").replace(/,rounds=\d+/, ",rounds=4");
/** Deals are added until the cost is known this well (in the bot's points: 1.2 are 1 % win chance). */
const ENOUGH = 1;
const BATCH = 16;

export type Effort = { cores?: number; deals?: number };

/** First what was swapped, then, a few seconds later, the same with its cost. */
export async function* reviewMulligan(
  { cfg, actions }: Session,
  { cores = configuredBotCores(), deals = 400 }: Effort,
): AsyncGenerator<MulliganReview> {
  const seed = cfg.seed.toString();
  const deckA = JSON.stringify(cfg.deckA);
  const deckB = JSON.stringify(cfg.deckB);
  const startAt = actions.findIndex((a) => "mulligan" in a && a.mulligan.player === cfg.humanSide);
  const yours = swapOf(actions[startAt] as NeutralAction);
  const game = makeGameFromLog(seed, deckA, deckB, cfg.first, actions, startAt);
  try {
    const { players } = JSON.parse(game.full()) as FullState;
    const cards = players[cfg.humanSide].hand.map((c) => c.card);
    // The bot's own choice takes up to a second and holds up the page: the review is on the screen by then.
    await new Promise((shown) => setTimeout(shown, 40));
    const bot = JSON.parse(game.botAction(REVIEW_SPEC, reviewBotSeed(seed, MULLIGAN))) as NeutralAction;
    const bots = alignSwap(cards, swapOf(bot), yours);
    const same = bots.every((back, i) => back === yours[i]);
    const review = { startAt, cards, yours, bots, cost: same ? 0 : null };
    yield review;
    if (same) return;

    const before = { seed, deckA, deckB, first: cfg.first, actions: actions.slice(0, startAt), hash: game.hash() };
    const pool = await makeReviewBenchPool(before, LOOK, cores).catch(() => null);
    const deal = reviewValueSeed(seed, MULLIGAN);
    const value = async (swap: Swap, n: number): Promise<number> => {
      const plan = JSON.stringify([{ t: "Mulligan", swap }]);
      if (pool?.lookWorld) return pool.lookWorld("rounds", LOOK, plan, deal, n);
      await new Promise((painted) => setTimeout(painted));
      return game.roundsLookWorld(LOOK, plan, deal, n);
    };
    const his: number[] = [];
    const its: number[] = [];
    do {
      const batch = Array.from({ length: BATCH }, (_, i) => his.length + i);
      const [a, b] = await Promise.all([yours, bots].map((swap) => Promise.all(batch.map((n) => value(swap, n)))));
      his.push(...a!);
      its.push(...b!);
    } while (his.length < deals && standardError(his.map((v, i) => v - its[i]!)) > ENOUGH);
    yield { ...review, cost: turnCost(mean(its), mean(his)) };
  } finally {
    game.free();
  }
}

function swapOf(action: NeutralAction | undefined): Swap {
  if (!action || !("mulligan" in action)) throw new Error("this game has no opening hand to review");
  return action.mulligan.swap;
}

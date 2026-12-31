/** The opening hand in the review: your swap and the bot's, both played on in the same deals. */
import { makeReviewPool } from "../../../src/bot-client.ts";
import { stripPlanFollowKeys } from "../../../src/policy-labels.ts";
import { lookWith, makeGameFromLog, reviewBotSeed, reviewValueSeed } from "../../../src/review-driver.ts";
import { REVIEW_SPEC } from "../../../src/review-spec.ts";
import { mean, standardError, turnCost } from "../../../src/review-values.ts";
import type { Session } from "../../../src/session.ts";
import type { FullState, NeutralAction } from "../../../src/types.ts";
import { alignSwap, MULLIGAN, type MulliganReview, type Swap } from "../model/review.ts";

/** Deals are added until the cost is known this well (in the bot's points: 1.2 are 1 % win chance). */
const ENOUGH = 1;
const BATCH = 16;

export type Effort = { cores?: number; deals?: number; spec?: string };

/**
 * First what was swapped, then, a few seconds later, the same with its cost. Each deal is played on to your eighth turn
 * and valued on the way, as the bot does itself before it swaps (`mulldeals` in `docs/engine-api.md`): by then it shows
 * what a card in the opening hand was worth. `mayHoldUp`: see `startReview`.
 */
export async function* reviewMulligan(
  { cfg, actions }: Pick<Session, "cfg" | "actions">,
  { cores, deals = 600, spec = REVIEW_SPEC }: Effort,
  mayHoldUp: () => boolean,
): AsyncGenerator<MulliganReview> {
  const seed = cfg.seed.toString();
  const deckA = JSON.stringify(cfg.deckA);
  const deckB = JSON.stringify(cfg.deckB);
  const startAt = actions.findIndex((a) => "mulligan" in a && a.mulligan.player === cfg.humanSide);
  const yours = swapOf(actions[startAt] as NeutralAction);
  const { first, boundaryDeaths } = cfg;
  const game = makeGameFromLog(seed, deckA, deckB, first, actions, startAt, boundaryDeaths);
  try {
    const { players } = JSON.parse(game.full()) as FullState;
    const cards = players[cfg.humanSide].hand.map((c) => c.card);
    const before = { seed, deckA, deckB, first, actions: actions.slice(0, startAt), hash: game.hash(), boundaryDeaths };
    const pool = await makeReviewPool(before, spec, cores).catch((err) => {
      if (!mayHoldUp()) throw err;
      return null;
    });
    const botSeed = reviewBotSeed(seed, MULLIGAN);
    // Without workers the bot does not play its swaps on at the table either.
    const bot = pool
      ? (await pool.job({ policy: spec, botSeed })).action
      : (JSON.parse(game.botAction(stripPlanFollowKeys(spec), botSeed)) as NeutralAction);
    const bots = alignSwap(cards, swapOf(bot), yours);
    const same = bots.every((back, i) => back === yours[i]);
    const review = { startAt, cards, yours, bots, cost: same ? 0 : null };
    yield review;
    if (same) return;

    const look = lookWith(pool, game, spec, reviewValueSeed(seed, MULLIGAN));
    const plans = [yours, bots].map((swap) => JSON.stringify([{ t: "Mulligan", swap }]));
    const his: number[] = [];
    const its: number[] = [];
    do {
      const batch = Array.from({ length: BATCH }, (_, i) => his.length + i);
      for (const [a, b] of await look(plans, batch)) {
        his.push(a!);
        its.push(b!);
      }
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

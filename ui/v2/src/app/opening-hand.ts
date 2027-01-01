/** An opening hand in the workers of a review: what the bot would do with it, and what another choice costs. */
import { makeReviewPool } from "../../../src/bot-client.ts";
import { stripPlanFollowKeys } from "../../../src/policy-labels.ts";
import {
  lookWith,
  makeGameFromLog,
  reviewBotSeed,
  reviewValueSeed,
  type Look,
  type ReviewPool,
} from "../../../src/review-driver.ts";
import { REVIEW_SPEC } from "../../../src/review-spec.ts";
import { mean, standardError, turnCost } from "../../../src/review-values.ts";
import type { FullState, NeutralAction, PlayerId, SessionConfig } from "../../../src/types.ts";
import { KEEP_ALL } from "../model/opening.ts";
import { MULLIGAN, type Swap } from "../model/review.ts";

/** Deals are added until the cost is known this well (in the bot's points: 1.2 are 1 % win chance). */
const ENOUGH = 1;
const BATCH = 16;

export type Effort = { cores?: number; deals?: number; spec?: string };

/** The match a hand is dealt in, and who holds it. */
export type Dealt = Pick<SessionConfig, "seed" | "deckA" | "deckB" | "first" | "boundaryDeaths"> & { seat: PlayerId };

type Game = ReturnType<typeof makeGameFromLog>;

/** Where `seat` chooses. What the other one has sent back is no business of the bot, so here that one keeps everything. */
function untilChosen({ seed, deckA, deckB, first, boundaryDeaths, seat }: Dealt) {
  const match = {
    seed: seed.toString(),
    deckA: JSON.stringify(deckA),
    deckB: JSON.stringify(deckB),
    first,
    actions: [] as NeutralAction[],
    boundaryDeaths,
  };
  const game = makeGameFromLog(match.seed, match.deckA, match.deckB, first, [], undefined, boundaryDeaths);
  const other = game.acting() as PlayerId;
  if (other !== seat) {
    match.actions.push({ mulligan: { player: other, swap: KEEP_ALL } });
    game.apply(JSON.stringify(match.actions[0]));
  }
  return { game, match };
}

const handOf = (game: Game, seat: PlayerId): string[] =>
  (JSON.parse(game.full()) as FullState).players[seat].hand.map(({ card }) => card);

/** The four cards. */
export function cardsOf(dealt: Dealt): string[] {
  const { game } = untilChosen(dealt);
  try {
    return handOf(game, dealt.seat);
  } finally {
    game.free();
  }
}

export class DealtHand {
  readonly cards: string[];
  private readonly game: Game;
  private readonly pool: ReviewPool | null;
  private readonly look: Look;
  private readonly seed: string;
  private readonly spec: string;
  private readonly deals: number;

  /** `mayHoldUp`: if there are no workers, it may think on the thread of the page. */
  static async open(dealt: Dealt, { cores, deals = 600, spec = REVIEW_SPEC }: Effort, mayHoldUp: () => boolean): Promise<DealtHand> {
    const { game, match } = untilChosen(dealt);
    try {
      const pool = await makeReviewPool({ ...match, hash: game.hash() }, spec, cores).catch((err) => {
        if (!mayHoldUp()) throw err;
        return null;
      });
      return new DealtHand(game, pool, handOf(game, dealt.seat), match.seed, spec, deals);
    } catch (err) {
      game.free();
      throw err;
    }
  }

  private constructor(game: Game, pool: ReviewPool | null, cards: string[], seed: string, spec: string, deals: number) {
    this.game = game;
    this.pool = pool;
    this.cards = cards;
    this.seed = seed;
    this.spec = spec;
    this.deals = deals;
    this.look = lookWith(pool, game, spec, reviewValueSeed(seed, MULLIGAN));
  }

  async bots(): Promise<Swap> {
    const botSeed = reviewBotSeed(this.seed, MULLIGAN);
    // Without workers the bot does not play its swaps on at the table either.
    const action = this.pool
      ? (await this.pool.job({ policy: this.spec, botSeed })).action
      : (JSON.parse(this.game.botAction(stripPlanFollowKeys(this.spec), botSeed)) as NeutralAction);
    return swapOf(action);
  }

  /** What the networks say of each of these choices in each of these deals. All are played on in the same ones. */
  async say(swaps: Swap[], deals: number[]): Promise<number[][]> {
    return this.look(
      swaps.map((swap) => JSON.stringify([{ t: "Mulligan", swap }])),
      deals,
    );
  }

  /**
   * What `yours` costs against `bots`, in win chance. Both are played on in the same deals to your eighth turn and valued
   * on the way, as the bot does itself before it swaps (`mulldeals` in `docs/engine-api.md`): by then it shows what a card
   * in the opening hand was worth.
   */
  async cost(yours: Swap, bots: Swap): Promise<number> {
    const [his, its]: [number[], number[]] = [[], []];
    do {
      const batch = Array.from({ length: BATCH }, (_, i) => his.length + i);
      for (const [a, b] of await this.say([yours, bots], batch)) {
        his.push(a!);
        its.push(b!);
      }
    } while (his.length < this.deals && standardError(his.map((v, i) => v - its[i]!)) > ENOUGH);
    return turnCost(mean(its), mean(his));
  }

  free(): void {
    this.game.free();
  }
}

export function swapOf(action: NeutralAction | undefined): Swap {
  if (!action || !("mulligan" in action)) throw new Error("this game has no opening hand to review");
  return action.mulligan.swap;
}

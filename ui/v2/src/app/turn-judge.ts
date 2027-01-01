/**
 * A turn of yours that is played once more: what it costs against the bot's line, which its review has found. By the judge of
 * the reviews and with their workers, so none of those may be going on.
 */
import {
  dealsToTheEnd,
  makeGameFromLog,
  planOf,
  reviewTurn,
  reviewValueSeed,
  type Decision,
  type ReviewLog,
  type ReviewPool,
} from "../../../src/review-driver.ts";
import { poolAfter, sessionLog } from "../../../src/review-session.ts";
import { judgeSpec, type ReviewEffort } from "../../../src/review-spec.ts";
import type { LogStep, NeutralAction } from "../../../src/types.ts";
import type { Played } from "./match.ts";

/** `cores`: as many as a review may take, if nothing is said. `ahead`: in so many deals the bot's line is played on while you still think. */
export type JudgeEffort = ReviewEffort & { cores?: number; ahead: number };

/** So many deals at a time: whoever wants something else from the workers waits for them. */
const BATCH = 32;

/** What has been said of a line deal by deal, by the position it begins in, the judge, the deals and the line. */
type Said = Map<string, Map<number, number>>;

export class TurnJudge {
  private readonly log: ReviewLog;
  private readonly turn: number;
  private readonly bots: NeutralAction[];
  private readonly effort: JudgeEffort;
  private readonly said: Said = new Map();
  /** There is nothing more to do before your line is known. */
  ready = false;

  /** `before`: the match up to where the turn begins, or up to its luck if only the rest is played. */
  constructor(before: Played, turn: number, bots: NeutralAction[], effort: JudgeEffort) {
    this.log = sessionLog(before);
    this.turn = turn;
    this.bots = bots;
    this.effort = effort;
  }

  /** Plays the bot's line on in the deals that yours will be played on in, for as long as it is `wanted`. */
  async goAhead(wanted: () => boolean): Promise<void> {
    const { log, turn, bots, effort } = this;
    const pool = await this.poolAt(log, log.actions.length);
    const plan = this.fromHere((game) => planOf(game, bots));
    for (let deals = 0; wanted(); deals += BATCH) {
      if (deals >= effort.ahead) return void (this.ready = true);
      const some = dealsToTheEnd(deals, Math.min(deals + BATCH, effort.ahead));
      await pool.lookWorlds!(judgeSpec(effort.spec), [plan], reviewValueSeed(log.seed, turn), some);
    }
  }

  /**
   * The decisions in your turn, one after the other as they become known: more than one if luck has spoken in it. Begun once
   * more after it was no longer `wanted`, it goes on from those that are `known` and from what has been said by then.
   */
  judge(steps: LogStep[], known: Array<Pick<Decision, "startAt" | "hisLuck">>, wanted: () => boolean): AsyncGenerator<Decision> {
    const { turn, bots, effort } = this;
    const startAt = this.log.actions.length;
    const log = { ...this.log, actions: [...this.log.actions, ...steps] };
    const poolAt = async (at: number) => {
      if (!wanted()) throw new Error("nobody waits for it any more");
      return this.poolAt(log, at);
    };
    const span = { turn, startAt, hisEndAt: log.actions.length };
    return reviewTurn(log, span, { ...effort, bots, poolAt, abort: () => !wanted() }, known);
  }

  /** Workers that hold the position after so many steps, and play no line on twice in the same deal. */
  private async poolAt(log: ReviewLog, at: number): Promise<ReviewPool> {
    const pool = await poolAfter(log, at, this.effort.spec, this.effort.cores);
    return {
      ...pool,
      lookWorlds: async (spec, plans, seed, worlds) => {
        const lines = plans.map((plan) => ({ plan, known: this.saidOf(at, spec, seed, plan) }));
        for (const { plan, known } of lines) {
          const open = worlds.filter((world) => !known.has(world));
          await pool.lookWorlds!(spec, [plan], seed, open, (_, world, value) => known.set(world, value));
        }
        return worlds.map((world) => lines.map(({ known }) => known.get(world)!));
      },
    };
  }

  private saidOf(...line: [at: number, spec: string, seed: string, plan: string]): Map<number, number> {
    const key = JSON.stringify(line);
    if (!this.said.has(key)) this.said.set(key, new Map());
    return this.said.get(key)!;
  }

  private fromHere<T>(look: (game: ReturnType<typeof makeGameFromLog>) => T): T {
    const { seed, deckA, deckB, first, actions, boundaryDeaths } = this.log;
    const game = makeGameFromLog(seed, deckA, deckB, first, actions, undefined, boundaryDeaths);
    try {
      return look(game);
    } finally {
      game.free();
    }
  }
}

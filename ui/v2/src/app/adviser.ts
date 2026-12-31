/** "Ask the bot": what it would do with an opening hand, and what another choice costs. The review of the match says the same. */
import { configuredBotCores, terminateReviewWorkers } from "../../../src/bot-client.ts";
import { createStore } from "../lib/store.ts";
import { keptBy, type Advice } from "../model/opening.ts";
import type { Swap } from "../model/review.ts";
import { DealtHand, type Dealt } from "./opening-hand.ts";
import type { Review } from "./review.ts";

/** Which hand it is. */
export const nameOfHand = ({ seed, deckA, deckB, first, seat }: Dealt): string =>
  JSON.stringify([seed.toString(), deckA, deckB, first, seat]);

const NOTHING = { of: null, bots: null, costs: {}, failed: false, working: false };

/** One hand at a time. From `ask` to `close` the workers of the reviews are here (`Backlog`). */
export class Adviser {
  readonly state = createStore<Advice & { of: string | null; working: boolean }>(NOTHING);

  private readonly review: Review;
  private hand: DealtHand | null = null;
  /** The choice whose cost somebody wants to know. */
  private wanted: Swap | null = null;
  /** Changes when the work in progress is no longer wanted. */
  private run = 0;

  constructor(review: Review) {
    this.review = review;
    // Whoever opens one waits for it.
    review.state.subscribe(() => {
      if (review.state.get().working) this.close();
    });
  }

  async ask(dealt: Dealt): Promise<void> {
    const of = nameOfHand(dealt);
    const { of: before, working, failed } = this.state.get();
    if (before === of && !failed) return;
    const { wanted } = this;
    // Workers at rest are taken over, with the networks they have loaded.
    this.drop(working || failed);
    // Asked about the same hand again, after a failure, it is still about the same choice.
    if (before === of) this.wanted = wanted;
    const run = this.run;
    const isWanted = () => run === this.run;
    this.state.set({ ...NOTHING, of, working: true });
    try {
      const { effort } = this.review;
      const hand = await DealtHand.open(dealt, { ...effort, cores: effort.cores ?? configuredBotCores() }, () => false);
      if (!isWanted()) return hand.free();
      this.hand = hand;
      const bots = await hand.bots();
      if (!isWanted()) return;
      this.state.set({ bots, working: false });
      await this.goOn();
    } catch (err) {
      if (!isWanted()) return;
      console.debug("the bot could not look at an opening hand:", err);
      this.state.set({ failed: true, working: false });
    }
  }

  /** The choice as it is now. What it costs is worked out as soon as the bot has made its own. */
  weigh(yours: Swap | null): void {
    if (yours?.join() === this.wanted?.join()) return;
    this.wanted = yours;
    if (!this.state.get().working) void this.goOn();
  }

  private async goOn(): Promise<void> {
    const { hand, run } = this;
    const { bots } = this.state.get();
    if (!hand || !bots) return;
    const isWanted = () => run === this.run;
    try {
      for (let yours = this.next(hand); yours; yours = this.next(hand)) {
        const now = yours;
        this.state.set({ working: true });
        const cost = await hand.cost(now, bots, () => isWanted() && this.wanted === now);
        if (!isWanted()) return;
        if (cost !== null) this.state.set({ costs: { ...this.state.get().costs, [keptBy(hand.cards, now)]: cost } });
      }
      this.state.set({ working: false });
    } catch (err) {
      if (!isWanted()) return;
      console.debug("the cost of an opening hand could not be worked out:", err);
      this.state.set({ failed: true, working: false });
    }
  }

  /** The choice that is wanted, unless its cost is known. */
  private next({ cards }: DealtHand): Swap | null {
    const { bots, costs } = this.state.get();
    if (!this.wanted || !bots) return null;
    const kept = keptBy(cards, this.wanted);
    return kept === keptBy(cards, bots) || kept in costs ? null : this.wanted;
  }

  private drop(workersToo: boolean): void {
    this.run += 1;
    this.hand?.free();
    this.hand = null;
    this.wanted = null;
    if (workersToo) terminateReviewWorkers();
  }

  /** The hand is chosen, or nobody looks at it any more. The reviews go on. */
  close(): void {
    if (this.state.get().of === null) return;
    this.drop(true);
    this.state.set(NOTHING);
  }
}

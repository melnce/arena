/** "Review my turns" of a match against the bot: the opening hand, then turn by turn, on the screen or out of sight. */
import { playedSteps, storeReview } from "../../../src/captures.ts";
import { makeGameFromLog, type Decision } from "../../../src/review-driver.ts";
import {
  abortReview,
  clearReviewCache,
  reviewSpec,
  reviewUiSnapshot,
  startReview,
  type ReviewRowView,
  type ReviewUiState,
} from "../../../src/review-session.ts";
import type { FullState } from "../../../src/types.ts";
import { createStore } from "../lib/store.ts";
import { lineOfPlay } from "../model/log.ts";
import {
  compareDecision,
  decisionsOf,
  isWhole,
  recordedLines,
  reviewRecord,
  type MulliganReview,
  type Swap,
  type TurnReview,
  type TwoLines,
} from "../model/review.ts";
import type { Played } from "./match.ts";
import { reviewMulligan } from "./mulligan-review.ts";
import type { Effort } from "./opening-hand.ts";

const NOTHING_YET = { of: null, mulligan: null, turns: null, opened: null };

type Turns = Omit<ReviewUiState, "rows"> & { rows: TurnReview[] };

export class Review {
  readonly state = createStore<{
    /** On the screen. */
    open: boolean;
    /** It goes on, whether it is on the screen or not. */
    working: boolean;
    /** The match it is about, by its session in the game record. */
    of: string | null;
    mulligan: MulliganReview | null;
    turns: Turns | null;
    /** Where the decision begins that was last put on the table from this list. */
    opened: number | null;
  }>({ open: false, working: false, ...NOTHING_YET });

  /** How closely the opening hand is looked at. The tests take less. */
  effort: Effort = {};

  /** The match under review. */
  private subject: Played | null = null;
  /** Changes when the work in progress is no longer wanted. */
  private run = 0;
  private work: Promise<void> = Promise.resolve();
  /** Both lines of each decision looked at so far, by where it begins. */
  private readonly lines = new Map<number, TwoLines>();

  /** Every decision of the match has been looked at. */
  get whole(): boolean {
    const { mulligan, turns } = this.state.get();
    return mulligan?.cost != null && turns != null && turns.done === turns.total;
  }

  /** Done when it is through, or when it has been stopped. Out of sight it goes into the game record all the same. */
  open(match: Played, inSight = true): Promise<void> {
    // Taken back and played on, it is another match, even with as many actions as before.
    const same = this.subject != null && nameOf(match) === nameOf(this.subject);
    if (!same) this.clear();
    if (inSight) this.state.set({ open: true });
    if (!same || !this.state.get().working) this.work = this.goOn(match);
    return this.work;
  }

  private async goOn(match: Played): Promise<void> {
    const known = this.subject ? [] : this.recall(match);
    this.subject = match;
    const run = ++this.run;
    const wanted = () => run === this.run;
    // The page waits for nobody who does not see why.
    const mayHoldUp = () => wanted() && this.state.get().open;
    const turns = reviewUiSnapshot();
    this.state.set({ of: match.id, working: true, turns: turns && this.withLines(match, turns) });
    try {
      if (this.state.get().mulligan?.cost == null) {
        for await (const mulligan of reviewMulligan(match, this.effort, mayHoldUp)) {
          if (!wanted()) return;
          this.state.set({ mulligan });
        }
      }
      if (!wanted()) return;
      const onUpdate = (turns: ReviewUiState) => {
        if (!wanted()) return;
        this.state.set({ turns: this.withLines(match, turns) });
        this.record(!turns.running);
      };
      await startReview(match, onUpdate, { known, mayHoldUp, inWords: false });
    } catch (err) {
      if (wanted()) throw err;
    } finally {
      if (wanted()) this.state.set({ working: false });
    }
  }

  /** What the game record has of it. Half a review is of use only to the bot that made it. */
  private recall({ cfg, actions, review }: Played): Decision[] {
    if (!review || !(isWhole(review) || review.policy === reviewSpec())) return [];
    if (review.mulligan) {
      const { at, cost, human, bot } = review.mulligan;
      const game = gameAt({ cfg, actions }, at);
      const { players } = JSON.parse(game.full()) as FullState;
      game.free();
      const cards = players[cfg.humanSide].hand.map((c) => c.card);
      this.state.set({ mulligan: { startAt: at, cards, yours: human as Swap, bots: bot as Swap, cost } });
    }
    for (const turn of review.turns) this.lines.set(turn.at, recordedLines(turn));
    return decisionsOf(review);
  }

  /** The review goes into the game record beside its match: a turn that beats the bot is worth a look. */
  private record(sendNow: boolean): void {
    const { mulligan, turns } = this.state.get();
    if (!this.subject?.id || !turns?.done) return;
    const review = {
      policy: reviewSpec(),
      created: new Date().toISOString(),
      total: turns.total,
      ...reviewRecord(mulligan, turns.rows),
    };
    void storeReview(this.subject, this.subject.id, review, sendNow);
  }

  private withLines(match: Played, turns: ReviewUiState): Turns {
    return { ...turns, rows: turns.rows.map((row) => ({ ...row, ...this.linesOf(match, row) })) };
  }

  private linesOf(match: Played, row: ReviewRowView): TwoLines {
    const known = this.lines.get(row.startAt);
    if (known) return known;
    const lines = linesOf(match, row);
    this.lines.set(row.startAt, lines);
    return lines;
  }

  /** Ends the work in progress; finished turns are kept for the next look. */
  stop(): void {
    this.run += 1;
    abortReview();
    this.record(true);
    this.state.set({ working: false });
  }

  /** Forget the last match. */
  clear(): void {
    this.stop();
    clearReviewCache();
    this.lines.clear();
    this.subject = null;
    this.state.set({ open: false, ...NOTHING_YET });
  }
}

/** Both lines of a decision move by move, compared. */
export function linesOf(
  match: Pick<Played, "cfg" | "actions">,
  { startAt, hisSteps, botActions, hisLuck, botLuck }: Pick<Decision, "startAt" | "hisSteps" | "botActions" | "hisLuck" | "botLuck">,
): TwoLines {
  const game = gameAt(match, startAt);
  try {
    return compareDecision(lineOfPlay(game, hisSteps), lineOfPlay(game, botActions), { you: hisLuck, better: botLuck });
  } finally {
    game.free();
  }
}

const nameOf = ({ id, cfg, actions }: Played): string => JSON.stringify([id, cfg.seed.toString(), playedSteps({ actions })]);

function gameAt({ cfg, actions }: Pick<Played, "cfg" | "actions">, at: number) {
  const [deckA, deckB] = [JSON.stringify(cfg.deckA), JSON.stringify(cfg.deckB)];
  return makeGameFromLog(cfg.seed.toString(), deckA, deckB, cfg.first, actions, at, cfg.boundaryDeaths);
}

/** "Review my turns" of a match against the bot: the opening hand, then turn by turn. */
import { storeReview, type CaptureReview } from "../../../src/captures.ts";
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
  reviewRecord,
  type MulliganReview,
  type Swap,
  type TurnReview,
  type TwoLines,
} from "../model/review.ts";
import type { Played } from "./match.ts";
import { reviewMulligan, type Effort } from "./mulligan-review.ts";

const NOTHING_YET = { mulligan: null, turns: null, opened: null };

type Turns = Omit<ReviewUiState, "rows"> & { rows: TurnReview[] };

export class Review {
  readonly state = createStore<{
    open: boolean;
    mulligan: MulliganReview | null;
    turns: Turns | null;
    /** Where the decision begins that was last put on the table from this list. */
    opened: number | null;
  }>({ open: false, ...NOTHING_YET });

  /** How closely the opening hand is looked at. The tests take less. */
  effort: Effort = {};

  /** The match under review. */
  private subject: Played | null = null;
  /** Changes when the work in progress is no longer wanted. */
  private run = 0;
  /** Both lines of each decision looked at so far, by where it begins. */
  private readonly lines = new Map<number, TwoLines>();

  async open(match: Played): Promise<void> {
    // Taken back and played on, it is another match, even with as many actions as before.
    if (!this.subject || nameOf(match) !== nameOf(this.subject)) this.clear();
    const known = this.subject ? [] : this.recall(match);
    this.subject = match;
    const run = ++this.run;
    const turns = reviewUiSnapshot();
    this.state.set({ open: true, turns: turns && this.withLines(match, turns) });
    if (this.state.get().mulligan?.cost == null) {
      for await (const mulligan of reviewMulligan(match, this.effort)) {
        if (run !== this.run) return;
        this.state.set({ mulligan });
      }
    }
    if (run !== this.run) return;
    const onUpdate = (turns: ReviewUiState) => {
      if (!this.state.get().open) return;
      this.state.set({ turns: this.withLines(match, turns) });
      this.record(!turns.running);
    };
    await startReview(match, onUpdate, known);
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

  private linesOf(match: Played, { startAt, hisSteps, botActions, hisLuck, botLuck }: ReviewRowView): TwoLines {
    const known = this.lines.get(startAt);
    if (known) return known;
    const game = gameAt(match, startAt);
    try {
      const [you, better] = [lineOfPlay(game, hisSteps), lineOfPlay(game, botActions)];
      const lines = compareDecision(you, better, { you: hisLuck, better: botLuck });
      this.lines.set(startAt, lines);
      return lines;
    } finally {
      game.free();
    }
  }

  /** Stops the work in progress; finished turns are kept for the next look. */
  close(): void {
    this.run += 1;
    abortReview();
    this.record(true);
    this.state.set({ open: false });
  }

  /** Forget the last match. */
  clear(): void {
    this.run += 1;
    clearReviewCache();
    this.lines.clear();
    this.subject = null;
    this.state.set({ open: false, ...NOTHING_YET });
  }

  /** Forget the last match when a new one starts. */
  clearUnlessAbout(id: string | null): void {
    if (id !== this.subject?.id) this.clear();
  }

  /** Makes room for one of its turns. */
  leaveFor(startAt: number): void {
    this.close();
    this.state.set({ opened: startAt });
  }
}

const nameOf = ({ id, cfg, actions }: Played): string => JSON.stringify([id, cfg.seed.toString(), actions]);

function gameAt({ cfg, actions }: Pick<Played, "cfg" | "actions">, at: number) {
  const [deckA, deckB] = [JSON.stringify(cfg.deckA), JSON.stringify(cfg.deckB)];
  return makeGameFromLog(cfg.seed.toString(), deckA, deckB, cfg.first, actions, at, cfg.boundaryDeaths);
}

/** Every turn has been looked at. Before `after` was recorded, what luck did still counted for the player. */
function isWhole({ total, mulligan, turns }: CaptureReview): boolean {
  return mulligan != null && turns.every((t) => t.after !== undefined) && new Set(turns.map((t) => t.turn)).size === total;
}

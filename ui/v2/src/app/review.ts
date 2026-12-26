/** "Review my turns" after a game against the bot: the opening hand, then turn by turn. */
import { captureSessionId, storeReview } from "../../../src/captures.ts";
import { makeGameFromLog } from "../../../src/review-driver.ts";
import {
  abortReview,
  clearReviewCache,
  reviewSpec,
  reviewUiSnapshot,
  startReview,
  type ReviewRowView,
  type ReviewUiState,
} from "../../../src/review-session.ts";
import { HISTORY_LIMIT, toPositionLog, type Session } from "../../../src/session.ts";
import type { PositionLog } from "../../../src/types.ts";
import { createStore } from "../lib/store.ts";
import { lineOfPlay } from "../model/log.ts";
import { compareDecision, reviewRecord, type MulliganReview, type TurnReview, type TwoLines } from "../model/review.ts";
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

  /** The match under review. It may be put aside for one of its turns and come back. */
  private subject: Session | null = null;
  /** Its actions when the review was opened. */
  private reviewed = "";
  /** Its name in the game record. */
  private recordedAs: string | null = null;
  /** Changes when the work in progress is no longer wanted. */
  private run = 0;
  /** Both lines of each decision looked at so far, by where it begins. */
  private readonly lines = new Map<number, TwoLines>();

  async open(session: Session): Promise<void> {
    // Taken back and played on, it is another game, even with as many actions as before.
    const game = JSON.stringify(session.actions);
    if (session !== this.subject || game !== this.reviewed) this.clear();
    this.subject = session;
    this.reviewed = game;
    this.recordedAs = captureSessionId();
    const run = ++this.run;
    const known = reviewUiSnapshot();
    this.state.set({ open: true, turns: known && this.withLines(session, known) });
    if (this.state.get().mulligan?.cost == null) {
      for await (const mulligan of reviewMulligan(session, this.effort)) {
        if (run !== this.run) return;
        this.state.set({ mulligan });
      }
    }
    if (run !== this.run) return;
    await startReview(session, (turns) => {
      if (!this.state.get().open) return;
      this.state.set({ turns: this.withLines(session, turns) });
      this.record(!turns.running);
    });
  }

  /** The review goes into the game record beside its match: a turn that beats the bot is worth a look. */
  private record(sendNow: boolean): void {
    const { mulligan, turns } = this.state.get();
    if (!this.subject || !this.recordedAs || !turns?.done) return;
    const review = {
      policy: reviewSpec(),
      created: new Date().toISOString(),
      total: turns.total,
      ...reviewRecord(mulligan, turns.rows),
    };
    void storeReview(this.subject, this.recordedAs, review, sendNow);
  }

  private withLines(session: Session, turns: ReviewUiState): Turns {
    return { ...turns, rows: turns.rows.map((row) => ({ ...row, ...this.linesOf(session, row) })) };
  }

  private linesOf({ cfg, actions }: Session, { startAt, hisSteps, botActions, hisLuck, botLuck }: ReviewRowView): TwoLines {
    const known = this.lines.get(startAt);
    if (known) return known;
    const [deckA, deckB] = [JSON.stringify(cfg.deckA), JSON.stringify(cfg.deckB)];
    const game = makeGameFromLog(cfg.seed.toString(), deckA, deckB, cfg.first, actions, startAt);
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

  /** Forget the last game. */
  clear(): void {
    this.run += 1;
    clearReviewCache();
    this.lines.clear();
    this.subject = null;
    this.state.set({ open: false, ...NOTHING_YET });
  }

  /** Forget the last game when a new one starts. */
  clearUnlessAbout(session: Session): void {
    if (session !== this.subject) this.clear();
  }

  /** Makes room for one of its turns: the game at that point, with what followed on Redo. */
  leaveFor({ startAt }: { startAt: number }): PositionLog | null {
    if (!this.subject) return null;
    this.close();
    this.state.set({ opened: startAt });
    const log = toPositionLog(this.subject);
    // Redo holds only so many steps, and the turn itself must stay within reach of them.
    return { ...log, actions: log.actions.slice(0, startAt + HISTORY_LIMIT), at: startAt };
  }
}

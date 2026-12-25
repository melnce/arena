/** "Review my turns" after a game against the bot: the opening hand, then turn by turn. */
import {
  abortReview,
  clearReviewCache,
  reviewUiSnapshot,
  startReview,
  type ReviewUiState,
} from "../../../src/review-session.ts";
import { HISTORY_LIMIT, toPositionLog, type Session } from "../../../src/session.ts";
import type { PositionLog } from "../../../src/types.ts";
import { createStore } from "../lib/store.ts";
import type { MulliganReview } from "../model/review.ts";
import { reviewMulligan, type Effort } from "./mulligan-review.ts";

const NOTHING_YET = { mulligan: null, turns: null, opened: null };

export class Review {
  readonly state = createStore<{
    open: boolean;
    mulligan: MulliganReview | null;
    turns: ReviewUiState | null;
    /** The turn last put on the table from this list. */
    opened: number | null;
  }>({ open: false, ...NOTHING_YET });

  /** How closely the opening hand is looked at. The tests take less. */
  effort: Effort = {};

  /** The match under review. It may be put aside for one of its turns and come back. */
  private subject: Session | null = null;
  /** Its actions when the review was opened. */
  private reviewed = "";
  /** Changes when the work in progress is no longer wanted. */
  private run = 0;

  async open(session: Session): Promise<void> {
    // Taken back and played on, it is another game, even with as many actions as before.
    const game = JSON.stringify(session.actions);
    if (session !== this.subject || game !== this.reviewed) this.clear();
    this.subject = session;
    this.reviewed = game;
    const run = ++this.run;
    this.state.set({ open: true, turns: reviewUiSnapshot() });
    if (this.state.get().mulligan?.cost == null) {
      for await (const mulligan of reviewMulligan(session, this.effort)) {
        if (run !== this.run) return;
        this.state.set({ mulligan });
      }
    }
    if (run !== this.run) return;
    await startReview(session, (turns) => {
      if (this.state.get().open) this.state.set({ turns });
    });
  }

  /** Stops the work in progress; finished turns are kept for the next look. */
  close(): void {
    this.run += 1;
    abortReview();
    this.state.set({ open: false });
  }

  /** Forget the last game. */
  clear(): void {
    this.run += 1;
    clearReviewCache();
    this.subject = null;
    this.state.set({ open: false, ...NOTHING_YET });
  }

  /** Forget the last game when a new one starts. */
  clearUnlessAbout(session: Session): void {
    if (session !== this.subject) this.clear();
  }

  /** Makes room for one of its turns: the game at that point, with what followed on Redo. */
  leaveFor({ turn, startAt }: { turn: number; startAt: number }): PositionLog | null {
    if (!this.subject) return null;
    this.close();
    this.state.set({ opened: turn });
    const log = toPositionLog(this.subject);
    // Redo holds only so many steps, and the turn itself must stay within reach of them.
    return { ...log, actions: log.actions.slice(0, startAt + HISTORY_LIMIT), at: startAt };
  }
}

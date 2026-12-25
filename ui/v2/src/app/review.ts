/** "Review my turns" after a game against the bot. */
import {
  abortReview,
  clearReviewCache,
  reviewPositionLog,
  reviewUiSnapshot,
  startReview,
  type ReviewRowView,
  type ReviewUiState,
} from "../../../src/review-session.ts";
import type { Session } from "../../../src/session.ts";
import type { First, PositionLog } from "../../../src/types.ts";
import { createStore } from "../lib/store.ts";

export class Review {
  readonly state = createStore<{
    open: boolean;
    result: ReviewUiState | null;
    /** The turn last put on the table from this list. */
    opened: number | null;
  }>({ open: false, result: null, opened: null });

  /** The match under review. It may be put aside for one of its turns and come back. */
  private subject: Session | null = null;

  async open(session: Session): Promise<void> {
    // Taken back and played on, it is another game, even with as many actions as before.
    const known = reviewPositionLog();
    if (known && JSON.stringify(known.actions) !== JSON.stringify(session.actions)) this.clear();
    this.subject = session;
    this.state.set({ open: true, result: reviewUiSnapshot() });
    await startReview(session, (result) => {
      if (this.state.get().open) this.state.set({ result });
    });
  }

  /** Stops the work in progress; finished turns are kept for the next look. */
  close(): void {
    abortReview();
    this.state.set({ open: false });
  }

  /** Forget the last game. */
  clear(): void {
    clearReviewCache();
    this.subject = null;
    this.state.set({ open: false, result: null, opened: null });
  }

  /** Forget the last game when a new one starts. */
  clearUnlessAbout(session: Session): void {
    if (session !== this.subject) this.clear();
  }

  /** Makes room for one of the turns: the game at its start, with the rest on Redo. */
  leaveFor(row: ReviewRowView): PositionLog | null {
    const log = reviewPositionLog();
    if (!log) return null;
    this.close();
    this.state.set({ opened: row.turn });
    return {
      v: 1,
      kind: "replay-log",
      seed: log.seed,
      deckA: log.deckA,
      deckB: log.deckB,
      deckAId: log.deckAId,
      deckBId: log.deckBId,
      first: log.first as First,
      actions: log.actions,
      at: row.startAt,
    };
  }
}

/** "Review my turns" after a game against the bot. */
import {
  abortReview,
  clearReviewCache,
  reviewPositionLog,
  reviewUiSnapshot,
  startReview,
  type ReviewUiState,
} from "../../../src/review-session.ts";
import type { Session } from "../../../src/session.ts";
import type { First, PositionLog } from "../../../src/types.ts";
import { createStore } from "../lib/store.ts";

export class Review {
  readonly state = createStore<{ open: boolean; result: ReviewUiState | null }>({
    open: false,
    result: null,
  });

  async open(session: Session): Promise<void> {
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

  /** Forget the last game (a new one starts). */
  clear(): void {
    clearReviewCache();
    this.state.set({ open: false, result: null });
  }

  /** The reviewed game, opened at the start of one of its turns with the rest on Redo. */
  positionAt(step: number): PositionLog | null {
    const log = reviewPositionLog();
    if (!log) return null;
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
      at: step,
    };
  }
}

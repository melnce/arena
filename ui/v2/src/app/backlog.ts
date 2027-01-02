/**
 * Every match gets its review without being asked for: when it is over, and beside the next one if that has begun by
 * then. What is not finished when the arena is closed goes on when it is opened again. One that was lost is played out by
 * bots before that.
 */
import { giveReview, terminateReviewWorkers, type ReviewShare } from "../../../src/bot-client.ts";
import { recordedMatch, whenRecorded, type CaptureReview, type GameCapture } from "../../../src/captures.ts";
import { readKey, writeKey } from "../lib/storage.ts";
import { createStore } from "../lib/store.ts";
import { nextReview } from "../model/backlog.ts";
import { needsReview } from "../model/history.ts";
import { wantsOdds } from "../model/odds.ts";
import { ofBoth } from "../model/retry.ts";
import type { App } from "../view/context.ts";
import { asPlayed } from "./history.ts";

/** The matches that wait, by their sessions in the game record, the latest last, and how often each was begun in vain. */
const KEY = "arena2.toReview";
type Queue = Record<string, number>;
/** More often it is not begun: it cannot be reviewed, or it is what brings the page down. */
const TRIES = 3;
/** The page comes first when it has just been opened. */
const HEAD_START_MS = 3000;

function stored(): Queue {
  try {
    return JSON.parse(readKey(KEY) ?? "{}") as Queue;
  } catch {
    return {};
  }
}

/** A retry begins as the match did that it was taken back from. What has been found there need not be looked at again. */
async function foundBefore({ retry }: GameCapture): Promise<CaptureReview | undefined> {
  const review = retry && (await recordedMatch(retry.of))?.review;
  return review && ofBoth(review, retry);
}

export class Backlog {
  readonly state = createStore<{ waiting: string[] }>({ waiting: Object.keys(stored()) });

  private readonly app: Omit<App, "backlog">;
  /** The one that is being looked at, and how often it had been begun before. */
  private now: { id: string; tries: number } | null = null;
  private wake = () => {};

  constructor(app: Omit<App, "backlog">) {
    this.app = app;
  }

  /** From now on, for as long as the page is open. */
  start(): void {
    const { match, playback, review, trainer, turnTrainer, settings } = this.app;
    whenRecorded(({ session_id: id }) => {
      // It has gone on since it was read: once more, as it is now.
      if (this.now?.id === id && review.state.get().of === id) review.stop();
      if (settings.get().autoReview) this.add(id);
    });
    let on = settings.get().autoReview;
    settings.subscribe(() => {
      const { autoReview } = settings.get();
      if (on && !autoReview) this.drop(...this.state.get().waiting);
      on = autoReview;
    });
    for (const store of [match.state, playback.state, review.state, trainer.state, turnTrainer.state]) store.subscribe(() => this.look());
    // Whoever closes the page has not brought it down.
    document.addEventListener("visibilitychange", () => {
      if (this.now) this.tried(this.now.id, this.now.tries + (document.hidden ? 0 : 1));
    });
    setTimeout(() => void this.work(), HEAD_START_MS);
  }

  /** The last of them goes first. */
  add(...ids: string[]): void {
    this.change((queue) => {
      for (const id of ids) {
        delete queue[id];
        queue[id] = 0;
      }
    });
  }

  drop(...ids: string[]): void {
    this.change((queue) => {
      for (const id of ids) delete queue[id];
    });
  }

  private tried(id: string, times: number): void {
    this.change((queue) => {
      if (id in queue) queue[id] = times;
    });
  }

  private change(some: (queue: Queue) => void): void {
    const queue = stored(); // another tab may have changed it
    some(queue);
    writeKey(KEY, JSON.stringify(queue));
    this.state.set({ waiting: Object.keys(queue) });
    this.look();
  }

  private next(): string | null {
    const { match, review, trainer, turnTrainer } = this.app;
    // The trainers have the workers of the reviews.
    if (trainer.state.get().drill || turnTrainer.state.get().open) return null;
    return nextReview(this.state.get().waiting, match.onTable, review.state.get());
  }

  /** Something has changed: which match goes first, or how much of the processor its review may take. */
  private look(): void {
    giveReview(this.share());
    const { review } = this.app;
    const { open, working, of } = review.state.get();
    if (working && !open && of === this.now?.id && this.next() !== of) review.stop();
    this.wake();
  }

  /** The bot of a match goes first, and the table has to move smoothly. */
  private share(): ReviewShare {
    const { match, playback, review } = this.app;
    const { session, watchPlaying } = match.state.get();
    if (!session || review.state.get().open) return "all";
    if (session.game.phase() === "terminal") return playback.state.get().busy ? "half" : "all";
    const { mode } = session.cfg;
    const thinking = mode === "watch" ? watchPlaying : mode === "vs-bot" && !match.humanMayAct;
    return thinking ? "none" : "half";
  }

  private async work(): Promise<never> {
    for (;;) {
      const id = this.next();
      if (id === null) await new Promise<void>((go) => (this.wake = go));
      else await this.take(id);
    }
  }

  /** How often the bot wins a deal that was lost. */
  private async odds(capture: GameCapture, stop: () => boolean): Promise<void> {
    const { odds, history } = this.app;
    let failed: unknown;
    for (let tries = 0; tries < TRIES; tries++) {
      try {
        const found = await odds.find(capture, stop);
        if (found) history.learn(capture.game_id, found);
        return;
      } catch (err) {
        // Something else has taken the workers, or it is the deal. New ones go on from where these were.
        if (stop()) return;
        failed = err;
      }
    }
    console.debug(`the deal of match ${capture.session_id} was not played out:`, failed);
  }

  /** The workers are 100 MB each. But a review that somebody has opened may have them by now, or a trainer. */
  private letGo(): void {
    const { review, trainer, turnTrainer } = this.app;
    if (!review.state.get().working && !trainer.state.get().drill && !turnTrainer.state.get().open) terminateReviewWorkers();
  }

  private async take(id: string): Promise<void> {
    const { review, history, screen } = this.app;
    const tries = stored()[id] ?? 0;
    if (tries >= TRIES) return this.giveUp(id);
    this.now = { id, tries };
    this.tried(id, tries + 1);
    try {
      const capture = await recordedMatch(id);
      if (!capture) return this.drop(id);
      // First: whoever has just lost wonders whether to try the same deal again.
      if (wantsOdds(capture)) await this.odds(capture, () => this.next() !== id);
      if (this.next() !== id) return this.tried(id, tries); // another one goes first
      if (!needsReview(capture)) return this.drop(id);
      const { match } = asPlayed(capture);
      // The record does not take the review of half a match.
      if (match.cutShort) return this.giveUp(id);
      match.review ??= await foundBefore(capture);
      if (this.next() === id) await review.open(match, false);
      if (review.whole && review.state.get().of === id) this.drop(id);
      else if (this.next() !== id) this.tried(id, tries);
    } catch (err) {
      console.debug(`no review of match ${id}:`, err);
    } finally {
      this.now = null;
      this.letGo();
      if (screen.get().panel === "history") void history.load();
    }
  }

  private giveUp(id: string): void {
    this.drop(id);
    if (this.app.screen.get().panel === "history") this.app.toast("1 match could not be reviewed.");
  }
}

/** After the match: who won and why, and what next. */
import { useState } from "preact/hooks";
import { useStore } from "../lib/store.ts";
import type { Outcome } from "../model/table.ts";
import { useApp } from "./context.ts";
import { BackToReview } from "./Review.tsx";

export function Result({ outcome }: { outcome: Outcome }) {
  const app = useApp();
  const { match, shown, review } = app;
  const [open, setOpen] = useState(true);
  const replaying = useStore(shown, (s) => s.replaying);
  // Same as Screen: a loaded result is first drawn as hotseat; armBot then
  // mutates cfg. Without revision this dialog would keep that first draw.
  useStore(match.state, (s) => s.revision);
  const canReview = outcome.review || match.session?.cfg.mode === "vs-bot";
  if (!open) {
    return (
      <button type="button" class="button button--go button--large result-tab" onClick={() => setOpen(true)}>
        {outcome.title}
      </button>
    );
  }
  return (
    <div
      class="dialog dialog--result"
      role="dialog"
      aria-modal="true"
      aria-label={outcome.title}
      data-won={outcome.won ?? undefined}
    >
      <div class="dialog-body">
        <h1>{outcome.title}</h1>
        <p>{outcome.reason}</p>
        <div class="dialog-actions">
          {replaying ? (
            <BackToReview look="button--go button--large" />
          ) : (
            <>
              <button type="button" class="button button--go button--large" onClick={() => match.rematch(false)}>
                Rematch
              </button>
              <button type="button" class="button" onClick={() => match.rematch(true)}>
                Same seed again
              </button>
            </>
          )}
          {canReview && (
            <button
              type="button"
              class="button"
              onClick={() => match.session && void review.open(match.session).catch((e) => app.toast(String(e)))}
            >
              Review my turns
            </button>
          )}
          <button type="button" class="button" onClick={() => setOpen(false)}>
            See the table
          </button>
          {!replaying && (
            <button type="button" class="button" onClick={() => match.leave()}>
              Change decks
            </button>
          )}
          <button type="button" class="button" onClick={() => match.undo()}>
            Undo
          </button>
        </div>
      </div>
    </div>
  );
}

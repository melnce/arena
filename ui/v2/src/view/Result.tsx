/** After the match: who won and why, and what next. */
import { useState } from "preact/hooks";
import { useStore } from "../lib/store.ts";
import type { Outcome } from "../model/table.ts";
import { reviewMatch, watchReplay } from "../app/replay.ts";
import { useApp } from "./context.ts";
import { BackToMatch } from "./Review.tsx";

export function Result({ outcome }: { outcome: Outcome }) {
  const app = useApp();
  const { match, shown } = app;
  const [open, setOpen] = useState(true);
  const behind = useStore(shown, (s) => s.behind);
  const vsBot = match.session?.cfg.mode === "vs-bot";
  if (!open) {
    return (
      <button type="button" class="button button--go button--large result-tab" onClick={() => setOpen(true)}>
        {outcome.title}
      </button>
    );
  }
  return (
    <div class="dialog dialog--result" role="dialog" aria-label={outcome.title} data-won={outcome.won ?? undefined}>
      <div class="dialog-body">
        <h1>{outcome.title}</h1>
        <p>{outcome.reason}</p>
        <div class="dialog-actions">
          {behind ? (
            <BackToMatch look="button--go button--large" />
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
          {vsBot && !behind && (
            <>
              <button type="button" class="button" onClick={() => reviewMatch(app)}>
                Review my turns
              </button>
              <button type="button" class="button" onClick={() => void watchReplay(app)}>
                Watch replay
              </button>
            </>
          )}
          <button type="button" class="button" onClick={() => setOpen(false)}>
            See the table
          </button>
          {!behind && (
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

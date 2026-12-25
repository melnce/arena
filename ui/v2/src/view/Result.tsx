/** After the match: who won and why, what next, and the turn review. */
import { useState } from "preact/hooks";
import { backToReview, replayTurn } from "../app/replay.ts";
import { useStore } from "../lib/store.ts";
import type { Outcome } from "../model/table.ts";
import { useApp } from "./context.ts";

export function Result({ outcome }: { outcome: Outcome }) {
  const app = useApp();
  const { match, review } = app;
  const [open, setOpen] = useState(true);
  const replaying = useStore(match.state, (s) => s.replaying);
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
          {replaying ? (
            <button type="button" class="button button--go button--large" onClick={() => backToReview(app)}>
              Back to review
            </button>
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
          {vsBot && (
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

/** Coming back, the list opens where it was left. */
const intoView = (row: HTMLElement | null) => row?.scrollIntoView({ block: "nearest" });

export function ReviewPanel() {
  const app = useApp();
  const { review } = app;
  const { open, result, opened } = useStore(review.state, (s) => s);
  if (!open) return null;
  return (
    <div class="dialog" role="dialog" aria-label="Review my turns">
      <div class="dialog-body dialog-body--wide review">
        <h2>{result?.summary || "Your turns, compared with the bot’s choice"}</h2>
        <p class="review-progress">
          {!result
            ? "Reading the game…"
            : result.running
              ? `Looking at turn ${Math.min(result.done + 1, result.total)} of ${result.total}`
              : `${result.done} of ${result.total} turns`}
        </p>
        <div class="review-rows">
          <table>
            <thead>
              <tr>
                <th>Turn</th>
                <th>Win chance</th>
                <th>You played</th>
                <th>The bot would play</th>
                <th />
              </tr>
            </thead>
            <tbody>
              {result?.rows.map((row) => (
                <tr
                  key={row.turn}
                  ref={row.turn === opened ? intoView : undefined}
                  data-expensive={row.expensive || undefined}
                  aria-current={row.turn === opened || undefined}
                >
                  <td>{row.turn}</td>
                  <td>
                    {row.costText}
                    {row.note && <small>{row.note}</small>}
                  </td>
                  <td>{row.you}</td>
                  <td>{row.better}</td>
                  <td>
                    <button type="button" class="button" onClick={() => replayTurn(app, row)}>
                      Open
                    </button>
                  </td>
                </tr>
              ))}
            </tbody>
          </table>
        </div>
        <div class="dialog-actions">
          <button type="button" class="button" onClick={() => review.close()}>
            Close
          </button>
        </div>
      </div>
    </div>
  );
}

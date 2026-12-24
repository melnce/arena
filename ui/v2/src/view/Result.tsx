/** After the match: who won and why, what next, and the turn review. */
import { useState } from "preact/hooks";
import { useStore } from "../lib/store.ts";
import type { Outcome } from "../model/table.ts";
import { useApp } from "./context.ts";

export function Result({ outcome }: { outcome: Outcome }) {
  const app = useApp();
  const { match, review } = app;
  const [open, setOpen] = useState(true);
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
          <button type="button" class="button button--go button--large" onClick={() => match.rematch(false)}>
            Rematch
          </button>
          <button type="button" class="button" onClick={() => match.rematch(true)}>
            Same seed again
          </button>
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
          <button type="button" class="button" onClick={() => match.leave()}>
            Change decks
          </button>
          <button type="button" class="button" onClick={() => match.undo()}>
            Undo
          </button>
        </div>
      </div>
    </div>
  );
}

export function ReviewPanel() {
  const app = useApp();
  const { match, review } = app;
  const { open, result } = useStore(review.state, (s) => s);
  if (!open) return null;
  const openTurn = (step: number) => {
    const log = review.positionAt(step);
    review.close();
    if (!log) return;
    const warning = match.load(log);
    if (warning) app.toast(warning);
  };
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
                <tr key={row.turn} data-expensive={row.expensive || undefined}>
                  <td>{row.turn}</td>
                  <td>
                    {row.costText}
                    {row.note && <small>{row.note}</small>}
                  </td>
                  <td>{row.you}</td>
                  <td>{row.better}</td>
                  <td>
                    <button type="button" class="button" onClick={() => openTurn(row.startAt)}>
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

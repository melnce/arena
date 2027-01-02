/** After the match: who won and why, and what next. */
import { useEffect, useState } from "preact/hooks";
import { useStore } from "../lib/store.ts";
import type { Outcome } from "../model/table.ts";
import { reviewMatch, watchReplay } from "../app/replay.ts";
import { lookAhead, rematch } from "../app/update.ts";
import { chanceOf, inPercent } from "../model/odds.ts";
import { nowAt, reviewTable } from "../model/review.ts";
import { turnOfStep } from "../model/turns.ts";
import { useApp } from "./context.ts";
import { BackToMatch } from "./Review.tsx";

export function Result({ outcome }: { outcome: Outcome }) {
  const app = useApp();
  const { match, shown } = app;
  const [open, setOpen] = useState(true);
  const behind = useStore(shown, (s) => s.behind);
  const vsBot = match.session?.cfg.mode === "vs-bot";
  const retry = behind ? undefined : match.onTable?.retry;
  useEffect(lookAhead, []);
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
        <p>
          {outcome.reason}
          {retry && `, retry from turn ${turnOfStep(match.session!.actions, retry.from)}`}
        </p>
        {vsBot && !behind && outcome.won === false && <Chance />}
        <div class="dialog-actions">
          {behind ? (
            <BackToMatch look="button--go button--large" />
          ) : (
            <>
              <button type="button" class="button button--go button--large" onClick={() => void rematch(app)}>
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
        {vsBot && !behind && <Reviewed />}
      </div>
    </div>
  );
}

/** Is this deal worth another try? It was in the cards, or it was not. */
function Chance() {
  const { match, odds: deals } = useApp();
  const { of, played, odds } = useStore(deals.state, (s) => s);
  const here = of !== null && of === match.onTable?.id;
  return (
    <p class="result-chance">
      {here && odds && (
        <>
          With your cards the bot wins this deal about <b>{inPercent(chanceOf(odds))} %</b> of the time.
        </>
      )}
      {here && !odds && `The bot tries this deal with your cards: ${played} of ${deals.effort.tries}`}
    </p>
  );
}

/** The review goes on by itself. Nobody has to wait for it, but whoever stays here sees what it comes to. */
function Reviewed() {
  const { match, review } = useApp();
  const { of, working, mulligan, turns } = useStore(review.state, (s) => s);
  const { id = null, retry } = match.onTable ?? {};
  const known = of !== null && of === id && (working || review.whole);
  const found = known && (working ? `Reviewing ${nowAt(turns)}…` : reviewTable(mulligan, turns!.rows, true).heading);
  return <p class="result-review">{retry && id === null ? "This retry is too short for the match history." : found}</p>;
}

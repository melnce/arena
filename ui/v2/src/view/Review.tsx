/** "Review my turns": each decision of yours beside the bot's, and the way to one of them and back. */
import { lookupText } from "../../../src/catalog.ts";
import type { Behind } from "../app/match.ts";
import { backToMatch, openTurn, watchTurn } from "../app/replay.ts";
import { useStore } from "../lib/store.ts";
import { MULLIGAN, reviewTable, swapText, type Compared, type ReviewRow, type Swap } from "../model/review.ts";
import { CardImage } from "./art.tsx";
import { useApp } from "./context.ts";
import { Icon } from "./glyphs.tsx";
import { MoveStrip } from "./MoveStrip.tsx";

export function ReviewPanel() {
  const { review } = useApp();
  const { open, mulligan, turns, opened } = useStore(review.state, (s) => s);
  if (!open) return null;
  const all = mulligan?.cost != null && turns != null && turns.done === turns.total;
  const { heading, rows } = reviewTable(mulligan, turns?.rows ?? [], all);
  return (
    <div class="dialog" role="dialog" aria-label="Review my turns">
      <div class="dialog-body dialog-body--wide review" data-reads-aside>
        <h2>{heading}</h2>
        <p class="review-progress">
          {mulligan?.cost == null
            ? "Looking at the mulligan"
            : !turns
              ? "Reading the game…"
              : turns.running
                ? `Looking at turn ${Math.min(turns.done + 1, turns.total)} of ${turns.total}`
                : `${turns.done} of ${turns.total} turns`}
        </p>
        <p class="review-hint">
          Point at a card or tap it to read it. A gold bar marks where your turn and the bot’s differ. A die marks
          luck: how it fell does not count, and what came after it is judged by itself, in a row of its own if it
          made a difference.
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
              {rows.map((row) => (
                <Decision key={row.startAt} row={row} opened={row.startAt === opened} />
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

/** Coming back, the list opens where it was left. */
const intoView = (row: HTMLElement | null) => row?.scrollIntoView({ block: "nearest" });

function Decision({ row, opened }: { row: ReviewRow; opened: boolean }) {
  const app = useApp();
  return (
    <tr
      ref={opened ? intoView : undefined}
      data-expensive={row.expensive || undefined}
      aria-current={opened || undefined}
    >
      <td>
        {row.turn === MULLIGAN ? (
          "Mulligan"
        ) : (
          <>
            <span class="review-turn">Turn </span>
            {row.turn}
          </>
        )}
        {row.after && <small> after {row.after}</small>}
      </td>
      <td>
        {row.cost}
        {row.note && <small> {row.note}</small>}
      </td>
      {"hand" in row ? (
        <>
          <td>
            <OpeningCards cards={row.hand.cards} swap={row.hand.yours} />
          </td>
          <td>
            <OpeningCards cards={row.hand.cards} swap={row.hand.bots} />
          </td>
        </>
      ) : (
        <>
          <td>{row.same ? "The same as the bot" : <Line moves={row.you} />}</td>
          <td>{!row.same && <Line moves={row.better} planned />}</td>
        </>
      )}
      <td>
        <span class="review-do">
          {"steps" in row && !row.same && row.better.length > 0 && (
            <button type="button" class="button" title="See on the table what the bot would play" onClick={() => watchTurn(app, row)}>
              Watch
            </button>
          )}
          <button type="button" class="button" title="Play it again, against the bot" onClick={() => openTurn(app, row)}>
            Open
          </button>
        </span>
      </td>
    </tr>
  );
}

/** One turn, one move below the other. */
function Line({ moves, planned }: { moves: Compared[]; planned?: boolean }) {
  if (moves.length === 0) return <>{planned ? "End the turn" : "Ended the turn"}</>;
  return (
    <ol class="review-line">
      {moves.map((move) => (
        <MoveStrip key={move.key} line={move} planned={planned} marked={move.only} luck={move.luck} later={move.later} />
      ))}
    </ol>
  );
}

/** The opening hand, small, marked as in the opening hand itself: dark and with arrows is sent back. */
function OpeningCards({ cards, swap }: { cards: string[]; swap: Swap }) {
  return (
    <span class="dealt" role="img" aria-label={swapText(cards.map((card) => lookupText(card).name), swap)}>
      {cards.map((card, i) => (
        <span key={i} class="dealt-card" data-back={swap[i] || undefined} data-read={card}>
          <CardImage card={card} />
          {swap[i] && <Icon name="swap" />}
        </span>
      ))}
    </span>
  );
}

const WAYS_BACK: Record<Behind, string> = { review: "Back to review", replay: "Back to the match", turns: "Back to the list" };

export const backTo = (behind: Behind): string => WAYS_BACK[behind];

/** Shown while a turn of a match that is over is played again, or another line of it. */
export function BackToMatch({ look = "" }: { look?: string }) {
  const app = useApp();
  const behind = useStore(app.shown, (s) => s.behind);
  if (!behind) return null;
  return (
    <button type="button" class={`button ${look}`} onClick={() => backToMatch(app)}>
      {backTo(behind)}
    </button>
  );
}

/** "Review my turns": each decision of yours beside the bot's, and the way to one of them and back. */
import { lookupText } from "../../../src/catalog.ts";
import type { Behind } from "../app/match.ts";
import { backToMatch, closeReview, openTurn, watchTurn } from "../app/replay.ts";
import { useStore } from "../lib/store.ts";
import { MULLIGAN, nowAt, reviewTable, swapText, type Compared, type ReviewRow, type Swap, type TwoLines, type Whose } from "../model/review.ts";
import { CardImage } from "./art.tsx";
import { useApp } from "./context.ts";
import { Icon } from "./glyphs.tsx";
import { MoveStrip } from "./MoveStrip.tsx";

export function ReviewPanel() {
  const app = useApp();
  const { open, mulligan, turns, opened } = useStore(app.review.state, (s) => s);
  if (!open) return null;
  const { heading, rows } = reviewTable(mulligan, turns?.rows ?? [], app.review.whole);
  return (
    <div class="dialog" role="dialog" aria-label="Review my turns">
      <div class="dialog-body dialog-body--wide review" data-reads-aside>
        <h2>{heading}</h2>
        <p class="review-progress">
          {!turns || turns.running ? `Looking at ${nowAt(turns)}` : `${turns.done} of ${turns.total} turns`}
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
          <button type="button" class="button" onClick={() => closeReview(app)}>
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
        {row.missedLethal ? <> <MissedLethal /></> : row.note && <small> {row.note}</small>}
      </td>
      {"hand" in row ? (
        <>
          <td class="review-hand">
            <OpeningCards cards={row.hand.cards} swap={row.hand.yours} />
          </td>
          <td class="review-hand">
            <OpeningCards cards={row.hand.cards} swap={row.hand.bots} />
          </td>
        </>
      ) : row.same ? (
        <td colSpan={2}>
          <WatchLine row={row} whose="you" onWatch={() => watchTurn(app, row, "you")} />
          The same as the bot
        </td>
      ) : (
        (["you", "better"] as const).map((whose) => (
          <td key={whose}>
            <WatchLine row={row} whose={whose} onWatch={() => watchTurn(app, row, whose)} />
            <Line moves={row[whose]} planned={whose === "better"} />
          </td>
        ))
      )}
      <td>
        <button type="button" class="button" title="Play it again, against the bot" onClick={() => openTurn(app, row)}>
          Open
        </button>
      </td>
    </tr>
  );
}

/** Said of a turn in which the match could have been won, whatever else it cost. */
export const MissedLethal = () => <small class="missed-lethal">Missed lethal</small>;

const WATCH: Record<Whose, string> = { you: "what you played", better: "what the bot would play" };

/** Has one of the two lines played on the table. One without a move has nothing to show. */
export function WatchLine({ row, whose, onWatch }: { row: TwoLines; whose: Whose; onWatch: () => void }) {
  if (row[whose].length === 0) return null;
  return (
    <button type="button" class="button watch-line" aria-label={`Watch ${WATCH[whose]}`} title={`See on the table ${WATCH[whose]}`} onClick={onWatch}>
      Watch
    </button>
  );
}

/** One turn, one move below the other. */
export function Line({ moves, planned }: { moves: Compared[]; planned?: boolean }) {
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

const WAYS_BACK: Record<Behind, string> = {
  review: "Back to review",
  replay: "Back to the match",
  turns: "Back to the list",
  trainer: "Back to the trainer",
};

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

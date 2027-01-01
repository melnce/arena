/** The turn trainer beside the table: which of your turns are dealt, and what came of the one you have just played again. */
import { useEffect, useMemo } from "preact/hooks";
import { deckById } from "../app/decks.ts";
import { dealTurn, watchTry, type Try } from "../app/turn-trainer.ts";
import { useStore } from "../lib/store.ts";
import { clock, dayName, ENDINGS, matching, turnsByLoss, type Filter } from "../model/history.ts";
import { costText, gradeTurn, inTheMatch, scoreText, verdict } from "../model/practice.ts";
import { reviewTable, type TurnRow, type Whose } from "../model/review.ts";
import { useApp } from "./context.ts";
import { Floor } from "./Floor.tsx";
import { emptyNote, Filters, LethalsOnly, Patches } from "./History.tsx";
import { IconButton } from "./IconButton.tsx";
import { Line, MissedLethal, WatchLine } from "./Review.tsx";
import { Sitting } from "./Sitting.tsx";

export function TurnTrainerScreen() {
  const app = useApp();
  const { turnTrainer, settings } = app;
  const { tries, at } = useStore(turnTrainer.state, (s) => s);
  const one = at === null ? undefined : tries[at];
  // Until there is one, as on the start screen.
  const { deckA, deckB } = settings.get();
  const { bots, yours } = one?.turn.match ?? { bots: deckById(deckB), yours: deckById(deckA) };
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Enter" && !(e.target as Element).closest("button, select")) dealTurn(app);
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, []);
  const count = tries.filter(({ judged, again }) => judged && !again);
  return (
    <div class="table table--setup">
      <Floor top={bots?.craft ?? "neutral"} bottom={yours?.craft ?? "neutral"} />
      <main class="practice">
        {one ? <PlayedAgain one={one} /> : <Choice />}
        <Sitting
          score={scoreText(count.map(({ then, decisions: now }) => ({ then, now })))}
          past={tries.map(({ judged, decisions }, i) => ({ label: `Practised turn ${i + 1}`, grade: judged ? gradeTurn(decisions) : undefined }))}
          at={at}
          onShow={(i) => turnTrainer.show(i)}
        >
          {one && (
            <div class="practice-go">
              <button type="button" class="button" onClick={() => dealTurn(app, one.turn)}>
                Play it again
              </button>
              <button type="button" class="button button--go button--large" onClick={() => dealTurn(app)}>
                Next turn
              </button>
            </div>
          )}
        </Sitting>
      </main>
    </div>
  );
}

/** Which turns are dealt: the same choice as above the list of the costly turns, but nothing is said of what was played in them. */
function Choice() {
  const app = useApp();
  const { history, turnTrainer } = app;
  const { matches, filter, lethals, coming } = useStore(history.state, (s) => s);
  const all = matches ?? [];
  const searched = useMemo(() => matching(all, filter), [matches, filter]);
  const found = useMemo(() => turnsByLoss(searched), [searched]);
  const turns = lethals ? found.filter(({ row }) => row.missedLethal) : found;
  const { practised } = turnTrainer;
  const last = turns.flatMap(({ key }) => practised[key] ?? []);
  const choice = { filter, onChange: (some: Partial<Filter>) => history.state.set({ filter: { ...filter, ...some } }) };
  return (
    <>
      <header class="trainer-head">
        <IconButton icon="left" label="Leave the trainer" onClick={() => turnTrainer.leave()} />
        <h2>Practise turns</h2>
        <Patches matches={all} {...choice} />
      </header>
      <section class="practice-choice">
        <p>
          You get one of your own turns that cost you win chance, as it was in the match. Play it again and end the turn.
          Then you see what it costs this time, and what the bot would play.
        </p>
        {all.length > 0 && (
          <Filters matches={all} {...choice}>
            <LethalsOnly turns={found} />
          </Filters>
        )}
        <p class="practice-count" role="status">
          {turns.length > 0 ? (
            <>
              <b>{turns.length}</b> {turns.length === 1 ? "turn" : "turns"}
              {last.length > 0 && `, ${last.length} played again, ${last.filter(({ right }) => right).length} as good as the bot’s`}
            </>
          ) : searched.length > 0 ? (
            "As far as these matches have been reviewed, there is no such turn in them."
          ) : matches?.length === 0 ? (
            "You have not played against the bot on this device yet."
          ) : (
            emptyNote(matches, filter)
          )}
          {coming > 0 && <small> {coming} more matches on their way</small>}
        </p>
        <button type="button" class="button button--go button--large" disabled={turns.length === 0} onClick={() => dealTurn(app)}>
          Deal a turn
        </button>
      </section>
    </>
  );
}

function PlayedAgain({ one }: { one: Try }) {
  const app = useApp();
  const { then, lines, decisions, judged, failed, won } = one;
  const { match, row: before } = one.turn;
  const known = decisions.length > 0 ? decisions : [lines!];
  const rows = reviewTable(null, known, true).rows.filter((row): row is TurnRow => "steps" in row);
  const [first, ...later] = rows as [TurnRow, ...TurnRow[]];
  const line = (of: string, row: TurnRow, whose: Whose, cost = "") => (
    <OneLine key={`${of} ${row.startAt}`} of={of} row={row} whose={whose} cost={cost} onWatch={() => watchTry(app, one, row, whose)} />
  );
  return (
    <>
      <header class="trainer-head">
        <IconButton icon="left" label="Choose other turns" onClick={() => app.turnTrainer.show(null)} />
        <h2>
          Turn {before.turn} against {match.bots.name}{" "}
          <small>
            {before.after && `after ${before.after}, `}
            {dayName(match.started, new Date())}, {clock(match.started)}, {ENDINGS[match.ending].toLowerCase()}
          </small>
        </h2>
      </header>
      <div class="practice-verdict">
        <p class="trainer-verdict" role="status" data-grade={judged ? gradeTurn(decisions) : undefined} data-waiting={!judged && !failed ? "" : undefined}>
          {failed ? "This turn could not be judged." : judged ? verdict(decisions, won) : "Working it out…"}
        </p>
        <p>{inTheMatch(then)}</p>
      </div>
      <div class="practice-lines" data-reads-aside>
        {line("You, this time", first, "you", judged ? costText(decisions) : "…")}
        {line("The bot", first, "better")}
        {line("You, in the match", before, "you", costText(then))}
        {later.flatMap((row) => [
          <h3 key={row.startAt}>After {row.after}</h3>,
          line("You, this time", row, "you", row.cost),
          line("The bot", row, "better"),
        ])}
      </div>
    </>
  );
}

type OneLineProps = { of: string; row: TurnRow; whose: Whose; cost: string; onWatch(): void };

/** One way to play the turn, move by move. */
function OneLine({ of, row, whose, cost, onWatch }: OneLineProps) {
  return (
    <section class="practice-line">
      <h4>
        {of} {cost && <b data-paid={cost.startsWith("-") || undefined}>{cost}</b>}
        {whose === "you" && row.missedLethal && <MissedLethal />}
      </h4>
      <WatchLine row={row} whose={whose} onWatch={onWatch} />
      <div class="practice-moves">
        <Line moves={row[whose]} planned={whose === "better"} />
      </div>
    </section>
  );
}

/** The match history: every match, against the bot or ranked, the latest first, and beside it the turns that cost most in them. */
import type { ComponentChildren } from "preact";
import { useMemo, useState } from "preact/hooks";
import { PATCHES } from "../../../src/patches.ts";
import { openPastMatch } from "../app/replay.ts";
import { practiseTurns } from "../app/turn-trainer.ts";
import { useIntoView } from "../lib/into-view.ts";
import { useStore } from "../lib/store.ts";
import {
  byDay,
  clock,
  deckNames,
  ENDINGS,
  matching,
  ofBothKinds,
  onPatch,
  patchesOf,
  patchName,
  score,
  toPatch,
  turnsByLoss,
  type CostlyTurn,
  type DeckFace,
  type Filter,
  type PastMatch,
  type Score,
} from "../model/history.ts";
import { inPercent } from "../model/odds.ts";
import { MULLIGAN } from "../model/review.ts";
import { Banner } from "./art.tsx";
import { NOTHING_READ, useApp } from "./context.ts";
import { CostlyTurns, Unreviewed } from "./Costly.tsx";
import { CraftGlyph } from "./glyphs.tsx";

const VIEWS = { matches: "Match history", turns: "Costly turns" } as const;
/** So many lines at a time. More come when the last of them comes near. */
const PAGE = { matches: 60, turns: 25 };

export function HistoryPanel() {
  const app = useApp();
  const { history, odds, screen } = app;
  const { matches, filter, view, lethals, opened, turn, coming } = useStore(history.state, (s) => s);
  const playedOut = useStore(odds.state, (s) => s.of);
  const [lines, setLines] = useState(0);
  const close = () => screen.set({ panel: null, ...NOTHING_READ });
  const change = (some: Partial<Filter>) => {
    setLines(0);
    history.state.set({ filter: { ...filter, ...some } });
  };
  const all = matches ?? [];
  const found = useMemo(() => matching(all, filter), [matches, filter]);
  const turns = useMemo(() => (view === "turns" ? turnsByLoss(found) : []), [found, view]);
  const missed = turns.filter(({ row }) => row.missedLethal);
  const costly = lethals ? missed : turns;
  const [total, last] =
    view === "turns" ? [costly.length, costly.findIndex(({ key }) => key === turn)] : [found.length, found.findIndex(({ key }) => key === opened)];
  const page = PAGE[view];
  const shown = Math.max(lines, page, last + page / 2);
  return (
    <div class="dialog" role="dialog" aria-label={VIEWS[view]} onClick={(e) => e.target === e.currentTarget && close()}>
      <div class="dialog-body dialog-body--wide history">
        <header class="history-head">
          <div class="history-views" role="tablist">
            {(["matches", "turns"] as const).map((other) => (
              <button
                key={other}
                type="button"
                role="tab"
                aria-selected={other === view}
                onClick={() => {
                  setLines(0);
                  history.state.set({ view: other });
                }}
              >
                {VIEWS[other]}
              </button>
            ))}
          </div>
          <Patches matches={all} filter={filter} onChange={change} />
          <p>
            {coming > 0 && <small>{coming} more on their way </small>}
            {view === "matches" ? <Won matches={found} /> : total > 0 && <><b>{total}</b> {total === 1 ? "turn" : "turns"}</>}
          </p>
        </header>
        {all.length > 0 && (
          <Filters matches={all} filter={filter} onChange={change}>
            {view === "turns" && <LethalsOnly turns={turns} onChange={() => setLines(0)} />}
          </Filters>
        )}
        <div
          key={view}
          class="history-days"
          data-reads-aside={view === "turns" ? "" : undefined}
          onScroll={({ currentTarget: el }) => {
            if (shown < total && el.scrollHeight - el.scrollTop < 2.5 * el.clientHeight) setLines(shown + page);
          }}
        >
          {view === "turns" ? (
            <>
              <Unreviewed matches={found} />
              <CostlyTurns turns={costly.slice(0, shown)} opened={turn} />
              {total === 0 && found.some(({ unreviewed }) => !unreviewed) && (
                <p class="history-empty">{lethals ? "No missed lethal here." : "No turn here cost you anything."}</p>
              )}
            </>
          ) : (
            byDay(found.slice(0, shown), new Date()).map(({ name, matches }) => (
              <section key={matches[0]!.key}>
                <h3>{name}</h3>
                <ul>
                  {matches.map((match) => (
                    <Line key={match.key} match={match} opened={match.key === opened} playedOut={match.id === playedOut} />
                  ))}
                </ul>
              </section>
            ))
          )}
          {found.length === 0 && <p class="history-empty">{emptyNote(matches, filter)}</p>}
        </div>
        <div class="dialog-actions">
          {view === "turns" && total > 0 && (
            <button type="button" class="button button--go" onClick={() => practiseTurns(app, true)}>
              Practise {total === 1 ? "this turn" : "these turns"}
            </button>
          )}
          <button type="button" class="button" onClick={close}>
            Close
          </button>
        </div>
      </div>
    </div>
  );
}

function Won({ matches }: { matches: PastMatch[] }) {
  const [bot, ranked] = [false, true].map((kind) => score(matches.filter((m) => m.ranked === kind)));
  const percent = ({ won, of }: Score) => Math.round((100 * won) / of);
  if (bot!.of > 0 && ranked!.of > 0) {
    return (
      <>
        You won <b>{percent(bot!)} %</b>
        <span class="history-of"> of {bot!.of}</span>, ranked <b>{percent(ranked!)} %</b>
        <span class="history-of"> of {ranked!.of}</span>
      </>
    );
  }
  const all = score(matches);
  if (all.of === 0) return null;
  return (
    <>
      You won <b>{all.won}</b> of {all.of}, {percent(all)} %
    </>
  );
}

export function emptyNote(matches: PastMatch[] | null, { patch }: Filter): string {
  if (!matches) return "Reading the matches…";
  if (matches.length === 0) return "Every match you play against the bot will be here.";
  if (onPatch(matches, patch).length > 0) return "No such match.";
  return "No match on this patch yet. The earlier ones are in the list above.";
}

type FilterProps = { matches: PastMatch[]; filter: Filter; onChange(some: Partial<Filter>): void };

/** The score is that of one patch. The list begins with the latest, and has nothing to choose while there is no other. */
export function Patches({ matches, filter, onChange }: FilterProps) {
  const patches = patchesOf(matches);
  if (patches.length < 2) return null;
  const today = new Date();
  return (
    <select
      class="history-patch"
      aria-label="Patch"
      value={filter.patch?.day ?? ""}
      onChange={(e) => onChange(toPatch(matches, filter, PATCHES.find(({ day }) => day === e.currentTarget.value) ?? null))}
    >
      {patches.map(({ patch, matches }) => (
        <option key={patch.day} value={patch.day}>
          {patchName(patch, today)} ({matches})
        </option>
      ))}
      <option value="">All patches ({matches.length})</option>
    </select>
  );
}

/** Decks of the patch that is chosen. */
export function Filters({ matches, filter, onChange, children }: FilterProps & { children: ComponentChildren }) {
  const there = onPatch(matches, filter.patch);
  const deck = (whose: "yours" | "bots", who: string, label: string) => (
    <label>
      <span>{who}</span>
      <select value={filter[whose] ?? ""} aria-label={label} onChange={(e) => onChange({ [whose]: e.currentTarget.value || null })}>
        <option value="">Any deck</option>
        {deckNames(there, whose).map(({ name, matches }) => (
          <option key={name} value={name}>
            {name} ({matches})
          </option>
        ))}
      </select>
    </label>
  );
  const ranked = there.filter((match) => match.ranked).length;
  return (
    <div class="history-filters">
      {deck("yours", "You", "Your deck")}
      {ranked > 0 ? deck("bots", "Against", "Their deck") : deck("bots", "Bot", "The bot’s deck")}
      <div class="segmented segmented--small" role="radiogroup" aria-label="Result">
        {([null, "won", "lost"] as const).map((ending) => (
          <button key={ending} type="button" role="radio" aria-checked={filter.ending === ending} onClick={() => onChange({ ending })}>
            {ending ? ENDINGS[ending] : "All"}
          </button>
        ))}
      </div>
      {ofBothKinds(there) && (
        <button type="button" class="history-ranked" aria-pressed={filter.ranked} onClick={() => onChange({ ranked: !filter.ranked })}>
          Ranked ({ranked})
        </button>
      )}
      {children}
    </div>
  );
}

/** Of the costly turns only those in which a lethal was missed. Nothing if there are none. */
export function LethalsOnly({ turns, onChange }: { turns: CostlyTurn[]; onChange?(): void }) {
  const { history } = useApp();
  const lethals = useStore(history.state, (s) => s.lethals);
  const missed = turns.filter(({ row }) => row.missedLethal).length;
  if (!lethals && missed === 0) return null;
  return (
    <button
      type="button"
      class="history-lethals"
      aria-pressed={lethals}
      onClick={() => {
        onChange?.();
        history.state.set({ lethals: !lethals });
      }}
    >
      Missed lethal ({missed})
    </button>
  );
}

/** `playedOut`: bots are at its deal right now. */
function Line({ match, opened, playedOut }: { match: PastMatch; opened: boolean; playedOut: boolean }) {
  const app = useApp();
  const { key, ending, yours, bots, started, turns, youBegan, retry, ranked, chance, level, costly } = match;
  const intoView = useIntoView(opened);
  return (
    <li>
      <button
        ref={intoView}
        type="button"
        class="past"
        data-ending={ending}
        data-match={key}
        aria-current={opened || undefined}
        onClick={() => openPastMatch(app, key)}
      >
        <b class="past-ending">
          {ENDINGS[ending]}
          {ranked && <small>ranked</small>}
          {retry && <small>retry</small>}
          {chance != null && <Winnable chance={chance} />}
          {chance === undefined && playedOut && <small>winnable…</small>}
        </b>
        <Side deck={yours} />
        <Side deck={bots} />
        <span class="past-facts">
          <b>{clock(started)}</b>
          <span>
            {retry
              ? `Turn ${retry} ${turns > retry ? `to ${turns}` : "only"}`
              : `${turns} ${turns === 1 ? "turn" : "turns"}, ${youBegan ? "you" : ranked ? "they" : "the bot"} first`}
          </span>
          <span class={costly?.size ? "past-costly" : ""}>{costly ? costlyNote(costly) : level}</span>
        </span>
      </button>
    </li>
  );
}

/** Whether a lost deal is worth another try. */
function Winnable({ chance }: { chance: number }) {
  const percent = inPercent(chance);
  return (
    <small data-worth={percent >= 50 || undefined} title={`With your cards the bot wins this deal about ${percent} % of the time.`}>
      winnable {percent} %
    </small>
  );
}

/** The worst of what its review has found. */
function costlyNote(costly: Map<number, string>): string {
  const [worst] = costly;
  if (!worst) return "Nothing costly";
  const [turn, what] = worst;
  return `${turn === MULLIGAN ? "Opening hand" : `Turn ${turn}`}: ${what}`;
}

function Side({ deck: { name, craft, ace } }: { deck: DeckFace }) {
  return (
    <span class="past-deck" data-craft={craft}>
      {ace && <Banner card={ace} />}
      <CraftGlyph craft={craft} />
      <span>{name}</span>
    </span>
  );
}

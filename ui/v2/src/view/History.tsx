/** The match history: every match against the bot, the latest first. A tap puts one back on the table. */
import { useEffect, useState } from "preact/hooks";
import { openPastMatch } from "../app/replay.ts";
import { useStore } from "../lib/store.ts";
import {
  byDay,
  clock,
  deckNames,
  matching,
  score,
  type DeckFace,
  type Ending,
  type Filter,
  type PastMatch,
} from "../model/history.ts";
import { MULLIGAN } from "../model/review.ts";
import { Banner } from "./art.tsx";
import { NOTHING_READ, useApp } from "./context.ts";
import { CraftGlyph } from "./glyphs.tsx";

/** So many lines at a time. More come when the last of them comes near. */
const PAGE = 60;

const ENDINGS: Record<Ending, string> = { won: "Won", lost: "Lost", draw: "Draw", left: "Left" };

export function HistoryPanel() {
  const { history, screen } = useApp();
  const { matches, filter, opened, coming } = useStore(history.state, (s) => s);
  const [lines, setLines] = useState(PAGE);
  const close = () => screen.set({ panel: null, ...NOTHING_READ });
  const change = (patch: Partial<Filter>) => {
    setLines(PAGE);
    history.state.set({ filter: { ...filter, ...patch } });
  };
  const found = matching(matches ?? [], filter);
  const shown = Math.max(lines, found.findIndex((m) => m.key === opened) + PAGE / 2);
  const { won, of } = score(found);
  return (
    <div class="dialog" role="dialog" aria-label="Match history" onClick={(e) => e.target === e.currentTarget && close()}>
      <div class="dialog-body dialog-body--wide history">
        <header class="history-head">
          <h2>Match history</h2>
          <p>
            {coming > 0 && <small>{coming} more on their way </small>}
            {of > 0 && (
              <>
                You won <b>{won}</b> of {of}, {Math.round((100 * won) / of)} %
              </>
            )}
          </p>
        </header>
        {matches && matches.length > 0 && <Filters matches={matches} filter={filter} onChange={change} />}
        <div
          class="history-days"
          onScroll={({ currentTarget: el }) => {
            if (shown < found.length && el.scrollHeight - el.scrollTop < 2.5 * el.clientHeight) setLines(shown + PAGE);
          }}
        >
          {byDay(found.slice(0, shown), new Date()).map(({ name, matches }) => (
            <section key={matches[0]!.key}>
              <h3>{name}</h3>
              <ul>
                {matches.map((match) => (
                  <Line key={match.key} match={match} opened={match.key === opened} />
                ))}
              </ul>
            </section>
          ))}
          {found.length === 0 && <p class="history-empty">{emptyNote(matches)}</p>}
        </div>
        <div class="dialog-actions">
          <button type="button" class="button" onClick={close}>
            Close
          </button>
        </div>
      </div>
    </div>
  );
}

function emptyNote(matches: PastMatch[] | null): string {
  if (!matches) return "Reading the matches…";
  return matches.length === 0 ? "Every match you play against the bot will be here." : "No such match.";
}

type FilterProps = { matches: PastMatch[]; filter: Filter; onChange(patch: Partial<Filter>): void };

function Filters({ matches, filter, onChange }: FilterProps) {
  const deck = (whose: "yours" | "bots", who: string, label: string) => (
    <label>
      <span>{who}</span>
      <select value={filter[whose] ?? ""} aria-label={label} onChange={(e) => onChange({ [whose]: e.currentTarget.value || null })}>
        <option value="">Any deck</option>
        {deckNames(matches, whose).map(({ name, matches }) => (
          <option key={name} value={name}>
            {name} ({matches})
          </option>
        ))}
      </select>
    </label>
  );
  return (
    <div class="history-filters">
      {deck("yours", "You", "Your deck")}
      {deck("bots", "Bot", "The bot’s deck")}
      <div class="segmented segmented--small" role="radiogroup" aria-label="Result">
        {([null, "won", "lost"] as const).map((ending) => (
          <button key={ending} type="button" role="radio" aria-checked={filter.ending === ending} onClick={() => onChange({ ending })}>
            {ending ? ENDINGS[ending] : "All"}
          </button>
        ))}
      </div>
    </div>
  );
}

/** The one that was looked at last is in view when the list opens again. */
function useIntoView(wanted: boolean) {
  const [el, setEl] = useState<HTMLElement | null>(null);
  useEffect(() => {
    if (wanted) el?.scrollIntoView({ block: "center" });
  }, [el]);
  return setEl;
}

function Line({ match, opened }: { match: PastMatch; opened: boolean }) {
  const app = useApp();
  const { key, ending, yours, bots, started, turns, youBegan, level, costly } = match;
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
        <b class="past-ending">{ENDINGS[ending]}</b>
        <Side deck={yours} />
        <Side deck={bots} />
        <span class="past-facts">
          <b>{clock(started)}</b>
          <span>
            {turns} {turns === 1 ? "turn" : "turns"}, {youBegan ? "you" : "the bot"} first
          </span>
          <span class={costly?.size ? "past-costly" : ""}>{costly ? costlyNote(costly) : level}</span>
        </span>
      </button>
    </li>
  );
}

/** The worst of what its review has found. */
function costlyNote(costly: Map<number, string>): string {
  const [worst] = [...costly].sort((a, b) => parseInt(a[1]) - parseInt(b[1]));
  if (!worst) return "Nothing costly";
  return `${worst[0] === MULLIGAN ? "Opening hand" : `Turn ${worst[0]}`}: ${worst[1]}`;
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

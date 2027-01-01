/** The matchup table: every archetype against every other, and one of them against all. */
import type { ComponentChildren } from "preact";
import { useState } from "preact/hooks";
import { deckById } from "../app/decks.ts";
import { useStore } from "../lib/store.ts";
import {
  archetypeOf,
  depth,
  matchupsOf,
  updatedOn,
  type Archetype,
  type Matchup,
  type MatchupTable,
} from "../model/matchups.ts";
import { NOTHING_READ, useApp, type App } from "./context.ts";
import { CraftGlyph } from "./glyphs.tsx";
import { IconButton } from "./IconButton.tsx";

export function openMatchups({ matchups, screen }: App): void {
  screen.set({ panel: "matchups", ...NOTHING_READ });
  void matchups.refresh();
}

type ViewProps = {
  table: MatchupTable;
  /** Another archetype against all the others. */
  onOpen(name: string): void;
  /** The way out, for the end of the heading. */
  children: ComponentChildren;
};

export function MatchupsPanel() {
  const { matchups, screen } = useApp();
  const { table, failed } = useStore(matchups.state, (s) => s);
  /** The one that is looked at against all the others. */
  const [one, setOne] = useState<string | null>(null);
  const close = () => screen.set({ panel: null, ...NOTHING_READ });
  const out = <IconButton icon="close" label="Close" onClick={close} />;
  return (
    <div class="dialog" role="dialog" aria-label="Matchups" onClick={(e) => e.target === e.currentTarget && close()}>
      <div class="dialog-body matchups">
        {!table ? (
          <>
            <header class="matchups-head">
              <h2>Matchups</h2>
              {out}
            </header>
            <div class="matchups-none">
              <p>{failed ? "The table could not be loaded." : "Loading the table…"}</p>
              {failed && (
                <button type="button" class="button" onClick={() => void matchups.refresh()}>
                  Try again
                </button>
              )}
            </div>
          </>
        ) : one && matchupsOf(table, one) ? (
          <OneDeck key={one} table={table} name={one} onOpen={setOne} onBack={() => setOne(null)}>
            {out}
          </OneDeck>
        ) : (
          <AllDecks table={table} onOpen={setOne}>
            {out}
          </AllDecks>
        )}
      </div>
    </div>
  );
}

function AllDecks({ table, onOpen, children }: ViewProps) {
  const { deckA, deckB } = useStore(useApp().settings, (s) => s);
  const [mine, theirs] = [deckA, deckB].map((id) => archetypeOf(deckById(id)?.name ?? ""));
  const chosen = (yes: boolean) => (yes ? "" : undefined);
  return (
    <>
      <header class="matchups-head">
        <div>
          <h2>Matchups</h2>
          <p>
            How often the deck on the left wins, in %. From {table.games.toLocaleString("en-GB")} games between strong bots,
            updated {updatedOn(table, new Date())}. A number can be off by {Math.round(table.off)} or so.
          </p>
        </div>
        {children}
      </header>
      <div class="matchups-scroll">
        <table>
          <thead>
            <tr>
              <td />
              <th scope="col" class="matchups-all">
                All
              </th>
              {table.decks.map((deck) => (
                <th key={deck.name} scope="col" data-craft={deck.craft} data-chosen={chosen(deck.name === theirs)}>
                  <button type="button" aria-label={`Against ${deck.name}`} onClick={() => onOpen(deck.name)}>
                    <span>{withoutClass(deck)}</span>
                    <CraftGlyph craft={deck.craft} />
                  </button>
                </th>
              ))}
            </tr>
          </thead>
          <tbody>
            {table.decks.map((deck, row) => (
              <tr key={deck.name} onClick={() => onOpen(deck.name)}>
                <th scope="row" data-craft={deck.craft} data-chosen={chosen(deck.name === mine)}>
                  <button type="button">
                    <CraftGlyph craft={deck.craft} />
                    <span>{deck.name}</span>
                  </button>
                </th>
                <td class="matchups-all">{Math.round(deck.all)}</td>
                {table.win[row]!.map((win, column) => {
                  const other = table.decks[column]!.name;
                  if (win == null) return <td key={other} />;
                  return (
                    <td
                      key={other}
                      class="matchups-win"
                      title={`${deck.name} against ${other}: ${Math.round(win)} %`}
                      data-chosen={chosen(deck.name === mine && other === theirs)}
                      {...colour(win)}
                    >
                      {Math.round(win)}
                    </td>
                  );
                })}
              </tr>
            ))}
          </tbody>
        </table>
      </div>
    </>
  );
}

function OneDeck({ table, name, onOpen, onBack, children }: ViewProps & { name: string; onBack(): void }) {
  const { deck, good, even, bad } = matchupsOf(table, name)!;
  return (
    <>
      <header class="matchups-head" data-craft={deck.craft}>
        <IconButton icon="left" label="All decks" onClick={onBack} />
        <CraftGlyph craft={deck.craft} />
        <div>
          <h2>{deck.name}</h2>
          <p>{Math.round(deck.all)} % against all decks together</p>
        </div>
        {children}
      </header>
      <div class="matchups-groups">
        <Group title="Good against" matchups={good} onOpen={onOpen} />
        <Group title="Even" matchups={even} onOpen={onOpen} />
        <Group title="Bad against" matchups={bad} onOpen={onOpen} />
      </div>
    </>
  );
}

function Group({ title, matchups, onOpen }: { title: string; matchups: Matchup[]; onOpen(name: string): void }) {
  return (
    <section aria-label={title}>
      <h3>{title}</h3>
      <ul>
        {matchups.map(({ name, craft, win }) => (
          <li key={name}>
            <button type="button" data-craft={craft} onClick={() => onOpen(name)}>
              <CraftGlyph craft={craft} />
              <span>{name}</span>
              <WinRate win={win} />
            </button>
          </li>
        ))}
        {matchups.length === 0 && <li class="matchups-nobody">No deck</li>}
      </ul>
    </section>
  );
}

/** Greener or redder, the further it is from even. */
export const WinRate = ({ win, unit }: { win: number; unit?: string }) => (
  <b class="matchups-win" {...colour(win)}>
    {Math.round(win)}
    {unit}
  </b>
);

/** "Vania" for "Vania Abyss": the sign beside it says the class. */
const withoutClass = ({ name }: Archetype) => name.replace(/ \S+$/, "");

const colour = (win: number) => ({
  "data-side": Math.round(win) > 50 ? "good" : Math.round(win) < 50 ? "bad" : undefined,
  style: `--depth: ${depth(win).toFixed(2)}`,
});

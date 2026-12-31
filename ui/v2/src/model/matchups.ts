/** The matchup table: which archetype wins how often against which. Made from the games of the bots' training. */
import { clock, dayName } from "./history.ts";

/** `all`: its win rate against all the others, each counted the same. */
export type Archetype = { name: string; craft: string; all: number };

export type MatchupTable = {
  updated: string;
  /** How many games it is made from. */
  games: number;
  /** By so many points a usual number is off (one standard error). */
  off: number;
  /** The best one first. */
  decks: Archetype[];
  /** In %, row by row against each column. A deck against itself has none. */
  win: Array<Array<number | null>>;
};

/** `null` for anything that is not a whole table: it has come over the network. */
export function readTable(raw: unknown): MatchupTable | null {
  if (typeof raw !== "object" || raw === null) return null;
  const { updated, games, off, decks, win } = raw as Partial<MatchupTable>;
  if (typeof updated !== "string" || Number.isNaN(Date.parse(updated))) return null;
  if (!isNumber(games) || !isNumber(off)) return null;
  if (!Array.isArray(decks) || decks.length < 2) return null;
  if (!decks.every((d) => typeof d?.name === "string" && typeof d.craft === "string" && isNumber(d.all))) return null;
  const whole = (row: unknown, i: number) =>
    Array.isArray(row) && row.length === decks.length && row.every((cell, j) => (i === j ? cell === null : isNumber(cell)));
  if (!Array.isArray(win) || win.length !== decks.length || !win.every(whole)) return null;
  return { updated, games, off, decks, win };
}

const isNumber = (n: unknown): n is number => typeof n === "number" && Number.isFinite(n);

/** What an archetype is called whose list may be the bot's: "Vania Abyss (bot)". */
export const archetypeOf = (deck: string): string => deck.replace(/ \([^)]*\)$/, "");

export type Matchup = { name: string; craft: string; win: number };

/** From here on a matchup is good or bad and not even. */
const CLEAR = 5;

/** One archetype against all the others. The best of the good ones and the worst of the bad ones come first. */
export function matchupsOf(table: MatchupTable, name: string): { deck: Archetype; good: Matchup[]; even: Matchup[]; bad: Matchup[] } | null {
  const row = table.decks.findIndex((deck) => deck.name === name);
  const deck = table.decks[row];
  if (!deck) return null;
  const all = table.decks
    .flatMap(({ name, craft }, column) => {
      const win = table.win[row]![column];
      return win == null ? [] : [{ name, craft, win }];
    })
    .sort((a, b) => b.win - a.win);
  const lead = ({ win }: Matchup) => Math.round(win) - 50;
  return {
    deck,
    good: all.filter((m) => lead(m) >= CLEAR),
    even: all.filter((m) => Math.abs(lead(m)) < CLEAR),
    bad: all.filter((m) => lead(m) <= -CLEAR).reverse(),
  };
}

/** How often the one wins against the other, in %. `null` for a deck against itself, and for one that is not in the table. */
export function winRate({ decks, win }: MatchupTable, name: string, other: string): number | null {
  const [row, column] = [name, other].map((one) => decks.findIndex((deck) => deck.name === one));
  return win[row!]?.[column!] ?? null;
}

/** How strongly a number is coloured, from 0 for an even match to 1 for one of 75 or 25 % and beyond. */
export const depth = (win: number): number => Math.min(1, Math.abs(Math.round(win) - 50) / 25);

export function updatedOn(table: MatchupTable, now: Date): string {
  const at = new Date(table.updated);
  const day = dayName(at, now);
  return `${day.charAt(0).toLowerCase()}${day.slice(1)}, ${clock(at)}`;
}

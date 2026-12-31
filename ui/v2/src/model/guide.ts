/**
 * The guides to the decks: the words out of the file of an archetype, and what the games of the bots say in numbers
 * (docs/guides.md). The lists of an archetype share everything but the opening hands, which are counted for each list.
 */
import { getCatalog } from "../../../src/catalog.ts";
import type { DeckList } from "../app/decks.ts";

/** With `card` it is the name of a card that can be read. */
export type Span = { text: string; bold?: true; card?: string };
export type Passage = { point: boolean; spans: Span[] };
export type Guide = {
  /** Above the first heading: what kind of deck it is. */
  about: Passage[];
  /** What stands under each heading. */
  parts: Record<string, Passage[]>;
};

/** `null` for what is no guide: in place of a file that is missing some page may come. */
export function readGuide(file: string): Guide | null {
  const [title = "", ...lines] = file.split(/\r?\n/);
  if (!title.startsWith("# ")) return null;
  const guide: Guide = { about: [], parts: {} };
  let part = guide.about;
  for (const line of lines) {
    if (line.startsWith("## ")) guide.parts[line.slice(3).trim()] = part = [];
    else if (line.trim()) part.push(passage(line.trim()));
  }
  return guide;
}

function passage(line: string): Passage {
  const point = line.startsWith("- ");
  const bits = (point ? line.slice(2) : line).split(/(\*\*.+?\*\*|\[[^\]]+\]\(\d+\))/);
  return {
    point,
    spans: bits.filter(Boolean).map((text) => {
      const [, name, card] = text.match(/^\[(.+)\]\((\d+)\)$/) ?? [];
      if (name && card) return { text: name, card };
      return text.startsWith("**") ? { text: text.slice(2, -2), bold: true } : { text };
    }),
  };
}

/** `against`: single decks, by their place in `decks`. The others are as usual. */
type Usual = [usual: number, against: Record<string, number>];

/** Two cards in one opening hand. */
export type Pair = [card: string, card: string];

/** What the games of the bots say, all decks in one file. */
export type Numbers = {
  /** The archetypes. Below, each of them is its place in this row. */
  decks: string[];
  /**
   * By the id of a list and by card: in how many of 100 opening hands the bot keeps it, going first and going second. Then
   * the same against single decks, where that makes a clear difference.
   */
  hands: Record<string, Record<string, [first: number, second: number, against: Record<string, [first: number, second: number]>]>>;
  /** By the id of a list: two cards that are kept more often beside each other, and two of which one is enough. */
  pairs: Record<string, [together: Pair[], apart: Pair[]]>;
  /** `clocks[a][b - a]`: deck a against b, the ones after it in the row. `clocks[a][0]`: against all others together. */
  clocks: Array<Array<[ends: number[], wins: number[]]>>;
  /** While the enemy has followers: how many of 100 attacks go at its leader. */
  leader: Usual[];
  /** By card: in how many of 100 games it gets an evolution point. */
  evolved: Array<Record<string, Usual>>;
  /** By card: what it deals to the enemy leader in a game. */
  damage: Array<Record<string, Usual>>;
};

/** The first is this turn or an earlier one, the last this one or a later one. */
export const END_TURNS = [6, 7, 8, 9, 10, 11];

type Check = (some: unknown) => boolean;
const isNumber: Check = (some) => typeof some === "number" && Number.isFinite(some);
const isRow = (...each: Check[]): Check => (some) => Array.isArray(some) && some.length === each.length && each.every((is, i) => is(some[i]));
const isRowOf = (n: number, is: Check): Check => isRow(...Array.from({ length: n }, () => is));
const isByKey = (is: Check): Check => (some) => !!some && Object.values(some).every(is);
const isCard: Check = (some) => typeof some === "string";
const arePairs: Check = (some) => Array.isArray(some) && some.every(isRow(isCard, isCard));
const isUsual = isRow(isNumber, isByKey(isNumber));
const isTurns = isRowOf(END_TURNS.length, isNumber);

/** `null` for anything that is not whole. */
export function readNumbers(raw: unknown): Numbers | null {
  const numbers = (raw ?? {}) as Numbers;
  const { decks, hands, pairs, clocks, leader, evolved, damage } = numbers;
  if (!Array.isArray(decks)) return null;
  const n = decks.length;
  const whole =
    isByKey(isByKey(isRow(isNumber, isNumber, isByKey(isRow(isNumber, isNumber)))))(hands) &&
    isByKey(isRow(arePairs, arePairs))(pairs) &&
    isRow(...decks.map((_, a) => isRowOf(n - a, isRow(isTurns, isTurns))))(clocks) &&
    isRowOf(n, isUsual)(leader) &&
    isRowOf(n, isByKey(isUsual))(evolved) &&
    isRowOf(n, isByKey(isUsual))(damage);
  return whole ? numbers : null;
}

/** Without `foe` it is about all other decks together. */
type Match = { name: string; foe: string | null };

/** `usual`: the number against most decks, where the one on the other side makes it another one. */
export type Rated = { card: string; value: number; usual?: number };
/** In how many of 100 opening hands the bot keeps each card, the most frequent ones first, and which cards change that for each other. */
export type OpeningHand = Record<"keep" | "depends" | "back", Rated[]> & Record<"together" | "apart", Pair[]>;

/** From here on it is no question of the other three any more. */
const KEEPS = 80;
const SENDS_BACK = 20;

/** `null` if there are no numbers about this list, nor about one that is nearly the same. */
export function openingHand(
  { decks, hands, pairs }: Numbers,
  { id, cards }: { id: string; cards: DeckList },
  first: boolean,
  foe: string | null,
): OpeningHand | null {
  const shared = (list: string) => Object.keys(hands[list] ?? {}).filter((card) => card in cards).length;
  const [best] = [id, ...Object.keys(hands)].sort((a, b) => shared(b) - shared(a)) as [string];
  if (shared(best) < 0.75 * Object.keys(cards).length) return null;
  const seat = first ? 0 : 1;
  const all = Object.entries(hands[best]!)
    .filter(([card]) => card in cards)
    .map(([card, kept]): Rated => {
      const [usual, value] = [kept[seat], (kept[2][decks.indexOf(foe ?? "")] ?? kept)[seat]];
      return value === usual ? { card, value } : { card, value, usual };
    })
    .sort((a, b) => b.value - a.value || (b.usual ?? b.value) - (a.usual ?? a.value));
  const [together, apart] = pairs[best] ?? [[], []];
  const here = (pair: Pair) => pair.every((card) => card in cards);
  return {
    keep: all.filter(({ value }) => value >= KEEPS),
    depends: all.filter(({ value }) => value < KEEPS && value > SENDS_BACK),
    back: all.filter(({ value }) => value <= SENDS_BACK),
    together: together.filter(here),
    apart: apart.filter(here),
  };
}

/** Which cards get the evolution points most often: those of this list, and those that they bring. */
export function evolvedMost({ decks, evolved }: Numbers, { name, foe }: Match, cards: DeckList, count: number): Rated[] {
  // It grows while it is gone through: what a card brings may bring another one.
  const own = new Set(Object.keys(cards));
  for (const card of own) for (const other of getCatalog(card)?.related ?? []) own.add(other);
  return highest(evolved[decks.indexOf(name)], decks.indexOf(foe ?? ""))
    .filter(({ card }) => own.has(card))
    .slice(0, count);
}

/** What hurts whoever plays against this deck. */
export const hurtsMost = ({ decks, damage }: Numbers, { name, foe }: Match, count: number): Rated[] =>
  highest(damage[decks.indexOf(name)], decks.indexOf(foe ?? "")).slice(0, count);

const highest = (cards: Record<string, Usual> = {}, foe: number): Rated[] =>
  Object.entries(cards)
    .map(([card, [usual, against]]): Rated => (foe in against ? { card, value: against[foe]!, usual } : { card, value: usual }))
    .sort((a, b) => b.value - a.value);

/** How often it attacks the leader where it could attack a follower. `null` where that is as usual. */
export function atLeader({ decks, leader }: Numbers, { name, foe }: Match): { value: number; usual: number } | null {
  const [usual, against] = leader[decks.indexOf(name)] ?? [];
  const value = against?.[decks.indexOf(foe ?? "")];
  return usual != null && value != null ? { value, usual } : null;
}

/** By the turn on which a game ends, as in `END_TURNS`: how many of 100 end there, and how many of 100 such games this deck wins. */
export type Clock = { ends: number[]; wins: number[] };

export function clockOf({ decks, clocks }: Numbers, { name, foe }: Match): Clock | null {
  const [a, b] = [name, foe ?? name].map((deck) => decks.indexOf(deck)) as [number, number];
  if (a < 0 || b < 0) return null;
  const [ends, wins] = clocks[Math.min(a, b)]![Math.abs(a - b)]!;
  return { ends, wins: a > b ? wins.map((win) => 100 - win) : wins };
}

/** Moved as a whole, so that all games together give `win`: the matchup table goes on while the numbers of the guides stay. */
export function movedTo({ ends, wins }: Clock, win: number): Clock {
  const moved = (by: number) => wins.map((n) => 100 / (1 + ((100 - n) / n) * Math.exp(-by)));
  const all = ends.reduce((sum, n) => sum + n, 0);
  const mean = (some: number[]) => some.reduce((sum, n, i) => sum + (n * ends[i]!) / all, 0);
  let [low, high] = [-9, 9];
  while (high - low > 0.001) {
    const by = (low + high) / 2;
    if (mean(moved(by)) < win) low = by;
    else high = by;
  }
  return { ends, wins: moved(high) };
}

/** What it wins of the games that end by `turn`, about half of all, and of the longer ones. */
export function pace({ ends, wins }: Clock): { turn: number; soon: number; later: number } {
  const games = (from: number, to: number) => ends.slice(from, to).reduce((sum, n) => sum + n, 0);
  const won = (from: number, to: number) => ends.slice(from, to).reduce((sum, n, i) => sum + n * wins[from + i]!, 0) / Math.max(1, games(from, to));
  let half = 1;
  while (half < ends.length - 1 && games(0, half) < 45) half++;
  return { turn: END_TURNS[half - 1]!, soon: won(0, half), later: won(half, ends.length) };
}

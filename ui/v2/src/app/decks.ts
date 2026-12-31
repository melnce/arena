/** Deck lists offered in setup, with the class and the card that stand for each deck. */
import { publicUrl } from "../../../src/base.ts";
import { decks as manifest, getCatalog, lookupText, parseDeckJson } from "../../../src/catalog.ts";

export type DeckList = Record<string, number>;

export type Deck = {
  id: string;
  name: string;
  /** Craft with the most cards; decides the light on that half of the table. */
  craft: string;
  /** The deck's most expensive follower of its craft: the portrait on the leader seat. */
  ace: string | null;
  cards: DeckList;
  imported: boolean;
};

const library = new Map<string, Deck>();
/** What every list there has been is called, by its cards. */
const names = new Map<string, string>();
const cardsOf = (cards: DeckList): string => JSON.stringify(Object.entries(cards).sort());

function describe(id: string, name: string, cards: DeckList, imported: boolean): Deck {
  const count = new Map<string, number>();
  for (const [card, n] of Object.entries(cards)) {
    const craft = getCatalog(card)?.class ?? "neutral";
    if (craft !== "neutral") count.set(craft, (count.get(craft) ?? 0) + n);
  }
  const craft = [...count].sort((a, b) => b[1] - a[1])[0]?.[0] ?? "neutral";
  const ace =
    Object.keys(cards)
      .map((card) => ({ card, info: getCatalog(card), copies: cards[card] ?? 0 }))
      .filter((c) => c.info?.kind === "follower" && c.info.class === craft)
      .sort(
        (a, b) =>
          (b.info?.cost ?? 0) - (a.info?.cost ?? 0) ||
          b.copies - a.copies ||
          b.card.localeCompare(a.card),
      )[0]?.card ?? null;
  return { id, name, craft, ace, cards, imported };
}

/** "Forest Combo (WGP)" and "meta-dragon-aggro" both become readable names. */
function readableName(label: string): string {
  if (/[A-Z]/.test(label)) return label.replace(/\s*\(WGP\)$/, "");
  const words = label.split("-").filter((w) => w !== "meta");
  return words.map((w) => w.charAt(0).toUpperCase() + w.slice(1)).join(" ");
}

export async function loadDecks(): Promise<void> {
  await Promise.all(
    manifest().map(async (entry) => {
      const raw = await fetch(publicUrl(`decks/${entry.file}`)).then((r) => r.text());
      library.set(entry.id, describe(entry.id, readableName(entry.label), parseDeckJson(raw), false));
    }),
  );
}

export function allDecks(): Deck[] {
  const order = new Map(manifest().map((e, i) => [e.id, i]));
  return [...library.values()].sort(
    (a, b) => (order.get(a.id) ?? 1e3) - (order.get(b.id) ?? 1e3) || a.name.localeCompare(b.name),
  );
}

export function deckById(id: string): Deck | undefined {
  return library.get(id);
}

/** A list of the menu as it stands there. One out of a file, or as an old match had it, is not. */
export function isOffered(id: string, cards: DeckList): boolean {
  const deck = library.get(id);
  return !!deck && !deck.imported && cardsOf(deck.cards) === cardsOf(cards);
}

/** A shared link may name a list that left the menu; the file stays under `/decks/`. */
export async function ensureDeck(id: string): Promise<Deck | undefined> {
  const have = library.get(id);
  if (have) return have;
  if (!id || id.startsWith("import-")) return undefined;
  const res = await fetch(publicUrl(`decks/${id}.json`));
  if (!res.ok) return undefined;
  const deck = describe(id, readableName(id), parseDeckJson(await res.text()), true);
  library.set(id, deck);
  return deck;
}

/** Craft and portrait for any list, including one that came with a loaded position. */
export function describeCards(id: string, cards: DeckList): Deck {
  return library.get(id) ?? describe(id, id || "Deck", cards, true);
}

/** Without them a past match still knows its crafts. */
export async function loadDeckNames(): Promise<void> {
  if (names.size > 0) return;
  const lists = await fetch(publicUrl("decks/lists.json")).then((r) => r.json() as Promise<Array<{ name: string; cards: DeckList }>>);
  for (const { name, cards } of lists) names.set(cardsOf(cards), name);
}

/** A list as a past match was played with it. `id`: what it was called, if the record says so. */
export function deckAsPlayed(cards: DeckList, id = ""): Deck {
  const deck = describe(id, "", cards, true);
  const known = library.get(id)?.name ?? readableName(id.replace(/^import-/, ""));
  const craft = deck.craft.charAt(0).toUpperCase() + deck.craft.slice(1);
  return { ...deck, name: names.get(cardsOf(cards)) || known || craft };
}

export function importDeck(fileName: string, json: string): Deck {
  const name = fileName.replace(/\.json$/i, "");
  const deck = describe(`import-${name}`, name, parseDeckJson(json), true);
  library.set(deck.id, deck);
  return deck;
}

/** `3x Name` lines, for pasting elsewhere. */
export function deckAsText(cards: DeckList): string {
  return Object.entries(cards)
    .map(([id, n]) => `${n}x ${lookupText(id).name || id}`)
    .join("\n");
}

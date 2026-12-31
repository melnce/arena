/** A deck list the way it is looked at: every card once and in order, and what they add up to. */
import { getCatalog, lookupText } from "../../../src/catalog.ts";
import type { DeckList } from "../app/decks.ts";

export type DeckFacts = {
  /** The cheapest first. Of the same cost, followers before spells before amulets. */
  cards: Array<{ card: string; name: string; copies: number }>;
  size: number;
  /** "27 followers", "10 spells" */
  kinds: string[];
  /** Copies for each cost. The last one has everything that costs more, too. */
  curve: Array<{ cost: string; copies: number }>;
};

const KINDS = ["follower", "spell", "amulet"];
const DEAREST = 8;

export function deckFacts(list: DeckList): DeckFacts {
  const cards = Object.entries(list)
    .map(([card, copies]) => {
      const { cost, kind } = getCatalog(card) ?? {};
      return { card, name: lookupText(card).name, copies, cost: cost ?? 0, kind: KINDS.indexOf(kind ?? "") };
    })
    .sort((a, b) => a.cost - b.cost || a.kind - b.kind || a.card.localeCompare(b.card));
  const copiesOf = (some: typeof cards) => some.reduce((sum, { copies }) => sum + copies, 0);
  const cheapest = Math.min(1, cards[0]?.cost ?? 1);
  return {
    cards: cards.map(({ card, name, copies }) => ({ card, name, copies })),
    size: copiesOf(cards),
    kinds: KINDS.map((kind, i) => ({ kind, copies: copiesOf(cards.filter((c) => c.kind === i)) }))
      .filter(({ copies }) => copies > 0)
      .map(({ kind, copies }) => `${copies} ${kind}${copies === 1 ? "" : "s"}`),
    curve: Array.from({ length: DEAREST + 1 - cheapest }, (_, i) => cheapest + i).map((cost) => ({
      cost: cost === DEAREST ? `${cost}+` : `${cost}`,
      copies: copiesOf(cards.filter((c) => Math.min(c.cost, DEAREST) === cost)),
    })),
  };
}

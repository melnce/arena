/** Opening hands to practise with, as they come in a match. */
import { archetypeOf } from "../model/matchups.ts";
import { allDecks, type Deck } from "./decks.ts";
import { guided } from "./guides.ts";
import { randomSeed } from "./match.ts";
import { cardsOf, type Dealt } from "./opening-hand.ts";

export type PracticeHand = { dealt: Dealt; cards: string[]; foe: Deck };

/** `against`: an archetype, or null for a random one. Each has the same chance, however many lists it has. */
export function dealHand(deck: Deck, against: string | null, first: boolean): PracticeHand {
  const name = against ?? anyOf(guided())?.name;
  const lists = allDecks().filter((other) => !other.imported && (!name || archetypeOf(other.name) === name));
  const foe = anyOf(lists) ?? deck;
  const dealt: Dealt = { seed: randomSeed(), deckA: deck.cards, deckB: foe.cards, first: first ? "a" : "b", seat: "a" };
  return { dealt, cards: cardsOf(dealt), foe };
}

const anyOf = <T>(some: T[]): T | undefined => some[Math.floor(Math.random() * some.length)];

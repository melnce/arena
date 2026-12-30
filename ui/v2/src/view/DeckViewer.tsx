/** All the cards of a deck, the cheapest first, and beside them what one of them does. */
import { useMemo, useState } from "preact/hooks";
import { getCatalog, lookupText } from "../../../src/catalog.ts";
import { formatCardTooltip } from "../../../src/tooltip.ts";
import type { Deck } from "../app/decks.ts";
import { useStore } from "../lib/store.ts";
import { deckFacts, type DeckFacts } from "../model/deck.ts";
import { Banner, CardImage } from "./art.tsx";
import { NOTHING_READ, useApp, type App } from "./context.ts";
import { CraftGlyph, Icon } from "./glyphs.tsx";

type Props = {
  deck: Deck;
  onClose(): void;
  /** Where a deck is being chosen: take this one. */
  onChoose?(): void;
};

/** From the start screen or from the table, which stays as it is behind it. */
export const lookAtDeck = ({ screen }: App, deck: Deck) => screen.set({ panel: "deck", deck, ...NOTHING_READ });

export function DeckPanel() {
  const { screen } = useApp();
  const deck = useStore(screen, (s) => s.deck);
  return deck && <DeckViewer deck={deck} onClose={() => screen.set({ panel: null, ...NOTHING_READ })} />;
}

export function DeckViewer({ deck, onClose, onChoose }: Props) {
  const { cards, size, kinds, curve } = useMemo(() => deckFacts(deck.cards), [deck]);
  /** The card that was tapped, then those that were opened from its text. The last one is read. */
  const [trail, setTrail] = useState(cards.slice(0, 1).map(({ card }) => card));
  /** What the mouse points at is read for as long as it does. */
  const [under, setUnder] = useState<string | null>(null);
  const reading = under ?? trail.at(-1);
  return (
    <div class="dialog dialog--deck" role="dialog" aria-label={deck.name} onClick={(e) => e.target === e.currentTarget && onClose()}>
      <div class="dialog-body deck" data-craft={deck.craft}>
        <header class="deck-head">
          <CraftGlyph craft={deck.craft} />
          <div class="deck-title">
            <h2>{deck.name}</h2>
            <p>
              {size} cards: {kinds.join(", ")}
            </p>
          </div>
          <Curve curve={curve} />
          {onChoose && (
            <button type="button" class="button button--go" onClick={onChoose}>
              Choose
            </button>
          )}
          <button type="button" class="icon-button" aria-label="Close" onClick={onClose}>
            <Icon name="close" />
          </button>
        </header>
        <ul class="deck-cards" onPointerLeave={() => setUnder(null)}>
          {cards.map(({ card, name, copies }) => (
            <li key={card}>
              <button
                type="button"
                class="deck-card"
                data-card={card}
                aria-label={`${copies} × ${name}`}
                aria-pressed={card === trail[0]}
                onClick={() => setTrail([card])}
                onPointerEnter={(e) => e.pointerType === "mouse" && setUnder(card)}
                onContextMenu={(e) => {
                  // Holding a card reads it, as everywhere. The browser would offer to save the picture.
                  e.preventDefault();
                  setTrail([card]);
                }}
              >
                <CardImage card={card} />
                <b>×{copies}</b>
              </button>
            </li>
          ))}
        </ul>
        {reading && (
          <Text
            key={reading}
            card={reading}
            from={under ? undefined : trail.at(-2)}
            onOpen={(other) => setTrail([...trail, other])}
            onBack={() => setTrail(trail.slice(0, -1))}
          />
        )}
      </div>
    </div>
  );
}

type TextProps = { card: string; from?: string; onOpen(card: string): void; onBack(): void };

/** What a card does. From here on to the cards it brings, and back. */
function Text({ card, from, onOpen, onBack }: TextProps) {
  const related = getCatalog(card)?.related ?? [];
  return (
    <aside class="deck-text">
      <CardImage card={card} />
      <div class="deck-words">
        {from && (
          <button type="button" class="button deck-back" onClick={onBack}>
            <Icon name="left" /> {lookupText(from).name}
          </button>
        )}
        <div class="card-text" dangerouslySetInnerHTML={{ __html: formatCardTooltip({ cardId: card }) }} />
        {related.length > 0 && (
          <section class="deck-related">
            <h3>Related cards</h3>
            {related.map((other) => (
              <button key={other} type="button" data-card={other} onClick={() => onOpen(other)}>
                <Banner card={other} />
                <span>{lookupText(other).name}</span>
              </button>
            ))}
          </section>
        )}
      </div>
    </aside>
  );
}

/** How many cards there are for each cost. */
function Curve({ curve }: Pick<DeckFacts, "curve">) {
  const most = Math.max(1, ...curve.map(({ copies }) => copies));
  return (
    <div class="deck-curve" role="img" aria-label={`Cards by cost: ${curve.map(({ cost, copies }) => `${copies} for ${cost}`).join(", ")}`}>
      {curve.map(({ cost, copies }) => (
        <span key={cost}>
          <small>{copies > 0 && copies}</small>
          <i style={{ "--share": copies / most }} />
          <b>{cost}</b>
        </span>
      ))}
    </div>
  );
}

/** A deck: all its cards, the cheapest first, and beside them what one of them does. Or the guide to it, or its opening hands to practise with. */
import { useMemo, useState } from "preact/hooks";
import { getCatalog, lookupText } from "../../../src/catalog.ts";
import { formatCardTooltip } from "../../../src/tooltip.ts";
import type { PlayerId } from "../../../src/types.ts";
import { deckAsPlayed, type Deck } from "../app/decks.ts";
import { guided, hasGuide } from "../app/guides.ts";
import { useStore } from "../lib/store.ts";
import { deckFacts, type DeckFacts } from "../model/deck.ts";
import { archetypeOf } from "../model/matchups.ts";
import { Banner, CardImage } from "./art.tsx";
import { NOTHING_READ, useApp, type App } from "./context.ts";
import { CraftGlyph, Icon } from "./glyphs.tsx";
import { GuideView, VersusChoice, type Versus } from "./Guide.tsx";
import { Practice } from "./Practice.tsx";

type Props = {
  deck: Deck;
  versus?: Versus;
  onClose(): void;
  /** Where a deck is being chosen: take this one. */
  onChoose?(): void;
};

/** From the start screen or from the table, which stays as it is behind it. The guide is then about that match. */
export function lookAtDeck({ screen }: App, deck: Deck, other: Deck | undefined, first: boolean): void {
  const foe = guided().find(({ name }) => name === archetypeOf(other?.name ?? ""))?.name ?? null;
  screen.set({ panel: "deck", deck: { deck, versus: { foe, first } }, ...NOTHING_READ });
}

/** The deck of one side of the match on the table, as it is played there. */
export function lookAtSide(app: App, seat: PlayerId): void {
  const { session, snap } = app.shown.get();
  const { deckA, deckAId, deckB, deckBId } = session!.cfg;
  const [a, b] = [deckAsPlayed(deckA, deckAId), deckAsPlayed(deckB, deckBId)];
  lookAtDeck(app, seat === "a" ? a : b, seat === "a" ? b : a, snap!.full.first === seat);
}

export function DeckPanel() {
  const { screen } = useApp();
  const shown = useStore(screen, (s) => s.deck);
  return shown && <DeckViewer {...shown} onClose={() => screen.set({ panel: null, ...NOTHING_READ })} />;
}

const VIEWS = { cards: "Cards", guide: "Guide", practice: "Mulligan" } as const;
type View = keyof typeof VIEWS;

export function DeckViewer({ deck, versus: match, onClose, onChoose }: Props) {
  const { settings, screen } = useApp();
  const { cards, size, kinds, curve } = useMemo(() => deckFacts(deck.cards), [deck]);
  const views: View[] = hasGuide(archetypeOf(deck.name)) ? ["cards", "guide", "practice"] : ["cards", "practice"];
  const wanted = useStore(settings, (s) => s.deckView);
  // Not kept for the next deck: the bot begins to think as soon as there is a hand.
  const [practising, practise] = useState(false);
  const view = practising ? "practice" : views.includes(wanted) ? wanted : "cards";
  const [versus, setVersus] = useState(match ?? { foe: null, first: true });
  const show = (one: View) => {
    screen.set(NOTHING_READ);
    practise(one === "practice");
    if (one !== "practice") settings.change({ deckView: one });
  };
  return (
    <div class="dialog dialog--deck" role="dialog" aria-label={deck.name} onClick={(e) => e.target === e.currentTarget && onClose()}>
      <div class="dialog-body deck" data-craft={deck.craft} data-view={view}>
        <header class="deck-head">
          <CraftGlyph craft={deck.craft} />
          <div class="deck-title">
            <h2>{deck.name}</h2>
            <p>
              {size} cards: {kinds.join(", ")}
            </p>
          </div>
          {view === "cards" ? <Curve curve={curve} /> : <VersusChoice {...versus} onChange={setVersus} />}
          <div class="segmented segmented--small deck-views" role="radiogroup" aria-label="Show">
            {views.map((one) => (
              <button key={one} type="button" role="radio" aria-checked={one === view} onClick={() => show(one)}>
                {VIEWS[one]}
              </button>
            ))}
          </div>
          {onChoose && (
            <button type="button" class="button button--go" onClick={onChoose}>
              Choose
            </button>
          )}
          <button type="button" class="icon-button" aria-label="Close" onClick={onClose}>
            <Icon name="close" />
          </button>
        </header>
        {view === "cards" && <Cards cards={cards} />}
        {view === "guide" && <GuideView deck={deck} {...versus} onPractise={() => show("practice")} />}
        {view === "practice" && <Practice deck={deck} {...versus} />}
      </div>
    </div>
  );
}

function Cards({ cards }: Pick<DeckFacts, "cards">) {
  /** The card that was tapped, then those that were opened from its text. The last one is read. */
  const [trail, setTrail] = useState(cards.slice(0, 1).map(({ card }) => card));
  /** What the mouse points at is read for as long as it does. */
  const [under, setUnder] = useState<string | null>(null);
  const reading = under ?? trail.at(-1);
  return (
    <>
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
    </>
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

/** Four cards of a deck, put together to a hand that is to be looked up. */
import { useEffect, useMemo, useState } from "preact/hooks";
import { lookupText } from "../../../src/catalog.ts";
import type { Deck } from "../app/decks.ts";
import { deckFacts } from "../model/deck.ts";
import { CardImage } from "./art.tsx";

type Props = { deck: Deck; onPick(cards: string[]): void; onClose(): void };

export function HandPicker({ deck, onPick, onClose }: Props) {
  const { cards } = useMemo(() => deckFacts(deck.cards), [deck]);
  const [hand, setHand] = useState<string[]>([]);
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => e.key === "Escape" && onClose();
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [onClose]);
  return (
    <div class="dialog" role="dialog" aria-label="Look up a hand" onClick={(e) => e.target === e.currentTarget && onClose()}>
      <div class="dialog-body dialog-body--wide hand-picker">
        <h2>Which four cards?</h2>
        <div class="picked">
          {[0, 1, 2, 3].map((i) => {
            const card = hand[i];
            return card ? (
              <button key={i} type="button" class="deck-card" aria-label={`Take ${lookupText(card).name} out`} onClick={() => setHand(hand.filter((_, j) => j !== i))}>
                <CardImage card={card} />
              </button>
            ) : (
              <span key={i} class="picked-none" />
            );
          })}
        </div>
        <ul class="deck-cards">
          {cards.map(({ card, name, copies }) => {
            const left = copies - hand.filter((one) => one === card).length;
            return (
              <li key={card}>
                <button type="button" class="deck-card" aria-label={`${left} × ${name}`} disabled={left === 0 || hand.length === 4} onClick={() => setHand([...hand, card])}>
                  <CardImage card={card} />
                  <b>×{left}</b>
                </button>
              </li>
            );
          })}
        </ul>
        <div class="dialog-actions">
          <button type="button" class="button button--go button--large" disabled={hand.length < 4} onClick={() => onPick(hand)}>
            Solve this hand
          </button>
          <button type="button" class="button button--large" onClick={onClose}>
            Close
          </button>
        </div>
      </div>
    </div>
  );
}

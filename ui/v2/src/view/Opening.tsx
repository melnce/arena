/** Four cards to choose from: in a match, and in the mulligan trainer. */
import type { ComponentChildren } from "preact";
import type { Swap } from "../model/review.ts";
import { Icon } from "./glyphs.tsx";

type Props = {
  /** `read`: how it is found when it is held, to be read. `below`: what there is to say of it. */
  cards: Array<{ key: number; picture: ComponentChildren; read: { "data-ref": string } | { "data-read": string }; below?: ComponentChildren }>;
  swap: Swap;
  /** Nothing if it is chosen already. */
  onToggle?(position: number): void;
};

export function FourCards({ cards, swap, onToggle }: Props) {
  return (
    <div class="opening-cards">
      {cards.map(({ key, picture, read, below }, i) => {
        const card = (
          <>
            {picture}
            {swap[i] && (
              <span class="opening-swap">
                <Icon name="swap" /> Send back
              </span>
            )}
          </>
        );
        return (
          <div key={key} class="opening-place">
            {onToggle ? (
              <button type="button" class="opening-card" {...read} aria-pressed={swap[i]} onClick={() => onToggle(i)}>
                {card}
              </button>
            ) : (
              <div class="opening-card" {...read} data-back={swap[i] || undefined}>
                {card}
              </div>
            )}
            {below}
          </div>
        );
      })}
    </div>
  );
}

export const chosenText = (swap: Swap): string => {
  const back = swap.filter(Boolean).length;
  return back === 0 ? "Keep this hand" : `Send back ${back} ${back === 1 ? "card" : "cards"}`;
};

/** What a match and the practice of opening hands have in common: the four cards, and what the bot says to your choice. */
import type { ComponentChildren } from "preact";
import { useEffect, useMemo } from "preact/hooks";
import { nameOfHand } from "../app/adviser.ts";
import type { Dealt } from "../app/opening-hand.ts";
import { useStore } from "../lib/store.ts";
import { wordOn, type Word } from "../model/opening.ts";
import type { Swap } from "../model/review.ts";
import { useApp } from "./context.ts";
import { Icon } from "./glyphs.tsx";

type Props = {
  /** `read`: how it is found when it is held, to be read. */
  cards: Array<{ key: number; picture: ComponentChildren; read: { "data-ref": string } | { "data-read": string } }>;
  swap: Swap;
  /** What the bot would send back, once that is known. */
  marked: Swap | null;
  onToggle(position: number): void;
};

export function FourCards({ cards, swap, marked, onToggle }: Props) {
  return (
    <div class="opening-cards">
      {cards.map(({ key, picture, read }, i) => (
        <button key={key} type="button" class="opening-card" {...read} aria-pressed={swap[i]} onClick={() => onToggle(i)}>
          {picture}
          <span class="opening-marks">
            {swap[i] && (
              <span class="opening-swap">
                <Icon name="swap" /> Send back
              </span>
            )}
            {marked?.[i] && (
              <span class="opening-swap opening-swap--bot">
                <Icon name="swap" /> Bot
              </span>
            )}
          </span>
        </button>
      ))}
    </div>
  );
}

/** First what to do, then what the bot says to it. */
export function BotsWord({ word }: { word: Word | null }) {
  return (
    <p class="opening-word" role="status" data-waiting={word?.waiting || undefined}>
      {word ? word.text : "Tap the cards you want to send back."}
      {word?.verdict && <b data-good={word.verdict.good || undefined}> {word.verdict.text}</b>}
    </p>
  );
}

export const chosenText = (swap: Swap): string => {
  const back = swap.filter(Boolean).length;
  return back === 0 ? "Keep this hand" : `Send back ${back} ${back === 1 ? "card" : "cards"}`;
};

/** What the bot says to the choice as it is now. Null as long as it has not been asked about this hand, or there is no choice. */
export function useWord(dealt: Dealt, cards: string[], yours: Swap | null): Word | null {
  const { adviser } = useApp();
  const advice = useStore(adviser.state, (s) => s);
  const name = useMemo(() => nameOfHand(dealt), [dealt]);
  const asked = advice.of === name;
  useEffect(() => {
    if (asked) adviser.weigh(yours);
  }, [asked, yours?.join()]);
  return asked && yours ? wordOn(cards, yours, advice) : null;
}

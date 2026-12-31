/** Opening hands of a deck, one after the other: you choose, then the bot says what it would do. */
import { useEffect, useMemo, useState } from "preact/hooks";
import type { Deck } from "../app/decks.ts";
import { dealHand, type PracticeHand } from "../app/practice.ts";
import { useStore } from "../lib/store.ts";
import { costOf, countIn, KEEP_ALL, NO_HANDS, tallyText } from "../model/opening.ts";
import type { Swap } from "../model/review.ts";
import { CardImage } from "./art.tsx";
import { useApp } from "./context.ts";
import type { Versus } from "./Guide.tsx";
import { BotsWord, chosenText, FourCards, useWord } from "./Opening.tsx";

export function Practice({ deck, foe, first }: Versus & { deck: Deck }) {
  const { adviser } = useApp();
  const [nth, setNth] = useState(0);
  const [tally, setTally] = useState(NO_HANDS);
  const hand = useMemo(() => dealHand(deck, foe, first), [deck, foe, first, nth]);
  useEffect(() => () => adviser.close(), []);
  return (
    <div class="practice">
      <Hand
        key={hand.dealt.seed.toString()}
        {...hand}
        first={first}
        onCounted={(cost, same) => setTally((before) => countIn(before, cost, same))}
        onNext={() => setNth(nth + 1)}
      />
      <p class="practice-tally">{tally.hands > 0 && tallyText(tally)}</p>
    </div>
  );
}

type Props = PracticeHand & { first: boolean; onCounted(cost: number, same: boolean): void; onNext(): void };

function Hand({ dealt, cards, foe, first, onCounted, onNext }: Props) {
  const { adviser } = useApp();
  const advice = useStore(adviser.state, (s) => s);
  const [swap, setSwap] = useState<Swap>(KEEP_ALL);
  /** The choice that counts. After it others can be tried. */
  const [chosen, choose] = useState<Swap | null>(null);
  const [counted, setCounted] = useState(false);
  // It begins at once, so that there is less to wait for once you have chosen.
  useEffect(() => void adviser.ask(dealt), []);
  const word = useWord(dealt, cards, chosen && (counted ? swap : chosen));
  const cost = chosen && costOf(cards, chosen, advice);
  useEffect(() => {
    if (!chosen || cost === null) return;
    setCounted(true);
    onCounted(cost, cost === 0);
  }, [cost]);
  const toggle = (position: number) => setSwap((now) => now.map((back, i) => (i === position ? !back : back)) as Swap);
  return (
    <>
      <h3>
        You go {first ? "first" : "second"} against {foe.name}
      </h3>
      <BotsWord word={word} />
      <FourCards
        cards={cards.map((card, i) => ({ key: i, picture: <CardImage card={card} />, read: { "data-read": card } }))}
        swap={swap}
        marked={word && word.marked}
        onToggle={toggle}
      />
      <div class="dialog-actions">
        {chosen ? (
          <button type="button" class="button button--go button--large" disabled={!counted && !advice.failed} onClick={onNext}>
            Next hand
          </button>
        ) : (
          <button type="button" class="button button--go button--large" onClick={() => choose(swap)}>
            {chosenText(swap)}
          </button>
        )}
      </div>
    </>
  );
}

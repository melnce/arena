/** The mulligan trainer. You choose, then every way to choose stands beside the hand, the best one on top. */
import { useLayoutEffect, useState } from "preact/hooks";
import { lookupText } from "../../../src/catalog.ts";
import { mean } from "../../../src/review-values.ts";
import { setUp, type Drill, type DrillHand } from "../app/trainer.ts";
import { useStore } from "../lib/store.ts";
import { habitsOf, scoreOf, type Score } from "../model/habits.ts";
import { KEEP_ALL, keptBy } from "../model/opening.ts";
import type { Swap } from "../model/review.ts";
import { asLoss, gradeOf, ratedAs, type Solution } from "../model/ways.ts";
import { CardImage, Portrait } from "./art.tsx";
import { useApp } from "./context.ts";
import { Floor } from "./Floor.tsx";
import { FoeChoice } from "./FoeChoice.tsx";
import { HandPicker } from "./HandPicker.tsx";
import { IconButton } from "./IconButton.tsx";
import { chosenText, FourCards } from "./Opening.tsx";
import { Reader } from "./Reader.tsx";

export function TrainerScreen() {
  const { trainer } = useApp();
  const { drill, hands, at, seeking } = useStore(trainer.state, (s) => s);
  const [picking, pick] = useState(false);
  const hand = hands[at]!;
  return (
    <div class="table table--setup">
      <Floor top={hand.foe.craft} bottom={drill!.deck.craft} />
      <main class="trainer">
        <header class="trainer-head">
          <IconButton icon="left" label="Leave the trainer" onClick={() => trainer.leave()} />
          <h2>{drill!.deck.name}</h2>
          <DrillChoice drill={drill!} />
          <button type="button" class="button" disabled={seeking} onClick={() => pick(true)}>
            {seeking ? "Dealing…" : "Look up a hand"}
          </button>
        </header>
        <Hand key={hand.dealt.seed.toString()} hand={hand} latest={at === hands.length - 1} />
        <Sitting hands={hands} at={at} />
        <aside class="trainer-side" data-reads-aside>
          {hand.yours || hand.lookedUp ? <Ways hand={hand} /> : <Habits deck={drill!.deck.id} />}
        </aside>
        <Reader />
      </main>
      {picking && (
        <HandPicker
          deck={drill!.deck}
          onClose={() => pick(false)}
          onPick={(cards) => {
            pick(false);
            void trainer.lookUp(cards);
          }}
        />
      )}
    </div>
  );
}

const TURNS: Array<[boolean | null, string]> = [
  [null, "either"],
  [true, "first"],
  [false, "second"],
];

/** Which matches the hands are from. */
function DrillChoice({ drill }: { drill: Drill }) {
  const app = useApp();
  const change = (some: Partial<Drill>) => {
    setUp(app, { ...drill, ...some });
    app.trainer.change({ ...drill, ...some });
  };
  return (
    <div class="versus">
      <span>Going</span>
      <div class="segmented segmented--small" role="radiogroup" aria-label="Turn order">
        {TURNS.map(([first, label]) => (
          <button
            key={label}
            type="button"
            role="radio"
            aria-checked={drill.first === first}
            onClick={() => change({ first })}
          >
            {label}
          </button>
        ))}
      </div>
      <FoeChoice foe={drill.foe} onChange={(foe) => change({ foe })} />
    </div>
  );
}

function Hand({ hand, latest }: { hand: DrillHand; latest: boolean }) {
  const { trainer } = useApp();
  const { cards, foe, dealt, yours, lookedUp, solution } = hand;
  const [swap, setSwap] = useState<Swap>(yours ?? KEEP_ALL);
  const chosen = yours !== null || lookedUp;
  const toggle = (position: number) => setSwap((now) => now.map((back, i) => (i === position ? !back : back)) as Swap);
  const goOn = !chosen ? () => trainer.choose(swap) : latest ? () => trainer.next() : () => trainer.show(trainer.state.get().hands.length - 1);
  // In step with the screen: Enter right after a number takes what is marked now.
  useLayoutEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      const target = e.target as Element;
      if (e.ctrlKey || e.metaKey || e.altKey || document.querySelector(".dialog, .sheet")) return;
      const nth = Number(e.key) - 1;
      if (!chosen && cards[nth]) toggle(nth);
      // On a card that was tapped it would mark that card once more.
      else if ((e.key === "Enter" || e.key === " ") && !target.closest("button:not(.opening-card), select, input")) {
        e.preventDefault();
        goOn();
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  });
  const shown = chosen && solution;
  return (
    <section class="trainer-hand">
      <h3>
        You go {dealt.first === "a" ? "first" : "second"} against {foe.name}
      </h3>
      <Verdict hand={hand} />
      <FourCards
        cards={cards.map((card, i) => ({
          key: i,
          picture: <CardImage card={card} />,
          read: { "data-read": card },
          below: <Worth of={shown ? solution.worth[i]! : null} />,
        }))}
        swap={lookedUp && shown ? solution.ways[0]!.swap : swap}
        onToggle={chosen ? undefined : toggle}
      />
      <button type="button" class="button button--go button--large" onClick={goOn}>
        {!chosen ? chosenText(swap) : latest ? "Next hand" : "Back to the latest hand"}
      </button>
    </section>
  );
}

function Verdict({ hand: { cards, yours, lookedUp, solution, solved, failed } }: { hand: DrillHand }) {
  const say = (text: string, grade?: string) => (
    <p class="trainer-verdict" role="status" data-grade={grade} data-waiting={text.endsWith("…") || undefined}>
      {text}
    </p>
  );
  if (failed) return say("This hand could not be solved.");
  if (!yours && !lookedUp) return say("Tap the cards you want to send back.");
  if (!solution || !solved) return say("Working it out…");
  if (!yours) return say("The best choice:");
  const mine = ratedAs(cards, solution, yours);
  const grade = gradeOf(mine);
  if (mine === solution.ways[0]) return say("The best choice.", grade);
  if (grade === "best") return say("As good as the best choice.", grade);
  return say(`That costs ${asLoss(mine.loss).slice(1)} win chance.`, grade);
}

/** What it is worth to keep a card, below it. */
function Worth({ of }: { of: number | null }) {
  const close = of !== null && Math.abs(of) < 0.005;
  return (
    <span class="card-worth" data-keep={of === null || close ? undefined : `${of > 0}`}>
      {of !== null && (close ? "Either way" : of > 0 ? "Keep" : "Send back")}{" "}
      {of !== null && !close && <b>+{(100 * Math.abs(of)).toFixed(1)} %</b>}
    </span>
  );
}

function Ways({ hand: { cards, yours, solution } }: { hand: DrillHand }) {
  if (!solution) return <p class="trainer-hint">Every way to choose stands here in a moment, the best one on top.</p>;
  const { ways } = solution;
  const error = Math.max(...ways.slice(0, 5).map((way) => way.error));
  return (
    <>
      <h3>
        All {ways.length} choices <small>win chance against the best one, ±{(100 * error).toFixed(1)} % near the top</small>
      </h3>
      <ol class="ways">
        {ways.map((way, i) => {
          const kept = keptBy(cards, way.swap);
          const mine = yours !== null && kept === keptBy(cards, yours);
          return (
            <li key={kept} data-grade={gradeOf(way)} data-mine={mine || undefined} aria-label={`${kept ? `Keep ${namesOf(cards, way.swap)}` : "Send all back"}: ${i === 0 ? "best" : asLoss(way.loss)}`}>
              {cards.map((card, j) => (
                <span key={j} class="way-card" data-back={way.swap[j] || undefined}>
                  <Portrait card={card} />
                </span>
              ))}
              <span class="way-mine">{mine && "You"}</span>
              <b>{i === 0 ? "Best" : asLoss(way.loss)}</b>
            </li>
          );
        })}
      </ol>
    </>
  );
}

const namesOf = (cards: string[], swap: Swap): string =>
  cards
    .filter((_, i) => !swap[i])
    .map((card) => lookupText(card).name)
    .join(", ");

const perHand = (loss: number): string => `${(100 * loss).toFixed(1)} % lost per hand`;

const scoreText = ({ hands, best, loss }: Score): string =>
  `${hands} ${hands === 1 ? "hand" : "hands"}, ${best} best, ${perHand(loss)}`;

/** The hands of this sitting, each of them a way back to it. */
function Sitting({ hands, at }: { hands: DrillHand[]; at: number }) {
  const { trainer } = useApp();
  const judged = hands.flatMap(({ cards, yours, solution, solved }) => (yours && solution && solved ? [judge(cards, solution, yours)] : []));
  return (
    <footer class="trainer-sitting">
      <p>{judged.length > 0 && scoreText(scoreOf(judged))}</p>
      <div class="trainer-past">
        {hands.map(({ cards, yours, lookedUp, solution, solved }, i) =>
          yours || lookedUp ? (
            <button
              key={i}
              type="button"
              aria-label={`Hand ${i + 1}`}
              aria-current={i === at || undefined}
              data-grade={yours && solution && solved ? gradeOf(ratedAs(cards, solution, yours)) : undefined}
              onClick={() => trainer.show(i)}
            />
          ) : null,
        )}
      </div>
    </footer>
  );
}

function judge(cards: string[], solution: Solution, yours: Swap): { loss: number; best: boolean } {
  const mine = ratedAs(cards, solution, yours);
  return { loss: mine.loss, best: gradeOf(mine) === "best" };
}

/** So many hands say something about somebody. */
const ENOUGH = 8;

/** While you choose: what you did otherwise than the best choice, over all hands with this deck. */
function Habits({ deck }: { deck: string }) {
  const { trainer } = useApp();
  const hands = trainer.practised(deck);
  const habits = habitsOf(hands).slice(0, 6);
  if (hands.length < ENOUGH || habits.length === 0) {
    return (
      <p class="trainer-hint">
        Choose first. Then all the ways to choose stand here, the best one on top, and below each card what it is worth to keep it.
      </p>
    );
  }
  return (
    <>
      <h3>
        Your habits with this deck{" "}
        <small>
          {hands.length} hands so far, {perHand(mean(hands.map(({ loss }) => loss)))}. These cards cost you the most of it:
        </small>
      </h3>
      <ul class="habits">
        {habits.map(({ card, seen, kept, better, loss }) => (
          <li key={card} data-read={card}>
            <span class="way-card">
              <Portrait card={card} />
            </span>
            <span>
              <b>{lookupText(card).name}</b>
              <small>
                You keep {kept} of {seen}, {better} would be best.
              </small>
            </span>
            <i>{asLoss(loss)}</i>
          </li>
        ))}
      </ul>
    </>
  );
}

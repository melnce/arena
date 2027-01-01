/** What somebody does otherwise than the best choice, over all the hands of a deck that were practised. */
import { mean } from "../../../src/review-values.ts";
import type { Swap } from "./review.ts";
import { CLOSE } from "./ways.ts";

export type Practised = { deck: string; cards: string[]; yours: Swap; best: Swap; loss: number };

/** `kept` and `better`: so many of the `seen` were kept, and so many should have been. `loss`: what that costs a hand. */
export type Habit = { card: string; seen: number; kept: number; better: number; loss: number };

export type Score = { hands: number; best: number; loss: number };

export const scoreOf = (hands: Array<{ loss: number; best: boolean }>): Score => ({
  hands: hands.length,
  best: hands.filter(({ best }) => best).length,
  loss: mean(hands.map(({ loss }) => loss)),
});

/** Once or twice may be chance. */
const OFTEN = 2;

/** The dearest one first. */
export function habitsOf(hands: Practised[]): Habit[] {
  const habits = new Map<string, Habit>();
  for (const { cards, yours, best, loss } of hands) {
    const copies = (card: string, swap: Swap) => cards.filter((other, i) => other === card && !swap[i]).length;
    // What is as good as the best choice is right, too.
    const right = loss < CLOSE ? yours : best;
    const all = [...new Set(cards)].map((card) => ({ card, kept: copies(card, yours), better: copies(card, right) }));
    const other = all.filter(({ kept, better }) => kept !== better).length;
    for (const { card, kept, better } of all) {
      const habit = habits.get(card) ?? { card, seen: 0, kept: 0, better: 0, loss: 0 };
      habits.set(card, habit);
      habit.seen += cards.filter((one) => one === card).length;
      habit.kept += kept;
      habit.better += better;
      if (kept !== better) habit.loss += loss / other / hands.length;
    }
  }
  return [...habits.values()].filter(({ kept, better }) => Math.abs(kept - better) >= OFTEN).sort((a, b) => b.loss - a.loss);
}

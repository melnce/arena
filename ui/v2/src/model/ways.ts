/** An opening hand, solved: every way to choose is played on in the same deals, and the good ones in the most of them. */
import { EVEN_COST, mean, SCORE_TO_P, standardError } from "../../../src/review-values.ts";
import { keptBy } from "./opening.ts";
import { alignSwap, type Swap } from "./review.ts";

/** One way to choose, and what was said of it deal by deal, in the bot's points. */
export type Way = { swap: Swap; said: number[] };

/** All of them. Those that keep the same cards are one. */
export function waysOf(cards: string[]): Way[] {
  const ways = new Map<string, Way>();
  for (let n = 0; n < 2 ** cards.length; n++) {
    const swap = cards.map((_, i) => (n >> i) % 2 === 1) as Swap;
    const kept = keptBy(cards, swap);
    if (!ways.has(kept)) ways.set(kept, { swap, said: [] });
  }
  return [...ways.values()];
}

/** Win chance against the best way, and how far off that may be (standard error). */
type Lost = { loss: number; error: number };

/** In the deals that both were played on in. */
function lost({ said }: Way, best: Way): Lost {
  const gaps = said.slice(0, best.said.length).map((value, i) => best.said[i]! - value);
  return { loss: mean(gaps) / SCORE_TO_P, error: standardError(gaps) / SCORE_TO_P };
}

/** Of those that were played on the most. */
function bestOf(ways: Way[]): Way {
  const most = Math.max(...ways.map(({ said }) => said.length));
  return ways.filter(({ said }) => said.length === most).reduce((best, way) => (mean(way.said) > mean(best.said) ? way : best));
}

/**
 * Every way is played on in `few` deals. Whatever may still be the best goes on, up to `many`. `enough` tell what a single
 * card is worth, and `sure` what the choice costs that was made.
 */
export type Deals = { few: number; enough: number; sure: number; many: number };

/** So little lies between two ways that it does not matter which one is taken. */
export const CLOSE = 0.005;
/** So many are held against the best one to the end. */
const RIVALS = 4;

/** Which ways are played on next, all in the same deals, and up to how many. Null when it is clear enough. */
export function toPlay(cards: string[], ways: Way[], yours: Swap | null, { few, enough, sure, many }: Deals): { ways: Way[]; upTo: number } | null {
  /** Those that have the fewest catch up first. */
  const behind = (some: Way[], upTo: number) => {
    const least = Math.min(...some.map(({ said }) => said.length));
    return least < upTo ? { ways: some.filter(({ said }) => said.length === least), upTo } : null;
  };
  const start = behind(ways, few);
  if (start) return start;
  const best = bestOf(ways);
  const most = best.said.length;
  const rivals = ways
    .filter((way) => way !== best)
    .map((way) => ({ way, ...lost(way, best) }))
    .filter(({ loss, error }) => loss < 2 * error + CLOSE)
    .sort((a, b) => a.loss - b.loss)
    .slice(0, most < enough ? ways.length : RIVALS)
    .map(({ way }) => way);
  const race = [best, ...rivals];
  if (rivals.length > 0) {
    const next = behind(race, most) ?? behind(race, Math.min(2 * most, many));
    if (next) return next;
  }
  const mine = ways.filter(({ swap }) => yours && keptBy(cards, swap) === keptBy(cards, yours));
  return (
    (mine.length > 0 && behind(mine, sure)) ||
    behind(
      cards.flatMap((_, i) => sides(cards, ways, best, i, yours)),
      enough,
    )
  );
}

export type Rated = Lost & { swap: Swap };

export type Solution = {
  /** The best one first. */
  ways: Rated[];
  /** Card by card what it is worth to keep it and not to send it back, with the best choice about the others both times. */
  worth: number[];
};

/** As far as it is known. Which of two copies goes back is as in `yours`. */
export function solutionOf(cards: string[], ways: Way[], yours: Swap | null): Solution | null {
  if (ways.some(({ said }) => said.length === 0)) return null;
  const best = bestOf(ways);
  const rated = ways.map((way) => ({ swap: alignSwap(cards, way.swap, yours ?? way.swap), ...lost(way, best) }));
  const worth = cards.map((_, i) => {
    const [keep, back] = sides(cards, ways, best, i, yours).map((way) => lost(way, best).loss) as [number, number];
    return back - keep;
  });
  return { ways: rated.sort((a, b) => a.loss - b.loss).map((way) => ({ ...way, loss: Math.max(0, way.loss) })), worth };
}

/** The best way with this card, and the best one without it. The second copy of a card is the one that you send back first. */
function sides(cards: string[], ways: Way[], best: Way, position: number, yours: Swap | null): [keep: Way, back: Way] {
  const card = cards[position]!;
  const copies = cards.flatMap((other, i) => (other === card ? [i] : []));
  const nth = copies.sort((a, b) => Number(yours?.[a] ?? 0) - Number(yours?.[b] ?? 0) || a - b).indexOf(position);
  const kept = ({ swap }: Way) => copies.filter((i) => !swap[i]).length;
  const top = (some: Way[]) => some.reduce((a, b) => (lost(b, best).loss < lost(a, best).loss ? b : a));
  return [top(ways.filter((way) => kept(way) > nth)), top(ways.filter((way) => kept(way) <= nth))];
}

/** Not to be told from the best one; less than the review would speak of; a mistake; a big one. */
export type Grade = "best" | "fine" | "off" | "bad";

export const gradeOf = ({ loss, error }: Lost): Grade =>
  loss < Math.max(CLOSE, Math.min(error, 0.01)) ? "best" : loss < EVEN_COST ? "fine" : loss < 0.05 ? "off" : "bad";

/** What was chosen, as it stands in the solution. */
export const ratedAs = (cards: string[], { ways }: Solution, yours: Swap): Rated =>
  ways.find(({ swap }) => keptBy(cards, swap) === keptBy(cards, yours))!;

/** "−1.2 %" */
export const asLoss = (loss: number): string => `−${(100 * loss).toFixed(1)} %`;

/** An opening hand while it is chosen: what the bot would do with it, and what that says about your choice. */
import { formatCostPct, playerBeatBot } from "../../../src/review-values.ts";
import { alignSwap, type Swap } from "./review.ts";

export const KEEP_ALL: Swap = [false, false, false, false];

/** Two choices that keep the same cards are one, whichever of two copies goes back. */
export const keptBy = (cards: string[], swap: Swap): string =>
  cards
    .filter((_, i) => !swap[i])
    .sort()
    .join();

/** What the bot says of a hand, as far as it has come. */
export type Advice = {
  /** Its own choice. Null while it is at it. */
  bots: Swap | null;
  /** The win chance that other choices lose against it, by the cards that they keep. */
  costs: Readonly<Record<string, number>>;
  /** It could not be asked. */
  failed: boolean;
};

export type Word = {
  /** What the bot would send back, or null as long as nobody knows. */
  marked: Swap | null;
  text: string;
  /** What that makes of your choice. */
  verdict?: { text: string; good: boolean };
  /** More is to come. */
  waiting: boolean;
  failed: boolean;
};

/** Null as long as it is not known. */
export function costOf(cards: string[], yours: Swap, { bots, costs }: Pick<Advice, "bots" | "costs">): number | null {
  const kept = keptBy(cards, yours);
  return bots && kept === keptBy(cards, bots) ? 0 : (costs[kept] ?? null);
}

/** What there is to say to the choice as it is now. */
export function wordOn(cards: string[], yours: Swap, advice: Advice): Word {
  const { bots, failed } = advice;
  if (failed) return { marked: null, text: "The bot could not look at this hand.", waiting: false, failed };
  if (!bots) return { marked: null, text: "The bot is trying your hand out. That takes a few seconds.", waiting: true, failed };
  const marked = alignSwap(cards, bots, yours);
  const cost = costOf(cards, yours, advice);
  const word = { marked, text: `The bot would ${asOrder(marked)}.`, waiting: cost === null, failed };
  if (cost === null) return { ...word, text: `${word.text} Working out what yours costs…` };
  if (marked.every((back, i) => back === yours[i])) return { ...word, verdict: { text: "That is your choice, too.", good: true } };
  const pct = formatCostPct(cost);
  if (pct === "even") return { ...word, verdict: { text: "Yours is about as good.", good: true } };
  return playerBeatBot(cost)
    ? { ...word, verdict: { text: `Yours may be ${pct.slice(1)} better.`, good: true } }
    : { ...word, verdict: { text: `Yours costs ${pct.slice(1)} win chance.`, good: false } };
}

function asOrder(swap: Swap): string {
  const back = swap.filter(Boolean).length;
  if (back === 0) return "keep all four";
  if (back === swap.length) return "send all four back";
  return `send back the marked card${back === 1 ? "" : "s"}`;
}

/** How somebody chooses, hand after hand. `lost`: win chance, over all of them. */
export type Tally = { hands: number; same: number; lost: number };

export const NO_HANDS: Tally = { hands: 0, same: 0, lost: 0 };

export const countIn = ({ hands, same, lost }: Tally, cost: number, likeTheBot: boolean): Tally => ({
  hands: hands + 1,
  same: same + Number(likeTheBot),
  lost: lost + cost,
});

export function tallyText({ hands, same, lost }: Tally): string {
  const cost = Math.max(0, (100 * lost) / hands);
  return `${hands} ${hands === 1 ? "hand" : "hands"}, ${same} like the bot. You lose ${cost.toFixed(1)} % win chance a hand.`;
}

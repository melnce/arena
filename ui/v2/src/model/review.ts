/** The review as it is read: the opening hand first, then the turns, the costliest ones marked. */
import type { ReviewRowView } from "../../../src/review-session.ts";
import { formatCostLabel, formatCostPct, mostExpensiveTurns } from "../../../src/review-values.ts";

/** Card by card, in the order they were dealt: true = sent back. */
export type Swap = [boolean, boolean, boolean, boolean];

export type MulliganReview = {
  startAt: number;
  cards: string[];
  yours: Swap;
  bots: Swap;
  /** Win chance lost to the bot's swap. Null until both have been played on. */
  cost: number | null;
};

/** The mulligan's place in the list: the engine, too, calls the time before the first turn 0. */
export const MULLIGAN = 0;

export type ReviewRow = {
  turn: number;
  startAt: number;
  cost: string;
  note?: string;
  expensive: boolean;
} & ({ hand: Pick<MulliganReview, "cards" | "yours" | "bots"> } | { you: string; better: string });

export type ReviewTable = { heading: string; rows: ReviewRow[] };

export function reviewTable(mulligan: MulliganReview | null, turns: ReviewRowView[]): ReviewTable {
  const known = turns.map(({ turn, cost }) => ({ turn, cost }));
  if (mulligan?.cost != null) known.unshift({ turn: MULLIGAN, cost: mulligan.cost });
  const top = mostExpensiveTurns(known);
  const expensive = (turn: number) => top.some((t) => t.turn === turn);
  const rows: ReviewRow[] = turns.map(({ turn, startAt, costText, note, you, better }) => ({
    turn,
    startAt,
    cost: costText,
    note,
    you,
    better,
    expensive: expensive(turn),
  }));
  if (mulligan) {
    const { startAt, cards, yours, bots, cost } = mulligan;
    rows.unshift({
      turn: MULLIGAN,
      startAt,
      ...(cost == null ? { cost: "…" } : formatCostLabel(cost)),
      hand: { cards, yours, bots },
      expensive: expensive(MULLIGAN),
    });
  }
  return { heading: heading(top, known.length), rows };
}

function heading(top: { turn: number; cost: number }[], known: number): string {
  if (known === 0) return "Your decisions, compared with the bot’s";
  if (top.length === 0) return "Every decision within 2 % of the bot’s";
  const list = top
    .map(({ turn, cost }) => `${turn === MULLIGAN ? "mulligan" : `turn ${turn}`} (${formatCostPct(cost)})`)
    .map((decision) => decision.replaceAll(" ", "\u00a0")); // lines break between them only
  return `Your most expensive ${top.length === 1 ? "decision" : "decisions"}: ${list.join(", ")}`;
}

/**
 * `swap` with as many copies of each card sent back, but the ones that `like` sends back where there is
 * a choice: which of two copies goes back makes no difference and should not look like one.
 */
export function alignSwap(cards: string[], swap: Swap, like: Swap): Swap {
  const left = new Map<string, number>();
  cards.forEach((card, i) => left.set(card, (left.get(card) ?? 0) + Number(swap[i])));
  const out: Swap = [false, false, false, false];
  const take = (i: number) => {
    const n = left.get(cards[i]!)!;
    if (n === 0 || out[i]) return;
    out[i] = true;
    left.set(cards[i]!, n - 1);
  };
  cards.forEach((_, i) => like[i] && take(i));
  cards.forEach((_, i) => take(i));
  return out;
}

export function swapText(names: string[], swap: Swap): string {
  const back = names.filter((_, i) => swap[i]);
  if (back.length === 0) return "Kept all four";
  if (back.length === names.length) return "Sent all four back";
  return `Sent back ${back.join(" and ")}`; // names have commas of their own
}

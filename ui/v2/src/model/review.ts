/** The review as it is read: the opening hand first, then the turns, the costliest ones marked. */
import type { CaptureReview } from "../../../src/captures.ts";
import type { ReviewRowView } from "../../../src/review-session.ts";
import { formatCostLabel, formatCostPct, mostExpensiveTurns, playerBeatBot } from "../../../src/review-values.ts";
import { moveText, type MoveLine } from "./log.ts";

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

export type TurnReview = Omit<ReviewRowView, "you" | "better" | "expensive" | "ms"> & TwoLines;

/** Your turn and the bot's from the same position, move by move. */
export type TwoLines = { you: Compared[]; better: Compared[] };

/** `only`: the other line has no such move at this place. */
export type Compared = MoveLine & { only: boolean };

/** The mulligan's place in the list: the engine, too, calls the time before the first turn 0. */
export const MULLIGAN = 0;

export type ReviewRow = {
  turn: number;
  startAt: number;
  cost: string;
  note?: string;
  expensive: boolean;
} & ({ hand: Pick<MulliganReview, "cards" | "yours" | "bots"> } | ({ same: boolean } & TwoLines));

export type ReviewTable = { heading: string; rows: ReviewRow[] };

/** `all`: every decision of the match has been looked at. */
export function reviewTable(mulligan: MulliganReview | null, turns: TurnReview[], all: boolean): ReviewTable {
  const known = turns.map(({ turn, cost }) => ({ turn, cost }));
  if (mulligan?.cost != null) known.unshift({ turn: MULLIGAN, cost: mulligan.cost });
  const top = mostExpensiveTurns(known);
  const expensive = (turn: number) => top.some((t) => t.turn === turn);
  const rows: ReviewRow[] = turns.map(({ turn, startAt, costText, note, same, you, better }) => ({
    turn,
    startAt,
    cost: costText,
    note,
    same,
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
  return { heading: heading(top, known.length, all), rows };
}

function heading(top: { turn: number; cost: number }[], known: number, all: boolean): string {
  if (known === 0) return "Your decisions, compared with the bot’s";
  const soFar = all ? "" : " so far";
  if (top.length === 0) return `Every decision${soFar} within 2 % of the bot’s`;
  const list = top
    .map(({ turn, cost }) => `${turn === MULLIGAN ? "mulligan" : `turn ${turn}`} (${formatCostPct(cost)})`)
    .map((decision) => decision.replaceAll(" ", "\u00a0")); // lines break between them only
  return `Your most expensive ${top.length === 1 ? "decision" : "decisions"}${soFar}: ${list.join(", ")}`;
}

/** What the game record keeps of it, for whoever improves the bot. */
export function reviewRecord(
  mulligan: MulliganReview | null,
  turns: TurnReview[],
): Pick<CaptureReview, "better" | "mulligan" | "turns"> {
  const hand = mulligan?.cost == null ? null : { ...mulligan, turn: MULLIGAN, cost: mulligan.cost };
  return {
    better: [...(hand ? [hand] : []), ...turns].filter(({ cost }) => playerBeatBot(cost)).map(({ turn }) => turn),
    mulligan: hand && { at: hand.startAt, cost: hand.cost, human: hand.yours, bot: hand.bots },
    turns: turns.map(({ turn, startAt, cost, hisSteps, botActions, you, better }) => ({
      turn,
      at: startAt,
      cost,
      human: hisSteps,
      bot: botActions,
      human_text: you.map(moveText),
      bot_text: better.map(moveText),
    })),
  };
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

/** Marks where two lines part: whatever is not in the longest run of moves that both make in the same order. */
export function compareLines(you: MoveLine[], better: MoveLine[]): TwoLines {
  const said = ({ act, form, who, at }: MoveLine) => JSON.stringify([act, form, who, at]);
  const [a, b] = [you.map(said), better.map(said)];
  // common[i][j]: how many moves the rest from `i` and the rest from `j` have in common.
  const common = Array.from({ length: a.length + 1 }, () => new Array<number>(b.length + 1).fill(0));
  for (let i = a.length - 1; i >= 0; i--) {
    for (let j = b.length - 1; j >= 0; j--) {
      common[i]![j] = a[i] === b[j] ? 1 + common[i + 1]![j + 1]! : Math.max(common[i + 1]![j]!, common[i]![j + 1]!);
    }
  }
  const lines: TwoLines = { you: [], better: [] };
  let [i, j] = [0, 0];
  while (i < a.length || j < b.length) {
    if (i < a.length && j < b.length && a[i] === b[j]) {
      lines.you.push({ ...you[i++]!, only: false });
      lines.better.push({ ...better[j++]!, only: false });
    } else if (j === b.length || (i < a.length && common[i + 1]![j]! >= common[i]![j + 1]!)) {
      lines.you.push({ ...you[i++]!, only: true });
    } else {
      lines.better.push({ ...better[j++]!, only: true });
    }
  }
  return lines;
}

export function swapText(names: string[], swap: Swap): string {
  const back = names.filter((_, i) => swap[i]);
  if (back.length === 0) return "Kept all four";
  if (back.length === names.length) return "Sent all four back";
  return `Sent back ${back.join(" and ")}`; // names have commas of their own
}

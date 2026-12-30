/** The review as it is read: the opening hand first, then the turns, the costliest ones marked. */
import type { CaptureReview, ReviewedTurn } from "../../../src/captures.ts";
import type { Decision } from "../../../src/review-driver.ts";
import {
  formatCostLabel,
  formatCostPct,
  hasRow,
  MISSED_LETHAL,
  mostExpensive,
  playerBeatBot,
  playerPaidCost,
} from "../../../src/review-values.ts";
import type { LogStep } from "../../../src/types.ts";
import { lineInWords, moveText, type MoveLine } from "./log.ts";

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

export type TurnReview = Omit<Decision, "ms"> & TwoLines;

/** Your turn and the bot's from the same position, move by move. */
export type TwoLines = Record<Whose, Compared[]>;
export type Whose = "you" | "better";

/** `only`: the other line has no such move at this place. */
export type Compared = MoveLine & {
  only: boolean;
  /** Luck decided what this move did, and with it ends the decision; whatever comes `later` is another one. */
  luck?: boolean;
  later?: boolean;
};

/** The mulligan's place in the list: the engine, too, calls the time before the first turn 0. */
export const MULLIGAN = 0;

type Row = {
  turn: number;
  /** The move of the same turn whose luck this decision follows. */
  after: string | null;
  startAt: number;
  /** Win chance lost to the bot, and how that is said. */
  loss: number;
  cost: string;
  note?: string;
  expensive: boolean;
  /** You could have won right there. */
  missedLethal: boolean;
};
type HandRow = Row & { hand: Pick<MulliganReview, "cards" | "yours" | "bots"> };
/** `steps`: both lines as they are played, with the targets that were picked. */
export type TurnRow = Row & { same: boolean; steps: Record<Whose, LogStep[]> } & TwoLines;
export type ReviewRow = HandRow | TurnRow;

export type ReviewTable = { heading: string; rows: ReviewRow[] };

/** `all`: every decision of the match has been looked at. */
export function reviewTable(mulligan: MulliganReview | null, turns: TurnReview[], all: boolean): ReviewTable {
  const known: Known[] = turns.map((t) => ({ turn: t.turn, after: followed(t, turns), startAt: t.startAt, cost: t.cost }));
  if (mulligan?.cost != null) known.unshift({ turn: MULLIGAN, after: null, startAt: mulligan.startAt, cost: mulligan.cost });
  const top = mostExpensive(known);
  const expensive = (startAt: number) => top.some((t) => t.startAt === startAt);
  const rows: ReviewRow[] = turns.filter(hasRow).map((t) => ({
    turn: t.turn,
    after: followed(t, turns),
    startAt: t.startAt,
    loss: t.cost,
    ...formatCostLabel(t.cost, t.missedLethal),
    missedLethal: t.missedLethal,
    same: t.same,
    steps: { you: t.hisSteps, better: t.botActions },
    you: t.you,
    better: t.better,
    expensive: expensive(t.startAt),
  }));
  if (mulligan) {
    const { startAt, cards, yours, bots, cost } = mulligan;
    rows.unshift({
      turn: MULLIGAN,
      after: null,
      startAt,
      loss: cost ?? 0,
      ...(cost == null ? { cost: "…" } : formatCostLabel(cost)),
      missedLethal: false,
      hand: { cards, yours, bots },
      expensive: expensive(startAt),
    });
  }
  const missed = turns.filter((t) => t.missedLethal).map((t) => t.turn);
  return { heading: heading(top, [...new Set(missed)], known.length, all), rows };
}

/** What a review is looking at. `turns`: how many it has been through, or null as long as it is not at them. */
export function nowAt(turns: { done: number; total: number } | null): string {
  return turns ? `turn ${Math.min(turns.done + 1, turns.total)} of ${turns.total}` : "the mulligan";
}

type Known = Pick<ReviewRow, "turn" | "after" | "startAt"> & { cost: number };

/** "Mysterian Missile", or "the 2nd Mysterian Missile" when luck has already decided what another one did. */
function followed({ turn, startAt }: TurnReview, turns: TurnReview[]): string | null {
  const lucky = turns
    .filter((t) => t.turn === turn && t.startAt < startAt)
    .map(({ you }) => you.find((move) => move.luck)?.who.name || "luck");
  const name = lucky.at(-1);
  if (name === undefined) return null;
  const nth = lucky.filter((other) => other === name).length;
  return nth === 1 ? name : `the ${nth}${["nd", "rd"][nth - 2] ?? "th"} ${name}`;
}

const inWords = new Intl.ListFormat("en-GB");

/** `missed`: the turns with a missed lethal. They come first, whatever they cost. */
function heading(top: Known[], missed: number[], known: number, all: boolean): string {
  if (known === 0) return "Your decisions, compared with the bot’s";
  const soFar = all ? "" : " so far";
  const lethal = missed.length > 0 ? `You missed lethal in turn${missed.length > 1 ? "s" : ""}\u00a0${inWords.format(missed.map(String))}. ` : "";
  if (top.length === 0) return `${lethal}No ${lethal && "other "}costly decision${soFar}`;
  const list = top.map(({ turn, after, cost }) => {
    // Lines break between the decisions, or within the name of a card, but not before a number.
    const which = turn === MULLIGAN ? "mulligan" : `turn\u00a0${turn}${after ? ` after ${after}` : ""}`;
    return `${which}\u00a0(${formatCostPct(cost).replace(" ", "\u00a0")})`;
  });
  return `${lethal}Your most expensive ${top.length === 1 ? "decision" : "decisions"}${soFar}: ${list.join(", ")}`;
}

/** The turns with a missed lethal, then those with the most expensive decisions, and the worst there is to say of each. 0 is the opening hand. */
export function costlyTurns({ mulligan, turns }: Pick<CaptureReview, "mulligan" | "turns">): Map<number, string> {
  const known = [...(mulligan ? [{ turn: MULLIGAN, cost: mulligan.cost }] : []), ...turns].sort((a, b) => b.cost - a.cost);
  const costly = new Map(turns.filter((t) => t.missed_lethal).map(({ turn }) => [turn, MISSED_LETHAL]));
  for (const { turn, cost } of mostExpensive(known)) if (!costly.has(turn)) costly.set(turn, formatCostPct(cost));
  return costly;
}

/** Decisions out of the game record, as they were when they had just been looked at. */
export function decisionsOf(review: CaptureReview): Decision[] {
  return review.turns.map((t) => ({
    turn: t.turn,
    startAt: t.at,
    after: t.after,
    hisSteps: t.human,
    botActions: t.bot,
    hisLuck: t.human_luck,
    botLuck: t.bot_luck,
    // Lines that part are played on, unless it is only by luck.
    same: t.deals === 0 && t.human_luck == null && t.bot_luck == null,
    cost: t.cost,
    error: t.error,
    deals: t.deals,
    missedLethal: t.missed_lethal ?? false,
    ms: 0,
  }));
}

/** Every turn has been looked at. Before `after` was recorded, what luck did still counted for the player. */
export function isWhole({ total, mulligan, turns }: CaptureReview): boolean {
  return mulligan != null && turns.every((t) => t.after !== undefined) && new Set(turns.map((t) => t.turn)).size === total;
}

/** Both lines of a decision in the game record, whose words are enough for that: no position has to be played. */
export function recordedLines({ human, bot, human_text, bot_text, human_luck, bot_luck }: ReviewedTurn): TwoLines {
  return compareDecision(lineInWords(human, human_text), lineInWords(bot, bot_text), { you: human_luck, better: bot_luck });
}

/** The turns that cost you something or in which you missed lethal, out of the game record. */
export function costlyRows(review: CaptureReview): TurnRow[] {
  const judged = { ...review, turns: review.turns.filter((t) => t.after !== undefined) };
  const turns = decisionsOf(judged).map((decision, i): TurnReview => ({ ...decision, ...recordedLines(judged.turns[i]!) }));
  return reviewTable(null, turns, true).rows.filter((row): row is TurnRow => "steps" in row && (row.missedLethal || playerPaidCost(row.loss)));
}

/** What the game record keeps of it, for whoever improves the bot. */
export function reviewRecord(
  mulligan: MulliganReview | null,
  turns: TurnReview[],
): Pick<CaptureReview, "better" | "mulligan" | "turns"> {
  const hand = mulligan?.cost == null ? null : { ...mulligan, turn: MULLIGAN, cost: mulligan.cost };
  const better = [...(hand ? [hand] : []), ...turns].filter(({ cost }) => playerBeatBot(cost)).map(({ turn }) => turn);
  return {
    better: [...new Set(better)],
    mulligan: hand && { at: hand.startAt, cost: hand.cost, human: hand.yours, bot: hand.bots },
    turns: turns.map((t) => ({
      turn: t.turn,
      at: t.startAt,
      after: t.after,
      cost: t.cost,
      error: t.error,
      deals: t.deals,
      missed_lethal: t.missedLethal,
      human: t.hisSteps,
      bot: t.botActions,
      human_luck: t.hisLuck,
      bot_luck: t.botLuck,
      human_text: t.you.map(moveText),
      bot_text: t.better.map(moveText),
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

/** Both lines as far as they are one decision, compared, and what followed. `luck`: the step of each that ends it. */
export function compareDecision(you: MoveLine[], better: MoveLine[], luck: { you: number | null; better: number | null }): TwoLines {
  const [yours, bots] = [cut(you, luck.you), cut(better, luck.better)];
  const judged = compareLines(yours.judged, bots.judged);
  return { you: [...judged.you, ...yours.later], better: [...judged.better, ...bots.later] };
}

function cut(line: MoveLine[], luck: number | null) {
  // A step that only picks a target belongs to the move before it.
  const last = luck == null ? line.length : line.filter((move) => move.key <= luck).length - 1;
  return {
    judged: line.slice(0, last + 1).map((move, i) => (i === last ? { ...move, luck: true } : move)),
    later: line.slice(last + 1).map((move) => ({ ...move, only: false, later: true })),
  };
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

/** Your costly turns, played again: which one is next, what it has come to this time, and what is remembered of it. */
import type { Decision } from "../../../src/review-driver.ts";
import { EVEN_COST, formatCostPct, mean, playerBeatBot, playerPaidCost } from "../../../src/review-values.ts";
import type { CostlyTurn } from "./history.ts";
import { gradeOf, type Grade } from "./ways.ts";

/** How a turn went the last time it was played again. `loss`: win chance lost to the bot, as in the match. */
export type Last = { at: number; loss: number; right: boolean };
/** By the keys of the costly turns. */
export type Practised = Record<string, Last>;

/** The decisions of one turn, in the match or this time: more than one if luck has spoken in it. They count together. */
export type Decisions = Array<Pick<Decision, "cost" | "missedLethal">>;

const lossOf = (turn: Decisions): number => turn.reduce((sum, { cost }) => sum + cost, 0);
const missedLethal = (turn: Decisions): boolean => turn.some((decision) => decision.missedLethal);

/** `right`: as good as the bot's turn, or better, and no lethal was missed. */
export function lastOf(turn: Decisions, at: number): Last {
  const loss = lossOf(turn);
  return { at, loss: Math.max(0, loss), right: !playerPaidCost(loss) && !missedLethal(turn) };
}

/** As in the review: "-4 %", "even", "+3 %". */
export const costText = (turn: Decisions): string => formatCostPct(lossOf(turn));

/** A mistake, a big one, or none. */
export function gradeTurn(turn: Decisions): Grade {
  if (lastOf(turn, 0).right) return "best";
  return missedLethal(turn) ? "bad" : gradeOf({ loss: lossOf(turn), error: 0 });
}

const percent = (loss: number): string => `${Math.round(100 * Math.abs(loss))} %`;

/** `won`: the match is over with this turn. */
export function verdict(turn: Decisions, won: boolean): string {
  const loss = lossOf(turn);
  const costs = playerPaidCost(loss) ? `That costs ${percent(loss)} win chance.` : "";
  if (missedLethal(turn)) return `You missed lethal. ${costs}`.trim();
  if (costs) return costs;
  if (won) return "That wins the match.";
  return playerBeatBot(loss) ? `Better than the bot’s turn, by ${percent(loss)}.` : "As good as the bot’s turn.";
}

/** What there was to say of it in the match. */
export function inTheMatch(turn: Decisions): string {
  const cost = `cost you ${percent(lossOf(turn))}`;
  if (!missedLethal(turn)) return `In the match it ${cost}.`;
  return `In the match you missed lethal${playerPaidCost(lossOf(turn)) ? `, which ${cost}` : ""}.`;
}

/** Every so many turns there is one that went wrong the last time. */
const AGAIN = 3;
/** So many others come between a turn and the same once more. */
const APART = 5;
/** A missed lethal is worth a look whatever it cost. */
const LETHAL = 0.1;

/**
 * The next turn to be dealt. Those that have not been played again come first, one that cost twice as much twice as often. Every
 * third one is one that went wrong the last time, the one that waits the longest. What went right comes again when there is
 * nothing else. `dealt`: the turns of this sitting. Null: there are none.
 */
export function nextTurn(turns: CostlyTurn[], known: Practised, dealt: string[], random: () => number): CostlyTurn | null {
  const lately = dealt.slice(-APART);
  const ready = turns.filter(({ key }) => !lately.includes(key));
  if (ready.length === 0) return [...turns].sort((a, b) => dealt.lastIndexOf(a.key) - dealt.lastIndexOf(b.key))[0] ?? null;
  const before = ready.filter(({ key }) => known[key]).sort((a, b) => known[a.key]!.at - known[b.key]!.at);
  const wrong = before.find(({ key }) => !known[key]!.right);
  const fresh = ready.filter(({ key }) => !known[key]);
  if (fresh.length === 0) return wrong ?? before[0]!;
  return wrong && dealt.length % AGAIN === AGAIN - 1 ? wrong : anyOf(fresh, random);
}

function anyOf(turns: CostlyTurn[], random: () => number): CostlyTurn {
  const weights = turns.map(({ row }) => Math.max(row.loss, row.missedLethal ? LETHAL : EVEN_COST));
  let left = random() * weights.reduce((a, b) => a + b, 0);
  return turns.find((_, i) => (left -= weights[i]!) < 0) ?? turns.at(-1)!;
}

/** "5 turns, 3 as good as the bot’s. In the match they cost you 18 % each, now 4 %." `then`: in the match. Nothing for none. */
export function scoreText(played: Array<{ then: Decisions; now: Decisions }>): string {
  if (played.length === 0) return "";
  const cost = (turns: Decisions[]) => percent(mean(turns.map((turn) => lastOf(turn, 0).loss)));
  const [then, now] = [cost(played.map((turn) => turn.then)), cost(played.map((turn) => turn.now))];
  const right = played.filter((turn) => lastOf(turn.now, 0).right).length;
  const [turns, cost1] = played.length === 1 ? ["1 turn", `it cost you ${then}`] : [`${played.length} turns`, `they cost you ${then} each`];
  return `${turns}, ${right} as good as the bot’s. In the match ${cost1}, now ${now}.`;
}

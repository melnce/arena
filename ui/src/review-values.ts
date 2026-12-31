/** What a decision cost in win chance, and how the review says it. */

/** The bot's points: 60 for a game as good as won, -60 for one as good as lost. */
export const SCORE_TO_P = 120;
export const EVEN_COST = 0.02;

export function mean(xs: number[]): number {
  if (xs.length === 0) return 0;
  let s = 0;
  for (const x of xs) s += x;
  return s / xs.length;
}

function squares(xs: number[]): number {
  const m = mean(xs);
  return xs.reduce((sum, x) => sum + (x - m) ** 2, 0);
}

export function standardError(xs: number[]): number {
  return xs.length < 2 ? 0 : Math.sqrt(squares(xs) / (xs.length - 1) / xs.length);
}

export function winChance(score: number): number {
  return Math.min(1, Math.max(0, 0.5 + score / SCORE_TO_P));
}

/** `p(the bot's) - p(his)`. */
export function turnCost(botScore: number, hisScore: number): number {
  return winChance(botScore) - winChance(hisScore);
}

/** One deal played on to the end, as win chances. Means, if it was played on in several games. */
export type PlayedOn = {
  /** What the bot's networks say after four half-turns. */
  word: number;
  /** Who won in the end: 1 or 0, or their word if nobody has after forty half-turns. */
  result: number;
};

/** The engine sends both in one number (`pack_end` in `engine/src/policy/roundend.rs`). */
export function unpackPlayedOn(packed: number): PlayedOn {
  const tag = Math.round(packed / 400);
  return { word: winChance(packed - 400 * tag), result: winChance(tag >= 2 ? tag - 62 : 60 * tag) };
}

/**
 * How much better `a` is than `b`, both played on in the same deals, and how far off that may be (standard error).
 * The words have little noise but miss part of what decides a game, the results miss nothing but are noisy: each
 * counts for as much as it is sure, as when the bot itself chooses between two lines (`end_gap`, same file). With
 * several `games` in each deal both have less noise, but the words miss as much as before.
 */
export function lead(a: PlayedOn[], b: PlayedOn[], games = 1): { by: number; error: number } {
  const word = spread(a.map((deal, i) => deal.word - b[i]!.word), 0.15 / Math.sqrt(games));
  const result = spread(a.map((deal, i) => deal.result - b[i]!.result), 0.42 / Math.sqrt(games));
  const wordCounts = 1 / (word.variance * (games * 0.2 ** 2 + 1 / a.length));
  const resultCounts = a.length / result.variance;
  const all = wordCounts + resultCounts;
  return { by: (wordCounts * word.mean + resultCounts * result.mean) / all, error: Math.sqrt(1 / all) };
}

/** A few deals alone say little about how much they differ: the `usual` difference counts as four more of them. */
function spread(xs: number[], usual: number): { mean: number; variance: number } {
  return { mean: mean(xs), variance: (4 * usual ** 2 + squares(xs)) / (3 + xs.length) };
}

/** Less than 2 %, or not to be told from nothing: less than two standard errors. */
export function isEven(cost: number, error: number): boolean {
  return Math.abs(cost) < Math.max(EVEN_COST, 2 * error);
}

/**
 * What is said of a cost: nothing if it is even, else one standard error less than it looks. The deals go on until it
 * is clear, which comes sooner when they happen to make it look large. 643 decisions judged again in fresh deals: what
 * had been shown was too large by about that much, the small ones as well as the large ones.
 */
export function careful(cost: number, error: number): number {
  const sure = Math.sign(cost) * (Math.abs(cost) - error);
  return isEven(cost, error) || isEven(sure, 0) ? 0 : sure;
}

export function formatCostLabel(cost: number, missedLethal = false): { cost: string; note?: string } {
  const costText = formatCostPct(cost);
  if (missedLethal) return { cost: costText, note: MISSED_LETHAL };
  if (playerBeatBot(cost)) return { cost: costText, note: "better than the bot" };
  return { cost: costText };
}

/** Said of it whatever it cost: a match that is not over can still be lost. */
export const MISSED_LETHAL = "missed lethal";

/** Display string for a signed win-chance delta already in [−1, 1]. */
export function formatCostPct(cost: number): string {
  if (isEven(cost, 0)) return "even";
  const pct = Math.round(cost * 100);
  if (pct === 0) return "even";
  if (pct <= -1) return `+${-pct} %`;
  return `-${pct} %`;
}

export function playerBeatBot(cost: number): boolean {
  return cost <= -EVEN_COST && Math.round(cost * 100) <= -1;
}

/** True when the displayed cost is a player loss of at least 2 % (`-N %`). */
export function playerPaidCost(cost: number): boolean {
  return formatCostPct(cost).startsWith("-");
}

/** The first decision of a turn has a row in the list, a later one only if there was something in it. */
export function hasRow({ after, cost, missedLethal }: { after: number | null; cost: number; missedLethal?: boolean }): boolean {
  return after == null || missedLethal === true || formatCostPct(cost) !== "even";
}

/** The `n` that cost the player most, in the order they were made. */
export function mostExpensive<T extends { cost: number }>(rows: T[], n = 3): T[] {
  const top = rows.filter((r) => playerPaidCost(r.cost)).sort((a, b) => b.cost - a.cost).slice(0, n);
  return rows.filter((r) => top.includes(r));
}

const COUNT_WORD = ["", "", "two", "three"] as const;

export function summaryLine(rows: { name: string; cost: number }[]): string {
  const top = mostExpensive(rows);
  if (top.length === 0) return "Every turn within 2 % of the bot's line.";
  const names = top.map((r) => r.name).join(", ");
  const costs = top.map((r) => formatCostPct(r.cost)).join(", ");
  if (top.length === 1) return `Your most expensive turn: ${names} (${costs})`;
  return `Your ${COUNT_WORD[top.length]} most expensive turns: ${names} (${costs})`;
}

/** Blend, win-chance, cost, and summary for post-game turn review. */

export const SCORE_TO_P = 120;
export const EVEN_COST = 0.02;
export const PAIRED_SE_STOP = 1.5;
export const ROUNDS_FIRST_BATCH = 8;
export const ROUNDS_NEXT_BATCH = 8;

export function clamp01(x: number): number {
  if (x < 0) return 0;
  if (x > 1) return 1;
  return x;
}

export function mean(xs: number[]): number {
  if (xs.length === 0) return 0;
  let s = 0;
  for (const x of xs) s += x;
  return s / xs.length;
}

export function sampleSd(xs: number[]): number {
  const n = xs.length;
  if (n < 2) return 0;
  const m = mean(xs);
  let v = 0;
  for (const x of xs) {
    const d = x - m;
    v += d * d;
  }
  return Math.sqrt(v / (n - 1));
}

export function standardError(xs: number[]): number {
  if (xs.length === 0) return 0;
  return sampleSd(xs) / Math.sqrt(xs.length);
}

/** `c = share[phase] * n / (n + roundn0)` as in `rounds`. */
export function blendC(share: number, n: number, n0: number): number {
  if (n <= 0) return 0;
  return (share * n) / (n + n0);
}

export function blendScore(look: number, cont: number, c: number): number {
  return (1 - c) * look + c * cont;
}

export function winChance(score: number): number {
  return clamp01(0.5 + score / SCORE_TO_P);
}

/** `p(bot's end) - p(his end)`. */
export function turnCost(botScore: number, hisScore: number): number {
  return winChance(botScore) - winChance(hisScore);
}

export function formatCostLabel(cost: number): { cost: string; note?: string } {
  const costText = formatCostPct(cost);
  if (playerBeatBot(cost)) return { cost: costText, note: "better than the bot" };
  return { cost: costText };
}

/** Display string for a signed win-chance delta already in [−1, 1]. */
export function formatCostPct(cost: number): string {
  if (Math.abs(cost) < EVEN_COST) return "even";
  const pct = Math.round(cost * 100);
  if (pct === 0) return "even";
  if (pct <= -1) return `+${-pct} %`;
  return `-${pct} %`;
}

export function playerBeatBot(cost: number): boolean {
  return cost <= -EVEN_COST && Math.round(cost * 100) <= -1;
}

export type RankedTurn = { turn: number; cost: number };

/** True when the displayed cost is a player loss of at least 2 % (`-N %`). */
export function playerPaidCost(cost: number): boolean {
  return formatCostPct(cost).startsWith("-");
}

const COUNT_WORD = ["", "", "two", "three"] as const;

/** Up to `n` largest player-paid costs, original order of those turns. */
export function mostExpensiveTurns(rows: RankedTurn[], n = 3): RankedTurn[] {
  const ranked = rows
    .map((r, i) => ({ ...r, i }))
    .filter((r) => playerPaidCost(r.cost))
    .sort((a, b) => b.cost - a.cost || a.turn - b.turn || a.i - b.i);
  return ranked.slice(0, n).sort((a, b) => a.i - b.i);
}

export function summaryLine(rows: RankedTurn[]): string {
  const top = mostExpensiveTurns(rows, 3);
  if (top.length === 0) return "Every turn within 2 % of the bot's line.";
  const turns = top.map((r) => String(r.turn)).join(", ");
  const costs = top.map((r) => formatCostPct(r.cost)).join(", ");
  if (top.length === 1) return `Your most expensive turn: ${turns} (${costs})`;
  const most = COUNT_WORD[top.length] ?? String(top.length);
  return `Your ${most} most expensive turns: ${turns} (${costs})`;
}

export function nextRoundsBatch(have: number, roundw: number): number {
  if (have >= roundw) return 0;
  const size = have === 0 ? ROUNDS_FIRST_BATCH : ROUNDS_NEXT_BATCH;
  return Math.min(size, roundw - have);
}

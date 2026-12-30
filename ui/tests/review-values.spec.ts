import { expect, test } from "@playwright/test";
import {
  careful,
  formatCostLabel,
  formatCostPct,
  hasRow,
  isEven,
  lead,
  mean,
  mostExpensive,
  playerBeatBot,
  playerPaidCost,
  summaryLine,
  turnCost,
  unpackPlayedOn,
  winChance,
  type PlayedOn,
} from "../src/review-values.ts";

test("win chance and cost labels", () => {
  expect(winChance(0)).toBe(0.5);
  expect(winChance(120)).toBe(1);
  expect(winChance(-120)).toBe(0);
  expect(winChance(60)).toBeCloseTo(1, 5);
  expect(turnCost(0, 14.4)).toBeCloseTo(-0.12, 8);
  expect(formatCostPct(0.12)).toBe("-12 %");
  expect(formatCostPct(-0.12)).toBe("+12 %");
  expect(formatCostPct(0.01)).toBe("even");
  expect(formatCostPct(-0.019)).toBe("even");
  expect(formatCostPct(-0.03)).toBe("+3 %");
  expect(playerBeatBot(-0.03)).toBe(true);
  expect(playerBeatBot(0.12)).toBe(false);
  expect(formatCostLabel(-0.03).note).toBe("better than the bot");
  expect(formatCostLabel(0.12).note).toBeUndefined();
  // Not to be told from nothing: even, however large it looks.
  expect([isEven(0.05, 0.03), isEven(-0.05, 0.03), isEven(0.07, 0.03), isEven(0.019, 0), isEven(0.021, 0)]).toEqual([
    true, true, false, true, false,
  ]);
  // What is clear is still said with one error less, for him and against him, and not at all if that is under 2 %.
  const said = [careful(0.23, 0.05), careful(-0.23, 0.05), careful(0.09, 0.05), careful(0.03, 0.014)];
  expect(said.map((cost) => Math.round(1000 * cost) / 1000)).toEqual([0.18, -0.18, 0, 0]);
});

test("a deal played on to the end comes in one number", () => {
  // `pack_end`: the word (60 is as good as won, a game won before that is 80) and 400 times who won.
  const read = (word: number, tag: number) => {
    const deal = unpackPlayedOn(word + 400 * tag);
    return [deal.word, deal.result].map((x) => Math.round(1000 * x) / 1000);
  };
  expect(read(80, 1)).toEqual([1, 1]);
  expect(read(-80, -1)).toEqual([0, 0]);
  expect(read(12, -1)).toEqual([0.6, 0]);
  expect(read(-12, 0)).toEqual([0.4, 0.5]);
  // Nobody has won after forty half-turns: the tag holds the word at that point, 62 above it.
  expect(read(12, 62 + 30)).toEqual([0.6, 0.75]);
  expect(read(-80, 62 - 60)).toEqual([0, 0]);
});

test("the lead of one line over another: words when there are few deals, results when there are many", () => {
  /** `n` deals in which `a` is ahead by `word` at first sight, and wins `more` of them. */
  const play = (n: number, word: number, more: number) => {
    const deals = Array.from({ length: n }, (_, i) => i);
    const noise = (i: number) => (i % 2 ? 0.2 : -0.2);
    return lead(
      deals.map((i) => ({ word: 0.4 + word + noise(i), result: i % 10 < 4 + 10 * more ? 1 : 0 })),
      deals.map((i) => ({ word: 0.4, result: (i + 3) % 10 < 4 ? 1 : 0 })),
    );
  };
  // They agree, and with more deals that is surer.
  const agreed = [10, 40, 160, 640, 2560].map((n) => play(n, 0.1, 0.1));
  for (const { by } of agreed) expect(by).toBeCloseTo(0.1, 5);
  const errors = agreed.map(({ error }) => error);
  expect(errors).toEqual([...errors].sort((a, b) => b - a));
  expect(errors[0]).toBeGreaterThan(0.05);
  expect(errors[4]).toBeLessThan(0.02);
  // The word promises 10 %, and nothing comes of it.
  const promises = [40, 160, 640, 2560].map((n) => play(n, 0.1, 0).by);
  expect(promises).toEqual([...promises].sort((a, b) => b - a));
  expect(promises[0]).toBeGreaterThan(0.05);
  expect(promises[3]).toBeLessThan(0.02);
  // The same line twice is even, and that is known at once.
  const same = Array.from({ length: 64 }, (_, i) => ({ word: 0.5, result: i % 2 }));
  expect(lead(same, same)).toEqual({ by: 0, error: expect.any(Number) });
  expect(lead(same, same).error).toBeLessThan(0.0125);
});

test("the lead does not depend on how many deals the same games are put into", () => {
  let seed = 7;
  const random = () => (seed = (seed * 48271) % 2147483647) / 2147483647;
  const play = (chance: number) =>
    Array.from({ length: 1024 }, () => ({ word: chance + 0.3 * (random() - 0.5), result: random() < chance ? 1 : 0 }));
  const inDeals = (games: PlayedOn[]) =>
    Array.from({ length: games.length / 16 }, (_, n) => {
      const deal = games.slice(16 * n, 16 * n + 16);
      return { word: mean(deal.map((game) => game.word)), result: mean(deal.map((game) => game.result)) };
    });
  const [a, b] = [play(0.6), play(0.5)];
  const [one, sixteen] = [lead(a, b), lead(inDeals(a), inDeals(b), 16)];
  expect(sixteen.by).toBeCloseTo(one.by, 2);
  expect(sixteen.error / one.error).toBeGreaterThan(0.8);
  expect(sixteen.error / one.error).toBeLessThan(1.25);
});

test("summary names the three largest costs in original order", () => {
  const rows = [
    { name: "8", cost: 0.12 },
    { name: "5", cost: 0.005 },
    { name: "6", cost: 0.07 },
    { name: "9 after Fairy", cost: 0.04 },
    { name: "2", cost: 0.03 },
    { name: "3", cost: -0.03 },
  ];
  expect(playerPaidCost(0.12)).toBe(true);
  expect(playerPaidCost(0.005)).toBe(false);
  expect(playerPaidCost(-0.03)).toBe(false);
  expect(mostExpensive(rows).map((r) => r.name)).toEqual(["8", "6", "9 after Fairy"]);
  expect(summaryLine(rows)).toBe("Your three most expensive turns: 8, 6, 9 after Fairy (-12 %, -7 %, -4 %)");
  expect(summaryLine([rows[1]!, rows[0]!])).toBe("Your most expensive turn: 8 (-12 %)");
  expect(summaryLine([rows[0]!, rows[2]!, rows[5]!])).toBe("Your two most expensive turns: 8, 6 (-12 %, -7 %)");
});

test("even and better-than-bot turns are in no summary, and a later decision without a cost has no row", () => {
  expect(summaryLine([])).toBe("Every turn within 2 % of the bot's line.");
  const rows = [
    { name: "2", cost: 0.01, after: null },
    { name: "4", cost: -0.05, after: null },
    { name: "4 after Fairy", cost: 0.01, after: 31 },
    { name: "7", cost: 0, after: null },
    { name: "7 after Fairy", cost: -0.03, after: 55 },
  ];
  expect(summaryLine(rows)).toBe("Every turn within 2 % of the bot's line.");
  expect(mostExpensive(rows)).toEqual([]);
  expect(rows.filter(hasRow).map((r) => r.name)).toEqual(["2", "4", "7", "7 after Fairy"]);
});

import { expect, test } from "@playwright/test";
import {
  formatCostLabel,
  formatCostPct,
  mostExpensiveTurns,
  nextRoundsBatch,
  playerBeatBot,
  playerPaidCost,
  summaryLine,
  turnCost,
  winChance,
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
});

test("summary names the three largest costs in original order", () => {
  const rows = [
    { turn: 8, cost: 0.12 },
    { turn: 5, cost: 0.005 },
    { turn: 6, cost: 0.07 },
    { turn: 9, cost: 0.04 },
    { turn: 3, cost: -0.03 },
  ];
  expect(playerPaidCost(0.12)).toBe(true);
  expect(playerPaidCost(0.005)).toBe(false);
  expect(playerPaidCost(-0.03)).toBe(false);
  const top = mostExpensiveTurns(rows, 3);
  expect(top.map((r) => r.turn)).toEqual([8, 6, 9]);
  expect(summaryLine(rows)).toBe("Your three most expensive turns: 8, 6, 9 (-12 %, -7 %, -4 %)");
  expect(nextRoundsBatch(0, 64)).toBe(8);
  expect(nextRoundsBatch(8, 64)).toBe(8);
  expect(nextRoundsBatch(60, 64)).toBe(4);
  expect(nextRoundsBatch(0, 192)).toBe(8);
  expect(nextRoundsBatch(188, 192)).toBe(4);
  expect(nextRoundsBatch(0, 256)).toBe(8);
  expect(nextRoundsBatch(252, 256)).toBe(4);
});

test("summary and marks skip even and better-than-bot turns", () => {
  expect(summaryLine([])).toBe("Every turn within 2 % of the bot's line.");
  expect(
    summaryLine([
      { turn: 2, cost: 0.01 },
      { turn: 4, cost: -0.05 },
      { turn: 7, cost: 0 },
    ]),
  ).toBe("Every turn within 2 % of the bot's line.");
  expect(mostExpensiveTurns([{ turn: 4, cost: -0.05 }, { turn: 2, cost: 0.01 }])).toEqual([]);

  const one = [
    { turn: 1, cost: 0.005 },
    { turn: 8, cost: 0.12 },
    { turn: 3, cost: -0.03 },
  ];
  expect(mostExpensiveTurns(one).map((r) => r.turn)).toEqual([8]);
  expect(summaryLine(one)).toBe("Your most expensive turn: 8 (-12 %)");

  const two = [
    { turn: 8, cost: 0.12 },
    { turn: 5, cost: 0.019 },
    { turn: 6, cost: 0.07 },
    { turn: 3, cost: -0.04 },
  ];
  expect(mostExpensiveTurns(two).map((r) => r.turn)).toEqual([8, 6]);
  expect(summaryLine(two)).toBe("Your two most expensive turns: 8, 6 (-12 %, -7 %)");
});

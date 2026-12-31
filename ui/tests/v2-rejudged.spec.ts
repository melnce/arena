/** Reviews made by the judge of before 31 December 2026 say what the present one found. */
import { readFileSync } from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { expect, test, type Page } from "@playwright/test";
import type { GameCapture } from "../src/captures.ts";
import { isEven } from "../src/review-values.ts";
import { keyOf } from "../v2/src/model/history.ts";
import { judgedAgain, type Rejudged } from "../v2/src/model/rejudged.ts";
import { openTable } from "./v2-helpers.ts";
import { inRecord, openHistory, played, putAway, record, reviewed } from "./v2-records.ts";

const table = JSON.parse(readFileSync(path.resolve(path.dirname(fileURLToPath(import.meta.url)), "../public/rejudged.json"), "utf8")) as Rejudged;
const button = (page: Page, name: string) => page.getByRole("button", { name, exact: true });
const costs = (by: Record<number, number>) => (turn: number) => ({ cost: by[turn] ?? 0 });
const startOf = ({ review }: GameCapture, turn: number) => String(review!.turns.find((t) => t.turn === turn)!.at);

test("only a decision that still has the old cost gets the new one", () => {
  const match = reviewed(record(played(5), 1), costs({ 3: 0.3, 5: -0.2, 7: 0.1 }));
  const [third, fifth, seventh] = [3, 5, 7].map((turn) => startOf(match, turn)) as [string, string, string];
  const again = judgedAgain(match, { [keyOf(match)]: { [third]: [0.3, 0, 0.04, 32], [fifth]: [-0.2, -0.05, 0.02, 128], [seventh]: [0.2, 0.15, 0.01, 64] } });
  const said = Object.fromEntries(again.review!.turns.map(({ turn, cost, error, deals }) => [turn, [cost, error, deals]]));
  expect(said).toMatchObject({ 3: [0, 0.04, 32], 5: [-0.05, 0.02, 128], 7: [0.1, 0.005, 64] });
  // Nothing else of the match has changed, and it has not been changed in place.
  const without = (m: GameCapture) => ({ ...m, review: { ...m.review!, turns: m.review!.turns.map(({ cost: _, error: __, deals: ___, ...turn }) => turn) } });
  expect(without(again)).toEqual(without(match));
  expect(match.review!.turns.find((t) => t.turn === 3)!.cost).toBe(0.3);
  // Once is enough, and a match that is not in the table stays as it is.
  expect(judgedAgain(again, { [keyOf(match)]: { [third]: [0.3, 0.2, 0.04, 32] } })).toEqual(again);
  expect(judgedAgain(match, {})).toBe(match);
});

test("the table holds what a review can say", () => {
  const all = Object.entries(table).flatMap(([key, turns]) => Object.entries(turns).map(([at, said]) => ({ key, at, said })));
  expect(all.length).toBeGreaterThan(300);
  for (const { key, at, said } of all) {
    const [was, cost, error, deals] = said;
    const which = `${key} at ${at}: ${said}`;
    expect(key, which).toMatch(/^\d+-[0-9a-f]{8}-[0-9a-z]+$/);
    expect(isEven(was, 0), which).toBe(false);
    expect(cost === 0 || !isEven(cost, 0), which).toBe(true);
    expect(Math.abs(cost) < 1 && error > 0 && error < 0.15 && Number.isInteger(Math.log2(deals)), which).toBe(true);
  }
});

test.describe("on a tablet", () => {
  test.use({ viewport: { width: 1180, height: 820 }, hasTouch: true, timezoneId: "Europe/Zurich" });

  test("the match history, the costly turns and the review say the new numbers", async ({ page }) => {
    const errors = await openTable(page);
    const old = reviewed(record(played(5), 1), costs({ 3: 0.3, 5: 0.2, 7: -0.23 }));
    const found = { [startOf(old, 3)]: [0.3, 0, 0.04, 32], [startOf(old, 5)]: [0.2, 0.11, 0.02, 64], [startOf(old, 7)]: [-0.23, -0.06, 0.02, 64] };
    await page.route("**/rejudged.json", (route) => route.fulfill({ json: { [keyOf(old)]: found } }));
    await putAway(page, [old]);
    await openHistory(page, 1);
    await expect(page.locator(".past-costly")).toHaveText("Turn 5: -11 %");
    await page.getByRole("tab", { name: "Costly turns" }).click();
    await expect(page.locator(".costly-loss")).toHaveText(["-11 %"]);
    await page.getByRole("tab", { name: "Match history" }).click();
    await page.locator(".past").click();
    await button(page, "Review my turns").click();
    const rows = page.locator(".review tbody tr");
    await expect(rows.filter({ hasText: "Turn 5" })).toContainText("-11 %");
    await expect(rows.filter({ hasText: "Turn 7" })).toContainText("+6 %");
    await expect(rows.filter({ hasText: "Turn 3" })).toContainText("even");
    // It was sent up as it was, and that is no reason to send it again.
    expect((await inRecord(page)).map(({ uploaded }) => uploaded)).toEqual([true]);
    expect(errors).toEqual([]);
  });

  test("without the table the reviews say what they have always said", async ({ page }) => {
    await openTable(page);
    const old = reviewed(record(played(5), 1), costs({ 5: 0.2 }));
    await page.route("**/rejudged.json", (route) => route.abort());
    await putAway(page, [old]);
    await openHistory(page, 1);
    await expect(page.locator(".past-costly")).toHaveText("Turn 5: -20 %");
  });
});

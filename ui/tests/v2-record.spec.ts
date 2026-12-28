/** The game record on the `captures` branch: a match against the bot goes there, and its review after it. */
import { expect, test, type Page } from "@playwright/test";
import type { CaptureReview, GameCapture } from "../src/captures.ts";
import { LATEST } from "../src/patches.ts";
import { hasRow } from "../src/review-values.ts";
import { openTable, startMatch } from "./v2-helpers.ts";

const button = (page: Page, name: string) => page.getByRole("button", { name, exact: true });

/** Your side is played by the quick bot too. */
async function playOut(page: Page): Promise<void> {
  await page.evaluate(async () => {
    const { match, act, botAction, full, actions } = window.__arena2!;
    while (full()!.phase !== "terminal") {
      if (match.humanMayAct) act(botAction("h0", String(actions().length)));
      else await new Promise((go) => setTimeout(go, 5));
    }
  });
}

const progress = (page: Page) => page.locator(".review-progress");
const turnsIn = (review: CaptureReview) => new Set(review.turns.map(({ turn }) => turn)).size;

/** Reads what this browser has stored of its only match, after changing it if asked to. */
const stored = (page: Page, otherEnding = false) =>
  page.evaluate(async (otherEnding) => {
    const done = <T>(r: IDBRequest<T>) => new Promise<T>((go, no) => ((r.onsuccess = () => go(r.result)), (r.onerror = () => no(r.error))));
    const db = await done(indexedDB.open("arena-captures"));
    const records = db.transaction("captures", "readwrite").objectStore("captures");
    const [record] = (await done(records.getAll())) as { uploaded: boolean; capture: GameCapture }[];
    if (otherEnding) {
      record!.capture.actions.splice(-1, 1, { end_turn: { player: "a" } });
      delete record!.capture.review;
      await done(records.put(record));
    }
    db.close();
    return record!;
  }, otherEnding);

test("the review follows its match into the game record, also what there is of it when it is closed", async ({ page }) => {
  test.setTimeout(240_000);
  await page.addInitScript(() => localStorage.setItem("svwb.captureKey", "test-key"));
  const sent: GameCapture[] = [];
  let letGo = () => {};
  const slowNetwork = new Promise<void>((go) => (letGo = go));
  await page.route("**/api/capture", async (route) => {
    sent.push(route.request().postDataJSON() as GameCapture);
    if (sent.length === 1) await slowNetwork;
    await route.fulfill({ status: 200, body: "{}" });
  });
  const errors = await openTable(page);
  await startMatch(page, { deckA: "wgp-sword-pirate", deckB: "wgp-forest-combo", seed: "7", mode: "vs-bot" });
  await playOut(page);
  await expect.poll(() => sent.length).toBe(1);
  expect(sent[0]).toMatchObject({ final: true, patch: LATEST.day });
  expect(sent[0]!.review).toBeUndefined();

  // Closed after two turns, with the match itself still on its way.
  await page.evaluate(() => window.__arena2!.quickReviews());
  await button(page, "Review my turns").click();
  await expect(progress(page)).toHaveText(/^Looking at turn [3-9]/, { timeout: 120_000 });
  await button(page, "Close").click();
  expect(sent.length).toBe(1);
  letGo();
  await expect.poll(() => sent.length).toBe(2);
  const { review: begun, ...match } = sent[1]!;
  expect(match).toEqual(sent[0]);
  expect(turnsIn(begun!)).toBeGreaterThanOrEqual(2);
  expect(turnsIn(begun!)).toBeLessThan(begun!.total);

  // Opened again and left alone, it goes up once more, whole.
  await button(page, "Review my turns").click();
  await expect(progress(page)).toHaveText(/^(\d+) of \1 turns$/, { timeout: 120_000 });
  await expect.poll(() => sent.length).toBe(3);
  const review = sent[2]!.review!;
  expect(turnsIn(review)).toBe(review.total);
  expect(review.mulligan).toMatchObject({ human: expect.any(Array), bot: expect.any(Array) });
  const played = sent[0]!.actions;
  for (const { at, human } of review.turns) expect(played.slice(at, at + human.length)).toEqual(human);
  // A turn begins with a decision of its own, and another follows wherever luck had a part in it.
  review.turns.forEach(({ turn, at, after }, i) => {
    const before = review.turns[i - 1];
    if (after == null) expect(before?.turn).not.toBe(turn);
    else expect([turn, at, after]).toEqual([before!.turn, after + 1, before!.at + before!.human_luck!]);
  });
  expect(review.turns.some(({ after }) => after != null)).toBe(true);

  // It says what the list on the screen says.
  const rows = await page.locator(".review tbody tr").evaluateAll((rows) =>
    rows.map((r) => ({
      turn: Number(r.children[0]!.textContent!.replace("Mulligan", "0").match(/\d+/)![0]),
      better: r.children[1]!.textContent!.includes("better than the bot"),
      told: [r.children[2]!, r.children[3]!].map((cell) =>
        [...cell.querySelectorAll(".move")].map((m) => [m.querySelector("b")!.textContent, ...[...m.querySelectorAll(".card-name")].map((n) => n.textContent)]),
      ),
    })),
  );
  expect(review.better).toEqual([...new Set(rows.filter((r) => r.better).map((r) => r.turn))]);
  const listed = review.turns.filter(hasRow);
  expect(rows.slice(1).map((r) => r.turn)).toEqual(listed.map((t) => t.turn));
  for (const [i, { told }] of rows.slice(1).entries()) {
    const { human_text, bot_text } = listed[i]!;
    for (const [i, texts] of [human_text, bot_text].entries()) {
      if (told[i]!.length === 0) continue; // "The same as the bot"
      expect(texts.length).toBe(told[i]!.length);
      texts.forEach((text, k) => told[i]![k]!.forEach((name) => expect(text).toContain(name)));
    }
  }

  // Looked at again, there is nothing new to send.
  await button(page, "Close").click();
  await expect.poll(async () => (await stored(page)).uploaded).toBe(true);
  expect(sent.length).toBe(3);

  // The record may hold the match with another ending, played before some moves were taken back. This is not its review.
  await stored(page, true);
  await button(page, "Review my turns").click();
  await expect(progress(page)).toHaveText(/^(\d+) of \1 turns$/);
  await button(page, "Close").click();
  await page.waitForTimeout(500);
  expect((await stored(page)).capture.review).toBeUndefined();
  expect(sent.length).toBe(3);
  expect(errors).toEqual([]);
});

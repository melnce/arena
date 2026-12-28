/** The site is updated while a match is on the table: the files of the version that is open are gone, and it goes on. */
import { expect, test, type Page } from "@playwright/test";
import type { GameCapture } from "../src/captures.ts";
import { QUICK_REVIEW } from "../src/review-spec.ts";
import { openTable, playOut, startMatch } from "./v2-helpers.ts";

const DECKS = { deckA: "wgp-sword-pirate", deckB: "wgp-forest-combo", mode: "vs-bot" } as const;

/** What a build names by its content is not found any more. Returns what is still asked for. */
async function updateSite(page: Page): Promise<string[]> {
  const missed: string[] = [];
  await page.route("**/assets/**", (route) => {
    missed.push(route.request().url());
    return route.fulfill({ status: 404, body: "NOT_FOUND" });
  });
  return missed;
}

/** Who thought for the bot in the match that is in the record, and what went wrong. Nothing until it is in there. */
const thinkers = (page: Page) =>
  page.evaluate(async () => {
    const done = <T>(r: IDBRequest<T>) => new Promise<T>((go, no) => ((r.onsuccess = () => go(r.result)), (r.onerror = () => no(r.error))));
    const db = await done(indexedDB.open("arena-captures"));
    const [record] = (await done(db.transaction("captures").objectStore("captures").getAll())) as { capture: GameCapture }[];
    db.close();
    const [_openingHand, ...turns] = record?.capture.bot_meta ?? []; // The page itself always chooses that one.
    return [...new Set(turns.map(({ backend, error }) => (error ? `${backend}: ${error}` : backend)))].sort();
  });

async function reviewToTheEnd(page: Page): Promise<void> {
  await page.evaluate(() => window.__arena2!.quickReviews());
  await page.getByRole("button", { name: "Review my turns", exact: true }).click();
  await expect(page.locator(".review-progress")).toHaveText(/^(\d+) of \1 turns$/, { timeout: 90_000 });
}

test("the bot plays on and the review runs to its end, without a file from the site", async ({ page }) => {
  test.setTimeout(180_000);
  const errors = await openTable(page);
  const missed = await updateSite(page);
  await startMatch(page, { ...DECKS, seed: "7" });
  await page.waitForTimeout(500); // A look at the opening hand: by then a worker without its files has failed.
  await playOut(page, "random");
  await expect.poll(() => thinkers(page)).toEqual(["worker"]);
  await reviewToTheEnd(page);
  expect(missed).toEqual([]);
  expect(errors).toEqual([]);
});

declare global {
  interface Window {
    /** `failing`: so many of the next workers fail as they start. `ending`: the newest one ends once it has the match. */
    workers: { started: number; failing: number; failed: number; ending: boolean };
  }
}

test("nobody waits for a worker that is lost: another one takes its place", async ({ page }) => {
  test.setTimeout(180_000);
  await page.addInitScript(() => {
    localStorage.setItem("svwb.botCores", "2");
    const workers = (window.workers = { started: 0, failing: 2, failed: 0, ending: false });
    const Real = Worker;
    window.Worker = class extends Real {
      nth = ++workers.started;
      lost = false;
      constructor(url: string | URL, options?: WorkerOptions) {
        super(workers.failing-- > 0 ? "data:text/javascript,throw 'no worker'" : url, options);
        this.addEventListener("error", () => {
          this.lost = true;
          workers.failed++;
        });
        this.addEventListener("message", ({ data }) => {
          if (data.type !== "prepared" || !workers.ending || this.nth !== workers.started) return;
          setTimeout(() => (super.terminate(), this.dispatchEvent(new Event("error"))));
        });
      }
      /** Once the bot has given up on the one that is left as well, the next ones live. */
      override terminate(): void {
        if (!this.lost) workers.ending = false;
        super.terminate();
      }
    };
  });
  await openTable(page);

  // Both of them have failed before the bot needs them. Of the next two, one ends in the middle of a turn.
  await startMatch(page, { ...DECKS, seed: "7", policy: QUICK_REVIEW.spec });
  await page.waitForFunction(() => window.workers.failed === 2);
  await page.evaluate(() => (window.workers.ending = true));
  await playOut(page, "random");
  await expect.poll(() => thinkers(page)).toEqual(["worker", "worker-retry"]);

  // The review has one, which fails. The next one does all of it.
  const before = await page.evaluate(() => ((window.workers.failing = 1), window.workers.started));
  await reviewToTheEnd(page);
  expect(await page.evaluate(() => window.workers.started)).toBe(before + 2);
});

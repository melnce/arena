/**
 * The site is updated while the page is open. The files of its version are gone, but what is on the table goes on.
 * Between two matches the page becomes the new version (ui/v2/src/app/update.ts).
 */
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

/** The match that is in the record. */
const recorded = (page: Page) =>
  page.evaluate(async () => {
    const done = <T>(r: IDBRequest<T>) => new Promise<T>((go, no) => ((r.onsuccess = () => go(r.result)), (r.onerror = () => no(r.error))));
    const db = await done(indexedDB.open("arena-captures"));
    const [record] = (await done(db.transaction("captures").objectStore("captures").getAll())) as { capture: GameCapture }[];
    db.close();
    return record?.capture;
  });

/** Who thought for the bot in it, and what went wrong. Nothing until it is in there. */
async function thinkers(page: Page): Promise<string[]> {
  const [_openingHand, ...turns] = (await recorded(page))?.bot_meta ?? []; // The page itself always chooses that one.
  return [...new Set(turns.map(({ backend, error }) => (error ? `${backend}: ${error}` : backend)))].sort();
}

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

/** The same page as a new version of the site: only the script it starts with goes by another name. */
async function newVersion(page: Page) {
  const html = await (await page.request.get("/")).text();
  const old = /\/assets\/main-[\w-]+\.js/.exec(html)![0];
  const site = {
    old,
    next: "/assets/main-next.js",
    /** It is there. */
    out: true,
    /** How often the page has looked. */
    asked: 0,
    status: 200,
    /** There is no network. */
    down: false,
    /** Whoever opens the page gets the old version, for once. */
    late: false,
    answer: Promise.resolve(),
    /** From now on there is no answer, until the returned function is called. */
    hold(): () => void {
      let go = () => {};
      site.answer = new Promise((done) => (go = done));
      return go;
    },
  };
  await page.route(({ pathname }) => pathname === site.next, async (route) => route.fulfill({ response: await page.request.get(old) }));
  await page.route(({ pathname }) => pathname === "/", async (route) => {
    const looks = route.request().resourceType() === "fetch";
    if (looks) site.asked++;
    await site.answer;
    if (site.down) return route.abort();
    const body = !site.out || (site.late && !looks) ? html : html.replace(old, site.next);
    await route.fulfill({ status: looks ? site.status : 200, contentType: "text/html", body });
  });
  return site;
}

const version = (page: Page) =>
  page.evaluate(() => document.querySelector("script[type=module][src]")?.getAttribute("src")).catch(() => "on its way");
const becomes = (page: Page, script: string) => expect.poll(() => version(page), { timeout: 15_000 }).toBe(script);

/** Somebody comes back to the page. */
const comeBack = (page: Page) => page.evaluate(() => void document.dispatchEvent(new Event("visibilitychange")));

/** Whatever is on its way into the record takes a second more than usual. */
const slowDevice = (page: Page) =>
  page.addInitScript(() => {
    const digest = crypto.subtle.digest.bind(crypto.subtle);
    crypto.subtle.digest = async (...of) => (await new Promise((go) => setTimeout(go, 1000)), digest(...of));
  });

const quickBot = (page: Page) =>
  page.addInitScript(() => {
    const settings = { "svwb.botPolicy": "h0", "arena2.animations": "off", "arena2.autoReview": "0" };
    for (const [key, value] of Object.entries(settings)) localStorage.setItem(key, value);
  });

/** Two decks that are offered today. */
async function fromMenu(page: Page): Promise<{ deckA: string; deckB: string }> {
  const { entries } = (await (await page.request.get("/decks/manifest.json")).json()) as { entries: { id: string }[] };
  return { deckA: entries[0]!.id, deckB: entries[1]!.id };
}

test("once the table is left the page becomes the new version, and the match is in the record", async ({ page }) => {
  await slowDevice(page);
  await quickBot(page);
  const { deckA, deckB } = await fromMenu(page);
  await page.goto(`/?localbot=0&seed=7&deckA=${deckA}&deckB=${deckB}&mode=vs-bot`);
  await page.waitForFunction(() => window.__arena2?.match.humanMayAct, null, { timeout: 30_000 });
  const site = await newVersion(page);
  const length = await page.evaluate(async () => {
    const { match, act, botAction, full, actions } = window.__arena2!;
    while (full()!.turn < 4) {
      if (match.humanMayAct) act(botAction("random", String(actions().length)));
      else await new Promise((go) => setTimeout(go, 5));
    }
    return actions().length;
  });
  await comeBack(page);
  await page.waitForTimeout(200);
  expect(site.asked, "not while a match is on the table").toBe(0);

  await page.getByRole("button", { name: "Settings" }).click();
  await page.getByRole("button", { name: "Leave this match" }).click();
  await becomes(page, site.next);
  await expect(page.locator(".toast")).toHaveText("The arena has been updated.");
  await expect(page.locator(".setup")).toBeVisible();
  expect(new URL(page.url()).search).toBe("?localbot=0");
  expect((await recorded(page))!.actions).toHaveLength(length);

  // It is the newest one now.
  expect(site.asked).toBe(1);
  await page.evaluate(() => Object.assign(window, { stays: true }));
  await comeBack(page);
  await expect.poll(() => site.asked).toBe(2);
  await page.waitForTimeout(300);
  expect(await page.evaluate(() => "stays" in window)).toBe(true);
});

for (const [what, begin, end] of [
  [
    "the settings are open",
    (page) => page.getByRole("button", { name: "Settings" }).click(),
    (page) => page.keyboard.press("Escape"),
  ],
  [
    "a deck is being chosen",
    (page) => page.locator(".setup-deck").first().click(),
    (page) => page.getByRole("button", { name: "Close" }).click(),
  ],
  [
    "the cards of a deck are looked at",
    (page) => page.locator(".setup-cards").first().click(),
    (page) => page.getByRole("button", { name: "Close" }).click(),
  ],
  [
    "the matchups are looked at",
    (page) => page.getByRole("button", { name: "Matchups" }).click(),
    (page) => page.getByRole("button", { name: "Close" }).click(),
  ],
  ["a seed is typed", (page) => page.getByLabel("Seed").fill("7"), (page) => page.getByLabel("Seed").fill("")],
  [
    "a deck is here that came out of a file",
    async (page) => {
      const buffer = await (await page.request.get("/decks/wgp-sword-pirate.json")).body();
      await page.locator(".setup-deck").first().click();
      await page.locator("input[type=file]").setInputFiles({ name: "mine.json", mimeType: "application/json", buffer });
      await expect(page.locator(".setup-deck", { hasText: "mine" })).toBeVisible();
    },
    null,
  ],
] as [string, (page: Page) => Promise<unknown>, ((page: Page) => Promise<unknown>) | null][]) {
  test(`the page stays the version it is while ${what}`, async ({ page }) => {
    await openTable(page);
    await begin(page);
    const site = await newVersion(page);
    await comeBack(page);
    await page.waitForTimeout(200);
    expect(site.asked).toBe(0);
    await end?.(page);
    await becomes(page, end ? site.next : site.old);
  });
}

test("a touch keeps the version that is open, and so does a match that begins while the page looks", async ({ page }) => {
  await openTable(page);
  const site = await newVersion(page);
  const looksWhile = async (n: number, what: () => Promise<unknown>) => {
    const answer = site.hold();
    await comeBack(page);
    await expect.poll(() => site.asked).toBe(n);
    await what();
    answer();
    await page.waitForTimeout(300);
    expect(await version(page)).toBe(site.old);
  };
  await looksWhile(1, () => page.mouse.click(5, 5));
  await looksWhile(2, () => startMatch(page, { ...DECKS, mode: "hotseat", seed: "7" }));
  await page.evaluate(() => window.__arena2!.match.leave());
  await becomes(page, site.next);
});

test("a version that does not come is gone for only once, and neither an error nor a page without a network counts", async ({ page }) => {
  const errors = await openTable(page);
  const site = await newVersion(page);
  const look = async (n: number) => {
    await comeBack(page);
    await expect.poll(() => site.asked).toBe(n);
    await page.waitForTimeout(300);
  };
  await page.evaluate(() => Object.assign(window, { stays: true }));
  site.status = 503;
  await look(1);
  Object.assign(site, { status: 200, down: true });
  await look(2);
  expect(await page.evaluate(() => "stays" in window)).toBe(true);

  Object.assign(site, { down: false, late: true });
  await Promise.all([page.waitForEvent("load"), page.evaluate(() => void window.dispatchEvent(new Event("online")))]);
  expect(site.asked, "once the network is back").toBe(3);
  await expect(page.locator(".setup")).toBeVisible({ timeout: 30_000 });
  await expect(page.locator(".toast")).toHaveText("");
  await page.evaluate(() => Object.assign(window, { stays: true }));
  await look(4);
  expect(await page.evaluate(() => "stays" in window)).toBe(true);
  expect(errors).toEqual([]);
});

test("a page that nobody touches looks every ten minutes, unless it is out of sight", async ({ page }) => {
  await page.clock.install();
  await openTable(page);
  const site = await newVersion(page);
  const outOfSight = (hidden: boolean) =>
    page.evaluate((hidden) => void Object.defineProperty(document, "hidden", { value: hidden, configurable: true }), hidden);
  await outOfSight(true);
  await page.clock.fastForward("20:00");
  await page.waitForTimeout(200);
  expect(site.asked).toBe(0);
  await outOfSight(false);
  await page.clock.fastForward("10:00");
  await becomes(page, site.next);
});

const onTheTable = (page: Page) =>
  page.evaluate(() => {
    const { seed, deckAId: deckA, deckBId: deckB, mode } = window.__arena2!.match.session!.cfg;
    return { seed: seed.toString(), deckA, deckB, mode };
  });

test("a rematch begins in the new version, and the match before it is in the record with its review", async ({ page }) => {
  test.setTimeout(180_000);
  await slowDevice(page);
  await quickBot(page);
  await openTable(page);
  const site = await newVersion(page);
  site.out = false;
  const match = { ...(await fromMenu(page)), mode: "vs-bot" } as const;
  await startMatch(page, { ...match, seed: "7" });
  await playOut(page, "random");
  await expect.poll(() => site.asked).toBe(1);

  // It comes out while the result is there, and is left alone until the button is pressed.
  site.out = true;
  await comeBack(page);
  await expect.poll(() => site.asked).toBe(2);
  await reviewToTheEnd(page);
  expect(await version(page)).toBe(site.old);
  const before = await page.evaluate(() => {
    const { actions, review } = window.__arena2!;
    return { length: actions().length, turns: review.state.get().turns!.rows.length };
  });
  await page.getByRole("button", { name: "Close" }).click();
  await page.getByRole("button", { name: "Rematch" }).click();
  await becomes(page, site.next);
  await page.waitForFunction(() => window.__arena2?.match.session, null, { timeout: 30_000 });
  expect(await onTheTable(page)).toEqual({ ...match, seed: expect.not.stringMatching(/^7$/) });
  await expect(page.locator(".toast")).toHaveText("The arena has been updated.");
  expect(await recorded(page)).toMatchObject({
    seed: "7",
    final: true,
    actions: { length: before.length },
    review: { turns: { length: before.turns } },
  });
});

test("a rematch begins where it is if the new version is out of reach, too slow, or would not know the decks", async ({ page }) => {
  await quickBot(page);
  const errors = await openTable(page);
  const site = await newVersion(page);
  await page.evaluate(() => Object.assign(window, { stays: true }));
  const rematch = page.getByRole("button", { name: "Rematch" });
  const playedOut = async (decks: { deckA: string; deckB: string }) => {
    const before = site.asked;
    await startMatch(page, { ...decks, mode: "hotseat", seed: "7" });
    await playOut(page, "random");
    await expect(rematch).toBeVisible();
    await expect.poll(() => site.asked).toBe(before + 1);
    await page.waitForTimeout(200); // By then it has read the answer.
  };
  const another = async (decks: { deckA: string; deckB: string }) => {
    await expect.poll(() => onTheTable(page)).toEqual({ ...decks, mode: "hotseat", seed: expect.not.stringMatching(/^7$/) });
    expect(await page.evaluate(() => "stays" in window)).toBe(true);
  };
  const [{ deckA, deckB }, offered] = [DECKS, await fromMenu(page)];

  await playedOut({ deckA, deckB });
  await rematch.click();
  await another({ deckA, deckB });

  // Where there is nothing new it does not even ask.
  site.out = false;
  await playedOut(offered);
  let answer = site.hold();
  await rematch.click();
  await expect.poll(() => onTheTable(page).then(({ seed }) => seed), { timeout: 2000 }).not.toBe("7");
  answer();
  site.out = true;

  await playedOut(offered);
  site.down = true;
  await rematch.click();
  await another(offered);
  site.down = false;

  // No answer: it does not wait for long, and not at all if the button is pressed again.
  for (const again of [false, true]) {
    await playedOut(offered);
    answer = site.hold();
    await rematch.click();
    if (again) await rematch.click({ timeout: 2000 });
    await expect.poll(() => onTheTable(page).then(({ seed }) => seed), { timeout: again ? 2000 : 10_000 }).not.toBe("7");
    const { seed } = await onTheTable(page);
    answer();
    await page.waitForTimeout(300);
    await another(offered);
    expect(await onTheTable(page)).toMatchObject({ seed });
  }
  expect(errors).toEqual([]);
});

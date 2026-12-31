/** A tablet lying on the table must not go dark while the bot thinks or a review runs. See ui/v2/src/lib/screen-on.ts. */
import { expect, test, type Page } from "@playwright/test";
import { openTable } from "./v2-helpers.ts";

declare global {
  interface Window {
    __locks: { released: boolean }[];
    __asked: number;
    __refuse: boolean;
  }
}

/** Plays the browser's part: grants a lock unless told not to, and takes it back when the page is not in front. */
async function fakeLocks(page: Page, refuse = false) {
  await page.addInitScript((refuse) => {
    Object.assign(window, { __locks: [], __asked: 0, __refuse: refuse });
    const request = async () => {
      window.__asked++;
      if (window.__refuse) throw new DOMException("battery low", "NotAllowedError");
      const lock = { released: false };
      window.__locks.push(lock);
      return lock;
    };
    Object.defineProperty(navigator, "wakeLock", { value: { request } });
  }, refuse);
}

const inFront = (page: Page, front: boolean) =>
  page.evaluate((front) => {
    Object.defineProperty(document, "hidden", { value: !front, configurable: true });
    if (!front) for (const lock of window.__locks) lock.released = true;
    document.dispatchEvent(new Event("visibilitychange"));
  }, front);

const held = (page: Page) => page.evaluate(() => window.__locks.filter((lock) => !lock.released).length);
const asked = (page: Page) => page.evaluate(() => window.__asked);

test("the browser keeps the screen on as soon as the arena is open", async ({ page, browser, baseURL }) => {
  // Chrome grants this without a question. The one without a window, in these tests, has to be told to.
  const { targetInfo } = await (await page.context().newCDPSession(page)).send("Target.getTargetInfo");
  await (await browser.newBrowserCDPSession()).send("Browser.setPermission", {
    origin: baseURL!,
    browserContextId: targetInfo.browserContextId,
    permission: { name: "screen-wake-lock" },
    setting: "granted",
  });
  await page.addInitScript(() => {
    window.__locks = [];
    const request = WakeLock.prototype.request;
    WakeLock.prototype.request = async function (type) {
      const lock = await request.call(this, type);
      window.__locks.push(lock);
      return lock;
    };
  });
  expect(await openTable(page)).toEqual([]);
  expect(await held(page)).toBe(1);
});

test("it stays on after a look at another app, without a touch", async ({ page }) => {
  await fakeLocks(page);
  const errors = await openTable(page);
  await page.mouse.click(5, 5);
  expect(await asked(page), "one lock is enough").toBe(1);
  await inFront(page, false);
  expect(await asked(page), "nothing to keep on while the page is away").toBe(1);
  await inFront(page, true);
  await expect.poll(() => held(page)).toBe(1);
  expect(errors).toEqual([]);
});

test("a browser that refuses is asked again at the next touch", async ({ page }) => {
  await fakeLocks(page, true);
  const errors = await openTable(page);
  await page.evaluate(() => (window.__refuse = false));
  expect(await held(page)).toBe(0);
  await page.mouse.click(5, 5);
  await expect.poll(() => held(page)).toBe(1);
  expect(errors).toEqual([]);
});

test("a browser that cannot do it opens the arena all the same", async ({ page }) => {
  await page.addInitScript(() => delete (Navigator.prototype as { wakeLock?: unknown }).wakeLock);
  expect(await openTable(page)).toEqual([]);
  expect(await page.evaluate(() => "wakeLock" in navigator)).toBe(false);
});

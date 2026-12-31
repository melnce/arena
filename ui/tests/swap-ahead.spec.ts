/** The bot plays its opening swaps on, which takes seconds. You choose your hand in that time, whoever goes first. */
import { expect, test, type Page } from "@playwright/test";
import { QUICK_OPENING_SPEC } from "../src/review-spec.ts";
import { startMatch } from "./v2-helpers.ts";

const DECKS = { deckA: "wgp-sword-pirate", deckB: "wgp-forest-combo", seed: "4242", mode: "vs-bot" } as const;
/** Some seconds of work for one core. */
const LONG_OPENING_SPEC = QUICK_OPENING_SPEC.replace("mulldeals=16", "mulldeals=64");

const dialog = (page: Page) => page.getByRole("dialog", { name: "Opening hand" });
const swaps = (page: Page) =>
  page.evaluate(() => window.__arena2!.actions().flatMap((a) => ("mulligan" in a ? [a.mulligan] : [])));

async function start(page: Page, first: "a" | "b", policy: string): Promise<void> {
  await page.goto("/?localbot=0&botcores=1");
  await page.waitForFunction(() => window.__arena2 != null);
  await startMatch(page, { ...DECKS, first, policy });
  await expect(dialog(page)).toBeVisible();
}

/** Sends one card back. */
async function sendBack(page: Page, card: number): Promise<void> {
  await dialog(page).locator(".opening-card").nth(card).click();
  await dialog(page).getByRole("button", { name: "Send back 1 card" }).click();
}

const bothChose = (page: Page) =>
  page.waitForFunction(() => window.__arena2!.actions().filter((a) => "mulligan" in a).length === 2, null, {
    timeout: 60_000,
  });

for (const wait of [true, false])
  test(`you go first: the bot works its swap out while you choose${wait ? "" : ", also if you are quicker"}`, async ({ page }) => {
    await start(page, "a", LONG_OPENING_SPEC);
    expect(await page.evaluate(() => window.__arena2!.botThinking())).toBe(true);
    // Not on show: the table waits for you.
    expect(await page.evaluate(() => window.__arena2!.match.state.get().thinkingSince)).toBeNull();
    if (wait) await page.waitForFunction(() => !window.__arena2!.botThinking(), null, { timeout: 60_000 });
    await sendBack(page, 0);
    await bothChose(page);
    const got = await page.evaluate((spec) => {
      const { past, cfg } = window.__arena2!.match.session!;
      const [yours, bots] = past;
      const after = JSON.parse(bots!.before.botAction(spec, cfg.seed.toString()));
      return { yours: yours!.action, bots: bots!.action, after, meta: window.__arena2!.match.session!.botSeq };
    }, LONG_OPENING_SPEC);
    expect(got.yours).toEqual({ mulligan: { player: "a", swap: [true, false, false, false] } });
    // The same as if it had begun only after you.
    expect(got.bots).toEqual(got.after);
  });

test("the bot goes first: you choose at once, and your hand waits for the bot's", async ({ page }) => {
  await start(page, "b", LONG_OPENING_SPEC);
  await expect(dialog(page)).toContainText("You go second");
  await sendBack(page, 1);
  // Yours is chosen, so the dialog is gone. The bot is still at its own, and nothing is played yet.
  await expect(dialog(page)).toHaveCount(0);
  expect(await swaps(page)).toEqual([]);
  await bothChose(page);
  const [bots, yours] = await swaps(page);
  expect(bots!.player).toBe("b");
  expect(yours).toEqual({ player: "a", swap: [false, true, false, false] });
});

/** "Review my turns": your opening hand and every turn against the bot's, the way to one of them and back. */
import { expect, test, type Page } from "@playwright/test";
import { alignSwap, reviewTable, type MulliganReview, type Swap } from "../v2/src/model/review.ts";
import { advance, openTable, startMatch, tableHash } from "./v2-helpers.ts";

const button = (page: Page, name: string) => page.getByRole("button", { name, exact: true });

/** A finished match against the bot, you on side a, with this swap of your opening hand. */
async function finishedMatch(page: Page, { first = "a" as "a" | "b", swap = [true, false, false, true] as Swap } = {}) {
  await startMatch(page, { deckA: "wgp-sword-pirate", deckB: "wgp-forest-combo", seed: "4242", first });
  if (first === "b") await advance(page, 1);
  const hand = await page.evaluate(() => window.__arena2!.full()!.players.a.hand.map((c) => c.name));
  await page.evaluate((swap) => window.__arena2!.act({ mulligan: { player: "a", swap } }), swap);
  await advance(page, 400);
  await page.evaluate(() => {
    window.__arena2!.quickReviews();
    window.__arena2!.armBot("a", "h0");
  });
  return { hand, end: await tableHash(page) };
}

test("the review begins with the opening hand", async ({ page }) => {
  test.setTimeout(180_000);
  const errors = await openTable(page);
  const { hand } = await finishedMatch(page, { swap: [false, false, false, true] });
  await button(page, "Review my turns").click();

  const row = page.locator(".review tbody tr").first();
  await expect(row.locator("td").first()).toHaveText("Mulligan");
  const [yours, bots] = [row.getByRole("img").first(), row.getByRole("img").last()];
  await expect(yours).toHaveAttribute("aria-label", `Sent back ${hand[3]}`);
  await expect(yours.locator("[data-read]")).toHaveCount(4);
  await expect(yours.locator("[data-back]")).toHaveCount(1);
  // Its choice for this hand whatever its luck, and 9 % better (128 deals; the test looks at 32).
  await expect(bots).toHaveAttribute("aria-label", `Sent back ${hand[2]}`);
  await expect(row.locator("td").nth(1)).toHaveText(/^-\d+ %$/, { timeout: 60_000 });

  // The turns follow, and the heading counts the opening hand among the costly decisions.
  await expect(page.locator(".review-progress")).toHaveText(/^(\d+) of \1 turns$/, { timeout: 120_000 });
  const costs = await page.locator(".review tbody tr").evaluateAll((rows) =>
    rows.map((r) => ({
      what: r.children[0]!.textContent!.toLowerCase(),
      cost: r.children[1]!.firstChild!.textContent!,
      marked: r.hasAttribute("data-expensive"),
    })),
  );
  const paid = costs.filter((c) => c.cost.startsWith("-")).sort((a, b) => parseInt(a.cost) - parseInt(b.cost));
  expect(costs.filter((c) => c.marked).length).toBe(Math.min(3, paid.length));
  const heading = (await page.locator(".review h2").textContent())!.replaceAll("\u00a0", " ");
  for (const c of costs.filter((c) => c.marked)) expect(heading).toContain(`${c.what} (${c.cost})`);
  expect(errors).toEqual([]);
});

for (const { first, swap, name } of [
  { first: "a", swap: [false, false, false, true], name: "going first" },
  { first: "b", swap: [true, true, true, true], name: "going second" },
] as { first: "a" | "b"; swap: Swap; name: string }[]) {
  test(`your opening hand again, ${name}`, async ({ page }) => {
    const errors = await openTable(page);
    const { hand, end } = await finishedMatch(page, { first, swap });
    const played = await page.evaluate(() => window.__arena2!.actions());
    const dealt = page.locator(".opening-card");
    const actions = () => page.evaluate(() => window.__arena2!.actions());
    await button(page, "Review my turns").click();
    await page.locator(".review tbody tr").first().getByRole("button", { name: "Open" }).click();

    // The hand as it was dealt, nothing marked, nothing to undo.
    const names = () => dealt.locator(".card-image-name").allTextContents();
    await expect(page.locator('.opening-card[aria-pressed="false"]')).toHaveCount(4);
    expect(await names()).toEqual(hand);
    const buttons = page.locator(".dialog--hand .dialog-actions button");
    await expect(buttons).toHaveText(["Keep this hand"]);
    const before = await tableHash(page);
    await page.keyboard.press("Control+z");
    expect(await tableHash(page)).toBe(before);

    // Swapped differently. The bot's own hand is not yours to swap: it does what it did.
    await dealt.nth(1).click();
    await buttons.first().click();
    await expect(page.locator(".dialog--hand")).toHaveCount(0);
    expect(await page.evaluate(() => window.__arena2!.full()!.turn)).toBe(1);
    const bots = played.findIndex((a) => "mulligan" in a && a.mulligan.player === "b");
    expect((await actions())[bots]).toEqual(played[bots]);
    const mine: Swap = [false, true, false, false];
    expect((await actions())[1 - bots]).toEqual({ mulligan: { player: "a", swap: mine } });

    // One step back is your opening hand again, one step on is the first turn.
    const turn = await tableHash(page);
    await button(page, "Undo").click();
    expect(await names()).toEqual(hand);
    await page.keyboard.press("Control+y");
    expect(await tableHash(page)).toBe(turn);

    // The way back is there even while the opening hand covers the table.
    await button(page, "Undo").click();
    await expect(dealt).toHaveCount(4);
    await button(page, "Back to review").click();
    await expect(page.locator('.review tr[aria-current="true"] td:first-child')).toHaveText("Mulligan");
    expect(await tableHash(page)).toBe(end);
    expect(errors).toEqual([]);
  });
}

test("the opening hand is still in reach after a match of more than 200 moves", async ({ page }) => {
  await openTable(page);
  await startMatch(page, { deckA: "wgp-sword-pirate", deckB: "wgp-forest-combo", seed: "4242" });
  await advance(page, 2);
  // The bonus play point can be taken and given back as often as you like.
  const moves = await page.evaluate(() => {
    const { act, legal, actions } = window.__arena2!;
    act(legal().find((a) => "end_turn" in a)!);
    for (let n = 0; n < 220; n++) act(legal().find((a) => "bonus_pp" in a)!);
    return actions().length;
  });
  expect(moves).toBe(223);
  await advance(page, 400);
  await page.evaluate(() => {
    window.__arena2!.quickReviews();
    window.__arena2!.armBot("a", "h0");
  });
  await button(page, "Review my turns").click();
  await page.locator(".review tbody tr").first().getByRole("button", { name: "Open" }).click();
  await expect(page.locator(".opening-card")).toHaveCount(4);
  expect(await page.evaluate(() => window.__arena2!.actions().length)).toBe(0);
});

test("copies of a card, the marks and the heading of the review", () => {
  const swap = (bits: string) => [...bits].map((b) => b === "1") as Swap;
  // Which of two copies goes back is no difference: it is shown where you sent one back.
  expect(alignSwap(["x", "x", "y", "z"], swap("1000"), swap("0100"))).toEqual(swap("0100"));
  expect(alignSwap(["x", "x", "y", "z"], swap("1010"), swap("0001"))).toEqual(swap("1010"));
  expect(alignSwap(["x", "y", "x", "x"], swap("1010"), swap("0011"))).toEqual(swap("0011"));
  expect(alignSwap(["x", "y", "x", "x"], swap("1111"), swap("0000"))).toEqual(swap("1111"));

  const mulligan = (cost: number | null): MulliganReview => ({ startAt: 0, cards: [], yours: swap("0000"), bots: swap("0001"), cost });
  const turn = (turn: number, cost: number) => ({
    turn, startAt: turn, same: false, cost, costText: "", you: "", better: "", expensive: false, ms: 0,
  });
  const read = (...args: Parameters<typeof reviewTable>) => {
    const { heading, rows } = reviewTable(...args);
    return [heading.replaceAll("\u00a0", " "), ...rows.filter((r) => r.expensive).map((r) => r.turn)];
  };
  expect(read(null, [])).toEqual(["Your decisions, compared with the bot’s"]);
  expect(read(mulligan(null), [])).toEqual(["Your decisions, compared with the bot’s"]);
  expect(read(mulligan(0.01), [turn(1, 0)])).toEqual(["Every decision within 2 % of the bot’s"]);
  expect(read(mulligan(0.06), [turn(1, -0.05), turn(2, 0.01)])).toEqual(["Your most expensive decision: mulligan (-6 %)", 0]);
  expect(read(mulligan(0.03), [turn(1, 0.04), turn(2, 0.02), turn(3, 0.2), turn(4, 0.05)])).toEqual([
    "Your most expensive decisions: turn 1 (-4 %), turn 3 (-20 %), turn 4 (-5 %)", 1, 3, 4,
  ]);
  expect(reviewTable(mulligan(-0.05), []).rows[0]).toMatchObject({ cost: "+5 %", note: "better than the bot" });
});

test("from the review into a turn and back to the review", async ({ page }) => {
  test.setTimeout(180_000);
  const errors = await openTable(page);
  const { end } = await finishedMatch(page);
  const rows = page.locator(".review tbody tr");
  const marked = page.locator('.review tr[aria-current="true"] td:first-child');
  const table = () => page.evaluate(() => ({ turn: window.__arena2!.full()!.turn, active: window.__arena2!.full()!.active }));

  await button(page, "Review my turns").click();
  // Straight into the first turn, while the others are still being looked at.
  await rows.nth(1).getByRole("button", { name: "Open" }).click();
  await expect(page.locator(".review")).toHaveCount(0);
  expect(await table()).toEqual({ turn: 1, active: "a" });
  await expect(button(page, "Redo")).toBeEnabled();
  // Played differently this time.
  await page.locator(".dial-button").click();
  expect(await table()).toEqual({ turn: 1, active: "b" });
  await button(page, "Back to review").click();
  await expect(marked).toHaveText("Turn 1");
  expect(await tableHash(page)).toBe(end);

  // The review goes on where it stopped, and nothing in it is lost.
  await expect(page.locator(".review-progress")).toHaveText(/^(\d+) of \1 turns$/, { timeout: 120_000 });
  const turns = await rows.locator("td:first-child").allTextContents();
  expect(turns.length).toBeGreaterThan(3);

  // Another turn, played out to the end this time: the result knows the way back too.
  await rows.last().getByRole("button", { name: "Open" }).click();
  expect(`Turn ${(await table()).turn}`).toBe(turns.at(-1));
  await advance(page, 400);
  const result = page.locator(".dialog--result");
  await expect(result.getByRole("button")).toHaveText(["Back to review", "See the table", "Undo"]);
  await result.getByRole("button", { name: "Back to review" }).click();
  await expect(marked).toHaveText(turns.at(-1)!);
  await expect(marked).toBeInViewport();
  expect(await rows.locator("td:first-child").allTextContents()).toEqual(turns);

  // Closed, the finished match is as it was; a new one forgets the review.
  await button(page, "Close").click();
  expect(await tableHash(page)).toBe(end);
  await expect(button(page, "Back to review")).toHaveCount(0);
  await expect(button(page, "Review my turns")).toBeVisible();
  await button(page, "Same seed again").click();
  const { mulligan, turns: known } = await page.evaluate(() => window.__arena2!.review.state.get());
  expect([mulligan, known]).toEqual([null, null]);
  expect(errors).toEqual([]);
});

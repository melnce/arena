import { expect, test, type Page } from "@playwright/test";

/** "On Spellboost: Reduce the cost of this card by 1.", cost 10. */
const BLAZE_DESTROYER = "10032120";
/** "Select a card in your hand and discard it. Draw 2 cards." */
const METAMORPHOSIS = "10531310";
/** 1/1, "Last Words: Summon a Netherworld Lieutenant, give it +1/+0 and Rush, and remove Last Words from it." */
const LIEUTENANT = "10951120";
/** "Select an allied follower on the field and destroy it. Draw 2 cards." */
const SOUL_PREDATION = "10052310";
/** Gives a follower "Last Words: Summon a copy of this card." */
const REAPERS_DUE = "10953310";

type Card = { id: number; card: string; cost: number };
type Full = {
  active: "a" | "b";
  players: Record<"a" | "b", { hand: Card[]; field: Array<Card | null> }>;
};

async function start(page: Page, cards: Record<string, number>) {
  await page.goto("/old/");
  await expect(page.locator("#bundleMeta")).toContainText("cards", { timeout: 30_000 });
  await page.evaluate((deck) => {
    window.__arena!.loadLog({
      v: 1,
      kind: "replay-log",
      seed: "1",
      deckA: deck,
      deckB: deck,
      deckAId: "copies",
      deckBId: "copies",
      first: "a",
      actions: [],
    });
  }, cards);
  for (const player of ["a", "b"]) {
    await apply(page, { mulligan: { player, swap: [false, false, false, false] } });
  }
}

const apply = (page: Page, action: unknown) =>
  page.evaluate((a) => void window.__arena!.apply(a), action);

const full = (page: Page) => page.evaluate(() => window.__arena!.full() as unknown) as Promise<Full>;

/** Plays `card` from the hand of A as soon as it can; both players only end their turns until then. */
async function playWhenPossible(page: Page, card: string) {
  for (let i = 0; i < 30; i++) {
    const done = await page.evaluate((id) => {
      const legal = window.__arena!.legal() as Array<Record<string, Record<string, unknown>>>;
      const play = legal.find((a) => a.play?.player === "a" && a.play.card === id);
      window.__arena!.apply(play ?? legal.find((a) => "end_turn" in a)!);
      return !!play;
    }, card);
    if (done) return;
  }
  throw new Error(`${card} never became playable`);
}

test("tapping the expensive one of two copies discards that one", async ({ page }) => {
  await start(page, { [BLAZE_DESTROYER]: 24, [METAMORPHOSIS]: 16 });
  // The first Metamorphosis makes the copies in hand cheaper; the drawn ones keep the full cost.
  await playWhenPossible(page, METAMORPHOSIS);
  await apply(page, {
    choose: { player: "a", option: { card: BLAZE_DESTROYER } },
  });
  await playWhenPossible(page, METAMORPHOSIS);
  const hand = (await full(page)).players.a.hand.filter((c) => c.card === BLAZE_DESTROYER);
  const cheap = hand[0]!;
  const dear = hand[hand.length - 1]!;
  expect(dear.cost).toBeGreaterThan(cheap.cost);

  await page.locator(`#blue-hand-${dear.id}`).click();
  const left = (await full(page)).players.a.hand.map((c) => c.id);
  expect(left).toContain(cheap.id);
  expect(left).not.toContain(dear.id);

  // The saved game knows which copy it was.
  const same = await page.evaluate(() => {
    const hash = window.__arena!.hash();
    window.__arena!.loadLog(window.__arena!.exportLog());
    return window.__arena!.hash() === hash;
  });
  expect(same).toBe(true);
});

test("the tooltip shows abilities a follower was given and has lost", async ({ page }) => {
  await start(page, { [LIEUTENANT]: 14, [SOUL_PREDATION]: 13, [REAPERS_DUE]: 13 });
  const tooltip = page.locator("#cardTooltip");
  const follower = page.locator("#blueBoard .card").first();
  const pickIt = () =>
    page.evaluate(() => {
      const legal = window.__arena!.legal() as Array<Record<string, unknown>>;
      window.__arena!.apply(legal.find((a) => "choose" in a));
    });

  await playWhenPossible(page, LIEUTENANT);
  await expect(follower.locator(".lastwords-icon")).toHaveCount(1);
  await playWhenPossible(page, SOUL_PREDATION);
  await pickIt();
  // The copy it leaves behind has no Last Words any more.
  await expect(follower.locator(".lastwords-icon")).toHaveCount(0);
  await follower.hover();
  await expect(tooltip.locator(".tooltip-lost")).toHaveText("No longer has: Last Words");
  await expect(tooltip.locator(".tooltip-granted")).toHaveCount(0);

  await page.mouse.move(5, 5);
  await playWhenPossible(page, REAPERS_DUE);
  await pickIt();
  await expect(follower.locator(".lastwords-icon")).toHaveCount(1);
  await follower.hover();
  await expect(tooltip.locator(".tooltip-granted")).toContainText(
    "Last Words: Summon a copy of this card.",
  );
});

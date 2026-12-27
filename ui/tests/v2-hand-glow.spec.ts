/** The light around a hand card: green can be played, yellow does more than usual right now. */
import { expect, test, type Page } from "@playwright/test";
import { openTable } from "./v2-helpers.ts";

const SNOW_DAY = "11153310"; // If your leader has taken damage this turn, summon a Wild Snowman instead.
const NIGHT_FIEND = "10051120"; // 3 play points. Fanfare: Deal 1 damage to your leader.
const FENNIE = "11144110"; // If this card's cost is 5 or less, deal 5 damage to all enemy followers.

/** A both-sides match with this deck on both sides, at the start of a's turn number `turn`. */
async function atTurn(page: Page, deck: Record<string, number>, turn: number): Promise<void> {
  await page.evaluate((deck) => {
    const sides = { deckA: deck, deckB: deck, deckAId: "", deckBId: "", policyA: "h0", policyB: "h0" };
    window.__arena2!.start({ ...sides, seed: "1", first: "a", mode: "hotseat", humanSide: "a", hideBotHand: true });
  }, deck);
  await passTo(page, turn);
}

/** Both players do nothing until a's turn number `turn`. */
const passTo = (page: Page, turn: number) =>
  page.evaluate((turn) => {
    const { act, full, legal } = window.__arena2!;
    for (let n = 0; n < 40 && (full()!.active !== "a" || full()!.players.a.pp_max < turn); n++) {
      act(legal().find((a) => "mulligan" in a || "end_turn" in a)!);
    }
  }, turn);

const playFromHand = (page: Page, card: string) =>
  page.evaluate((card) => {
    const { act, legal } = window.__arena2!;
    act(legal().find((a) => "play" in a && a.play.card === card)!);
  }, card);

const inHand = (page: Page, card: string) => page.locator(`.hand[data-side="bottom"] .card[data-card="${card}"]`);

test("Hellhound's Snow Day turns yellow once the own leader has taken damage, for this turn", async ({ page }) => {
  const errors = await openTable(page);
  await atTurn(page, { [SNOW_DAY]: 20, [NIGHT_FIEND]: 20 }, 5);
  const card = inHand(page, SNOW_DAY).first();
  const readsWhenPointedAt = async (line: string) => {
    await page.mouse.move(5, 450);
    await card.hover({ position: { x: 12, y: 60 } });
    await expect(page.locator(".reader")).toContainText(line);
  };
  await expect(card).toHaveAttribute("data-glow", "ready");
  await readsWhenPointedAt("Your leader has taken damage this turn ✗");

  await playFromHand(page, NIGHT_FIEND);
  await expect(card).toHaveAttribute("data-glow", "special");
  await readsWhenPointedAt("Your leader has taken damage this turn ✓");

  await passTo(page, 6);
  await expect(card).toHaveAttribute("data-glow", "ready");
  expect(errors).toEqual([]);
});

test("a yellow card keeps the colour of a lowered cost", async ({ page }) => {
  await openTable(page);
  await atTurn(page, { [FENNIE]: 40 }, 7);
  // Every card left in the deck now costs 5, so the next one drawn is the only cheap one.
  await playFromHand(page, FENNIE);
  await passTo(page, 8);
  const looks = await inHand(page, FENNIE).evaluateAll((cards) =>
    cards.map((c) => {
      const cost = c.querySelector(".stat--cost")!;
      return `${cost.textContent} ${cost.getAttribute("data-tone")} ${c.getAttribute("data-glow")}`;
    }),
  );
  expect(new Set(looks)).toEqual(new Set(["7 base ready", "5 up special"]));
});

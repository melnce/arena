/** The moves so far, beside the table: what they say, scrolling back, and reading a card named there. */
import { expect, test, type Page } from "@playwright/test";
import { advance, finger, openTable, startMatch } from "./v2-helpers.ts";

const SWORD_FOREST = { deckA: "wgp-sword-pirate", deckB: "wgp-forest-combo", seed: "4242" };

const list = (page: Page) => page.locator(".feed ol");
const scrolled = (page: Page) => list(page).evaluate((el) => Math.round(el.scrollTop));
const toEnd = (page: Page) => list(page).evaluate((el) => Math.round(el.scrollHeight - el.clientHeight - el.scrollTop));
const latest = (page: Page) => page.getByRole("button", { name: "To the latest move" });

test("each move names the cards it was made with and on", async ({ page }) => {
  await openTable(page);
  await startMatch(page, SWORD_FOREST);
  const wrong = await page.evaluate(async () => {
    const { act, botAction, full, match } = window.__arena2!;
    const wrong: string[] = [];
    const targets: string[] = [];
    for (let n = 0; full()!.phase !== "terminal" && n < 400; n++) {
      const action = botAction("h0", String(n));
      const { players } = full()!;
      const [kind, what] = Object.entries(action)[0] as [string, never];
      const { player, hand_pos, slot, attacker_slot, target } = what as {
        player: "a" | "b"; hand_pos: number; slot: number; attacker_slot: number; target: "leader" | { slot: number };
      };
      const me = players[player];
      const enemy = players[player === "a" ? "b" : "a"];
      // The choice marks its options on the table by the engine's own word for each of them.
      const option = match.state.get().snap!.choice?.options.find((o) => JSON.stringify(o.action) === JSON.stringify(action));
      const [zone, seat, place] = option && "ref" in option.at ? option.at.ref.split(":") : [];
      const want =
        kind === "play" ? [me.hand[hand_pos]!.name]
        : kind === "evolve" ? [me.field[slot]!.name]
        : kind === "attack" ? [me.field[attacker_slot]!.name, target === "leader" ? "the leader" : enemy.field[target.slot]!.name]
        : zone === "field" ? [null, players[seat as "a" | "b"].field[Number(place)]!.name]
        : null;
      act(action);
      if (!want) continue;
      await new Promise((drawn) => setTimeout(drawn));
      const line = [...document.querySelectorAll<HTMLElement>(".feed .move")].at(-1)!;
      const [who, on] = [line.querySelector("b")!.textContent, line.querySelector(".move-what")!.textContent!];
      if (zone) targets.push(`${seat === player ? "own" : "enemy"} ${zone}`);
      if ((want[0] && who !== want[0]) || (want[1] && !on.endsWith(want[1]))) wrong.push(`${JSON.stringify(action)}: ${who} | ${on}, not ${want}`);
    }
    if (!targets.includes("enemy field")) wrong.push("no effect was aimed at the enemy's field");
    return wrong;
  });
  expect(wrong).toEqual([]);
});

test("an effect aimed at your own card names your own card", async ({ page }) => {
  await openTable(page);
  await startMatch(page, { deckA: "meta-haven-amulet", deckB: "meta-abyss-midrange", seed: "5" });
  const named = await page.evaluate(async () => {
    const { act, botAction, full, match } = window.__arena2!;
    for (let n = 0; n < 400 && full()!.phase !== "terminal"; n++) {
      const { snap } = match.state.get();
      const { active, players } = full()!;
      const own = snap!.choice?.options.find(({ at }) => "ref" in at && at.ref.startsWith(`field:${active}:`));
      const names = (seat: "a" | "b") => players[seat].field.map((c) => c?.name);
      if (own && "ref" in own.at) {
        const slot = Number(own.at.ref.split(":")[2]);
        const [mine, theirs] = [names(active)[slot], names(active === "a" ? "b" : "a")[slot]];
        // Only a place that holds another card on the other side tells the two sides apart.
        if (theirs && mine !== theirs) {
          act(own.action);
          await new Promise((drawn) => setTimeout(drawn));
          return { mine, line: [...document.querySelectorAll(".feed .move-what")].at(-1)!.textContent };
        }
      }
      act(botAction("h0", String(n)));
    }
    return null;
  });
  expect(named).not.toBeNull();
  expect(named!.line!.endsWith(named!.mine!), JSON.stringify(named)).toBe(true);
});

test("what the bot does with the cards in its hand stays its secret", async ({ page }) => {
  await openTable(page);
  await startMatch(page, { deckA: "wgp-sword-pirate", deckB: "wgp-portal-fusion", seed: "11" });
  await advance(page, 60);
  const fused = page.locator(".feed .move", { hasText: "Fused" });
  const open = await fused.count();
  expect(open).toBeGreaterThan(0);
  expect(await fused.locator("b").allTextContents()).not.toContain("Cards in hand");
  await page.evaluate(() => window.__arena2!.armBot("a", "h0"));
  await expect(fused).toHaveCount(open);
  for (const line of await fused.all()) {
    await expect(line.locator("b")).toHaveText("Cards in hand");
    await expect(line.locator(".move-what")).toHaveText("Fused");
    expect(await line.evaluate((el) => el.outerHTML)).not.toMatch(/data-read|<img/);
  }
});

test.describe("scrolling", () => {
  test("the wheel goes back, new moves leave the place alone, and the arrow leads to the latest", async ({ page }) => {
    await openTable(page);
    await startMatch(page, SWORD_FOREST);
    await advance(page, 40);
    await expect.poll(() => toEnd(page)).toBeLessThan(2);
    await expect(latest(page)).toHaveCount(0);
    const height = await list(page).evaluate((el) => el.clientHeight);

    const box = (await list(page).boundingBox())!;
    await page.mouse.move(box.x + 40, box.y + box.height / 2);
    await page.mouse.wheel(0, -160);
    await expect(latest(page)).toBeVisible();
    await expect.poll(() => toEnd(page)).toBeGreaterThan(100);
    const place = await scrolled(page);
    await advance(page, 6, 40);
    await expect(page.locator(".feed .move").last()).not.toBeInViewport();
    expect(await scrolled(page)).toBe(place);
    // It did not grow for it.
    expect(await list(page).evaluate((el) => el.clientHeight)).toBe(height);

    await latest(page).click();
    await expect.poll(() => toEnd(page)).toBeLessThan(2);
    await expect(latest(page)).toHaveCount(0);
    await advance(page, 3, 46);
    await expect.poll(() => toEnd(page)).toBeLessThan(2);
    // All the way back to the first turn.
    await page.mouse.move(box.x + 40, box.y + box.height / 2);
    await page.mouse.wheel(0, -20_000);
    await expect(page.locator(".feed-turn").first()).toBeInViewport();
  });
});

test.describe("with a finger", () => {
  test.use({ viewport: { width: 1180, height: 820 }, hasTouch: true });

  test("the log follows the finger, and a tap reads the card beside its name", async ({ page }) => {
    const errors = await openTable(page);
    const hand = await finger(page);
    await startMatch(page, SWORD_FOREST);
    await advance(page, 40);
    await expect.poll(() => toEnd(page)).toBeLessThan(2);
    const moves = await page.evaluate(() => window.__arena2!.actions().length);
    const box = (await list(page).boundingBox())!;
    const x = box.x + box.width / 2;
    await hand.drag({ x, y: box.y + 60 }, { x, y: box.y + 220 });
    await expect.poll(() => toEnd(page)).toBeGreaterThan(90);
    await expect(page.locator(".reader")).toHaveCount(0);
    await hand.tap(await centre(latest(page)));
    await expect.poll(() => toEnd(page)).toBeLessThan(2);

    // One of these lines names two cards; each can be read.
    const line = page.locator(".feed .move:has(.card-name)").last();
    await line.scrollIntoViewIfNeeded();
    const reader = page.locator(".reader");
    for (const el of [line.locator("b"), line.locator(".card-name").first()]) {
      const name = (await el.textContent())!;
      await hand.tap(await centre(el));
      await expect(reader).toHaveCount(1);
      await expect(reader.locator(".tooltip-header-name")).toHaveText(name);
      const [text, at] = [(await reader.boundingBox())!, (await el.boundingBox())!];
      expect(text.x >= at.x + at.width || text.x + text.width <= at.x || text.y >= at.y + at.height || text.y + text.height <= at.y).toBe(true);
      expect(text.x >= 0 && text.y >= 0 && text.x + text.width <= 1180 && text.y + text.height <= 820).toBe(true);
      // The same tap again puts it away.
      await hand.tap(await centre(el));
      await expect(reader).toHaveCount(0);
    }
    // None of this was a move.
    expect(await page.evaluate(() => window.__arena2!.actions().length)).toBe(moves);
    expect(errors).toEqual([]);
  });
});

async function centre(what: { boundingBox(): Promise<{ x: number; y: number; width: number; height: number } | null> }) {
  const box = (await what.boundingBox())!;
  return { x: box.x + box.width / 2, y: box.y + box.height / 2 };
}

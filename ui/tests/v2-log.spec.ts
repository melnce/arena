/** The moves so far, beside the table: what they say, scrolling back, and reading a card named there. */
import { expect, test, type Locator, type Page } from "@playwright/test";
import { advance, finger, openTable, startMatch } from "./v2-helpers.ts";

const SWORD_FOREST = { deckA: "wgp-sword-pirate", deckB: "wgp-forest-combo", seed: "4242" };

const list = (page: Page) => page.locator(".feed ol");
const scrolled = (page: Page) => list(page).evaluate((el) => Math.round(el.scrollTop));
const toEnd = (page: Page) => list(page).evaluate((el) => Math.round(el.scrollHeight - el.clientHeight - el.scrollTop));
const latest = (page: Page) => page.getByRole("button", { name: "To the latest move" });

declare global {
  interface Window {
    __clicks: string[];
  }
}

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
    // And to the very end again, also when the last bit of a glide comes after the press.
    await latest(page).evaluate((arrow: HTMLElement) => {
      const list = arrow.previousElementSibling!;
      arrow.click();
      queueMicrotask(() => (list.scrollTop -= 19));
    });
    await expect.poll(() => toEnd(page)).toBeLessThan(2);
    await expect(latest(page)).toHaveCount(0);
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
    await hand.tap(await centre(latest(page)), 60);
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

  // Chrome takes a finger that comes down while a list still glides for one that stops it, and sends no click.
  test("a button beside the log works while the log still glides, and works once", async ({ page }) => {
    await openTable(page);
    const hand = await finger(page);
    await startMatch(page, SWORD_FOREST);
    await advance(page, 40);
    const box = (await list(page).boundingBox())!;
    const x = box.x + box.width / 2;
    const flick = () => hand.drag({ x, y: box.y + 60 }, { x, y: box.y + 220 });
    for (let n = 1; n <= 3; n++) {
      await flick();
      await hand.tap(await centre(latest(page)), 60);
      await expect(latest(page)).toHaveCount(0);
      await expect.poll(() => toEnd(page), `time ${n}`).toBeLessThan(2);
    }
    const dial = page.locator(".dial-button");
    for (let n = 40; !(await dial.isEnabled()); n++) await advance(page, 1, n);
    const moves = () => page.evaluate(() => window.__arena2!.actions().length);
    const before = await moves();
    await flick();
    await hand.tap(await centre(dial), 60);
    await page.waitForTimeout(300);
    expect(await moves()).toBe(before + 1);
    // In case the browser does send its click.
    await glides(list(page));
    await hand.tap(await centre(dial), 60);
    await page.waitForTimeout(300);
    expect(await moves()).toBe(before + 2);
  });

  test("a finger that stops the log reads nothing", async ({ page }) => {
    await openTable(page);
    const hand = await finger(page);
    await startMatch(page, SWORD_FOREST);
    await advance(page, 40);
    const line = await centre(page.locator(".feed .move").last());
    const reader = page.locator(".reader");
    await glides(list(page));
    await hand.tap(line, 60);
    await page.waitForTimeout(200);
    await expect(reader).toHaveCount(0);
    await rests(list(page));
    await hand.tap(line, 60);
    await expect(reader).toHaveCount(1);
    await hand.tap(line, 60);
    await expect(reader).toHaveCount(0);
    // An Undo makes the log shorter: it moves, and the browser does not say that it is at rest again.
    await glides(list(page));
    await rests(list(page), "without a word");
    await page.waitForTimeout(600);
    await hand.tap(line, 60);
    await expect(reader).toHaveCount(1);
  });

  test("a button on the gliding list itself is left to the browser", async ({ page }) => {
    await openTable(page);
    const hand = await finger(page);
    await page.locator(".setup-deck").first().click();
    const decks = page.locator(".deck-grid");
    await glides(decks);
    await page.evaluate(() => {
      window.__clicks = [];
      window.addEventListener("click", (e) => window.__clicks.push(e.isTrusted ? "browser" : "own"), true);
    });
    await hand.tap(await centre(decks.locator("button").first()), 60);
    await expect(decks).toHaveCount(0);
    expect(await page.evaluate(() => window.__clicks)).toEqual(["browser"]);
  });
});

/** For all the page can tell, the list now glides: the browser says so in every frame, until it `rests`. */
const glides = (what: Locator) =>
  what.evaluate((el: HTMLElement) => {
    el.dataset.glides = "";
    const step = () => {
      if (el.dataset.glides == null) return;
      el.dispatchEvent(new Event("scroll"));
      requestAnimationFrame(step);
    };
    step();
  });
const rests = (what: Locator, how?: "without a word") =>
  what.evaluate((el: HTMLElement, how) => {
    delete el.dataset.glides;
    if (!how) el.dispatchEvent(new Event("scrollend"));
  }, how);

async function centre(what: { boundingBox(): Promise<{ x: number; y: number; width: number; height: number } | null> }) {
  const box = (await what.boundingBox())!;
  return { x: box.x + box.width / 2, y: box.y + box.height / 2 };
}

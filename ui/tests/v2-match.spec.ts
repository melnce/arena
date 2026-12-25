/** Everything around the cards: history, reading, the bot, watching, links, positions. */
import { expect, test, type Page } from "@playwright/test";
import { advance, finger, mouse, openTable, pointOn, startMatch, tableHash } from "./v2-helpers.ts";

const SWORD_FOREST = { deckA: "wgp-sword-pirate", deckB: "wgp-forest-combo", seed: "4242" };

const button = (page: Page, name: string) => page.getByRole("button", { name, exact: true });

test.describe("history", () => {
  test("undo, redo, mark, return and reroll", async ({ page }) => {
    await openTable(page);
    await startMatch(page, SWORD_FOREST);
    await advance(page, 7);
    const before = await tableHash(page);
    await advance(page, 1, 7);
    const after = await tableHash(page);

    await button(page, "Undo").click();
    expect(await tableHash(page)).toBe(before);
    await button(page, "Redo").click();
    expect(await tableHash(page)).toBe(after);
    await page.keyboard.press("Control+z");
    expect(await tableHash(page)).toBe(before);
    await page.keyboard.press("Control+Shift+z");
    expect(await tableHash(page)).toBe(after);

    // Nothing to return to until there is a mark.
    await expect(button(page, "Return")).toHaveCount(0);
    await button(page, "Mark").click();
    const passTurns = () =>
      page.evaluate(() => {
        const { act, legal, botAction, full } = window.__arena2!;
        for (let n = 0; n < 6; n++) act(legal().find((a) => "end_turn" in a) ?? botAction("first-legal", String(n)));
        return JSON.stringify(full()!.players.a.hand.concat(full()!.players.b.hand).map((c) => c.card));
      });
    const drawn = await passTurns();
    await button(page, "Return").click();
    expect(await tableHash(page)).toBe(after);
    expect(await passTurns()).toBe(drawn);
    await button(page, "Reroll").click();
    expect(await tableHash(page)).toBe(after);
    expect(await passTurns()).not.toBe(drawn);
  });
});

test.describe("reading on a touch screen", () => {
  test.use({ viewport: { width: 1280, height: 800 }, hasTouch: true });

  test("holding a card reads it, and the next tap only puts the text away", async ({ page }) => {
    await openTable(page);
    const hand = await finger(page);
    await startMatch(page, SWORD_FOREST);
    const card = page.locator(".opening-card").first();
    const box = (await card.boundingBox())!;
    const at = { x: box.x + box.width / 2, y: box.y + box.height / 2 };
    const cdp = await page.context().newCDPSession(page);
    await cdp.send("Input.dispatchTouchEvent", { type: "touchStart", touchPoints: [{ ...at, id: 1 }] });
    await expect(page.locator(".reader")).toBeVisible();
    await cdp.send("Input.dispatchTouchEvent", { type: "touchEnd", touchPoints: [] });
    await expect(card).toHaveAttribute("aria-pressed", "false");
    await hand.tap(at);
    await expect(page.locator(".reader")).toHaveCount(0);
    await expect(card).toHaveAttribute("aria-pressed", "false");
    await hand.tap(at);
    await expect(card).toHaveAttribute("aria-pressed", "true");
  });

  test("End turn answers right after a dragged card", async ({ page }) => {
    await openTable(page);
    const hand = await finger(page);
    // Several times, because the browser only sometimes takes the drag for a fling.
    for (const seed of ["500", "501", "502", "503", "504"]) {
      await startMatch(page, { ...SWORD_FOREST, seed });
      // On to a turn with a card that is played without a question.
      const ref = await page.evaluate(() => {
        const { act, botAction, match } = window.__arena2!;
        for (let n = 0; n < 60; n++) {
          const { snap, touch } = match.state.get();
          for (const [ref, action] of snap!.phase === "play" ? touch!.play : []) {
            const probe = match.session!.game.clone();
            probe.apply(JSON.stringify(action));
            const asks = probe.phase() !== "main";
            probe.free();
            if (!asks) return ref;
          }
          act(botAction("h0", String(n)));
        }
        throw new Error("no such card came up");
      });
      await page.waitForTimeout(200);
      const table = (await page.locator(".seam").boundingBox())!;
      const dial = (await page.locator(".dial-button").boundingBox())!;
      await hand.drag(await pointOn(page, ref), { x: table.x + table.width / 2, y: table.y + table.height / 2 });
      await page.waitForTimeout(120);
      await hand.tap({ x: dial.x + dial.width / 2, y: dial.y + dial.height / 2 });
      await expect
        .poll(() => page.evaluate(() => window.__arena2!.actions().slice(-2).map((a) => Object.keys(a)[0])), { message: `seed ${seed}` })
        .toEqual(["play", "end_turn"]);
    }
  });
});

test("the click after a tap never presses what the tap has opened", async ({ page }) => {
  await openTable(page);
  await startMatch(page, { deckA: "wgp-forest-combo", deckB: "wgp-sword-pirate", seed: "13" });
  await advance(page, 14);
  // This card asks for one of its effects. Safari names the mouse, not the finger, in the click that follows.
  await page.locator('.hand [data-ref="hand:a:2"]').evaluate((card) => {
    for (const type of ["pointerdown", "pointerup"]) {
      card.dispatchEvent(new PointerEvent(type, { bubbles: true, pointerId: 7, pointerType: "touch" }));
    }
  });
  const option = page.locator(".choice-option").first();
  await option.evaluate((el) =>
    el.dispatchEvent(new PointerEvent("click", { bubbles: true, cancelable: true, detail: 1, pointerId: 1, pointerType: "mouse" })),
  );
  const played = () => page.evaluate(() => window.__arena2!.actions().slice(14).map((a) => Object.keys(a)[0]));
  expect(await played()).toEqual(["play"]);
  await option.click();
  expect(await played()).toEqual(["play", "choose"]);
});

test.describe("against the bot", () => {
  test("from the start screen to the result, with the bot's hand never on the page", async ({ page }) => {
    test.setTimeout(180_000);
    const errors = await openTable(page);
    await page.evaluate(() => window.__arena2!.settings.change({ mode: "vs-bot", first: "a", bot: "h0" }));
    await button(page, "Start match").click();
    await expect(page.getByRole("dialog", { name: "Opening hand" })).toBeVisible();
    await button(page, "Keep this hand").click();
    let spotlights = 0;
    for (let n = 0; n < 2000; n++) {
      const now = await page.evaluate((n) => {
        const { match, act, botAction, full } = window.__arena2!;
        if (full()!.phase === "terminal") return "over";
        if (match.humanMayAct) act(botAction("h0", String(n)));
        return document.querySelector(".spotlight") ? "spotlight" : "";
      }, n);
      if (now === "over") break;
      if (now === "spotlight") spotlights++;
      if (n % 10 === 0) {
        const leak = await page.evaluate(() => {
          const shown = document.querySelectorAll('.hand[data-side="top"] .card-back').length;
          const named = document.querySelectorAll('.hand[data-side="top"] :is([data-card], [data-ref], img)').length;
          return { missing: window.__arena2!.full()!.players.b.hand.length - shown, named };
        });
        expect(leak).toEqual({ missing: 0, named: 0 });
      }
      await page.waitForTimeout(50);
    }
    expect(spotlights).toBeGreaterThan(0);
    await expect(page.locator(".dialog--result h1")).toHaveText(/You win|The bot wins|Draw/);
    await button(page, "See the table").click();
    await expect(page.locator(".dialog--result")).toHaveCount(0);
    await page.locator(".result-tab").click();
    const seed = await page.evaluate(() => window.__arena2!.match.session!.cfg.seed.toString());
    await button(page, "Same seed again").click();
    await expect(page.getByRole("dialog", { name: "Opening hand" })).toBeVisible();
    expect(await page.evaluate(() => window.__arena2!.match.session!.cfg.seed.toString())).toBe(seed);
    expect(errors).toEqual([]);
  });

  test("the bot makes the same moves in both clients", async ({ page }) => {
    test.setTimeout(180_000);
    await openTable(page);
    await startMatch(page, SWORD_FOREST);
    const log = await page.evaluate(() => {
      const { act, botAction, full, match, exportLog } = window.__arena2!;
      for (let n = 0; full()!.turn < 4 || match.state.get().snap!.phase !== "play" || full()!.active !== "a"; n++) {
        act(botAction("h0", String(n)));
      }
      return exportLog();
    });
    /** You pass up to three turns, or until the bot has won; returns everything played by then. */
    const passThreeTurns = async (client: "__arena" | "__arena2", endTurn: string) => {
      const over = () => page.evaluate((c) => (window[c]!.full() as { phase: unknown }).phase === "terminal", client);
      const botIsDone = () =>
        page.waitForFunction(
          (c) => {
            const legal = window[c]!.legal() as Array<{ end_turn?: { player: string } }>;
            return legal.length === 0 || legal.some((a) => a.end_turn?.player === "a");
          },
          client,
          { timeout: 60_000 },
        );
      await botIsDone();
      for (let turn = 0; turn < 3 && !(await over()); turn++) {
        await page.locator(endTurn).click();
        await botIsDone();
      }
      return page.evaluate((c) => window[c]!.actions(), client);
    };
    await page.evaluate(() => window.__arena2!.armBot("a", "h0:nodes=6000"));
    const second = await passThreeTurns("__arena2", ".dial-button");
    expect(second.length).toBeGreaterThan(log.actions.length + 12);

    await page.goto("/old/?localbot=0");
    await expect(page.locator("#bundleMeta")).toContainText("cards", { timeout: 30_000 });
    await page.evaluate((l) => window.__arena!.loadLog(l), log);
    await page.evaluate(() => window.__arena!.armVsBot({ humanSide: "a", botPolicy: "h0:nodes=6000" }));
    expect(await passThreeTurns("__arena", "#endTurnRed:visible, #endTurnBlue:visible")).toEqual(second);
  });
});

test("from the review into a turn and back to the review", async ({ page }) => {
  test.setTimeout(180_000);
  const errors = await openTable(page);
  await startMatch(page, SWORD_FOREST);
  await advance(page, 400);
  await page.evaluate(() => {
    window.__arena2!.quickReviews();
    window.__arena2!.armBot("a", "h0");
  });
  const end = await tableHash(page);
  const rows = page.locator(".review tbody tr");
  const marked = page.locator('.review tr[aria-current="true"] td:first-child');
  const table = () => page.evaluate(() => ({ turn: window.__arena2!.full()!.turn, active: window.__arena2!.full()!.active }));

  await button(page, "Review my turns").click();
  // Straight into the first turn, while the others are still being looked at.
  await rows.first().getByRole("button", { name: "Open" }).click();
  await expect(page.locator(".review")).toHaveCount(0);
  expect(await table()).toEqual({ turn: 1, active: "a" });
  await expect(button(page, "Redo")).toBeEnabled();
  // Played differently this time.
  await page.locator(".dial-button").click();
  expect(await table()).toEqual({ turn: 1, active: "b" });
  await button(page, "Back to review").click();
  await expect(marked).toHaveText("1");
  expect(await tableHash(page)).toBe(end);

  // The review goes on where it stopped, and nothing in it is lost.
  await expect(page.locator(".review-progress")).toHaveText(/^(\d+) of \1 turns$/, { timeout: 120_000 });
  const turns = await rows.locator("td:first-child").allTextContents();
  expect(turns.length).toBeGreaterThan(3);

  // Another turn, played out to the end this time: the result knows the way back too.
  await rows.last().getByRole("button", { name: "Open" }).click();
  expect((await table()).turn).toBe(Number(turns.at(-1)));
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
  expect(await page.evaluate(() => window.__arena2!.review.state.get().result)).toBeNull();
  expect(errors).toEqual([]);
});

test("watching two bots: pause, step, play to the end", async ({ page }) => {
  test.setTimeout(180_000);
  await openTable(page);
  await page.evaluate(() => window.__arena2!.settings.change({ watchSpeed: 5 }));
  await startMatch(page, { ...SWORD_FOREST, mode: "watch" });
  const played = () => page.evaluate(() => window.__arena2!.actions().length);
  await expect.poll(played).toBeGreaterThan(1);
  await button(page, "Pause").click();
  const paused = await played();
  await page.waitForTimeout(1200);
  expect(await played()).toBe(paused);
  await button(page, "Step").click();
  expect(await played()).toBe(paused + 1);
  await button(page, "Undo").click();
  expect(await played()).toBe(paused);
  await page.evaluate(() => window.__arena2!.settings.change({ watchSpeed: 20 }));
  await button(page, "Play").click();
  await expect(page.locator(".dialog--result h1")).toHaveText(/Bot [AB] wins|Draw/, { timeout: 120_000 });
});

for (const mode of ["hotseat", "vs-bot"] as const) {
  test(`the address of a match opens the same match, ${mode}`, async ({ page }) => {
    await openTable(page);
    await startMatch(page, { ...SWORD_FOREST, mode });
    const address = page.url();
    expect(address).toContain("seed=4242");
    await page.goto("about:blank");
    await page.goto(address);
    await expect(page.locator(".opening-card")).toHaveCount(4, { timeout: 30_000 });
    const cfg = await page.evaluate(() => {
      const { seed, deckAId, deckBId, mode } = window.__arena2!.match.session!.cfg;
      return [seed.toString(), deckAId, deckBId, mode];
    });
    expect(cfg).toEqual(["4242", SWORD_FOREST.deckA, SWORD_FOREST.deckB, mode]);
  });
}

test("a saved position survives a reload and opens in the old client too", async ({ page }) => {
  await openTable(page);
  await startMatch(page, SWORD_FOREST);
  await advance(page, 20);
  const hash = await tableHash(page);
  const log = await page.evaluate(() => window.__arena2!.exportLog());
  page.on("dialog", (d) => void d.accept("Before the push"));
  await button(page, "Settings").click();
  await button(page, "Save this position").click();
  await page.reload();
  await page.waitForFunction(() => window.__arena2 != null);
  await expect(page.locator(".opening-card")).toHaveCount(4, { timeout: 30_000 });
  await button(page, "Keep this hand").click();
  await button(page, "Keep this hand").click();
  await expect(page.getByRole("dialog", { name: "Opening hand" })).toHaveCount(0);
  await button(page, "Settings").click();
  await page.locator(".position-name", { hasText: "Before the push" }).click();
  await expect.poll(() => tableHash(page)).toBe(hash);

  await page.goto("/old/?localbot=0");
  await expect(page.locator("#bundleMeta")).toContainText("cards", { timeout: 30_000 });
  await page.evaluate((l) => window.__arena!.loadLog(l), log);
  expect(await page.evaluate(() => window.__arena!.hash())).toBe(hash);
});

test("hovering explains a card, and the start screen's own buttons stay reachable", async ({ page }) => {
  const errors = await openTable(page);
  await button(page, "Settings").click();
  await expect(page.getByRole("dialog", { name: "Settings" })).toBeVisible();
  await page.keyboard.press("Escape");
  await page.locator(".setup-deck").first().click();
  await expect(page.locator(".deck-tile").first()).toBeVisible();
  await page.keyboard.press("Escape");
  await startMatch(page, SWORD_FOREST);
  await advance(page, 12);
  const at = await pointOn(page, "hand:a:0");
  await mouse(page).tap({ x: 5, y: 450 });
  await page.mouse.move(at.x, at.y);
  const name = await page.evaluate(() => window.__arena2!.full()!.players.a.hand[0]!.name);
  await expect(page.locator(".reader")).toContainText(name);
  expect(errors).toEqual([]);
});

/** Phones on their side and upright (the smallest and a tall one), tablets both ways round, desktops. */
const SCREENS = [
  [667, 375], [740, 360], [360, 640], [412, 915], [768, 1024], [1024, 768], [1280, 800], [1920, 950],
] as const;

test("the start screen fits on every screen", async ({ page }) => {
  await openTable(page);
  for (const [width, height] of SCREENS) {
    await page.setViewportSize({ width, height });
    expect(await page.evaluate(layoutFaults), `${width} × ${height}`).toEqual([]);
  }
});

for (const hidden of [false, true]) {
  const mode = hidden ? "the bot's hand hidden" : "both hands open";
  test(`${mode}: on every screen all is in view, nothing covers anything, and no line is cut`, async ({ page }) => {
    await openTable(page);
    await startMatch(page, { deckA: "wgp-rune-test-subject", deckB: "meta-haven-evo", seed: "1002", first: "b" });
    // A late turn with full boards and nine cards in one hand.
    await advance(page, 115);
    if (hidden) await page.evaluate(() => window.__arena2!.armBot("a", "first-legal"));
    // A replayed turn adds the way back to its review.
    else await page.evaluate(() => window.__arena2!.match.state.set({ replaying: true }));
    await expect(page.locator(".piece")).toHaveCount(10);
    await fillCorners(page);
    await expect(page.locator(".crest--empty")).toHaveCount(0);
    for (const [width, height] of SCREENS) {
      await page.setViewportSize({ width, height });
      expect(await page.evaluate(layoutFaults), `${width} × ${height}`).toEqual([]);
    }
  });
}

/** The most a corner can hold: five crests with a number, and a craft with its own count. */
const fillCorners = (page: Page) =>
  page.evaluate(() => {
    const { state } = window.__arena2!.match;
    const { decks, snap } = structuredClone(state.get());
    const crest = Object.values(snap!.full.players).flatMap((p) => p.crests)[0]!;
    for (const seat of ["a", "b"] as const) {
      snap!.full.players[seat].crests = Array.from({ length: 5 }, () => ({ ...crest, countdown: 10 }));
      snap!.full.players[seat].rally = 27;
      decks![seat].craft = "swordcraft";
    }
    state.set({ snap, decks });
  });

/** Runs in the page: names what leaves the screen, covers something else, or sticks out of its line. */
async function layoutFaults(): Promise<string[]> {
  // Cards slide in from outside; measure where they end up.
  const passing = document.getAnimations().filter((a) => a.effect?.getTiming().iterations !== Infinity);
  await Promise.allSettled(passing.map((a) => a.finished));

  type Box = { left: number; top: number; right: number; bottom: number };
  const shown = (selector: string) =>
    [...document.querySelectorAll<HTMLElement>(selector)].filter((el) => el.checkVisibility({ visibilityProperty: true }));
  const inside = (a: Box, b: Box) =>
    a.left >= b.left - 1 && a.top >= b.top - 1 && a.right <= b.right + 1 && a.bottom <= b.bottom + 1;
  const name = (el: Element) => el.closest("[data-ref]")?.getAttribute("data-ref") ?? (el.className || el.textContent!);

  const parts = [
    ".menu button", ".tools .icon-button", ".crest, .counts", ".orb, .leader", ".seat-name:not(:empty)",
    ".piece", ".hand .card, .card-back", ".dial-button, .pp-value, .bonus", ".feed",
    ".segmented button", ".setup-portrait", ".setup-deck, .setup-bot select", ".setup-start", ".setup-seed input",
  ].flatMap((selector) =>
    shown(selector).map((el) => {
      const { left, top, right, bottom, width } = el.getBoundingClientRect();
      // A card picture has clear margins around the printed frame.
      const clear = el.matches(".card") ? width * 0.08 : 0;
      return { el, selector, box: { left: left + clear, top, right: right - clear, bottom } };
    }),
  );
  const screen = { left: 0, top: 0, right: innerWidth, bottom: innerHeight };
  const out = parts.filter((p) => !inside(p.box, screen)).map((p) => `${name(p.el)} leaves the screen`);
  const covers = parts.flatMap((p, i) =>
    parts
      .slice(i + 1)
      .filter(
        (q) =>
          q.selector !== p.selector &&
          Math.min(p.box.right, q.box.right) - Math.max(p.box.left, q.box.left) > 2 &&
          Math.min(p.box.bottom, q.box.bottom) - Math.max(p.box.top, q.box.top) > 2,
      )
      .map((q) => `${name(p.el)} covers ${name(q.el)}`),
  );
  const cut = shown(".feed-move b, .feed-what")
    .filter((el) => !inside(el.getBoundingClientRect(), el.parentElement!.getBoundingClientRect()))
    .map((el) => `${name(el)} is cut`);
  return [...out, ...covers, ...cut];
}

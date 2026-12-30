/** The cards of a deck, looked at from the start screen, while a deck is being chosen, and from the table. */
import { readFileSync } from "node:fs";
import { expect, test, type Locator, type Page } from "@playwright/test";
import { deck } from "./v2-engine.ts";
import { advance, finger, layoutFaults, openTable, SCREENS, startMatch, tableHash } from "./v2-helpers.ts";

type Official = { name: string; kind: string; cost: number; text: string; related_card_ids: Array<string | number> };
const OFFICIAL = JSON.parse(readFileSync(new URL("../../cards/official/catalog.json", import.meta.url), "utf8")) as Record<string, Official>;

type List = Record<string, number>;
const list = (id: string) => JSON.parse(deck(id)) as List;
/** Files of decks that are kept, whatever leaves Rotation. */
const [SWORD, FOREST] = ["wgp-sword-pirate", "wgp-forest-combo"] as const;
/** With a card that leads to eight others, and one of these on to more. And with one whose page names its own crest. */
const [BULLET, GEAR, STRIKER, FILENE] = ["10071310", "90071210", "90072110", "11144120"] as const;
const { "10771110": _, ...portal } = list("wgp-portal-artifact");
const PORTAL: List = { ...portal, "10671110": 1, [BULLET]: 1, [FILENE]: 1 };

/** The pictures of some three hundred cards are of no use here. */
test.beforeEach(({ page }) => page.route("https://shadowverse-wb.com/**", (route) => route.abort()));

const viewer = (page: Page) => page.locator(".dialog--deck");
const card = (page: Page, id: string) => page.locator(`.deck-card[data-card="${id}"]`);
const related = (page: Page, id: string) => page.locator(`.deck-related [data-card="${id}"]`);
const countOf = (page: Page, side: "top" | "bottom") => page.locator(`.corner[data-side="${side}"] .count-deck`);
const button = (page: Page, name: string) => page.getByRole("button", { name, exact: true });
/** Name of the card that is read. */
const reading = (page: Page) => page.locator(".deck-text .tooltip-header-name");

/** The number of cards for each cost. */
const bars = (page: Page) =>
  page.locator(".deck-curve span").evaluateAll((all) => all.map((bar) => [bar.querySelector("b")!.textContent, Number(bar.querySelector("small")!.textContent)]));

/** What is on show, in its order. */
const shown = (page: Page) =>
  page.locator(".deck-card").evaluateAll((cards) => cards.map((el) => [(el as HTMLElement).dataset.card!, Number(el.textContent!.split("×")[1])] as const));

const sum = (some: ReadonlyArray<readonly [string, number]>) => some.reduce((n, [, copies]) => n + copies, 0);

/** A match with exactly these cards, whatever the lists are called. */
const startWith = (page: Page, deckA: List, deckB: List, more: Partial<{ deckAId: string; deckBId: string; mode: "hotseat" | "vs-bot" }> = {}) =>
  page.evaluate(
    (o) =>
      window.__arena2!.start({
        seed: "4242",
        deckAId: "",
        deckBId: "",
        first: "a",
        mode: "hotseat",
        humanSide: "a",
        hideBotHand: true,
        policyA: "first-legal",
        policyB: "first-legal",
        ...o,
      }),
    { deckA, deckB, ...more },
  );

test("every deck that can be chosen: each of its cards, how many there are, and the cheapest first", async ({ page }) => {
  const errors = await openTable(page);
  await page.locator(".setup-deck").first().click();
  const ids = await page.locator(".deck-tile").evaluateAll((tiles) => tiles.map((el) => (el as HTMLElement).dataset.deck!));
  expect(ids.length).toBeGreaterThan(20);
  for (const [i, id] of ids.entries()) {
    await page.locator(".deck-look").nth(i).click();
    const cards = await shown(page);
    expect(Object.fromEntries(cards), id).toEqual(list(id));

    const costs = cards.map(([card]) => OFFICIAL[card]!.cost);
    const KINDS = ["follower", "spell", "amulet"];
    /** By cost, and for the same cost by kind. */
    const places = cards.map(([card], n) => 10 * costs[n]! + KINDS.indexOf(OFFICIAL[card]!.kind));
    expect(places, id).toEqual([...places].sort((a, b) => a - b));
    const kinds = KINDS
      .map((kind) => [kind, sum(cards.filter(([card]) => OFFICIAL[card]!.kind === kind))] as const)
      .filter(([, n]) => n > 0)
      .map(([kind, n]) => `${n} ${kind}${n === 1 ? "" : "s"}`);
    await expect(page.locator(".deck-title p"), id).toHaveText(`${sum(cards)} cards: ${kinds.join(", ")}`);
    const labels = [...(costs[0] === 0 ? ["0"] : []), "1", "2", "3", "4", "5", "6", "7", "8+"];
    expect(await bars(page), id).toEqual(labels.map((cost) => [cost, sum(cards.filter((_, n) => (costs[n]! < 8 ? `${costs[n]}` : "8+") === cost))]));
    await page.keyboard.press("Escape");
    await expect(viewer(page)).toHaveCount(0);
  }
  expect(errors).toEqual([]);
});

test.describe("from the start screen", () => {
  test("each seat leads to its own deck, and every way out leads back", async ({ page }) => {
    await openTable(page);
    const [mine, bots] = await page.evaluate(() => {
      const { settings } = window.__arena2!;
      return [settings.get().deckA, settings.get().deckB];
    });
    expect(mine).not.toBe(bots);
    const waysOut = [
      () => page.keyboard.press("Escape"),
      () => button(page, "Close").click(),
      () => page.mouse.click(3, 400), // beside it
    ];
    for (const [i, [name, id]] of [["You", mine!], ["Bot", bots!], ["You", mine!]].entries()) {
      await button(page, `${name}: see the cards`).click();
      expect(Object.fromEntries(await shown(page))).toEqual(list(id));
      await expect(viewer(page).locator("h2")).toHaveText(await page.locator(`.setup-seat[data-seat="${name === "You" ? "a" : "b"}"] .setup-deck`).innerText());
      // It is only looked at here.
      await expect(button(page, "Choose")).toHaveCount(0);
      await waysOut[i]!();
      await expect(viewer(page)).toHaveCount(0);
      await expect(page.locator(".setup")).toBeVisible();
    }
  });

  test("while a deck is being chosen: back to the others, or this one", async ({ page }) => {
    await openTable(page);
    const deckA = () => page.evaluate(() => window.__arena2!.settings.get().deckA);
    const before = await deckA();
    await page.locator('[data-seat="a"] .setup-deck').click();
    const grid = page.locator(".deck-grid");
    const look = page.locator(".deck-choice", { has: page.locator('[aria-pressed="false"]') }).first().locator(".deck-look");
    const other = await page.locator('.deck-tile[aria-pressed="false"]').first().getAttribute("data-deck");

    await look.click();
    await page.keyboard.press("Escape");
    await expect(viewer(page)).toHaveCount(0);
    await expect(grid).toBeVisible();
    await look.click();
    await viewer(page).getByRole("button", { name: "Close" }).click();
    await expect(viewer(page)).toHaveCount(0);
    await expect(grid).toBeVisible();
    expect(await deckA()).toBe(before);

    await look.click();
    await button(page, "Choose").click();
    await expect(page.locator(".dialog")).toHaveCount(0);
    expect(await deckA()).toBe(other);
  });

  test("the longest names leave room for the way to the cards on every screen", async ({ page }) => {
    await openTable(page);
    await page.evaluate(async () => {
      const { entries } = (await (await fetch("/decks/manifest.json")).json()) as { entries: Array<{ id: string; label: string }> };
      const [deckA, deckB] = entries.sort((a, b) => b.label.length - a.label.length).map(({ id }) => id);
      window.__arena2!.settings.change({ deckA, deckB });
    });
    for (const [width, height] of SCREENS) {
      await page.setViewportSize({ width, height });
      expect(await page.evaluate(layoutFaults), `${width} × ${height}`).toEqual([]);
    }
  });
});

test.describe("reading", () => {
  const nameOf = (id: string) => OFFICIAL[id]!.name;

  test("with a mouse: what it points at, and the chosen one again when it leaves", async ({ page }) => {
    await openTable(page);
    await startWith(page, PORTAL, list(FOREST));
    await countOf(page, "bottom").click();
    const cards = await shown(page);
    const [first, second, third] = cards.map(([id]) => id);
    await expect(reading(page)).toHaveText(nameOf(first!));
    await card(page, second!).hover();
    await expect(reading(page)).toHaveText(nameOf(second!));
    await expect(card(page, first!)).toHaveAttribute("aria-pressed", "true");
    await page.locator(".deck-title").hover();
    await expect(reading(page)).toHaveText(nameOf(first!));
    await card(page, third!).click();
    await card(page, second!).hover();
    await page.locator(".deck-words").hover();
    await expect(reading(page)).toHaveText(nameOf(third!));
    await expect(card(page, third!)).toHaveAttribute("aria-pressed", "true");
  });

  test("the cards that a card brings, further on, and all the way back", async ({ page }) => {
    await openTable(page);
    await startWith(page, PORTAL, list(FOREST));
    await countOf(page, "bottom").click();
    for (const [id] of await shown(page)) {
      await card(page, id).click();
      const others = OFFICIAL[id]!.related_card_ids.map(String).filter((other) => other !== id && OFFICIAL[other]);
      expect(await page.locator(".deck-related [data-card]").evaluateAll((all) => all.map((el) => (el as HTMLElement).dataset.card)), nameOf(id)).toEqual(others);
    }
    await card(page, BULLET).click();
    for (const id of [GEAR, STRIKER]) {
      await related(page, id).click();
      await expect(reading(page)).toHaveText(nameOf(id));
      // It is in no list, so the one it was opened from stays marked.
      await expect(card(page, BULLET)).toHaveAttribute("aria-pressed", "true");
    }
    for (const id of [GEAR, BULLET]) {
      await page.locator(".deck-back").click();
      await expect(reading(page)).toHaveText(nameOf(id));
    }
    await expect(page.locator(".deck-back")).toHaveCount(0);
    await related(page, GEAR).click();
    const [other] = (await shown(page)).map(([id]) => id);
    await card(page, other!).click();
    await expect(reading(page)).toHaveText(nameOf(other!));
    await expect(page.locator(".deck-back")).toHaveCount(0);
  });

  test("a text says what is printed, and counts nothing that only a match could know", async ({ page }) => {
    // Rally, and a crest with a text of its own.
    const RALLY = "10824110";
    const CREST = "10724110";
    expect(OFFICIAL[RALLY]!.text).toContain("Rally (20)");
    await openTable(page);
    await startWith(page, { ...list(SWORD), [RALLY]: 1, [CREST]: 1 }, list(FOREST));
    await countOf(page, "bottom").click();
    await card(page, RALLY).click();
    await expect(page.locator(".deck-words")).toContainText("Rally (20) - Deal 4 damage to the enemy leader.");
    await expect(page.locator(".deck-words")).not.toContainText("/ 20");
    await card(page, CREST).click();
    await expect(page.locator(".deck-words .tooltip-crest-name")).toHaveText(`Crest: ${nameOf(CREST)}`);
  });

  test.describe("with a finger", () => {
    test.use({ viewport: { width: 740, height: 360 }, hasTouch: true });

    const middle = async (what: Locator) => {
      const box = (await what.boundingBox())!;
      return { x: box.x + box.width / 2, y: box.y + box.height / 2 };
    };

    test("tapped or held, a card is read; drawn along, the list only moves", async ({ page }) => {
      await openTable(page);
      const hand = await finger(page);
      await startWith(page, PORTAL, list(FOREST));
      await hand.tap(await middle(countOf(page, "bottom")), 60);
      const ids = (await shown(page)).map(([id]) => id);
      await expect(reading(page)).toHaveText(nameOf(ids[0]!));
      await hand.tap(await middle(card(page, ids[1]!)), 60);
      await expect(reading(page)).toHaveText(nameOf(ids[1]!));

      // What a phone sends for a card that is held: no click, and its menu unless that is prevented.
      const prevented = await card(page, ids[2]!).evaluate((el) => !el.dispatchEvent(new MouseEvent("contextmenu", { bubbles: true, cancelable: true })));
      expect(prevented).toBe(true);
      await expect(reading(page)).toHaveText(nameOf(ids[2]!));

      // On its way the finger comes down on another card. That one is not meant.
      await page.evaluate(() => {
        new MutationObserver(() => (document.body.dataset.changed = "")).observe(document.querySelector(".deck")!, { childList: true });
      });
      const from = await middle(card(page, ids[6]!));
      await hand.drag(from, { x: from.x, y: from.y - 140 });
      const drawnUp = (what: string) => page.locator(what).evaluate((el) => el.scrollTop);
      await expect.poll(() => drawnUp(".deck-cards")).toBeGreaterThan(60);
      await expect(reading(page)).toHaveText(nameOf(ids[2]!));
      await expect(page.locator("body")).not.toHaveAttribute("data-changed");

      // Every text begins at its beginning.
      await card(page, BULLET).evaluate((el: HTMLElement) => el.click());
      await page.locator(".deck-words").evaluate((el) => (el.scrollTop = el.scrollHeight));
      expect(await drawnUp(".deck-words")).toBeGreaterThan(20);
      await related(page, GEAR).evaluate((el: HTMLElement) => el.click());
      await expect(reading(page)).toHaveText(nameOf(GEAR));
      expect(await drawnUp(".deck-words")).toBe(0);
    });
  });
});

test.describe("in a match", () => {
  test("a list of three: one costs nothing, one is alone, and a long text moves nothing", async ({ page }) => {
    const [NOTHING, NINE] = ["10461210", "11074110"];
    await openTable(page);
    await startWith(page, { [NINE]: 3, [BULLET]: 1, [NOTHING]: 36 }, list(FOREST));
    await countOf(page, "bottom").click();
    expect(await shown(page)).toEqual([[NOTHING, 36], [BULLET, 1], [NINE, 3]]);
    await expect(page.locator(".deck-title p")).toHaveText("40 cards: 3 followers, 1 spell, 36 amulets");
    const costs = ["0", "1", "2", "3", "4", "5", "6", "7", "8+"];
    expect(await bars(page)).toEqual(costs.map((cost) => [cost, { "0": 36, [OFFICIAL[BULLET]!.cost]: 1, "8+": 3 }[cost] ?? 0]));
    const box = await page.locator(".deck").boundingBox();
    for (const id of [BULLET, NINE]) {
      await card(page, id).click();
      expect(await page.locator(".deck").boundingBox()).toEqual(box);
    }
  });

  test("each side's count opens its list, as the match is played with it", async ({ page }) => {
    await openTable(page);
    // Named like a deck of the menu, but one card is another: the match counts.
    const menu = await page.evaluate(() => window.__arena2!.settings.get().deckA);
    await startWith(page, PORTAL, list(FOREST), { deckAId: menu, mode: "vs-bot" });
    const open = async (side: "top" | "bottom") => {
      await countOf(page, side).click();
      const cards = Object.fromEntries(await shown(page));
      await page.keyboard.press("Escape");
      await expect(viewer(page)).toHaveCount(0);
      return cards;
    };
    // The opening hand is the best time to look.
    await expect(page.getByRole("dialog", { name: "Opening hand" })).toBeVisible();
    expect(await open("bottom")).toEqual(PORTAL);
    expect(await open("top")).toEqual(list(FOREST));
    await expect(page.getByRole("dialog", { name: "Opening hand" })).toBeVisible();
    await button(page, "Keep this hand").click();
    await page.waitForFunction(() => window.__arena2!.match.humanMayAct && window.__arena2!.full()!.turn > 0);
    expect(await open("bottom")).toEqual(PORTAL);
    expect(await open("top")).toEqual(list(FOREST));
  });

  test("it is the same list all along: what has been drawn is not said", async ({ page }) => {
    await openTable(page);
    await startMatch(page, { deckA: SWORD, deckB: FOREST, seed: "7" });
    const lists = async () => {
      const seen: string[] = [];
      for (const side of ["top", "bottom"] as const) {
        await countOf(page, side).click();
        seen.push((await viewer(page).textContent())!);
        await page.keyboard.press("Escape");
      }
      return seen;
    };
    const before = await lists();
    await advance(page, 60);
    await page.evaluate(() => window.__arena2!.armBot("a", "first-legal"));
    expect(await page.evaluate(() => window.__arena2!.full()!.players.b.deck.length)).toBeLessThan(34);
    expect(await lists()).toEqual(before);
  });

  test("the match waits behind it as it was", async ({ page }) => {
    const errors = await openTable(page, "normal");
    await startMatch(page, { deckA: SWORD, deckB: FOREST, seed: "7" });
    await advance(page, 24);
    await page.waitForFunction(() => !window.__arena2!.playback.state.get().busy, null, { timeout: 60_000 });
    const [hash, moves] = [await tableHash(page), await page.evaluate(() => window.__arena2!.actions().length)];
    await countOf(page, "bottom").click();
    const [first, second] = (await shown(page)).map(([id]) => id);
    await card(page, second!).click();
    await card(page, first!).click({ button: "right" });
    await expect(reading(page)).toHaveText(OFFICIAL[first!]!.name);
    // The table reads a card in its left column. That one is not for this list.
    await expect(page.locator(".column .reader")).toHaveCount(0);
    await page.keyboard.press("Escape");
    expect(await tableHash(page)).toBe(hash);
    expect(await page.evaluate(() => window.__arena2!.actions().length)).toBe(moves);
    expect(errors).toEqual([]);
  });
});

/** Runs in the page: names what leaves the screen, lies over something else, or cannot be reached. */
async function viewerFaults(): Promise<string[]> {
  await Promise.allSettled(document.getAnimations().map((a) => a.finished));
  const el = (selector: string) => document.querySelector<HTMLElement>(`.dialog--deck ${selector}`)!;
  const box = (selector: string) => el(selector).getBoundingClientRect();
  type Box = Pick<DOMRect, "left" | "top" | "right" | "bottom">;
  const inside = (a: Box, b: Box) => a.left >= b.left - 1 && a.top >= b.top - 1 && a.right <= b.right + 1 && a.bottom <= b.bottom + 1;
  const apart = (a: Box, b: Box) => a.right <= b.left + 1 || b.right <= a.left + 1 || a.bottom <= b.top + 1 || b.bottom <= a.top + 1;
  const out: string[] = [];
  const screen = { left: 0, top: 0, right: innerWidth, bottom: innerHeight };
  if (!inside(box(".deck"), screen)) out.push("it leaves the screen");
  const parts = [".deck-head", ".deck-cards", ".deck-text"];
  for (const part of [...parts, ".deck-title", '[aria-label="Close"]', ".deck-text .card-image"]) {
    if (!inside(box(part), box(".deck"))) out.push(`${part} leaves the box`);
    if (el(part).scrollWidth > el(part).clientWidth + 1) out.push(`${part} is wider than its place`);
  }
  for (const [i, a] of parts.entries()) for (const b of parts.slice(i + 1)) if (!apart(box(a), box(b))) out.push(`${a} covers ${b}`);
  if (!apart(box(".deck-title"), box('[aria-label="Close"]'))) out.push("the name covers the button");
  if (box(".deck-card").width < 54) out.push(`a card is only ${box(".deck-card").width} wide`);
  if (box(".deck-cards").height < 1.5 * box(".deck-card").height) out.push("less than a row and a half of cards");
  if (box(".deck-words").height < 120 || box(".deck-words").width < 150) out.push("too little room for the text");
  // Whatever is longer than its place can be drawn up to its end.
  for (const [list, last] of [[".deck-cards", ".deck-cards li:last-child"], [".deck-words", ".deck-words > :last-child > :last-child"]] as const) {
    el(list).scrollTop = el(list).scrollHeight;
    if (box(last).bottom > box(list).bottom + 1) out.push(`${last} is out of reach`);
    el(list).scrollTop = 0;
  }
  return out;
}

test("on every screen: the longest list and the longest text", async ({ page }) => {
  await openTable(page);
  const longest = list("wgp-portal-highlander");
  await startWith(page, { ...longest, [BULLET]: 1 }, list(FOREST));
  await countOf(page, "bottom").click();
  await card(page, BULLET).click();
  await page.locator(".deck-title").hover();
  await expect(page.locator(".deck-related [data-card]")).toHaveCount(8);
  for (const [width, height] of SCREENS) {
    await page.setViewportSize({ width, height });
    expect(await page.evaluate(viewerFaults), `${width} × ${height}`).toEqual([]);
  }
  // An ordinary deck needs no scrolling on a tablet or a desktop on its side.
  await page.keyboard.press("Escape");
  await countOf(page, "top").click();
  for (const [width, height] of SCREENS.filter(([width, height]) => width > height && height > 520)) {
    await page.setViewportSize({ width, height });
    const hidden = await page.locator(".deck-cards").evaluate((el) => el.scrollHeight - el.clientHeight);
    expect(hidden, `${width} × ${height}`).toBeLessThanOrEqual(0);
  }
});

for (const mode of ["hotseat", "vs-bot"] as const) {
  test(`over the opening hand both decks are in reach, and nothing lies over the cards, ${mode}`, async ({ page }) => {
    await openTable(page);
    await startMatch(page, { deckA: SWORD, deckB: FOREST, seed: "4242", mode, policy: "first-legal" });
    await expect(page.locator(".opening-card")).toHaveCount(4);
    for (const [width, height] of SCREENS) {
      await page.setViewportSize({ width, height });
      const [covered, blocked] = await page.evaluate(async () => {
        await Promise.allSettled(document.getAnimations().map((a) => a.finished));
        /** Is it on top at its corners, a little inside, and in its middle? A card picture has clear margins. */
        const free = (el: HTMLElement) => {
          const { left, top, width, height } = el.getBoundingClientRect();
          return [[0.12, 0.1], [0.88, 0.1], [0.5, 0.5], [0.12, 0.9], [0.88, 0.9]].every(([x, y]) =>
            el.contains(document.elementFromPoint(left + x! * width, top + y! * height)),
          );
        };
        return [".opening-card, .dialog--hand :is(h2, p, button)", ".count-deck, .menu button"].map((what) =>
          [...document.querySelectorAll<HTMLElement>(what)].filter((el) => !free(el)).map((el) => el.className || el.textContent),
        );
      });
      expect(covered, `${width} × ${height}`).toEqual([]);
      expect(blocked, `${width} × ${height}`).toEqual([]);
    }
    // Once a deck is open, what stayed in reach lies under it.
    await countOf(page, "top").click();
    for (const [width, height] of SCREENS) {
      await page.setViewportSize({ width, height });
      const onTop = await page.evaluate(() =>
        [...document.querySelectorAll(".count-deck, .menu button")].filter((el) => {
          const { left, top, width, height } = el.getBoundingClientRect();
          return !document.elementFromPoint(left + width / 2, top + height / 2)?.closest(".dialog--deck");
        }).length,
      );
      expect(onTop, `${width} × ${height}`).toBe(0);
    }
  });
}

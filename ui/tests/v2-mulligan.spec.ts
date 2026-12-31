/** "Ask the bot" at the opening hand, and opening hands to practise with in the deck viewer. */
import { readFileSync } from "node:fs";
import { expect, test, type Page } from "@playwright/test";
import { makeGameFromLog, reviewBotSeed, reviewValueSeed } from "../src/review-driver.ts";
import { QUICK_OPENING_SPEC } from "../src/review-spec.ts";
import { mean, turnCost } from "../src/review-values.ts";
import type { NeutralAction } from "../src/types.ts";
import { costOf, countIn, KEEP_ALL, NO_HANDS, tallyText, wordOn, type Advice } from "../v2/src/model/opening.ts";
import { alignSwap, MULLIGAN, type Swap } from "../v2/src/model/review.ts";
import { deck, loadEngine } from "./v2-engine.ts";
import { openTable, playOut, SCREENS, startMatch } from "./v2-helpers.ts";
import { putAway, played, record } from "./v2-records.ts";

const button = (page: Page, name: string) => page.getByRole("button", { name, exact: true });
const cards = (page: Page) => page.locator(".opening-card");
const word = (page: Page) => page.locator(".opening-word");
const LONG = { timeout: 60_000 };

/** A match whose end comes soon. */
const DECKS = { deckA: "meta-abyss-aggro", deckB: "meta-rune-spell", mode: "vs-bot", seed: "7" } as const;

type Watched = { alive: Set<Worker>; busy: Map<Worker, Set<number>>; most: number };

/** Counts the workers there are, and how many of them were at work at once. */
const watchWorkers = (page: Page) =>
  page.addInitScript(() => {
    const [alive, busy] = [new Set<Worker>(), new Map<Worker, Set<number>>()];
    const watched: Watched = { alive, busy, most: 0 };
    Object.assign(window, { watched });
    window.Worker = class extends Worker {
      constructor(...how: ConstructorParameters<typeof Worker>) {
        super(...how);
        alive.add(this);
        busy.set(this, new Set());
        this.addEventListener("message", ({ data }) => busy.get(this)?.delete(data.id));
      }
      override terminate(): void {
        alive.delete(this);
        busy.delete(this);
        super.terminate();
      }
      override postMessage(message: { id?: number }): void {
        if (message.id != null) busy.get(this)?.add(message.id);
        watched.most = Math.max(watched.most, [...busy.values()].filter((jobs) => jobs.size > 0).length);
        super.postMessage(message);
      }
    };
  });
const workers = (page: Page) =>
  page.evaluate(() => {
    const { alive, most } = (window as unknown as { watched: Watched }).watched;
    return { alive: alive.size, most };
  });

/** The table, where the bot takes a quick look at an opening hand instead of a thorough one. */
async function openQuickTable(page: Page, cores: number | null = 1): Promise<string[]> {
  const errors = await openTable(page);
  await page.evaluate((cores) => window.__arena2!.quickReviews(cores), cores);
  return errors;
}

/** What the bot does with the hand of side a, and what `mine` costs against that, by the engine alone. */
function byEngine(first: "a" | "b", mine: Swap): { bots: Swap; cost: number } {
  loadEngine();
  const { seed, deckA, deckB } = DECKS;
  const other: NeutralAction = { mulligan: { player: "b", swap: [true, true, false, false] } };
  // Whatever the other one sends back, it is the same.
  const game = makeGameFromLog(seed, deck(deckA), deck(deckB), first, first === "b" ? [other] : []);
  const { mulligan } = JSON.parse(game.botAction(QUICK_OPENING_SPEC, reviewBotSeed(seed, MULLIGAN))) as { mulligan: { swap: Swap } };
  const said = (swap: Swap) =>
    mean(Array.from({ length: 32 }, (_, deal) => game.roundsLookWorld(QUICK_OPENING_SPEC, JSON.stringify([{ t: "Mulligan", swap }]), reviewValueSeed(seed, MULLIGAN), deal)));
  const cost = turnCost(said(mulligan.swap), said(mine));
  game.free();
  return { bots: mulligan.swap, cost };
}

const advice = (page: Page) => page.evaluate(() => window.__arena2!.adviser.state.get());
/** What the bot would send back, card by card. */
const marks = (page: Page) => cards(page).evaluateAll((all) => all.map((card) => card.querySelector(".opening-swap--bot") !== null));
const yours = (page: Page) => cards(page).evaluateAll((all) => all.map((card) => card.getAttribute("aria-pressed") === "true"));
/** Until there is nothing more to come. */
const lastWord = async (page: Page) => {
  await expect(word(page).locator("b")).toBeVisible(LONG);
  return (await word(page).textContent())!;
};

test.beforeEach(async ({ page }) => {
  await page.route("https://shadowverse-wb.com/**", (route) => route.abort());
});

test("what the bot says to a choice", () => {
  const hand = ["bat", "cat", "bat", "dog"];
  const swap = (...back: number[]) => KEEP_ALL.map((_, i) => back.includes(i)) as Swap;
  const said = (mine: Swap, how: Partial<Advice>) => {
    const { marked, text, verdict, waiting } = wordOn(hand, mine, { bots: null, costs: {}, failed: false, ...how });
    return { marked, waiting, says: [text, verdict?.text].filter(Boolean).join(" "), good: verdict?.good };
  };
  const waiting = "The bot is trying your hand out. That takes a few seconds.";
  expect(said(KEEP_ALL, {})).toEqual({ marked: null, waiting: true, says: waiting, good: undefined });
  expect(said(KEEP_ALL, { failed: true })).toMatchObject({ marked: null, waiting: false, says: "The bot could not look at this hand." });
  expect(said(swap(1), { bots: KEEP_ALL })).toMatchObject({ marked: KEEP_ALL, waiting: true, says: "The bot would keep all four. Working out what yours costs…" });
  expect(said(KEEP_ALL, { bots: KEEP_ALL })).toMatchObject({ waiting: false, says: "The bot would keep all four. That is your choice, too.", good: true });
  // Which of two copies goes back is no difference, and does not look like one.
  expect(said(swap(2, 3), { bots: swap(0, 3) })).toMatchObject({ marked: swap(2, 3), says: "The bot would send back the marked cards. That is your choice, too." });
  const costs = { "bat,bat,dog": 0.043, "cat,dog": 0.012, dog: -0.031 };
  const all = swap(0, 1, 2, 3);
  expect(said(swap(1), { bots: all, costs })).toMatchObject({ marked: all, says: "The bot would send all four back. Yours costs 4 % win chance.", good: false });
  expect(said(swap(1, 3), { bots: swap(3), costs })).toMatchObject({ marked: swap(3), waiting: true });
  expect(said(swap(2, 0), { bots: swap(3), costs: { "cat,dog": 0.012 } })).toMatchObject({ says: "The bot would send back the marked card. Yours is about as good.", good: true });
  expect(said(swap(0, 1, 2), { bots: swap(3), costs })).toMatchObject({ says: "The bot would send back the marked card. Yours may be 3 % better.", good: true });
  expect(costOf(hand, swap(1), { bots: null, costs: {} })).toBeNull();

  const three = countIn(countIn(countIn(NO_HANDS, 0, true), 0.045, false), -0.006, false);
  expect(tallyText(three)).toBe("3 hands, 1 like the bot. You lose 1.3 % win chance a hand.");
  expect(tallyText(countIn(NO_HANDS, -0.02, false))).toBe("1 hand, 0 like the bot. You lose 0.0 % win chance a hand.");
});

for (const first of ["a", "b"] as const) {
  test(`the bot is asked at the opening hand, and the review of the match says the same, going ${first === "a" ? "first" : "second"}`, async ({ page }) => {
    test.setTimeout(180_000);
    await watchWorkers(page);
    const errors = await openQuickTable(page);
    await startMatch(page, { ...DECKS, first });
    await expect(word(page)).toHaveText("Tap the cards you want to send back.");
    const ofTheMatch = (await workers(page)).alive;
    const hand = await page.evaluate(() => window.__arena2!.full()!.players.a.hand.map(({ card }) => card));
    await cards(page).nth(1).click();
    await button(page, "Ask the bot").click();
    await expect(button(page, "Ask the bot")).toBeDisabled();
    await lastWord(page);
    const { bots } = await advice(page);
    expect(await marks(page)).toEqual(bots);
    expect(await yours(page), "yours is left as it is").toEqual([false, true, false, false]);

    // Another choice, and what it costs. What is known already is there at once.
    const cost = async (swap: Swap) => costOf(hand, swap, await advice(page));
    const mine: Swap = [false, true, false, true];
    await cards(page).nth(3).click();
    await expect.poll(() => cost(mine), LONG).not.toBeNull();
    const known = await lastWord(page);
    await cards(page).nth(3).click();
    await lastWord(page);
    await cards(page).nth(3).click();
    expect((await advice(page)).working).toBe(false);
    expect(await word(page).textContent()).toBe(known);
    const found = await cost(mine);
    const engine = byEngine(first, mine);
    expect(bots).toEqual(engine.bots);
    expect(found).toBeCloseTo(engine.cost, 6);

    await button(page, "Send back 2 cards").click();
    await expect(cards(page)).toHaveCount(0);
    expect((await advice(page)).of, "nobody looks at it any more").toBeNull();
    expect((await workers(page)).alive).toBe(ofTheMatch);
    await playOut(page);
    await button(page, "Review my turns").click();
    const judged = () => page.evaluate(() => window.__arena2!.review.state.get().mulligan);
    await expect.poll(async () => (await judged())?.cost ?? null, LONG).not.toBeNull();
    expect(await judged()).toMatchObject({ cards: hand, yours: mine, bots: alignSwap(hand, bots!, mine), cost: found });
    expect(errors).toEqual([]);
  });
}

test("a hand that could not be looked at can be asked about again", async ({ page }) => {
  await openQuickTable(page);
  await startMatch(page, { ...DECKS, first: "a" });
  await page.evaluate(() => {
    const { review } = window.__arena2!;
    Object.assign(window, { quick: review.effort });
    review.effort = { ...review.effort, spec: "h0:nonsense=1" };
  });
  await button(page, "Ask the bot").click();
  await expect(word(page)).toHaveText("The bot could not look at this hand.", LONG);
  await page.evaluate(() => (window.__arena2!.review.effort = (window as unknown as { quick: object }).quick));
  await button(page, "Ask the bot").click();
  await lastWord(page);
  expect(await marks(page)).toEqual((await advice(page)).bots);
});

test("whoever asks has all cores, although a match is on the table", async ({ page }) => {
  await watchWorkers(page);
  await page.addInitScript(() => Object.defineProperty(navigator, "hardwareConcurrency", { get: () => 4 }));
  await openQuickTable(page, null);
  await startMatch(page, { ...DECKS, first: "a" });
  await button(page, "Ask the bot").click();
  await lastWord(page);
  expect((await workers(page)).most).toBe(4);
});

test("the reviews wait for whoever asks, and go on afterwards", async ({ page }) => {
  test.setTimeout(180_000);
  await page.addInitScript(() => localStorage.setItem("arena2.autoReview", "1"));
  await openQuickTable(page);
  const older = record(played(6, DECKS.deckA, DECKS.deckB), 1);
  await putAway(page, [older]);
  const reviewing = () => page.evaluate(() => window.__arena2!.review.state.get().working);
  await page.evaluate((id) => window.__arena2!.backlog.add(id), older.session_id!);
  await expect.poll(reviewing, LONG).toBe(true);
  await startMatch(page, { ...DECKS, first: "a" });
  await expect(cards(page)).toHaveCount(4);
  await button(page, "Ask the bot").click();
  expect(await reviewing(), "at once").toBe(false);
  await lastWord(page);
  await page.waitForTimeout(500);
  expect(await reviewing(), "nor while the hand is looked at").toBe(false);
  await button(page, "Keep this hand").click();
  await expect.poll(reviewing, LONG).toBe(true);
});

/** The lists of the menu, and the archetypes that have a guide. */
type Entry = { id: string; label: string };
const { entries, guides } = JSON.parse(readFileSync(new URL("../public/decks/manifest.json", import.meta.url), "utf8")) as { entries: Entry[]; guides: string[] };
const archetypeOf = ({ label }: Entry) => label.replace(/ \([^)]*\)$/, "");
const slugOf = (archetype: string) => archetype.toLowerCase().replaceAll(" ", "-");
const [MINE, THEIRS] = entries
  .filter((entry, i, all) => guides.includes(slugOf(archetypeOf(entry))) && all.findIndex((other) => archetypeOf(other) === archetypeOf(entry)) === i)
  .slice(0, 2) as [Entry, Entry];
const LISTS = new Map(entries.map((entry) => [entry.id, JSON.parse(readFileSync(new URL(`../public/decks/${entry.id}.json`, import.meta.url), "utf8")) as Record<string, number>]));

const dealt = (page: Page) => cards(page).evaluateAll((all) => all.map((card) => (card as HTMLElement).dataset.read!));
const heading = (page: Page) => page.locator(".practice h3");
/** Whether the match that the hand is from is one in which you go first. */
const goesFirst = async (page: Page) => {
  const [, , , first, seat] = JSON.parse((await advice(page)).of!) as string[];
  return first === seat;
};
const tally = (page: Page) => page.locator(".practice-tally");

/** The deck viewer over the start screen, with the opening hands of my deck. */
async function openPractice(page: Page): Promise<string[]> {
  const errors = await openQuickTable(page);
  await page.evaluate(([deckA, deckB]) => window.__arena2!.settings.change({ deckA, deckB, first: "b", deckView: "cards" }), [MINE.id, THEIRS.id] as const);
  await button(page, "You: see the cards").click();
  await page.getByRole("radio", { name: "Mulligan" }).click();
  await expect(cards(page)).toHaveCount(4);
  return errors;
}

test("opening hands to practise with: you choose first, then the bot says what it would do", async ({ page }) => {
  test.setTimeout(180_000);
  const errors = await openPractice(page);
  await expect(heading(page)).toHaveText(new RegExp(`^You go second against ${archetypeOf(THEIRS)}( \\(.*\\))?$`));
  expect(await goesFirst(page)).toBe(false);
  const hand = await dealt(page);
  expect(hand.every((card) => card in LISTS.get(MINE.id)!)).toBe(true);
  // It is at work before you have chosen, but says nothing of what it finds.
  await expect.poll(async () => (await advice(page)).bots, LONG).not.toBeNull();
  await expect(word(page)).toHaveText("Tap the cards you want to send back.");
  expect(await marks(page)).toEqual(KEEP_ALL);
  await expect(tally(page)).toHaveText("");
  // Sent back what the bot keeps, and kept what it sends back: that is another choice for sure.
  const { bots } = await advice(page);
  for (const [i, back] of bots!.entries()) if (!back) await cards(page).nth(i).click();
  await page.locator(".practice .button--go").click();
  await expect(button(page, "Next hand")).toBeVisible();
  await lastWord(page);
  await expect(button(page, "Next hand")).toBeEnabled();
  expect(await marks(page)).toEqual(bots);
  await expect(tally(page)).toHaveText(/^1 hand, 0 like the bot\. You lose \d+\.\d % win chance a hand\.$/);
  // Others can be tried now, and count for nothing.
  for (const [i, back] of (await yours(page)).entries()) if (back !== bots![i]) await cards(page).nth(i).click();
  await expect(word(page)).toHaveText(/That is your choice, too\.$/, LONG);
  await expect(tally(page)).toHaveText(/^1 hand, 0 like the bot\./);

  await button(page, "Next hand").click();
  await expect(word(page)).toHaveText("Tap the cards you want to send back.");
  expect(await yours(page)).toEqual(KEEP_ALL);
  expect(await marks(page)).toEqual(KEEP_ALL);
  // Chosen before the bot is ready: its word comes when it has one. This time it is the same.
  await expect.poll(async () => (await advice(page)).bots, LONG).not.toBeNull();
  for (const [i, back] of (await advice(page)).bots!.entries()) if (back) await cards(page).nth(i).click();
  await page.locator(".practice .button--go").click();
  await expect(word(page)).toHaveText(/That is your choice, too\.$/);
  await expect(tally(page)).toHaveText(/^2 hands, 1 like the bot\. You lose \d+\.\d % win chance a hand\.$/);

  // For another match there is another hand. Against any deck it says which one it is.
  const before = await advice(page);
  await page.locator(".versus").getByRole("radio", { name: "first" }).click();
  await expect(heading(page)).toHaveText(/^You go first against /);
  expect((await advice(page)).of).not.toBe(before.of);
  expect(await goesFirst(page)).toBe(true);
  await page.locator(".versus select").selectOption("");
  const against = (await heading(page).textContent())!.replace("You go first against ", "");
  expect(guides).toContain(slugOf(archetypeOf({ id: "", label: against })));

  // Closed, it is at rest, and the next deck opens with its cards.
  await page.keyboard.press("Escape");
  expect(await advice(page)).toMatchObject({ of: null, working: false });
  await button(page, "Bot: see the cards").click();
  await expect(page.locator(".deck-card").first()).toBeVisible();
  expect(errors).toEqual([]);
});

test("a deck without a guide has opening hands to practise with, and so has the guide", async ({ page }) => {
  await openPractice(page);
  await page.getByRole("radio", { name: "Guide" }).click();
  await expect(cards(page)).toHaveCount(0);
  await button(page, "Practise with the bot").click();
  await expect(cards(page)).toHaveCount(4);
  await page.keyboard.press("Escape");
  const without = entries.find((entry) => !guides.includes(slugOf(archetypeOf(entry))))!;
  await page.evaluate((deckA) => window.__arena2!.settings.change({ deckA }), without.id);
  await button(page, "You: see the cards").click();
  await expect(page.locator(".deck-views").getByRole("radio")).toHaveText(["Cards", "Mulligan"]);
  await page.getByRole("radio", { name: "Mulligan" }).click();
  await expect.poll(() => dealt(page)).toHaveLength(4);
  expect((await dealt(page)).every((card) => card in LISTS.get(without.id)!)).toBe(true);
});

/** Runs in the page: what is cut off, or lies over something else, in the box that is on top. */
async function handFaults(): Promise<string[]> {
  await Promise.allSettled(document.getAnimations().filter((a) => a.effect?.getTiming().iterations !== Infinity).map((a) => a.finished));
  const box = [...document.querySelectorAll<HTMLElement>(".dialog-body")].at(-1)!;
  const all = [...box.querySelectorAll<HTMLElement>(".opening-word, .practice h3, .practice-tally, .dialog-actions button, .opening-card, .opening-swap")];
  const rect = (el: Element) => el.getBoundingClientRect();
  const name = (el: HTMLElement) => el.className || el.textContent;
  const out: string[] = [];
  const place = rect(box.querySelector(".practice") ?? box);
  for (const el of all) {
    const { left, right, top, bottom } = rect(el);
    if (left < place.left - 1 || right > place.right + 1 || top < place.top - 1 || bottom > place.bottom + 1) out.push(`${name(el)} is cut off`);
    if (!el.matches(".opening-card") && el.scrollWidth > el.clientWidth + 1) out.push(`${name(el)}: the text does not fit`);
  }
  const apart = all.filter((el) => !el.matches(".opening-swap"));
  for (const [i, a] of apart.entries()) {
    for (const b of apart.slice(i + 1)) {
      const [p, q] = [rect(a), rect(b)];
      if (Math.min(p.right, q.right) - Math.max(p.left, q.left) > 1 && Math.min(p.bottom, q.bottom) - Math.max(p.top, q.top) > 3) out.push(`${name(a)} lies over ${name(b)}`);
    }
  }
  for (const card of box.querySelectorAll(".opening-card")) {
    const [mine, bots] = [...card.querySelectorAll(".opening-swap")].map(rect);
    if (mine && bots && mine.bottom > bots.top + 1) out.push("your mark lies over the bot's");
  }
  return out;
}

test("everything has its place on every screen, and nothing moves when the bot has spoken", async ({ page }) => {
  test.setTimeout(180_000);
  await openQuickTable(page);
  await startMatch(page, { ...DECKS, first: "a" });
  await expect(cards(page)).toHaveCount(4);
  const places = () => page.locator(".opening-card, .dialog-actions button").evaluateAll((all) => all.map((el) => Math.round(el.getBoundingClientRect().top)));
  const [before, after]: Record<string, number[]>[] = [{}, {}];
  const onAll = async (keep: Record<string, number[]> | null, what: string) => {
    for (const [width, height] of SCREENS) {
      await page.setViewportSize({ width, height });
      expect(await page.evaluate(handFaults), `${what}, ${width} × ${height}`).toEqual([]);
      if (keep) keep[`${width} × ${height}`] = await places();
    }
  };
  await onAll(before!, "before");
  // The longest that it can say.
  const said = { bots: [true, true, false, false] as Swap, costs: {}, failed: false, working: false };
  await page.evaluate((said) => {
    const { adviser } = window.__arena2!;
    adviser.weigh = () => {};
    adviser.ask = async () => adviser.state.set({ ...said, of: JSON.stringify([...Object.values((({ seed, deckA, deckB, first }) => ({ seed: seed.toString(), deckA, deckB, first }))(window.__arena2!.match.session!.cfg)), "a"]) });
  }, said);
  await button(page, "Ask the bot").click();
  await expect(word(page)).toHaveText(/Working out what yours costs…$/);
  await onAll(after!, "afterwards");
  expect(after).toEqual(before);

  // The practice, with every mark there is.
  await page.evaluate(([deckA, deckB]) => {
    window.__arena2!.match.leave();
    window.__arena2!.settings.change({ deckA, deckB, deckView: "cards" });
    const { adviser } = window.__arena2!;
    adviser.ask = async ({ seed, deckA, deckB, first, seat }) =>
      adviser.state.set({ of: JSON.stringify([seed.toString(), deckA, deckB, first, seat]), bots: [true, true, true, false], costs: {}, failed: false, working: false });
  }, [MINE.id, THEIRS.id] as const);
  await button(page, "You: see the cards").click();
  await page.getByRole("radio", { name: "Mulligan" }).click();
  await cards(page).nth(1).click();
  await cards(page).nth(3).click();
  await button(page, "Send back 2 cards").click();
  await expect(page.locator(".opening-swap--bot")).toHaveCount(3);
  await page.locator(".practice-tally").evaluate((el) => (el.textContent = "100 hands, 88 like the bot. You lose 10.4 % win chance a hand."));
  await onAll(null, "practice");
});

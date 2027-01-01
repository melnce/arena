/** The mulligan trainer: how a hand is solved, what is dealt, what is remembered, and its screen. */
import { readFileSync } from "node:fs";
import { expect, test, type Page } from "@playwright/test";
import { makeGameFromLog, reviewValueSeed } from "../src/review-driver.ts";
import { REVIEW_SPEC } from "../src/review-spec.ts";
import { firstFour, laidOut } from "../v2/src/model/deal.ts";
import { habitsOf, scoreOf } from "../v2/src/model/habits.ts";
import { keptBy } from "../v2/src/model/opening.ts";
import { MULLIGAN, type Swap } from "../v2/src/model/review.ts";
import { asLoss, gradeOf, ratedAs, solutionOf, toPlay, waysOf, type Deals, type Way } from "../v2/src/model/ways.ts";
import { deck, loadEngine } from "./v2-engine.ts";
import { openTable, SCREENS, startMatch } from "./v2-helpers.ts";
import { putAway, played, record } from "./v2-records.ts";

const LONG = { timeout: 60_000 };
const [KEEP, BACK] = [false, true];

/** The bot's points for 1 % win chance. */
const POINT = 1.2;

test.describe("the solver", () => {
  const cards = ["ant", "bat", "cat", "dog"];
  /** Plays every way on as long as the solver asks for it. `worth`: what is said of a way in a deal, in % win chance. */
  function solve(cards: string[], yours: Swap | null, deals: Deals, worth: (kept: string[], deal: number) => number): Way[] {
    const ways = waysOf(cards);
    for (let next = toPlay(cards, ways, yours, deals); next; next = toPlay(cards, ways, yours, deals)) {
      expect(new Set(next.ways.map(({ said }) => said.length)).size, "all in the same deals").toBe(1);
      for (const { swap, said } of next.ways) {
        const kept = cards.filter((_, i) => !swap[i]);
        while (said.length < next.upTo) said.push(POINT * worth(kept, said.length));
      }
    }
    return ways;
  }
  const FEW: Deals = { few: 4, enough: 8, sure: 16, many: 32 };

  test("every way to choose is there once", () => {
    for (const [hand, ways] of [["ant bat cat dog", 16], ["ant bat ant cat", 12], ["ant bat bat ant", 9], ["ant ant bat ant", 8]] as const) {
      const all = waysOf(hand.split(" ")).map(({ swap }) => keptBy(hand.split(" "), swap));
      expect(all).toHaveLength(ways);
      expect(new Set(all).size).toBe(ways);
    }
  });

  test("what may be the best is played on the most, what was chosen long enough, and the rest a few times", () => {
    let seed = 1;
    const random = () => (seed = (seed * 48271) % 2147483647) / 2147483647 - 0.5;
    // Bat is worth nothing, so with it and without it is the same.
    const worth = (kept: string[]) => (kept.includes("ant") ? 20 : 0) - (kept.includes("dog") ? 20 : 0) - (kept.includes("cat") ? 20 : 0) + 4 * random();
    const chosen: Swap = [BACK, KEEP, KEEP, KEEP];
    const ways = solve(cards, chosen, FEW, worth);
    const deals = Object.fromEntries(ways.map(({ swap, said }) => [keptBy(cards, swap), said.length]));
    expect(deals).toMatchObject({ ant: 32, "ant,bat": 32, "bat,cat,dog": 16, "cat,dog": 4 });
    // The best way with a card and the best one without it, for what it is worth.
    expect([Math.max(deals["ant,cat"]!, deals["ant,bat,cat"]!), Math.max(deals["ant,dog"]!, deals["ant,bat,dog"]!), Math.max(deals[""]!, deals.bat!)]).toEqual([8, 8, 8]);
    const { ways: rated, worth: each } = solutionOf(cards, ways, chosen)!;
    expect(keptBy(cards, rated[0]!.swap)).toMatch(/^ant(,bat)?$/);
    expect(rated.map(({ loss }) => loss)).toEqual(rated.map(({ loss }) => loss).sort((a, b) => a - b));
    expect(ratedAs(cards, { ways: rated, worth: each }, chosen).loss).toBeCloseTo(0.6, 1);
    // Nothing has been chosen: nothing more has to be known of it.
    expect(solve(cards, null, FEW, worth).find(({ swap }) => keptBy(cards, swap) === "bat,cat,dog")!.said).toHaveLength(4);
  });

  test("what each card is worth, and the second copy of it", () => {
    const each: Record<string, number[]> = { ant: [3, -1], bat: [-2], cat: [1], dog: [0.2] };
    const worth = (kept: string[]) => [...new Set(kept)].reduce((sum, card) => sum + each[card]!.slice(0, kept.filter((one) => one === card).length).reduce((a, b) => a + b, 0), 0);
    const solved = (hand: string[], yours: Swap | null) => solutionOf(hand, solve(hand, yours, FEW, worth), yours)!;
    const round = (all: number[]) => all.map((n) => Math.round(1000 * n) / 10);
    expect(round(solved(cards, null).worth)).toEqual([3, -2, 1, 0.2]);
    expect(solved(cards, null).ways[0]).toMatchObject({ swap: [KEEP, BACK, KEEP, KEEP], loss: 0 });
    const twice = ["ant", "bat", "ant", "cat"];
    expect(round(solved(twice, null).worth)).toEqual([3, -2, -1, 1]);
    // Which of two copies goes back is as you have it.
    for (const [yours, worth] of [[[BACK, BACK, KEEP, KEEP], [-1, -2, 3, 1]], [[KEEP, BACK, BACK, KEEP], [3, -2, -1, 1]]] as Array<[Swap, number[]]>) {
      const mine = solved(twice, yours);
      expect(round(mine.worth)).toEqual(worth);
      expect(mine.ways[0]!.swap).toEqual(yours);
    }
    expect(solutionOf(cards, waysOf(cards), null)).toBeNull();
  });

  test("what is said of a loss", () => {
    const grades = [0, 0.004, 0.006, 0.019, 0.021, 0.049, 0.051].map((loss) => gradeOf({ loss, error: 0.001 }));
    expect(grades).toEqual(["best", "best", "fine", "fine", "off", "off", "bad"]);
    // As good as the best one, as far as anybody can tell. But not whatever happens to be uncertain.
    expect([gradeOf({ loss: 0.008, error: 0.009 }), gradeOf({ loss: 0.015, error: 0.03 })]).toEqual(["best", "fine"]);
    expect(asLoss(0.0314)).toBe("−3.1 %");
  });
});

test("a seed deals what the engine deals", () => {
  loadEngine();
  for (const [mine, first, size] of [["wgp-sword-pirate", "a", 40], ["wgp-forest-combo", "b", 40], ["meta-rune-spell", "a", 35]] as const) {
    const cards = laidOut(JSON.parse(deck(mine)) as Record<string, number>).slice(0, size);
    const list = JSON.stringify(Object.fromEntries(cards.map((card) => [card, cards.filter((one) => one === card).length])));
    // The second number of the third one is refused, and the engine draws once more.
    for (const seed of ["1", "4242", "10309825", "13496289570566862765", "18446744073709551615"]) {
      const game = makeGameFromLog(seed, list, deck("meta-abyss-aggro"), first, []);
      const hand = (JSON.parse(game.handInfo("a")) as Array<{ id: string }>).map(({ id }) => id);
      game.free();
      expect(firstFour(BigInt(seed), cards), `${mine}, ${seed}`).toEqual(hand);
    }
  }
});

test("habits: what is kept too often or too rarely, the dearest first", () => {
  const hand = (cards: string, yours: Swap, best: Swap, loss: number) => ({ deck: "x", cards: cards.split(" "), yours, best, loss });
  const all = [
    ...Array.from({ length: 3 }, () => hand("ant bat cat dog", [BACK, KEEP, KEEP, KEEP], [KEEP, KEEP, KEEP, BACK], 0.04)),
    hand("ant bat cat eel", [BACK, KEEP, KEEP, KEEP], [KEEP, KEEP, KEEP, KEEP], 0.02),
    // Once is chance, and which of two copies goes back is no difference.
    hand("cat cat bat bat", [BACK, KEEP, BACK, KEEP], [KEEP, BACK, KEEP, KEEP], 0.01),
    // As good as the best choice.
    ...Array.from({ length: 3 }, () => hand("cat bat eel fox", [KEEP, KEEP, KEEP, KEEP], [BACK, KEEP, KEEP, KEEP], 0.004)),
  ];
  const habits = habitsOf(all).map(({ loss, ...habit }) => ({ ...habit, loss: Math.round(1000 * loss) }));
  expect(habits).toEqual([
    { card: "ant", seen: 4, kept: 0, better: 4, loss: 10 },
    { card: "dog", seen: 3, kept: 3, better: 0, loss: 8 },
  ]);
  expect(scoreOf([{ loss: 0.03, best: false }, { loss: 0, best: true }])).toEqual({ hands: 2, best: 1, loss: 0.015 });
});

type Entry = { id: string; label: string };
const { entries, guides } = JSON.parse(readFileSync(new URL("../public/decks/manifest.json", import.meta.url), "utf8")) as { entries: Entry[]; guides: string[] };
const archetypeOf = ({ label }: Entry) => label.replace(/ \([^)]*\)$/, "");
const hasGuide = (entry: Entry) => guides.includes(archetypeOf(entry).toLowerCase().replaceAll(" ", "-"));
/** Three lists of different archetypes that have a guide. */
const [MINE, THEIRS, OTHER] = entries
  .filter((entry, i, all) => hasGuide(entry) && all.findIndex((other) => archetypeOf(other) === archetypeOf(entry)) === i)
  .slice(0, 3) as [Entry, Entry, Entry];
const listOf = ({ id }: Entry) => JSON.parse(deck(id)) as Record<string, number>;
const OFFICIAL = JSON.parse(readFileSync(new URL("../../cards/official/catalog.json", import.meta.url), "utf8")) as Record<string, { name: string }>;
const nameOf = (card: string) => OFFICIAL[card]!.name;

const button = (page: Page, name: string | RegExp) => page.getByRole("button", { name, exact: true });
const cards = (page: Page) => page.locator(".trainer .opening-card");
/** Those of a chosen hand that go back, and the same for each of the four. */
const back = (page: Page) => page.locator(".trainer div.opening-card[data-back]");
const marked = (page: Page) => page.locator(".trainer div.opening-card").evaluateAll((all) => all.map((card) => card.matches("[data-back]")));
const heading = (page: Page) => page.locator(".trainer-hand h3");
const verdict = (page: Page) => page.locator(".trainer-verdict");
const ways = (page: Page) => page.locator(".ways li");
const go = (page: Page) => page.locator(".trainer-hand > .button--go");
async function choose(page: Page, swap: Swap): Promise<void> {
  for (const [i, goes] of swap.entries()) if (goes) await cards(page).nth(i).click();
  await go(page).click();
}
const hands = (page: Page) => page.evaluate(() => window.__arena2!.trainer.state.get().hands.map(({ dealt, foe, ...hand }) => ({ ...hand, seed: dealt.seed.toString(), first: dealt.first, foe: foe.id })));
const latest = async (page: Page) => (await hands(page)).at(-1)!;
const solved = (page: Page) => page.waitForFunction(() => window.__arena2!.trainer.atRest, null, LONG);

/** Enough to see that the numbers are right, and no more. */
const DEALS: Deals = { few: 6, enough: 6, sure: 12, many: 12 };

/** The start screen with these two decks, and a trainer that takes a quick look at the same hands in every run. */
async function openStart(page: Page, first: "coin" | "a" | "b" = "b"): Promise<string[]> {
  await page.addInitScript(() => {
    let last = 20270101;
    const next = () => (last = (last * 48271) % 2147483647);
    Math.random = () => next() / 2147483647;
    Object.assign(crypto, { getRandomValues: (all: Uint32Array) => all.map(next).forEach((n, i) => (all[i] = n)) ?? all });
  });
  const errors = await openTable(page);
  await page.evaluate(
    ([deckA, deckB, first, deals]) => {
      const { settings, trainer } = window.__arena2!;
      settings.change({ deckA, deckB, first });
      trainer.effort = { deals, cores: 1 };
    },
    [MINE.id, THEIRS.id, first, DEALS] as const,
  );
  return errors;
}

async function openTrainer(page: Page, first?: "coin" | "a" | "b"): Promise<string[]> {
  const errors = await openStart(page, first);
  await button(page, "Practise mulligans").click();
  await expect(cards(page)).toHaveCount(4);
  return errors;
}

test.beforeEach(async ({ page }) => {
  await page.route("https://**", (route) => route.abort());
});

test("a hand is dealt, you choose, and then every way to choose stands there with what it costs", async ({ page }) => {
  test.setTimeout(120_000);
  const errors = await openTrainer(page);
  await expect(heading(page)).toHaveText(new RegExp(`^You go second against ${archetypeOf(THEIRS)}`));
  const hand = await latest(page);
  const list = listOf(MINE);
  expect(hand.cards.every((card) => card in list)).toBe(true);
  // Solved long before you have chosen, but nothing of it is said.
  await solved(page);
  await expect(verdict(page)).toHaveText("Tap the cards you want to send back.");
  await expect(ways(page)).toHaveCount(0);
  await expect(page.locator(".card-worth")).toHaveText(["", "", "", ""]);

  // The worst there is.
  const yours = (await latest(page)).solution!.ways.at(-1)!.swap;
  await choose(page, yours);
  await expect(verdict(page)).not.toHaveText(/…$/, LONG);
  const { solution } = await latest(page);
  // The engine alone says the same.
  loadEngine();
  const game = makeGameFromLog(hand.seed, deck(MINE.id), deck(hand.foe), "b", [{ mulligan: { player: "b", swap: [BACK, KEEP, KEEP, KEEP] } }]);
  const all = waysOf(hand.cards);
  for (const chosen of [null, yours]) {
    for (let next = toPlay(hand.cards, all, chosen, DEALS); next; next = toPlay(hand.cards, all, chosen, DEALS)) {
      for (const { swap, said } of next.ways) {
        while (said.length < next.upTo) said.push(game.roundsLookWorld(REVIEW_SPEC, JSON.stringify([{ t: "Mulligan", swap }]), reviewValueSeed(hand.seed, MULLIGAN), said.length));
      }
    }
  }
  game.free();
  expect(solution).toEqual(solutionOf(hand.cards, all, yours));
  expect(solution!.ways[0]!.loss).toBe(0);

  await expect(ways(page)).toHaveCount(waysOf(hand.cards).length);
  await expect(ways(page).locator("b")).toHaveText(solution!.ways.map(({ loss }, i) => (i === 0 ? "Best" : asLoss(loss))));
  const { loss } = ratedAs(hand.cards, solution!, yours);
  await expect(page.locator(".ways li[data-mine]")).toHaveCount(1);
  await expect(page.locator(".ways li[data-mine]")).toHaveText(new RegExp(`You\\s*${asLoss(loss)}$`));
  await expect(verdict(page)).toHaveText(`That costs ${asLoss(loss).slice(1)} win chance.`);
  await expect(page.locator(".card-worth")).toHaveText(
    solution!.worth.map((worth) => (Math.abs(worth) < 0.005 ? "Either way" : new RegExp(`^${worth > 0 ? "Keep" : "Send back"}\\s+\\+${(100 * Math.abs(worth)).toFixed(1)} %$`))),
  );
  // It is chosen now.
  await cards(page).nth(1).click();
  expect(await marked(page)).toEqual(yours);
  await expect(page.locator(".trainer-sitting p")).toHaveText(`1 hand, 0 best, ${(100 * loss).toFixed(1)} % lost per hand`);

  // The next one was solved in the meantime.
  await solved(page);
  await button(page, "Next hand").click();
  const second = await latest(page);
  expect(second.seed).not.toBe(hand.seed);
  expect(second.solved).toBe(true);
  const best = second.solution!.ways[0]!.swap;
  await choose(page, best);
  await expect(verdict(page)).toHaveText("The best choice.", LONG);
  await expect(page.locator(".trainer-sitting p")).toHaveText(`2 hands, 1 best, ${(50 * loss).toFixed(1)} % lost per hand`);
  // Back to the first one, which is as it was.
  await button(page, "Hand 1").click();
  expect(await marked(page)).toEqual(yours);
  await expect(ways(page)).toHaveCount(waysOf(hand.cards).length);
  await button(page, "Back to the latest hand").click();
  expect(await marked(page)).toEqual(best);

  // Nobody goes on working for it.
  expect(page.workers()).not.toHaveLength(0);
  await button(page, "Leave the trainer").click();
  await expect(button(page, "Start match")).toBeVisible();
  await expect.poll(() => page.workers().length).toBe(0);
  expect(errors).toEqual([]);
});

test("with the keyboard: a number for each card, and Enter", async ({ page }) => {
  await openTrainer(page);
  const { seed } = await latest(page);
  await cards(page).nth(3).click();
  await page.keyboard.press("1");
  await page.keyboard.press("2");
  await page.keyboard.press("2");
  await expect(go(page)).toHaveText("Send back 2 cards");
  // The card that was clicked has the focus, and is not marked once more.
  await page.keyboard.press("Enter");
  await expect(back(page)).toHaveCount(2);
  expect(await marked(page)).toEqual([BACK, KEEP, KEEP, BACK]);
  expect((await latest(page)).yours).toEqual([BACK, KEEP, KEEP, BACK]);
  await page.keyboard.press("Enter");
  await expect.poll(async () => (await latest(page)).seed).not.toBe(seed);
  await expect(go(page)).toHaveText("Keep this hand");
});

test("a card of the hand is read where the choices stand", async ({ page }) => {
  await openTrainer(page);
  const { cards: hand } = await latest(page);
  const text = page.locator(".trainer > .reader");
  await cards(page).nth(1).hover();
  await expect(text.locator(".tooltip-header-name")).toHaveText(nameOf(hand[1]!));
  await verdict(page).hover();
  await expect(text).toHaveCount(0);
  await page.keyboard.press("Enter");
  await solved(page);
  // Of a list it stands beside the name.
  await cards(page).nth(2).hover();
  await expect(text.locator(".tooltip-header-name")).toHaveText(nameOf(hand[2]!));
});

test("another enemy and the other turn order, and the start screen says the same afterwards", async ({ page }) => {
  await openTrainer(page, "coin");
  const { seed } = await latest(page);
  await page.locator(".trainer").getByRole("radio", { name: "first" }).click();
  await expect(heading(page)).toHaveText(/^You go first against /);
  // Not chosen yet, so it is gone.
  expect(await hands(page)).toHaveLength(1);
  expect((await latest(page)).seed).not.toBe(seed);
  const against = page.locator(".trainer-head select");
  await expect(against).toHaveValue(archetypeOf(THEIRS));
  await against.selectOption(archetypeOf(OTHER));
  await expect(heading(page)).toHaveText(new RegExp(`^You go first against ${archetypeOf(OTHER)}`));
  await button(page, "Leave the trainer").click();
  await expect(page.locator('.setup-seat[data-seat="b"] .setup-deck')).toHaveText(new RegExp(`^${archetypeOf(OTHER)}`));
  await expect(page.getByRole("radio", { name: "You" })).toBeChecked();

  await button(page, "Practise mulligans").click();
  await against.selectOption("");
  for (let n = 0; n < 4; n++) {
    await button(page, "Keep this hand").click();
    await button(page, "Next hand").click();
  }
  const foes = (await hands(page)).map(({ foe }) => archetypeOf(entries.find(({ id }) => id === foe)!));
  expect(new Set(foes).size, `another one each time: ${foes.join(", ")}`).toBeGreaterThan(3);
  await page.reload();
  await page.waitForFunction(() => window.__arena2 != null);
  await button(page, "Practise mulligans").click();
  await expect(against).toHaveValue("");
  // An enemy that is chosen on the start screen is one again.
  await button(page, "Leave the trainer").click();
  await button(page, "Bot: choose a deck").click();
  await page.locator(`.deck-tile[data-deck="${THEIRS.id}"]`).click();
  await button(page, "Practise mulligans").click();
  await expect(against).toHaveValue(archetypeOf(THEIRS));
});

test("four cards of your own are solved at once, and count for nothing", async ({ page }) => {
  await openTrainer(page);
  const waiting = await latest(page);
  await button(page, "Look up a hand").click();
  const list = Object.entries(listOf(MINE));
  const twice = list.find(([, copies]) => copies === 2)![0];
  const single = list.filter(([card]) => card !== twice).slice(0, 2).map(([card]) => card);
  const all = page.locator(".hand-picker .deck-cards .deck-card");
  await expect(all).toHaveCount(list.length);
  const offered = (card: string) => page.locator(".hand-picker .deck-cards").getByRole("button", { name: new RegExp(`^\\d × ${nameOf(card)}$`) });
  await expect(button(page, "Solve this hand")).toBeDisabled();
  await offered(twice).click();
  await offered(single[0]!).click();
  await expect(offered(twice)).toHaveAccessibleName(/^1 ×/);
  await offered(twice).click();
  await expect(offered(twice), "the deck has no more of them").toBeDisabled();
  await expect(offered(single[0]!)).toBeEnabled();
  await offered(single[1]!).click();
  // Four are enough, and one of them can go again.
  await expect(page.locator(".hand-picker .deck-cards .deck-card:disabled")).toHaveCount(list.length);
  await button(page, `Take ${nameOf(single[0]!)} out`).click();
  await expect(button(page, "Solve this hand")).toBeDisabled();
  await offered(single[0]!).click();
  await button(page, "Solve this hand").click();
  await expect(ways(page).first()).toBeVisible(LONG);
  await solved(page);
  const found = await latest(page);
  expect([...found.cards].sort()).toEqual([twice, twice, ...single].sort());
  expect(found).toMatchObject({ lookedUp: true, first: waiting.first, foe: waiting.foe });
  await expect(ways(page)).toHaveCount(12);
  await expect(verdict(page)).toHaveText("The best choice:");
  expect(await marked(page)).toEqual(found.solution!.ways[0]!.swap);
  await expect(page.locator(".trainer-sitting p")).toHaveText("");
  // The hand that was waiting comes again.
  await button(page, "Next hand").click();
  expect((await latest(page)).seed).toBe(waiting.seed);
});

test("what you do otherwise than the best choice is remembered, deck by deck", async ({ page }) => {
  const [first, second] = Object.keys(listOf(MINE)) as [string, string];
  await page.addInitScript(
    ([deck, first, second]) => {
      if (localStorage.getItem("arena2.mulligans")) return;
      const hand = { deck, cards: [first, second, second, second], yours: [true, false, false, false], best: [false, false, false, false], loss: 0.03 };
      localStorage.setItem("arena2.mulligans", JSON.stringify([...Array.from({ length: 8 }, () => hand), { ...hand, deck: "another" }]));
    },
    [MINE.id, first, second] as const,
  );
  await openTrainer(page);
  await expect(page.locator(".trainer-side h3")).toHaveText("Your habits with this deck 8 hands so far, 3.0 % lost per hand. These cards cost you the most of it:");
  await expect(page.locator(".habits li")).toHaveCount(1);
  await expect(page.locator(".habits li")).toContainText("You keep 0 of 8, 8 would be best.");
  await expect(page.locator(".habits i")).toHaveText("−3.0 %");
  await page.keyboard.press("Enter");
  await expect(page.locator(".trainer-sitting p")).toHaveText(/^1 hand, /, LONG);
  await page.keyboard.press("Enter");
  await expect(page.locator(".trainer-side small").first()).toContainText("9 hands so far");
  await page.reload();
  await page.waitForFunction(() => window.__arena2 != null);
  await button(page, "Practise mulligans").click();
  await expect(page.locator(".trainer-side small").first()).toContainText("9 hands so far");
});

test("a hand that cannot be solved does not stop the others", async ({ page }) => {
  await openStart(page);
  await page.evaluate(() => {
    const { trainer } = window.__arena2!;
    Object.assign(window, { quick: trainer.effort });
    trainer.effort = { ...trainer.effort, spec: "h0:nonsense=1" };
  });
  await button(page, "Practise mulligans").click();
  await button(page, "Keep this hand").click();
  await expect(verdict(page)).toHaveText("This hand could not be solved.", LONG);
  await solved(page);
  await page.evaluate(() => (window.__arena2!.trainer.effort = (window as unknown as { quick: object }).quick as typeof window.__arena2.trainer.effort));
  await button(page, "Next hand").click();
  await button(page, "Keep this hand").click();
  await button(page, "Next hand").click();
  await button(page, "Keep this hand").click();
  await expect(ways(page).first()).toBeVisible(LONG);
});

test("the reviews wait while you practise, and go on afterwards", async ({ page }) => {
  test.setTimeout(120_000);
  await page.addInitScript(() => localStorage.setItem("arena2.autoReview", "1"));
  await openStart(page);
  await page.evaluate(() => window.__arena2!.quickReviews(1));
  const older = record(played(6, "meta-abyss-aggro", "meta-rune-spell"), 1);
  await putAway(page, [older]);
  const reviewing = () => page.evaluate(() => window.__arena2!.review.state.get().working);
  await page.evaluate((id) => window.__arena2!.backlog.add(id), older.session_id!);
  await expect.poll(reviewing, LONG).toBe(true);
  await button(page, "Practise mulligans").click();
  expect(await reviewing(), "at once").toBe(false);
  await solved(page);
  await page.waitForTimeout(500);
  expect(await reviewing(), "nor when everything is solved").toBe(false);
  await button(page, "Leave the trainer").click();
  await expect.poll(reviewing, LONG).toBe(true);
});

test("from the guide to a deck, for the match it is about, but not away from one on the table", async ({ page }) => {
  await openStart(page);
  await page.evaluate(() => window.__arena2!.settings.change({ deckView: "guide" }));
  await button(page, "Bot: see the cards").click();
  await expect(page.locator(".versus select")).toHaveValue(archetypeOf(MINE));
  await button(page, "Practise these hands").click();
  await expect(page.locator(".deck")).toHaveCount(0);
  // Seen from the other side: that deck, going first against yours.
  await expect(page.locator(".trainer-head h2")).toHaveText(new RegExp(`^${archetypeOf(THEIRS)}`));
  await expect(heading(page)).toHaveText(new RegExp(`^You go first against ${archetypeOf(MINE)}`));
  // So does the start screen from now on.
  await button(page, "Leave the trainer").click();
  for (const [seat, entry] of [["a", THEIRS], ["b", MINE]] as const) {
    await expect(page.locator(`.setup-seat[data-seat="${seat}"] .setup-deck`)).toHaveText(new RegExp(`^${archetypeOf(entry)}`));
  }
  await expect(page.getByRole("radio", { name: "You" })).toBeChecked();
  await startMatch(page, { deckA: MINE.id, deckB: THEIRS.id, seed: "4242", mode: "vs-bot", first: "a", policy: "first-legal" });
  await button(page, "Guide").click();
  await expect(page.locator(".guide-practice")).toBeVisible();
  await expect(button(page, "Practise these hands")).toHaveCount(0);
});

/** Runs in the page: what is cut off, or lies over something else. */
async function faults(selector: string): Promise<string[]> {
  await Promise.allSettled(document.getAnimations().filter((a) => a.effect?.getTiming().iterations !== Infinity).map((a) => a.finished));
  const all = [...document.querySelectorAll<HTMLElement>(selector)].filter((el) => el.offsetParent !== null);
  const name = (el: HTMLElement) => `${el.className} ${el.textContent?.trim().slice(0, 24)}`;
  const out: string[] = [];
  // Upright all of it scrolls, and may end below the screen.
  const trainer = document.querySelector(".trainer");
  const scrolls = trainer && getComputedStyle(trainer).overflowY === "auto";
  const rects = all.map((el) => ({ el, rect: el.getBoundingClientRect() }));
  for (const { el, rect } of rects) {
    if (rect.left < -1 || rect.right > innerWidth + 1 || rect.top < -1 || (!scrolls && rect.bottom > innerHeight + 1)) out.push(`${name(el)} is cut off`);
    if (el.matches("h2") && rect.height > 1.9 * parseFloat(getComputedStyle(el).fontSize)) out.push(`${name(el)} takes more than one line`);
    if (!el.matches(".opening-card, select, input") && el.scrollWidth > el.clientWidth + 1 && getComputedStyle(el).textOverflow !== "ellipsis") out.push(`${name(el)}: the text does not fit`);
  }
  for (const [i, a] of rects.entries()) {
    for (const b of rects.slice(i + 1)) {
      if (a.el.contains(b.el) || b.el.contains(a.el)) continue;
      const [w, h] = [Math.min(a.rect.right, b.rect.right) - Math.max(a.rect.left, b.rect.left), Math.min(a.rect.bottom, b.rect.bottom) - Math.max(a.rect.top, b.rect.top)];
      if (w > 1 && h > 3) out.push(`${name(a.el)} lies over ${name(b.el)}`);
    }
  }
  return out;
}

test("everything has its place on every screen", async ({ page }) => {
  test.setTimeout(120_000);
  await openStart(page);
  const longest = entries.reduce((a, b) => (b.label.length > a.label.length ? b : a));
  await page.evaluate(([deckA, deckB]) => window.__arena2!.settings.change({ deckA, deckB }), [longest.id, longest.id] as const);
  const onAll = async (what: string, selector: string) => {
    // And a window that is not full size, and a phone with the bars of its browser.
    for (const [width, height] of [...SCREENS, [960, 860], [915, 360]] as const) {
      await page.setViewportSize({ width, height });
      expect(await page.evaluate(faults, selector), `${what}, ${width} × ${height}`).toEqual([]);
    }
  };
  await onAll("start screen", ".setup > .segmented, .setup-start, .setup-train, .setup-first, .setup-seed, .setup-deck, .setup-cards, .menu button");
  await button(page, "Practise mulligans").click();
  const parts = ".trainer-head > button, .trainer-head h2, .trainer-head .segmented, .trainer-head select, .trainer-hand h3, .trainer-verdict, .opening-card, .card-worth, .trainer-hand > button, .trainer-sitting p, .trainer-side";
  await onAll("before the choice", parts);
  await cards(page).nth(1).click();
  await go(page).click();
  await solved(page);
  await onAll("solved", parts);
  await button(page, "Look up a hand").click();
  await onAll("the picker", ".hand-picker h2, .picked, .hand-picker .deck-cards, .hand-picker .dialog-actions button");
});

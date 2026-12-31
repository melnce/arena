/** One of your turns on the table again, as the bot would have played it or as you did: move by move, and the ways into it and out. */
import { readFileSync } from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { expect, test, type Locator, type Page } from "@playwright/test";
import type { GameCapture, ReviewedTurn } from "../src/captures.ts";
import { humanTurnsFromLog, reviewTurn } from "../src/review-driver.ts";
import { QUICK_REVIEW } from "../src/review-spec.ts";
import type { FullState, LogStep } from "../src/types.ts";
import { lineOfPlay } from "../v2/src/model/log.ts";
import { compareDecision, reviewRecord, type Compared } from "../v2/src/model/review.ts";
import { moveAt, movesOf } from "../v2/src/model/turns.ts";
import { makeGameFromLog } from "../src/review-driver.ts";
import { finger, layoutFaults, openTable, playOut, pointOn, SCREENS, startMatch, tableHash } from "./v2-helpers.ts";
import { inRecord, openHistory, played, positions, putAway, record, reviewed, server } from "./v2-records.ts";

const button = (page: Page, name: string) => page.getByRole("button", { name, exact: true });
const dial = (page: Page) => page.locator(".dial-button");
const at = (page: Page) => page.evaluate(() => window.__arena2!.match.state.get().played.length);
const keyOf = ({ game_id, session_id }: GameCapture) => `${game_id}-${session_id}`;
/** Every line has a button of its own. */
const BOTS = "Watch what the bot would play";
const YOURS = "Watch what you played";
/** One turn in the list. */
const costly = (page: Page, match: GameCapture, { at }: ReviewedTurn) => page.locator(`.costly[data-turn="${keyOf(match)} ${at}"]`);

/** The match with one turn that cost much: the one in which the bot makes the most moves. In another cost less. */
function oneCostly(match: GameCapture, rules?: "as_recorded"): { match: GameCapture; turn: ReviewedTurn; key: string } {
  const { turns } = reviewed(match, () => ({}), rules).review!;
  const long = turns.reduce((most, turn) => (turn.bot_text.length > most.bot_text.length ? turn : most));
  expect(long.bot_text.length).toBeGreaterThan(3);
  expect(long.bot.length, "one of them has a target").toBeGreaterThan(long.bot_text.length);
  const judged = reviewed(match, (turn) => ({ cost: turn === long.turn ? 0.2 : turn === 2 ? 0.05 : 0 }), rules);
  return { match: judged, turn: judged.review!.turns.find(({ turn }) => turn === long.turn)!, key: keyOf(match) };
}

/**
 * The match with one turn of each kind: the longest of yours, which cost much, one as the bot would play it, two in which only
 * one of you does something, and one that is the same in another order.
 */
function eachKind(match: GameCapture): { match: GameCapture } & Record<"long" | "same" | "yours" | "bots" | "order", ReviewedTurn> {
  const turns = reviewed(match, () => ({})).review!.turns.slice(0, -1); // The last one wins, and then the dial says so.
  const long = turns.reduce((most, turn) => (turn.human_text.length > most.human_text.length ? turn : most));
  expect(long.human_text.length).toBeGreaterThan(3);
  // Every step a move of its own, so that they can change places.
  const order = turns.find((t) => t !== long && t.human.length === t.human_text.length && new Set(t.human_text).size > 1)!;
  const [same, yours, bots] = turns.filter((t) => t !== long && t !== order && t.human.length > 0 && t.bot.length > 0);
  const bot = same!.human as ReviewedTurn["bot"];
  const reversed = (order.human as ReviewedTurn["bot"]).toReversed();
  const judged = reviewed(match, (turn) => {
    if (turn === long.turn) return { cost: 0.2 };
    if (turn === same!.turn) return { deals: 0, bot, bot_text: same!.human_text };
    if (turn === yours!.turn) return { cost: 0.1, bot: [], bot_text: [] };
    if (turn === order.turn) return { cost: 0.07, bot: reversed, bot_text: order.human_text.toReversed() };
    return turn === bots!.turn ? { cost: 0.05, missed_lethal: true, human: [], human_text: [] } : {};
  });
  const as = ({ turn }: ReviewedTurn) => judged.review!.turns.find((t) => t.turn === turn)!;
  return { match: judged, long, same: as(same!), yours: as(yours!), bots: as(bots!), order: as(order) };
}

type Stop = { at: number; hash: string };

/** By the engine alone: the position before a line, and after each of its moves with the targets that were picked for it. */
function stops(match: GameCapture, { at, ...turn }: ReviewedTurn, whose: "human" | "bot", rules?: string): Stop[] {
  const steps: LogStep[] = turn[whose];
  const { hashes } = positions({ ...match, actions: [...match.actions.slice(0, at), ...steps] }, rules);
  const ends: number[] = [];
  steps.forEach((step, i) => {
    if ("reseed" in step) return; // It goes with the move after it.
    if ("choose" in step || "confirm" in step) ends.pop();
    ends.push(at + i + 1);
  });
  const before = "reseed" in match.actions[at - 1]! ? at - 1 : at;
  return [before, ...ends].map((n) => ({ at: n, hash: hashes[n]! }));
}

/** What the table shows, and what is said about it beside the table, on the line between the fields and in the dial. */
const shown = (page: Page) =>
  page.evaluate(() => {
    const marked = (list: string) => [...document.querySelectorAll(list)].findIndex((el) => el.getAttribute("aria-current") === "step");
    return {
      at: window.__arena2!.match.state.get().played.length,
      hash: window.__arena2!.hash(),
      strip: marked(".script li"),
      piece: marked(".turns .turn"),
      dial: document.querySelector(".dial-button small")!.textContent!,
    };
  });

/** Paused, before the first move. */
async function toStart(page: Page): Promise<void> {
  await expect(page.locator(".script")).toBeVisible();
  await page.evaluate(() => window.__arena2!.match.pauseWatch());
  const start = button(page, "To the beginning");
  if (await start.isEnabled()) await start.click();
}

/** From the first move to the last, and back. `end`: what the dial says then, if the match is over with it. */
async function stepThrough(page: Page, line: Stop[], end?: string): Promise<void> {
  const of = line.length - 1;
  const dial = (i: number) => (i === 0 ? `${of} ${of === 1 ? "move" : "moves"}` : (i === of && end) || `Move ${i} of ${of}`);
  const is = (i: number) => expect.poll(() => shown(page)).toEqual({ ...line[i]!, strip: i - 1, piece: i - 1, dial: dial(i) });
  await is(0);
  for (let i = 1; i <= of; i++) {
    await button(page, "One move on").click();
    await is(i);
  }
  await expect(button(page, "One move on")).toBeDisabled();
  for (let i = of - 1; i >= 0; i--) {
    await button(page, "One move back").click();
    await is(i);
  }
  await expect(button(page, "One move back")).toBeDisabled();
}

async function openCostly(page: Page): Promise<void> {
  await openHistory(page);
  await page.getByRole("tab", { name: "Costly turns" }).click();
}

test.describe("on a tablet", () => {
  test.use({ viewport: { width: 1180, height: 820 }, hasTouch: true });

  test("move by move, as the bot would play it and as you did, with the words beside it", async ({ page }) => {
    const errors = await openTable(page);
    const { match, turn } = oneCostly(record(played(5)));
    await putAway(page, [match]);
    await openCostly(page);
    await costly(page, match, turn).getByRole("button", { name: BOTS }).click();
    await toStart(page);
    const [bots, yours] = [stops(match, turn, "bot"), stops(match, turn, "human")];
    const words = page.locator(".script li");
    // What it would do, and what you did.
    const plan = turn.bot_text.map((move) => move.replace(": ", ""));
    const deeds = turn.human_text.map((move) => move.replace(/: (Play|Super-evolve|Evolve|Attack)/, (_, verb) => `${verb}${verb.endsWith("e") ? "d" : "ed"}`));
    await expect(page.locator(".script .feed-turn")).toHaveText(`Turn ${turn.turn}, played by`);
    await expect(words).toHaveText(plan);
    await stepThrough(page, bots);

    // To its end at once, and a finger on a piece shows that move.
    await button(page, "To the end").click();
    await expect.poll(() => shown(page)).toMatchObject(bots.at(-1)!);
    await expect(dial(page)).toHaveText(/^Again/);
    const hand = await finger(page);
    const pieces = page.locator(".turns .turn");
    await expect(pieces).toHaveCount(bots.length - 1);
    const middle = async (n: number) => {
      const box = (await pieces.nth(n).boundingBox())!;
      return { x: box.x + box.width / 2, y: box.y + box.height / 2 };
    };
    await hand.tap(await middle(1));
    await expect.poll(() => shown(page)).toMatchObject({ ...bots[2]!, strip: 1, piece: 1 });
    // Made once more, not only undone as far as that.
    const made = await page.evaluate(() => window.__arena2!.match.state.get().via?.steps.length);
    expect(made).toBe(bots[2]!.at - bots[1]!.at);
    // Drawn along the line, the table goes with it.
    const [from, to] = [await middle(0), await middle(bots.length - 2)];
    await hand.drag({ ...from, x: from.x - 8 }, { ...to, x: 1179 });
    await expect.poll(() => shown(page)).toMatchObject(bots.at(-1)!);

    // The other line from the same position.
    await page.getByRole("radio", { name: "You" }).click();
    await toStart(page);
    await expect(words).toHaveText(deeds);
    await stepThrough(page, yours);
    await page.getByRole("radio", { name: "The bot" }).click();
    await expect(words).toHaveText(plan);
    expect(errors).toEqual([]);
  });

  test("each line has a button of its own, yours too, also where the bot has the same", async ({ page }) => {
    const errors = await openTable(page);
    const { match, long, same, yours, bots, order } = eachKind(record(played(5)));
    await putAway(page, [match]);
    const youPlayed = async (turn: ReviewedTurn) => {
      await expect(page.getByRole("radio", { name: "You" })).toHaveAttribute("aria-checked", "true");
      await expect(page.locator(".script .feed-turn")).toHaveText(`Turn ${turn.turn}, played by`);
      await toStart(page);
      await stepThrough(page, stops(match, turn, "human"));
    };
    const watch = (row: Locator) => row.getByRole("button", { name: /^Watch/ }).evaluateAll((all) => all.map((el) => el.getAttribute("aria-label")));

    await openCostly(page);
    expect(await watch(costly(page, match, long))).toEqual([YOURS, BOTS]);
    expect(await watch(costly(page, match, yours))).toEqual([YOURS]);
    expect(await watch(costly(page, match, bots))).toEqual([BOTS]);
    expect(await watch(costly(page, match, order))).toEqual([YOURS, BOTS]);
    await expect(costly(page, match, order).locator(".costly-deeds")).toHaveText(["The same cards", "In another order or at other targets"]);
    await costly(page, match, long).getByRole("button", { name: YOURS }).click();
    await youPlayed(long);
    await button(page, "Back to the list").click();
    await expect(page.locator('.costly[aria-current="true"]')).toHaveAttribute("data-turn", `${keyOf(match)} ${long.at}`);

    await page.getByRole("tab", { name: "Match history" }).click();
    await page.locator(".past").click();
    const row = ({ turn }: ReviewedTurn) => page.locator(".review tbody tr", { has: page.locator("td:first-child", { hasText: new RegExp(`^Turn ${turn}$`) }) });
    await button(page, "Review my turns").click();
    expect(await watch(row(bots))).toEqual([BOTS]);
    await expect(row(bots).locator("td").nth(2)).toHaveText("Ended the turn");
    await expect(row(same).locator("td").nth(2)).toHaveText("WatchThe same as the bot");
    for (const [turn, names] of [[long, [YOURS, BOTS]], [same, [YOURS]], [yours, [YOURS]]] as const) {
      expect(await watch(row(turn))).toEqual(names);
      await row(turn).getByRole("button", { name: YOURS }).click();
      await youPlayed(turn);
      await button(page, "Back to review").click();
      await expect(page.locator('.review tr[aria-current="true"] td:first-child')).toHaveText(`Turn ${turn.turn}`);
    }
    expect(errors).toEqual([]);
  });

  test("by itself to its end, once more, and it stops for whoever reads a card", async ({ page }) => {
    const errors = await openTable(page, "normal", 10);
    const { match, turn } = oneCostly(record(played(5)));
    await putAway(page, [match]);
    await openCostly(page);
    await page.evaluate(() => {
      const { state } = window.__arena2!.playback;
      const seen: Array<[number, number]> = [];
      state.subscribe(() => {
        const { at } = state.get();
        if (seen.at(-1)?.[0] !== at) seen.push([at, performance.now()]);
      });
      Object.assign(window, { seen });
    });
    const seen = () => page.evaluate(() => (window as unknown as { seen: Array<[number, number]> }).seen);
    await costly(page, match, turn).getByRole("button", { name: BOTS }).click();
    await expect(page.locator(".banner")).toHaveText("The bot would play");
    await expect(dial(page)).toHaveText(/^Pause/);
    await expect(dial(page)).toHaveText(/^Again/, { timeout: 30_000 });
    const steps = [turn.at, ...turn.bot.map((_, i) => turn.at + i + 1)];
    expect((await seen()).slice(-steps.length).map(([at]) => at)).toEqual(steps);
    // A look at the table comes first.
    const [before, first] = (await seen()).slice(-steps.length);
    expect(first![1] - before![1]).toBeGreaterThan(1000);
    expect(await tableHash(page)).toBe(stops(match, turn, "bot").at(-1)!.hash);
    await expect(page.locator(".script li").last()).toHaveAttribute("aria-current", "step");
    await expect(page.locator(".dialog--result")).toHaveCount(0);

    await dial(page).click();
    await expect.poll(() => at(page)).toBe(turn.at);
    await expect.poll(() => at(page), { timeout: 10_000 }).toBeGreaterThan(turn.at);
    await (await finger(page)).tap(await pointOn(page, "hand:a:0"));
    await expect(page.locator(".reader")).toBeVisible();
    await expect(dial(page)).toHaveText(/^Play/);
    const paused = await at(page);
    await page.waitForTimeout(900);
    expect(await at(page)).toBe(paused);
    expect(errors).toEqual([]);
  });

  test("from the list: played on from any point, and the way back leads to the list", async ({ page }) => {
    const sent = await server(page, []);
    const errors = await openTable(page);
    const { match, turn, key } = oneCostly(record(played(5)));
    await putAway(page, [match]);
    const before = await inRecord(page);
    const bots = stops(match, turn, "bot");
    await openCostly(page);
    await costly(page, match, turn).getByRole("button", { name: BOTS }).click();
    expect(new URL(page.url()).searchParams.get("match")).toBe(key);
    await toStart(page);
    // The hand of the bot is open or not, here as in the replay.
    const theirs = page.locator('.hand[data-side="top"]');
    await expect(theirs.locator(".card").first()).toBeVisible();
    await button(page, "Bot’s hand").click();
    await expect(theirs.locator(".card")).toHaveCount(0);
    await button(page, "One move on").click();
    await button(page, "One move on").click();
    await button(page, "Take over").click();
    expect(await tableHash(page)).toBe(bots[2]!.hash);
    expect(await page.evaluate(() => window.__arena2!.match.humanMayAct)).toBe(true);
    await expect(page.locator(".script, .turns")).toHaveCount(0);
    // Two moves back is where the bot began, and on is what it did.
    await button(page, "Undo").click();
    await button(page, "Redo").click();
    await dial(page).click();
    await page.waitForFunction(() => window.__arena2!.match.humanMayAct, null, { timeout: 60_000 });
    await button(page, "Back to the list").click();
    const list = page.getByRole("dialog", { name: "Costly turns" });
    await expect(list).toBeVisible();
    await expect(page.locator('.costly[aria-current="true"]')).toHaveAttribute("data-turn", `${key} ${turn.at}`);

    // Opened to be played at once.
    await costly(page, match, turn).getByRole("button", { name: "Open" }).click();
    expect(await tableHash(page)).toBe(bots[0]!.hash);
    expect(await page.evaluate(() => window.__arena2!.match.humanMayAct)).toBe(true);
    await playOut(page, "random");
    await page.locator(".dialog--result").getByRole("button", { name: "Back to the list" }).click();
    await expect(list).toBeVisible();
    // The match itself, from the other list.
    await page.getByRole("tab", { name: "Match history" }).click();
    await page.locator(".past").click();
    await expect(page.locator(".script")).toHaveCount(0);
    await expect(button(page, "Bot’s hand")).toHaveAttribute("aria-pressed", "false");
    await button(page, "Match history").click();

    await page.evaluate(() => window.dispatchEvent(new Event("pagehide")));
    await page.waitForTimeout(300);
    expect(await inRecord(page)).toEqual(before);
    expect(sent.filter((request) => request.method() === "POST")).toEqual([]);
    expect(errors).toEqual([]);
  });

  test("a link has the bot play the turn it names, and leads back to the match", async ({ page }) => {
    const errors = await openTable(page);
    const { match, turn, key } = oneCostly(record(played(5)));
    await putAway(page, [match]);
    const open = async (query: string) => {
      await page.goto(`/?localbot=0&match=${key}&${query}`);
      await expect(page.locator(".turns")).toBeVisible({ timeout: 30_000 });
    };
    await open(`at=${turn.at}&watch`);
    await expect(page.getByRole("radio", { name: "The bot" })).toHaveAttribute("aria-checked", "true");
    await toStart(page);
    expect(await shown(page)).toMatchObject(stops(match, turn, "bot")[0]!);
    await button(page, "One move on").click();
    // The hand of the bot is closed here, and then also in the match behind it.
    const theirs = page.locator('.hand[data-side="top"] .card');
    await expect(theirs.first()).toBeVisible();
    await button(page, "Bot’s hand").click();
    await button(page, "Back to the match").click();
    await expect(page.locator(".script")).toHaveCount(0);
    await expect(theirs).toHaveCount(0);
    expect(await at(page)).toBe(turn.at);
    expect(Object.fromEntries(new URL(page.url()).searchParams)).toEqual({ localbot: "0", match: key });
    // Where there is nothing to watch, it opens the match there.
    const other = match.review!.turns.find(({ cost }) => cost === 0)!;
    await open(`at=${other.at}&watch`);
    await expect.poll(() => at(page)).toBe(other.at);
    await expect(page.locator(".script")).toHaveCount(0);
    expect(errors).toEqual([]);
  });
});

test("with the keyboard", async ({ page }) => {
  await openTable(page);
  const { match, turn } = oneCostly(record(played(5)));
  const bots = stops(match, turn, "bot");
  await putAway(page, [match]);
  await openCostly(page);
  await costly(page, match, turn).getByRole("button", { name: BOTS }).click();
  await toStart(page);
  await page.evaluate(() => (document.activeElement as HTMLElement).blur());
  const press = async (key: string, i: number) => {
    await page.keyboard.press(key);
    expect(await shown(page)).toMatchObject(bots[i]!);
  };
  await press("ArrowRight", 1);
  await press("ArrowRight", 2);
  await press("ArrowLeft", 1);
  await press("Shift+ArrowRight", bots.length - 1);
  await press("ArrowRight", bots.length - 1);
  await press("Shift+ArrowLeft", 0);
  await press("ArrowLeft", 0);
  await page.keyboard.press(" ");
  await expect(dial(page)).toHaveText(/^Pause/);
  await page.keyboard.press(" ");
  await expect(dial(page)).toHaveText(/^Play/);
});

test("from the review of a match just over, and back to it", async ({ page }) => {
  test.setTimeout(120_000);
  const errors = await openTable(page);
  await startMatch(page, { deckA: "wgp-sword-pirate", deckB: "wgp-forest-combo", seed: "5", mode: "vs-bot" });
  await playOut(page, "random");
  const end = await tableHash(page);
  await page.evaluate(() => window.__arena2!.quickReviews());
  await button(page, "Review my turns").click();
  const row = page.locator(".review tbody tr", { has: button(page, BOTS) }).first();
  await expect(row).toBeVisible({ timeout: 60_000 });
  const name = (await row.locator("td").first().textContent())!;
  const count = await row.locator("td").nth(3).locator(".move").count();
  // While the others are still being looked at.
  await row.getByRole("button", { name: BOTS }).click();
  await toStart(page);
  await expect(page.locator(".script li")).toHaveCount(count);
  await page.getByRole("radio", { name: "You" }).click();
  await button(page, "Take over").click();
  expect(await page.evaluate(() => window.__arena2!.match.humanMayAct)).toBe(true);
  await button(page, "Back to review").click();
  await expect(page.locator('.review tr[aria-current="true"] td:first-child')).toHaveText(name);
  await page.locator('.review tr[aria-current="true"]').getByRole("button", { name: BOTS }).click();
  await expect(page.locator(".script")).toBeVisible();
  await button(page, "Back to review").click();
  await button(page, "Close").click();
  // The match itself has waited where it was.
  expect(await tableHash(page)).toBe(end);
  await expect(page.locator(".script, .turns")).toHaveCount(0);
  await expect(button(page, "Review my turns")).toBeVisible();
  expect((await inRecord(page)).length).toBe(1);
  expect(errors).toEqual([]);
});

test("from the review of an earlier match, which opens at the turn on the table", async ({ page }) => {
  const errors = await openTable(page);
  const { match, turn } = oneCostly(record(played(5)));
  await putAway(page, [match]);
  await openHistory(page);
  await page.locator(".past").click();
  await button(page, `Your turn ${turn.turn}, -20 %`).click();
  await button(page, "One move on").click();
  const here = await tableHash(page);
  await button(page, "Review my turns").click();
  const marked = page.locator('.review tr[aria-current="true"]');
  await expect(marked.locator("td").first()).toHaveText(`Turn ${turn.turn}`);
  await expect(marked).toBeInViewport();
  await button(page, "Close").click();
  expect(await tableHash(page)).toBe(here);
  await button(page, "Review my turns").click();
  await marked.getByRole("button", { name: BOTS }).click();
  await toStart(page);
  expect(await shown(page)).toMatchObject(stops(match, turn, "bot")[0]!);
  await button(page, "Back to review").click();
  await expect(marked.locator("td").first()).toHaveText(`Turn ${turn.turn}`);
  await button(page, "Close").click();
  // The replay stands at that turn now.
  await expect(page.locator(".turns")).toBeVisible();
  expect(await at(page)).toBe(turn.at);
  expect(errors).toEqual([]);
});

test("after luck in the same turn, and with new luck in it", async ({ page }) => {
  test.setTimeout(120_000);
  const errors = await openTable(page);
  // Luck has a part in most turns of this deck.
  const lucky = record(played(2, "wgp-rune-test-subject"), 1);
  const [deckA, deckB] = [JSON.stringify(lucky.deckA), JSON.stringify(lucky.deckB)];
  const log = { seed: lucky.seed, deckA, deckB, first: "a", actions: lucky.actions, human: "a" } as const;
  let found: ReviewedTurn[] = [];
  for (const span of humanTurnsFromLog(log.seed, deckA, deckB, "a", log.actions, "a")) {
    const decisions = [];
    for await (const d of reviewTurn(log, span, { ...QUICK_REVIEW, poolAt: async () => null, abort: () => false })) {
      const game = makeGameFromLog(log.seed, deckA, deckB, "a", log.actions, d.startAt);
      const lines = compareDecision(lineOfPlay(game, d.hisSteps), lineOfPlay(game, d.botActions), { you: d.hisLuck, better: d.botLuck });
      game.free();
      decisions.push({ ...d, ...lines, cost: 0.1 });
    }
    // The first of two, and both lines go on after it.
    const [first, second] = decisions;
    if (!second?.better.length || !first!.you.some((m) => m.later) || !first!.better.some((m) => m.luck)) continue;
    found = reviewRecord(null, decisions).turns;
    break;
  }
  expect(found.length, "a turn that luck has cut in two").toBeGreaterThan(1);
  const quiet = reviewed(lucky, () => ({}));
  const turns = quiet.review!.turns.flatMap((t) => (t.turn === found[0]!.turn ? found : [t]));

  // Rerolled in the middle of your turn, and as another one of yours begins.
  let rolled = 0;
  const reroll = ({ active, phase, turn }: FullState, log: readonly LogStep[]) => {
    const begins = "end_turn" in (log.at(-1) ?? {});
    const now = phase === "main" && active === "a" && ((rolled === 0 && turn >= 4 && !begins) || (rolled === 1 && begins));
    return now ? String(++rolled) : null;
  };
  const rerolled = record(played(3, undefined, undefined, undefined, reroll), 2);
  const luck = rerolled.actions.flatMap((step, i) => ("reseed" in step ? [i] : []));
  expect(luck.length).toBe(2);
  const both = reviewed(rerolled, () => ({ cost: 0.05 }));
  const [inside, begins] = luck.map((i) => both.review!.turns.find(({ at, human }) => at <= i + 1 && i < at + human.length)!);
  expect([inside!.at <= luck[0]!, begins!.at === luck[1]! + 1]).toEqual([true, true]);
  await putAway(page, [{ ...lucky, review: { ...quiet.review!, turns } }, both]);

  await openCostly(page);
  const rows = page.locator(`.costly[data-turn^="${keyOf(lucky)}"]`);
  await expect(rows).toHaveCount(found.length);
  for (const decision of found.slice(0, 2)) {
    await costly(page, lucky, decision).getByRole("button", { name: BOTS }).click();
    await toStart(page);
    const title = decision.after == null ? `Turn ${decision.turn}, played by` : new RegExp(`^Turn ${decision.turn} after .+, played by$`);
    await expect(page.locator(".script .feed-turn")).toHaveText(title);
    // What comes after the die is there, and is no part of what was compared.
    for (const [who, whose, step] of [["You", "human", decision.human_luck], ["The bot", "bot", decision.bot_luck]] as const) {
      await page.getByRole("radio", { name: who }).click();
      await toStart(page);
      await stepThrough(page, stops(lucky, decision, whose));
      await expect(page.locator(".script").getByRole("img", { name: "Luck" })).toHaveCount(step == null ? 0 : 1);
    }
    await button(page, "Back to the list").click();
  }
  for (const turn of [inside!, begins!]) {
    await costly(page, rerolled, turn).getByRole("button", { name: BOTS }).click();
    for (const [who, whose] of [["You", "human"], ["The bot", "bot"]] as const) {
      await page.getByRole("radio", { name: who }).click();
      await toStart(page);
      await stepThrough(page, stops(rerolled, turn, whose));
    }
    await button(page, "Back to the list").click();
  }
  expect(errors).toEqual([]);
});

test("a match from before a change of rules, by its own, and one that does not come that far any more", async ({ page }) => {
  const errors = await openTable(page);
  // Not in fixtures/: the engine pins the hashes of every match in there (recording_action_hashes.rs).
  const file = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "match-under-old-rules.json");
  const old = record({ ...(JSON.parse(readFileSync(file, "utf8")) as GameCapture), final: true, review: undefined }, 1);
  const { review } = reviewed(old, () => ({}), "as_recorded");
  // The rules part in the course of the match: its last turn is another one by those of today.
  const [then, today] = [positions(old, "as_recorded").hashes, positions(old).hashes];
  const turn = review!.turns.at(-1)!;
  expect(today[turn.at]).not.toBe(then[turn.at]);
  const dear = (t: ReviewedTurn) => ({ ...t, cost: t.turn === turn.turn ? 0.2 : 0 });
  const match = { ...old, review: { ...review!, turns: review!.turns.map(dear) } };
  // One move of it that nobody could have made then or now.
  const nonsense: LogStep = { attack: { player: "a", attacker_slot: 4, target: "leader" } };
  const broken = { ...match, session_id: "session002", actions: match.actions.map((step, i) => (i === turn.at - 1 ? nonsense : step)) };
  await putAway(page, [match, broken]);
  await openCostly(page);
  await costly(page, match, turn).getByRole("button", { name: BOTS }).click();
  await toStart(page);
  await stepThrough(page, stops(match, turn, "bot", "as_recorded"), "You win");
  await button(page, "Back to the list").click();

  for (const how of [YOURS, BOTS, "Open"]) {
    await costly(page, broken, turn).getByRole("button", { name: how }).click();
    await expect(page.locator(".toast")).toHaveText(/^The rules have changed since this match\. It can be shown up to turn \d+\.$/);
    // As far as there is a match, it is there.
    await expect(page.locator(".turns")).toBeVisible();
    await expect(page.locator(".script")).toHaveCount(0);
    expect(await at(page)).toBe(0);
    await button(page, "Match history").click();
  }
  expect(errors).toEqual([]);
});

test("a line that wins says so, one without a move ends the turn", async ({ page }) => {
  const errors = await openTable(page);
  const match = record(played(5));
  const { hashes } = positions(match);
  const { turns } = reviewed(match, () => ({})).review!;
  const last = turns.at(-1)!;
  // You won this one. The bot is as good as you in its last turn, and in the second it does nothing.
  expect([match.winner, last.at + last.human.length]).toEqual(["a", match.actions.length]);
  const judged = reviewed(match, (turn) => {
    if (turn === last.turn) return { cost: 0.3, bot: last.human as ReviewedTurn["bot"], bot_text: last.human_text };
    return turn === 2 ? { cost: 0.1, bot: [], bot_text: [] } : {};
  });
  await putAway(page, [judged]);
  await openCostly(page);
  await costly(page, judged, last).getByRole("button", { name: BOTS }).click();
  await toStart(page);
  await button(page, "To the end").click();
  await expect(dial(page)).toHaveText(/^Again\s*You win$/);
  expect(await tableHash(page)).toBe(hashes.at(-1));
  await expect(page.locator(".dialog--result")).toHaveCount(0);
  await expect(button(page, "Take over")).toBeDisabled();
  await button(page, "Back to the list").click();

  // There is nothing to see of it, so it has no button. From your line it can be reached.
  await expect(costly(page, judged, turns[1]!).getByRole("button", { name: /^Watch/ })).toHaveAttribute("aria-label", YOURS);
  await costly(page, judged, turns[1]!).getByRole("button", { name: YOURS }).click();
  await page.getByRole("radio", { name: "The bot" }).click();
  await expect(page.locator(".script li")).toHaveText(["End the turn"]);
  await expect(dial(page)).toBeDisabled();
  await expect(dial(page)).toHaveText(/^End turn\s*Turn 2$/);
  for (const name of ["To the beginning", "One move back", "One move on", "To the end"]) await expect(button(page, name)).toBeDisabled();
  await button(page, "Take over").click();
  expect(await tableHash(page)).toBe(hashes[turns[1]!.at]);
  expect(errors).toEqual([]);
});

test("on every screen a turn that is watched has its moves in sight and nothing in the way", async ({ page }) => {
  await openTable(page);
  const { match, turn } = oneCostly(record(played(5)));
  await putAway(page, [match]);
  await openCostly(page);
  await costly(page, match, turn).getByRole("button", { name: BOTS }).click();
  await toStart(page);
  const faults = () =>
    page.evaluate(() => {
      const out: string[] = [];
      const box = (el: Element) => el.getBoundingClientRect();
      const within = (el: Element, frame: Element, what: string) => {
        const [a, b] = [box(el), box(frame)];
        if (a.left < b.left - 1 || a.right > b.right + 1 || a.top < b.top - 1 || a.bottom > b.bottom + 1) out.push(`${what} sticks out`);
      };
      const script = document.querySelector(".script")!;
      const list = script.querySelector("ol")!;
      if (!script.checkVisibility()) return ["the words are not there"];
      const now = script.querySelector('[aria-current="step"]') ?? list.firstElementChild!;
      if (box(list).height < 30) out.push("no room for a move");
      within(now, list, "the move that is shown");
      within(document.querySelector(".dial-button small")!, document.querySelector(".dial-button")!, "the count in the dial");
      for (const el of script.querySelectorAll('.feed-turn, [role="radiogroup"], [role="radio"]')) within(el, script, el.textContent!);
      for (const el of script.querySelectorAll('[role="radio"]')) if (box(el).height > 60) out.push(`${el.textContent} takes two lines`);
      for (const el of document.querySelectorAll(".turns .turn")) {
        within(el, document.querySelector(".turns")!, el.getAttribute("aria-label")!);
        within(el.firstElementChild!, el, `the sign of ${el.getAttribute("aria-label")}`);
        if (box(el).width < 16) out.push(`${el.getAttribute("aria-label")} is too narrow for a finger`);
      }
      return out;
    });
  for (const [width, height] of SCREENS) {
    await page.setViewportSize({ width, height });
    for (const to of [turn.at + turn.bot.length, turn.at]) {
      await page.evaluate((to) => window.__arena2!.match.goTo(to), to);
      await page.waitForTimeout(50);
      const where = `${width} × ${height}, step ${to}`;
      const count = page.locator(".dial-button small");
      expect(await count.evaluate((el) => el.getClientRects().length * el.clientHeight), where).toBeLessThan(24);
      expect(await page.evaluate(layoutFaults), where).toEqual([]);
      expect(await faults(), where).toEqual([]);
      await expect(button(page, "Back to the list"), where).toBeVisible();
    }
  }
});

test("a turn move by move: its targets go with a move, and new luck with the one after it", () => {
  const [play, choose, roll] = [{ play: {} }, { choose: {} }, { reseed: "1" }] as unknown as LogStep[];
  const steps = [play!, choose!, choose!, play!, roll!, roll!, play!, choose!];
  const moves = [0, 3, 6].map((key) => ({ key })) as Compared[];
  const read = (to: number) => movesOf(moves, steps, { from: 10, to }).map(({ from, to }) => [from, to]);
  expect(read(18)).toEqual([[10, 13], [13, 14], [14, 18]]);
  // As far as it goes.
  expect(read(13)).toEqual([[10, 13]]);
  expect(read(12)).toEqual([[10, 12]]);
  const spans = movesOf(moves, steps, { from: 10, to: 18 });
  expect([10, 11, 13, 14, 17, 18].map((at) => moveAt(spans, at))).toEqual([-1, 0, 0, 1, 2, 2]);
});

test("on every screen the review has its buttons at the lines they play", async ({ page }) => {
  await openTable(page);
  await putAway(page, [eachKind(record(played(5))).match]);
  await openHistory(page);
  await page.locator(".past").click();
  await button(page, "Review my turns").click();
  await expect(page.locator(".review td[colspan]")).toHaveCount(1);
  for (const [width, height] of SCREENS) {
    await page.setViewportSize({ width, height });
    const faults = await page.evaluate(() => {
      const out: string[] = [];
      const box = (el: Element) => el.getBoundingClientRect();
      const middle = ({ top, bottom }: DOMRect) => (top + bottom) / 2;
      const words = (node: Node) => {
        const range = document.createRange();
        range.selectNodeContents(node);
        return range;
      };
      const list = document.querySelector(".review-rows")!;
      if (list.scrollWidth > list.clientWidth) out.push("the list is too wide");
      for (const row of document.querySelectorAll(".review tbody tr")) {
        const cells = [...row.children];
        const turn = cells[0]!.textContent!;
        for (const el of row.querySelectorAll("button")) {
          const [b, cell] = [box(el), box(el.closest("td")!)];
          if (b.height < 30) out.push(`${turn}: ${el.textContent} is too low for a finger`);
          if (b.left < cell.left || b.right > cell.right + 1 || b.top < cell.top - 1 || b.bottom > cell.bottom + 1) out.push(`${turn}: ${el.textContent} sticks out`);
          const line = el.nextElementSibling;
          if (line && (box(line).top < b.bottom || Math.abs(box(line).left - b.left) > 1)) out.push(`${turn}: a line is not below its button`);
        }
        // The turn stands beside the way into it, and that is at the edge.
        const open = box(cells.at(-1)!.querySelector("button")!);
        if (Math.abs(middle(words(cells[0]!.lastChild!).getBoundingClientRect()) - middle(open)) > 4) out.push(`${turn} is not beside its button`);
        if (box(list).right - open.right > 40) out.push(`${turn}: the way into it is not at the edge`);
        const both = row.querySelector("td[colspan]");
        if (both) {
          const said = words(both.lastChild!);
          const [text, b] = [said.getBoundingClientRect(), box(both.querySelector("button")!)];
          if (said.getClientRects().length > 1) out.push(`${turn}: the words for both take two lines`);
          if (text.left < b.right || Math.abs(middle(text) - middle(b)) > 4) out.push(`${turn}: the words for both are not beside the button`);
        } else if (Math.abs(box(cells[2]!).width - box(cells[3]!).width) > 2) out.push(`${turn}: one line has more room than the other`);
      }
      return out;
    });
    expect(faults, `${width} × ${height}`).toEqual([]);
  }
});

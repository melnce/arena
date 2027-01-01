/** The turn trainer: which of your turns is dealt, how it is played again and judged, and every way into it and out. */
import { readFileSync } from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { expect, test, type Page } from "@playwright/test";
import type { GameCapture, ReviewedTurn } from "../src/captures.ts";
import { makeGameFromLog, reviewTurn, type Decision } from "../src/review-driver.ts";
import { QUICK_REVIEW } from "../src/review-spec.ts";
import type { LogStep } from "../src/types.ts";
import type { CostlyTurn } from "../v2/src/model/history.ts";
import { lineOfPlay } from "../v2/src/model/log.ts";
import { costText, gradeTurn, inTheMatch, lastOf, nextTurn, scoreText, verdict, type Decisions, type Practised } from "../v2/src/model/practice.ts";
import { compareDecision, reviewRecord, type TurnReview } from "../v2/src/model/review.ts";
import { layoutFaults, openTable, SCREENS, tableHash } from "./v2-helpers.ts";
import { inRecord, openHistory, played, positions, putAway, record, reviewed, server } from "./v2-records.ts";

const LONG = { timeout: 90_000 };
/** Matches with much luck in them, by their seeds. */
const LUCKY = [7, 3, 4, 6, 8, 9, 10, 11];
const button = (page: Page, name: string) => page.getByRole("button", { name, exact: true });
const tool = (page: Page, name: "Undo" | "Redo") => page.getByTitle(name, { exact: true });
const keyOf = ({ game_id, session_id }: GameCapture) => `${game_id}-${session_id}`;
const keyOfTurn = (match: GameCapture, { at }: ReviewedTurn) => `${keyOf(match)} ${at}`;
const verdictOf = (page: Page) => page.locator(".practice .trainer-verdict");
const lines = (page: Page) => page.locator(".practice-line");
const score = (page: Page) => page.locator(".trainer-sitting p");
const count = (page: Page) => page.locator(".practice-count");

test.describe("which turn is next", () => {
  const turn = (key: string, loss = 0.1, missedLethal = false) => ({ key, row: { loss, missedLethal } }) as unknown as CostlyTurn;
  const all = [..."abcdefgh"].map((key) => turn(key));
  const wrong = (at: number) => ({ at, loss: 0.1, right: false });
  const right = (at: number) => ({ at, loss: 0, right: true });
  const next = (turns: CostlyTurn[], known: Practised, dealt = "", random = 0) => nextTurn(turns, known, [...dealt], () => random)?.key ?? null;

  test("the expensive ones more often, and first those that have not been played again", () => {
    const turns = [turn("dear", 0.3), turn("cheap", 0.02), turn("lethal", 0, true), turn("mid", 0.08)];
    const times = new Map<string, number>();
    for (let i = 0; i < 500; i++) {
      const key = next(turns, {}, "", (i + 0.5) / 500)!;
      times.set(key, (times.get(key) ?? 0) + 1);
    }
    expect(Object.fromEntries(times)).toEqual({ dear: 300, cheap: 20, lethal: 100, mid: 80 });
    expect(next(all, { a: wrong(1), b: right(2) }, "", 0.999)).toBe("h");
    expect(next(all, { a: wrong(1), b: right(2) })).toBe("c");
    expect(next([], {})).toBeNull();
  });

  test("every third one went wrong the last time, but never one that was there just now", () => {
    const known = { d: wrong(3), a: wrong(7), b: wrong(5), c: right(1) };
    expect([next(all, known, "ef"), next(all, known, "e"), next(all, known, "efg")]).toEqual(["d", "f", "h"]);
    // The one that has waited the longest, without those of the last five turns.
    expect(next(all, known, "dxxxx")).toBe("b");
    expect(next(all, known, "dxxxxx".slice(0, 5))).toBe("b");
    expect(next(all, known, "dxxxxxxx")).toBe("d");
    // None has gone wrong: on with the others.
    expect(next(all, { a: right(1) }, "xx")).toBe("b");
  });

  test("when all have been played again, those that went wrong, then the others, the oldest first", () => {
    const some = all.slice(0, 4);
    expect(next(some, { a: right(4), b: wrong(3), c: wrong(2), d: right(1) })).toBe("c");
    expect(next(some, { a: right(4), b: right(3), c: right(2), d: right(5) })).toBe("c");
    // Fewer than have to lie between two times.
    expect(next(some, { a: right(1), b: right(2), c: right(3), d: right(4) }, "abcd")).toBe("a");
    expect(next(some.slice(0, 2), {}, "abab")).toBe("a");
    expect(next(some.slice(0, 1), {}, "a")).toBe("a");
  });
});

test("what is said of a turn, all its decisions together", () => {
  const turn = (...costs: Array<number | string>): Decisions => costs.map((cost) => ({ cost: Number(cost), missedLethal: typeof cost === "string" }));
  const say = (turn: Decisions, won = false) => [verdict(turn, won), costText(turn), gradeTurn(turn), lastOf(turn, 7)];
  expect(say(turn(0))).toEqual(["As good as the bot’s turn.", "even", "best", { at: 7, loss: 0, right: true }]);
  expect(say(turn(0), true)[0]).toBe("That wins the match.");
  expect(say(turn(0.019))).toEqual(["As good as the bot’s turn.", "even", "best", { at: 7, loss: 0.019, right: true }]);
  expect(say(turn(0.03, 0, 0.01))).toEqual(["That costs 4 % win chance.", "-4 %", "off", { at: 7, loss: 0.04, right: false }]);
  expect(say(turn(0.2, 0.1))).toEqual(["That costs 30 % win chance.", "-30 %", "bad", expect.objectContaining({ right: false })]);
  // What was won after a mistake makes up for it.
  expect(say(turn(0.05, -0.04)).slice(0, 3)).toEqual(["As good as the bot’s turn.", "even", "best"]);
  expect(say(turn(-0.06))).toEqual(["Better than the bot’s turn, by 6 %.", "+6 %", "best", { at: 7, loss: 0, right: true }]);
  // A lethal that was missed is a mistake, whatever it cost.
  expect(say(turn("0"))).toEqual(["You missed lethal.", "even", "bad", { at: 7, loss: 0, right: false }]);
  expect(say(turn(0, "0.3"))[0]).toBe("You missed lethal. That costs 30 % win chance.");

  expect([turn(0.16, 0.18), turn("0"), turn("0.5")].map(inTheMatch)).toEqual([
    "In the match it cost you 34 %.",
    "In the match you missed lethal.",
    "In the match you missed lethal, which cost you 50 %.",
  ]);
  expect(scoreText([])).toBe("");
  expect(scoreText([{ then: turn(0.2), now: turn(-0.1) }])).toBe("1 turn, 1 as good as the bot’s. In the match it cost you 20 %, now 0 %.");
  // Better than the bot in one makes no other one cheaper.
  expect(scoreText([{ then: turn(0.2), now: turn(-0.1) }, { then: turn(0.1, 0.1), now: turn(0.1) }, { then: turn("0"), now: turn("0") }])).toBe(
    "3 turns, 1 as good as the bot’s. In the match they cost you 13 % each, now 3 %.",
  );
});

/** A match by the rules of today, reviewed: these turns cost something and the others nothing. */
const costing = (match: GameCapture, costs: Record<number, Partial<ReviewedTurn>>, created = "2026-12-28T12:00:00.000Z"): GameCapture =>
  reviewed({ ...match, created, updated: created }, (turn) => costs[turn] ?? { cost: 0 });
const turnOf = (match: GameCapture, turn: number): ReviewedTurn => match.review!.turns.find((t) => t.turn === turn)!;
/** With the targets it asks for: the turn cannot end before they are chosen. */
const firstMove = ({ human }: ReviewedTurn): LogStep[] => human.slice(0, human.findIndex((step, i) => i > 0 && !("choose" in step || "reseed" in step)));

const gameAt = ({ seed, deckA, deckB, first, actions }: GameCapture, at: number) =>
  makeGameFromLog(seed, JSON.stringify(deckA), JSON.stringify(deckB), first, actions, at);

/** What these steps cost in the place of that turn, by the engine alone. */
async function byEngine(match: GameCapture, { turn, at, bot }: ReviewedTurn, steps: LogStep[], boundaryDeaths?: "as_recorded"): Promise<Decision[]> {
  const { seed, first, actions } = match;
  const [deckA, deckB] = [match.deckA, match.deckB].map((deck) => JSON.stringify(deck)) as [string, string];
  const log = { seed, deckA, deckB, first, actions: [...actions.slice(0, at), ...steps], human: "a" as const, boundaryDeaths };
  const found: Decision[] = [];
  const span = { turn, startAt: at, hisEndAt: log.actions.length };
  for await (const d of reviewTurn(log, span, { ...QUICK_REVIEW, bots: bot, poolAt: async () => null, abort: () => false })) found.push(d);
  return found;
}

/** A match whose last turn wins it. The review has it that you just ended that turn, and that the bot would have won. */
function letSlip(): { match: GameCapture; win: LogStep[] } {
  const won = record(played(2, "meta-abyss-aggro", "meta-rune-spell"));
  expect(won.winner).toBe("a");
  const { turn, human, human_text } = costing(won, {}).review!.turns.at(-1)!;
  const win = { bot: human as ReviewedTurn["bot"], bot_text: human_text };
  return { match: costing(won, { [turn]: { cost: 0.4, missed_lethal: true, ...win, human: [], human_text: [] } }), win: human };
}

/** What the engine has found in them, without the words and the time it took. */
const numbers = (decisions: Decision[]) =>
  decisions.map(({ startAt, cost, error, deals, hisLuck, botLuck, missedLethal, botActions }) => {
    return { startAt, cost, error, deals, hisLuck, botLuck, missedLethal, botActions };
  });

/** The turns of this sitting. */
async function tries(page: Page) {
  const all = await page.evaluate(() =>
    window.__arena2!.turnTrainer.state.get().tries.map(({ turn, again, decisions, judged, failed, lines }) => {
      return { key: turn.key, again, decisions, judged, failed, onTable: !lines };
    }),
  );
  return all.map((one) => ({ ...one, decisions: numbers(one.decisions) }));
}

/** Makes these moves on the table, and ends the turn if they do not end the match. */
const playTurn = (page: Page, steps: LogStep[]) =>
  page.evaluate((steps) => {
    const { act, match } = window.__arena2!;
    for (const step of steps) if (!("reseed" in step)) act(step);
    if (match.humanMayAct) act({ end_turn: { player: "a" } });
  }, steps);

/** The words on whatever looks like this from now on, however short it is there. */
async function watchFor(page: Page, selector: string): Promise<() => Promise<string[]>> {
  const seen = await page.evaluateHandle((selector) => {
    const seen: string[] = [];
    new MutationObserver((all) => {
      for (const el of all.flatMap(({ addedNodes }) => [...addedNodes])) if (el instanceof Element && el.matches(selector)) seen.push(el.textContent!);
    }).observe(document.body, { childList: true, subtree: true });
    return seen;
  }, selector);
  return () => seen.jsonValue();
}

/** Everything that has been played, and none is left on the table. */
const judged = (page: Page) =>
  page.waitForFunction(() => window.__arena2!.turnTrainer.state.get().tries.every((one) => one.judged || one.failed), null, LONG);

async function openTrainer(page: Page, matches: GameCapture[]): Promise<string[]> {
  const errors = await openTable(page);
  await putAway(page, matches);
  await page.evaluate(() => window.__arena2!.quickReviews());
  await button(page, "Practise turns").click();
  return errors;
}

test.beforeEach(async ({ page }) => {
  await page.route("https://**", (route) => route.abort());
});

test.describe("on a tablet", () => {
  test.use({ viewport: { width: 1180, height: 820 }, hasTouch: true, timezoneId: "Europe/Zurich" });

  test("a turn is dealt as it was, you play it again, and it stands beside the bot's and the one in the match", async ({ page }) => {
    test.setTimeout(120_000);
    await page.clock.setFixedTime("2026-12-29T12:00:00.000Z");
    const sent = await server(page, []);
    const match = costing(record(played(2)), { 6: { cost: 0.2 } }, "2026-12-28T17:05:00.000Z");
    const turn = turnOf(match, 6);
    const errors = await openTrainer(page, [match]);
    const before = await inRecord(page);
    await expect(count(page)).toHaveText("1 turn");
    await button(page, "Deal a turn").click();

    // The position in which the turn began, and nothing of how it went on.
    const { hashes } = positions(match);
    expect(await tableHash(page)).toBe(hashes[turn.at]);
    await expect(page.locator('.hand[data-side="top"] .card')).toHaveCount(0);
    await expect(tool(page, "Undo")).toBeDisabled();
    await expect(tool(page, "Redo")).toBeDisabled();
    await page.evaluate(() => (window.__arena2!.match.undo(), window.__arena2!.match.redo()));
    expect(await tableHash(page)).toBe(hashes[turn.at]);
    expect(new URL(page.url()).search).toBe("?localbot=0");

    // Move by move as it was. Each can be taken back, as far as the beginning of the turn.
    const [move, ...others] = turn.human;
    await page.evaluate((move) => window.__arena2!.act(move as never), move!);
    await tool(page, "Undo").click();
    expect(await tableHash(page)).toBe(hashes[turn.at]);
    await expect(tool(page, "Undo")).toBeDisabled();
    await tool(page, "Redo").click();
    await playTurn(page, others);
    await expect(page.locator(".practice h2")).toHaveText(`Turn 6 against Combo Forest Yesterday, 18:05, ${match.winner === "a" ? "won" : "lost"}`);
    await expect(lines(page).locator("h4")).toHaveText([/^You, this time /, /^The bot/, "You, in the match -20 %"]);
    const did = turn.human_text.map((move) => move.replace(/: ([\w-]+)/, (_, verb: string) => verb.replace(/e?$/, "ed")));
    const would = turn.bot_text.map((move) => move.replace(": ", ""));
    for (const [i, moves] of [did, would, did].entries()) await expect(lines(page).nth(i).locator("li")).toHaveText(moves);

    // The engine alone says the same.
    await judged(page);
    const found = await byEngine(match, turn, turn.human);
    expect((await tries(page))[0]!.decisions).toEqual(numbers(found));
    expect(found[0]!.deals, "a turn in which the two lines part").toBe(16);
    await expect(verdictOf(page)).toHaveText(verdict(found, false));
    await expect(lines(page).first().locator("h4")).toHaveText(`You, this time ${costText(found)}`);
    await expect(page.locator(".practice-verdict")).toContainText("In the match it cost you 20 %.");
    await expect(score(page)).toHaveText(scoreText([{ then: [{ cost: 0.2, missedLethal: false }], now: found }]));

    // It is no match: nothing of it is kept or sent, and nothing is left at work.
    await page.evaluate(() => window.dispatchEvent(new Event("pagehide")));
    await page.waitForTimeout(300);
    expect(await inRecord(page)).toEqual(before);
    expect(sent.filter((request) => request.method() === "POST")).toEqual([]);
    expect(page.workers()).not.toHaveLength(0);
    await button(page, "Choose other turns").click();
    const { right } = lastOf(found, 0);
    await expect(count(page)).toHaveText(`1 turn, 1 played again, ${right ? 1 : 0} as good as the bot’s`);
    await button(page, "Leave the trainer").click();
    await expect(button(page, "Start match")).toBeVisible();
    await expect.poll(() => page.workers().length).toBe(0);
    expect(errors).toEqual([]);
  });

  test("the bot's own line is as good as the bot's, and the same turn once more at once does not count", async ({ page }) => {
    const match = costing(record(played(5)), { 5: { cost: 0.2 } });
    const turn = turnOf(match, 5);
    const errors = await openTrainer(page, [match]);
    await button(page, "Deal a turn").click();
    await playTurn(page, turn.bot);
    await expect(verdictOf(page)).toHaveText("As good as the bot’s turn.", LONG);
    await expect(lines(page).locator("li[data-marked]")).toHaveCount((await lines(page).nth(2).locator("li[data-marked]").count()));
    const said = "1 turn, 1 as good as the bot’s. In the match it cost you 20 %, now 0 %.";
    await expect(score(page)).toHaveText(said);
    await button(page, "Play it again").click();
    await playTurn(page, []);
    await judged(page);
    const [first, second] = await tries(page);
    expect([first!.again, second!.again, second!.key]).toEqual([false, true, first!.key]);
    await expect(score(page)).toHaveText(said);
    await button(page, "Choose other turns").click();
    await expect(count(page)).toHaveText("1 turn, 1 played again, 1 as good as the bot’s");
    // Both are still there to be looked at.
    await button(page, "Practised turn 2").click();
    await expect(lines(page).first()).toContainText("Ended the turn");
    await button(page, "Practised turn 1").click();
    await expect(verdictOf(page)).toHaveText("As good as the bot’s turn.");
    expect(errors).toEqual([]);
  });

  test("the end of the turn can be taken back for as long as it is on the table", async ({ page }) => {
    const match = costing(record(played(5)), { 5: { cost: 0.2 } });
    const errors = await openTrainer(page, [match]);
    await button(page, "Deal a turn").click();
    const endAndUndo = (redo = false) =>
      page.evaluate(async (redo) => {
        const { act, match } = window.__arena2!;
        act({ end_turn: { player: "a" } });
        await new Promise((go) => setTimeout(go, 100));
        match.undo();
        if (redo) match.redo();
      }, redo);
    await endAndUndo();
    await page.waitForTimeout(600);
    await expect(lines(page)).toHaveCount(0);
    expect(await page.evaluate(() => window.__arena2!.match.humanMayAct)).toBe(true);
    await tool(page, "Redo").click();
    await expect(lines(page)).toHaveCount(3);
    // Taken back and made again at once: it is over once, not twice.
    await button(page, "Play it again").click();
    await endAndUndo(true);
    await expect(lines(page)).toHaveCount(3);
    await judged(page);
    expect((await tries(page)).map(({ onTable }) => onTable)).toEqual([false, false]);
    expect(errors).toEqual([]);
  });

  test("a turn that wins the match is over with it, and a missed lethal is said again", async ({ page }) => {
    test.setTimeout(120_000);
    const { match, win } = letSlip();
    const errors = await openTrainer(page, [match]);
    await button(page, "Missed lethal (1)").click();
    await button(page, "Deal a turn").click();
    await playTurn(page, []);
    await expect(verdictOf(page)).toHaveText(/^You missed lethal\./, LONG);
    await expect(page.locator(".practice-verdict")).toContainText("In the match you missed lethal, which cost you 40 %.");
    await expect(lines(page).locator(".missed-lethal")).toHaveCount(2);
    await button(page, "Next turn").click();
    const results = await watchFor(page, ".dialog--result");
    await playTurn(page, win);
    await expect(verdictOf(page)).toHaveText("That wins the match.", LONG);
    expect(await results()).toEqual([]);
    await expect(lines(page).locator(".missed-lethal")).toHaveCount(1);
    expect(errors).toEqual([]);
  });

  test("with its animations it is seen to its end before the table goes, and no turn of the bot is announced", async ({ page }) => {
    const { match, win } = letSlip();
    const errors = await openTable(page, "normal");
    await putAway(page, [match]);
    await page.evaluate(() => window.__arena2!.quickReviews());
    const banners = await watchFor(page, ".banner");
    await button(page, "Practise turns").click();
    await button(page, "Deal a turn").click();
    await playTurn(page, win);
    const busy = await page.evaluate(
      () =>
        new Promise<boolean[]>((go) => {
          const busy: boolean[] = [];
          const look = () => {
            if (document.querySelector(".practice")) return go(busy);
            busy.push(window.__arena2!.playback.state.get().busy);
            requestAnimationFrame(look);
          };
          look();
        }),
    );
    expect([busy[0], busy.at(-1)], "the last move is on its way, and then it is over").toEqual([true, false]);
    await button(page, "Play it again").click();
    await playTurn(page, []);
    await expect(lines(page)).toHaveCount(3);
    expect(await banners()).toEqual(["Play this turn again", "Play this turn again"]);
    expect(errors).toEqual([]);
  });

  test("left in the middle it counts for nothing, and another one comes next", async ({ page }) => {
    const match = costing(record(played(5)), { 4: { cost: 0.2 }, 5: { cost: 0.2 } });
    const errors = await openTrainer(page, [match]);
    await button(page, "Deal a turn").click();
    const [first] = await tries(page);
    const at = Number(first!.key.split(" ")[1]);
    await button(page, "Back to the trainer").click();
    await expect(count(page)).toHaveText("2 turns");
    expect(await tries(page)).toEqual([]);
    await button(page, "Deal a turn").click();
    const other = match.review!.turns.find((turn) => turn.cost > 0 && turn.at !== at)!;
    expect(await tableHash(page)).toBe(positions(match).hashes[other.at]);
    // Out of the settings it is left as well.
    await button(page, "Settings").click();
    await button(page, "Leave this match").click();
    await page.keyboard.press("Escape");
    await expect(button(page, "Deal a turn")).toBeVisible();
    expect(await tries(page)).toEqual([]);
    expect(errors).toEqual([]);
  });

  test("every line can be watched, and played on from, and the way back leads to where it was", async ({ page }) => {
    const match = costing(record(played(5)), { 5: { cost: 0.2 } });
    const turn = turnOf(match, 5);
    const errors = await openTrainer(page, [match]);
    await button(page, "Deal a turn").click();
    const yours = firstMove(turn);
    await playTurn(page, yours);
    await judged(page);
    const lastOf = (steps: LogStep[]) => positions({ ...match, actions: [...match.actions.slice(0, turn.at), ...steps] }).hashes.at(-1);
    for (const [nth, steps, who] of [[0, yours, "You"], [1, turn.bot, "The bot"], [2, turn.human, "You"]] as const) {
      await lines(page).nth(nth).getByRole("button", { name: /^Watch/ }).click();
      await expect(page.getByRole("radio", { name: who })).toHaveAttribute("aria-checked", "true");
      await page.evaluate(() => window.__arena2!.match.pauseWatch());
      await button(page, "To the end").click();
      await expect.poll(() => tableHash(page)).toBe(lastOf(steps));
      expect(new URL(page.url()).searchParams.get("match")).toBeNull();
      await button(page, "Back to the trainer").click();
      await expect(lines(page)).toHaveCount(3);
    }
    await lines(page).nth(1).getByRole("button", { name: /^Watch/ }).click();
    await page.evaluate(() => window.__arena2!.match.pauseWatch());
    await button(page, "Take over").click();
    // Against the bot, which answers now.
    await page.locator(".dial-button").click();
    await page.waitForFunction(() => window.__arena2!.match.humanMayAct, null, LONG);
    await button(page, "Back to the trainer").click();
    await expect(lines(page)).toHaveCount(3);
    expect(await tries(page)).toHaveLength(1);
    expect(errors).toEqual([]);
  });

  test("from the list of the costly turns: one of those that are in it, and the trainer has the same choice", async ({ page }) => {
    const pirates = costing(record(played(5), 1), { 4: { cost: 0.3 }, 5: { cost: 0.3 } });
    const spells = costing(record({ ...played(2, "wgp-rune-test-subject"), winner: "b" }, 2), { 4: { cost: 0.03 }, 5: { cost: 0.04, missed_lethal: true } });
    const errors = await openTable(page);
    await putAway(page, [pirates, spells]);
    await page.evaluate(() => window.__arena2!.quickReviews());
    await openHistory(page);
    await expect(button(page, "Practise these turns")).toHaveCount(0);
    await page.getByRole("tab", { name: "Costly turns" }).click();
    await page.getByLabel("Your deck").selectOption({ label: "Test Subject Rune (1)" });
    await button(page, "Practise these turns").click();
    await expect(page.getByRole("dialog")).toHaveCount(0);
    for (const dealt of [1, 2, 3]) {
      expect((await tries(page)).map(({ key }) => key.startsWith(keyOf(spells)))).toEqual(Array.from({ length: dealt }, () => true));
      await playTurn(page, []);
      await expect(lines(page).first()).toBeVisible();
      if (dealt < 3) await button(page, "Next turn").click();
    }
    await button(page, "Choose other turns").click();
    await expect(page.getByLabel("Your deck")).toHaveValue("Test Subject Rune");
    await button(page, "Missed lethal (1)").click();
    await expect(count(page)).toHaveText(/^1 turn/);
    for (const next of ["Deal a turn", "Next turn"]) {
      await button(page, next).click();
      expect((await tries(page)).at(-1)!.key).toBe(keyOfTurn(spells, turnOf(spells, 5)));
      await playTurn(page, []);
    }
    await button(page, "Choose other turns").click();
    await page.getByRole("radio", { name: "Won" }).click();
    await expect(button(page, "Deal a turn")).toBeDisabled();
    await expect(count(page)).toHaveText("No such match.");
    await button(page, "Leave the trainer").click();
    await openHistory(page, 0).catch(() => {});
    await expect(page.getByLabel("Your deck")).toHaveValue("Test Subject Rune");
    await page.getByRole("radio", { name: "Lost" }).click();
    await expect(page.locator(".costly")).toHaveCount(1);
    await expect(button(page, "Practise this turn")).toBeVisible();
    expect(errors).toEqual([]);
  });

  test("the last turn is still judged while you are at the next one, and what you look at goes first", async ({ page }) => {
    test.setTimeout(180_000);
    const match = costing(record(played(5)), { 4: { cost: 0.2 }, 5: { cost: 0.2 } });
    const errors = await openTrainer(page, [match]);
    // So many deals that the first one cannot be through when the second is played. `asked`: what the workers have to play on.
    await page.evaluate(() => {
      const { turnTrainer } = window.__arena2!;
      turnTrainer.effort = { ...turnTrainer.effort, deals: { first: 192, most: 192 }, ahead: 0 };
      const asked: string[] = [];
      const post = Worker.prototype.postMessage;
      Worker.prototype.postMessage = function (this: Worker, ...message: unknown[]) {
        const { type, planJson, planSeed, world } = message[0] as Record<string, string>;
        if (type === "roundsLookWorld") asked.push(`${planSeed} ${world} ${planJson}`);
        return (post as (...all: unknown[]) => void).apply(this, message);
      };
      Object.assign(window, { asked });
    });
    const asked = () => page.evaluate(() => (window as unknown as { asked: string[] }).asked);
    await button(page, "Deal a turn").click();
    await playTurn(page, []);
    await expect(verdictOf(page)).toHaveText("Working it out…");
    await expect.poll(async () => (await asked()).length, LONG).toBeGreaterThan(20);
    await button(page, "Next turn").click();
    const soFar = (await asked()).length;
    await expect.poll(async () => (await asked()).length, LONG).toBeGreaterThan(soFar + 10);
    expect((await tries(page)).map(({ judged, onTable }) => [judged, onTable])).toEqual([[false, false], [false, true]]);
    await playTurn(page, []);
    await expect(verdictOf(page)).not.toHaveText("Working it out…", LONG);
    expect((await tries(page)).map(({ judged }) => judged)).toEqual([false, true]);
    await judged(page);
    const [first, second] = await tries(page);
    expect([first!.judged, second!.judged]).toEqual([true, true]);
    expect(first!.decisions[0]!.deals).toBe(192);
    // What had been played on by then is not played on once more. Only what was on its way is lost.
    const all = await asked();
    expect(all.length - new Set(all).size).toBeLessThanOrEqual(1);
    expect(errors).toEqual([]);
  });

  test("the bot's line is played on while you think, and then only yours is missing", async ({ page }) => {
    const match = costing(record(played(5)), { 5: { cost: 0.2 } });
    const errors = await openTrainer(page, [match]);
    await page.evaluate(() => {
      const plans: string[] = [];
      const post = Worker.prototype.postMessage;
      Worker.prototype.postMessage = function (this: Worker, ...message: unknown[]) {
        const { type, planJson } = message[0] as Record<string, string>;
        if (type === "roundsLookWorld") plans.push(planJson!);
        return (post as (...all: unknown[]) => void).apply(this, message);
      };
      Object.assign(window, { plans });
    });
    const plans = () => page.evaluate(() => (window as unknown as { plans: string[] }).plans);
    await button(page, "Deal a turn").click();
    await page.waitForFunction(() => window.__arena2!.turnTrainer.atRest, null, LONG);
    const ahead = await plans();
    expect([ahead.length, new Set(ahead).size]).toEqual([16, 1]);
    await playTurn(page, []);
    await expect(verdictOf(page)).not.toHaveText("Working it out…", LONG);
    const after = (await plans()).slice(16);
    expect([after.length, new Set(after).size, after.includes(ahead[0]!)]).toEqual([16, 1, false]);
    expect((await tries(page))[0]!.decisions).toEqual(numbers(await byEngine(match, turnOf(match, 5), [])));
    expect(errors).toEqual([]);
  });

  test("the reviews wait for as long as the trainer is open", async ({ page }) => {
    test.setTimeout(120_000);
    await page.addInitScript(() => localStorage.setItem("arena2.autoReview", "1"));
    const older = record(played(6, "meta-abyss-aggro", "meta-rune-spell"), 1);
    const match = costing(record(played(5), 2), { 5: { cost: 0.2 } });
    await openTable(page);
    await putAway(page, [older, match]);
    await page.evaluate(() => window.__arena2!.quickReviews(1));
    const reviewing = () => page.evaluate(() => window.__arena2!.review.state.get().working);
    await page.evaluate((id) => window.__arena2!.backlog.add(id), older.session_id);
    await expect.poll(reviewing, LONG).toBe(true);
    await button(page, "Practise turns").click();
    expect(await reviewing(), "at once").toBe(false);
    await button(page, "Deal a turn").click();
    await playTurn(page, []);
    await expect(verdictOf(page)).not.toHaveText("Working it out…", LONG);
    await page.waitForTimeout(500);
    expect(await reviewing(), "nor when everything is judged").toBe(false);
    await button(page, "Leave the trainer").or(button(page, "Choose other turns")).click();
    await button(page, "Leave the trainer").click();
    await expect.poll(reviewing, LONG).toBe(true);
  });

  test("a turn that cannot be judged does not stop the others", async ({ page }) => {
    const match = costing(record(played(5)), { 4: { cost: 0.2 }, 5: { cost: 0.2 } });
    await openTrainer(page, [match]);
    await page.evaluate(() => {
      const { turnTrainer } = window.__arena2!;
      Object.assign(window, { quick: turnTrainer.effort });
      turnTrainer.effort = { ...turnTrainer.effort, spec: "h0:nonsense=1" };
    });
    await button(page, "Deal a turn").click();
    await playTurn(page, []);
    await expect(verdictOf(page)).toHaveText("This turn could not be judged.", LONG);
    await expect(lines(page)).toHaveCount(3);
    await page.evaluate(() => (window.__arena2!.turnTrainer.effort = (window as unknown as { quick: typeof window.__arena2.turnTrainer.effort }).quick));
    await button(page, "Next turn").click();
    await playTurn(page, []);
    await expect(verdictOf(page)).toHaveText(/^(That costs|As good|Better)/, LONG);
    await expect(score(page)).toHaveText(/^1 turn, /);
    // Nothing is known of the first, so it waits for another time.
    await button(page, "Choose other turns").click();
    await expect(count(page)).toHaveText(/^2 turns, 1 played again/);
  });

  test("Enter goes on, and what went wrong is remembered for the next time", async ({ page }) => {
    const match = costing(record(played(5)), { 3: { cost: 0.1 }, 4: { cost: 0.2 }, 5: { cost: 0.2 } });
    await openTrainer(page, [match]);
    await expect(count(page)).toHaveText("3 turns");
    await page.keyboard.press("Enter");
    await playTurn(page, []);
    await expect(lines(page)).toHaveCount(3);
    await page.keyboard.press("Enter");
    await expect.poll(async () => (await tries(page)).length).toBe(2);
    await playTurn(page, []);
    await judged(page);
    const kept = () => page.evaluate(() => JSON.parse(localStorage.getItem("arena2.turns")!) as Record<string, { at: number; loss: number; right: boolean }>);
    const all = await tries(page);
    expect(Object.fromEntries(Object.entries(await kept()).map(([key, { loss, right }]) => [key, [loss, right]]))).toEqual(
      Object.fromEntries(all.map(({ key, decisions }) => [key, [lastOf(decisions, 0).loss, lastOf(decisions, 0).right]])),
    );
    await page.reload();
    await page.waitForFunction(() => window.__arena2 != null);
    await button(page, "Practise turns").click();
    await expect(count(page)).toHaveText(/^3 turns, 2 played again/);
    // First the one that has not been played again.
    await button(page, "Deal a turn").click();
    expect(all.map(({ key }) => key)).not.toContain((await tries(page))[0]!.key);
  });
});

test("what luck has dealt in your turn is another decision, dealt by itself, and with lines of its own beside the whole turn", async ({ page }) => {
  test.setTimeout(240_000);
  // A turn in which something is drawn or hit at random, and what is then played has its price as well.
  const afterLuck = (decisions: Decision[]) => decisions.filter(({ after, cost }) => after !== null && Math.abs(cost) >= 0.02);
  let found: { match: GameCapture; turn: ReviewedTurn; decisions: Decision[] } | undefined;
  for (const seed of LUCKY) {
    const match = costing(record(played(seed, "wgp-rune-test-subject")), {});
    for (const turn of match.review!.turns.filter(({ human }) => human.length > 2)) {
      const decisions = await byEngine(match, turn, turn.human);
      if (afterLuck(decisions).length > 0) found = { match, turn, decisions };
      if (found) break;
    }
    if (found) break;
  }
  const { match, turn, decisions } = found!;
  // The review has found the same decisions, at prices of its own.
  const judgedThen = decisions.map((d, i): TurnReview => {
    const game = gameAt(match, d.startAt);
    const lines = compareDecision(lineOfPlay(game, d.hisSteps), lineOfPlay(game, d.botActions), { you: d.hisLuck, better: d.botLuck });
    game.free();
    return { ...d, ...lines, missedLethal: false, cost: i ? 0.1 : 0.2 };
  });
  const { turns } = reviewRecord(null, judgedThen);
  const whole = { ...match, review: { ...match.review!, turns: match.review!.turns.flatMap((t) => (t === turn ? turns : [t])) } };
  const errors = await openTrainer(page, [whole]);
  await expect(count(page)).toHaveText(`${turns.length} turns`);

  for (const nth of turns.keys()) {
    await button(page, nth ? "Next turn" : "Deal a turn").click();
    const { key } = (await tries(page)).at(-1)!;
    const dealt = turns.findIndex((t) => keyOfTurn(match, t) === key);
    const { at } = turns[dealt]!;
    const rest = match.actions.slice(at, turn.at + turn.human.length);
    expect(await tableHash(page)).toBe(positions(match).hashes[at]);
    await playTurn(page, rest);
    await judged(page);
    // From here to the end of the turn, in the match and now.
    const now = await byEngine(match, turns[dealt]!, rest);
    expect((await tries(page)).at(-1)!.decisions).toEqual(numbers(now));
    await expect(verdictOf(page)).toHaveText(verdict(now, false));
    const [first] = (await lines(page).first().locator("h4").allTextContents()) as [string];
    expect(first.trim()).toBe(`You, this time ${costText(now)}`);
    await expect(page.locator(".practice-verdict")).toContainText(`In the match it cost you ${(dealt ? 10 : 20) + 10 * (turns.length - 1 - dealt)} %.`);
    const after = page.locator(".practice h2 small");
    if (dealt) await expect(after).toHaveText(/^after \S.*, .*, \d\d:\d\d, (won|lost)$/);
    else await expect(after).not.toContainText("after");

    const later = afterLuck(now);
    await expect(page.locator(".practice-lines h3")).toHaveCount(later.length);
    await expect(lines(page)).toHaveCount(3 + 2 * later.length);
    if (dealt) continue;
    await expect(lines(page).nth(3).locator("h4")).toHaveText(`You, this time ${costText([later[0]!])}`);
    await expect(lines(page).first().locator(".move-luck")).toHaveCount(1);
    // Watched from where luck has spoken this time.
    await lines(page).nth(4).getByRole("button", { name: /^Watch/ }).click();
    await page.evaluate(() => window.__arena2!.match.pauseWatch());
    await page.evaluate((at) => window.__arena2!.match.goTo(at), later[0]!.startAt);
    expect(await tableHash(page)).toBe(positions(match).hashes[later[0]!.startAt]);
    await button(page, "Back to the trainer").click();
    await expect(lines(page).first()).toBeVisible();
  }
  expect(errors).toEqual([]);
});

test("a turn that the rules of today do not reach any more is not dealt", async ({ page }) => {
  const errors = await openTable(page);
  const file = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "match-under-old-rules.json");
  const old = record({ ...(JSON.parse(readFileSync(file, "utf8")) as GameCapture), final: true, review: undefined }, 1);
  const { review } = reviewed(old, () => ({}), "as_recorded");
  const turn = review!.turns.at(-1)!;
  const match = { ...old, review: { ...review!, turns: review!.turns.map((t) => ({ ...t, cost: t === turn ? 0.2 : 0 })) } };
  const nonsense: LogStep = { attack: { player: "a", attacker_slot: 4, target: "leader" } };
  const broken = { ...match, session_id: "session002", actions: match.actions.map((step, i) => (i === turn.at - 1 ? nonsense : step)) };
  await putAway(page, [broken]);
  await page.evaluate(() => window.__arena2!.quickReviews());
  await button(page, "Practise turns").click();
  await button(page, "Deal a turn").click();
  await expect(page.locator(".toast")).toHaveText("There is no turn here that can be played.");
  await expect(button(page, "Deal a turn")).toBeVisible();
  // By the rules of its time another one is played as it was.
  await putAway(page, [match]);
  await button(page, "Leave the trainer").click();
  await button(page, "Practise turns").click();
  await expect(count(page)).toHaveText("2 turns");
  for (let n = 0; n < 4; n++) {
    await button(page, n ? "Next turn" : "Deal a turn").click();
    expect((await tries(page)).at(-1)!.key).toBe(keyOfTurn(match, turn));
    expect(await tableHash(page)).toBe(positions(match, "as_recorded").hashes[turn.at]);
    await playTurn(page, []);
    await expect(lines(page)).toHaveCount(3);
  }
  // And judged by them.
  await judged(page);
  const found = numbers(await byEngine(match, turn, [], "as_recorded"));
  for (const { decisions } of await tries(page)) expect(decisions).toEqual(found);
  expect(errors).toEqual([]);
});

test("who has not played yet reads that, and cannot be dealt a turn", async ({ page }) => {
  const errors = await openTrainer(page, []);
  await expect(count(page)).toHaveText("You have not played against the bot on this device yet.");
  await expect(button(page, "Deal a turn")).toBeDisabled();
  expect(errors).toEqual([]);
});

test("nothing to practise: it says why, and waits for what the other devices have", async ({ page }) => {
  const match = costing(record(played(5)), { 5: { cost: 0.2 } });
  await server(page, [match]);
  const errors = await openTable(page);
  await page.evaluate(() => window.__arena2!.quickReviews());
  await button(page, "Practise turns").click();
  await expect(count(page)).toHaveText("1 turn");
  await button(page, "Leave the trainer").click();
  // Another patch has come since.
  await page.evaluate(() => {
    const { history } = window.__arena2!;
    const { filter } = history.state.get();
    history.state.set({ filter: { ...filter, patch: { ...filter.patch!, day: "2030-01-01" } } });
  });
  await button(page, "Practise turns").click();
  await expect(count(page)).toHaveText("No match on this patch yet. The earlier ones are in the list above.");
  await expect(button(page, "Deal a turn")).toBeDisabled();
  expect(errors).toEqual([]);
});

/** Runs in the page: what of the trainer is cut off, or lies over something else. */
function faults(selector: string): string[] {
  const name = (el: Element) => `${el.className} ${el.textContent?.trim().slice(0, 24)}`;
  const all = [...document.querySelectorAll<HTMLElement>(selector)].filter((el) => el.checkVisibility());
  const out: string[] = [];
  const box = (el: Element) => el.getBoundingClientRect();
  for (const [i, el] of all.entries()) {
    const scrolled = el.closest(".practice-lines");
    const { left, right, top, bottom } = box(el);
    if (left < -1 || right > innerWidth + 1 || (!scrolled && (top < -1 || bottom > innerHeight + 1))) out.push(`${name(el)} is cut off`);
    if (el.scrollWidth > el.clientWidth + 1 && !el.matches("select") && getComputedStyle(el).textOverflow !== "ellipsis") out.push(`${name(el)}: the text does not fit`);
    for (const other of all.slice(i + 1)) {
      if (el.contains(other) || other.contains(el) || !!scrolled !== !!other.closest(".practice-lines")) continue;
      const [a, b] = [box(el), box(other)];
      if (Math.min(a.right, b.right) - Math.max(a.left, b.left) > 1 && Math.min(a.bottom, b.bottom) - Math.max(a.top, b.top) > 3) out.push(`${name(el)} lies over ${name(other)}`);
    }
  }
  for (const el of document.querySelectorAll(".practice button:not(.trainer-past button)")) if (box(el).height < 30) out.push(`${name(el)} is too low for a finger`);
  for (const line of document.querySelectorAll(".practice-line")) {
    if (box(line.lastElementChild!).top < box(line.querySelector("h4")!).bottom - 1) out.push(`${name(line)}: the moves are not below the heading`);
  }
  const list = document.querySelector(".practice-lines");
  if (!list) return out;
  if (list.scrollWidth > list.clientWidth + 1 || list.clientHeight < innerHeight * 0.35) out.push("the lines have no room");
  list.scrollTop = list.scrollHeight;
  if (box(list.lastElementChild!).bottom > box(list).bottom + 1) out.push("the last line is out of reach");
  list.scrollTop = 0;
  if (box(document.querySelector(".trainer-sitting p")!).height > 60) out.push("the score is squeezed");
  return out;
}

test("everything has its place on every screen", async ({ page }) => {
  test.setTimeout(180_000);
  const long = costing(record(played(5, "s11-portal-puppet-artifact", "s11bot-portal-extinction")), { 5: { cost: 0.2, missed_lethal: true }, 6: { cost: 0.2, missed_lethal: true } });
  const other = record({ ...played(2), patch: "2026-10-28", created: "2026-11-02T10:00:00.000Z" }, 2);
  await openTrainer(page, [long, other]);
  await expect(count(page)).toHaveText("2 turns");
  const onAll = async (what: string, look: () => Promise<string[]>) => {
    for (const [width, height] of SCREENS) {
      await page.setViewportSize({ width, height });
      await page.waitForTimeout(30);
      expect(await look(), `${what}, ${width} × ${height}`).toEqual([]);
    }
  };
  const within = (selector: string) => () => page.evaluate(faults, selector);
  await onAll("the choice", within(".trainer-head > *, .practice-choice > p, .practice-choice select, .practice-choice .segmented, .history-lethals, .practice-choice > button"));
  await button(page, "Deal a turn").click();
  await onAll("the table", () => page.evaluate(layoutFaults));
  const { at } = await page.evaluate(() => ({ at: window.__arena2!.turnTrainer.state.get().tries[0]!.turn.row.startAt }));
  await playTurn(page, firstMove(long.review!.turns.find((turn) => turn.at === at)!));
  await judged(page);
  // As after a long sitting.
  await page.evaluate(() => {
    const { state } = window.__arena2!.turnTrainer;
    const [one] = state.get().tries;
    state.set({ tries: Array.from({ length: 14 }, () => one!), at: 13 });
  });
  const parts = ".trainer-head > *, .practice-verdict > p, .practice-line, .practice-line > *, .trainer-sitting p, .trainer-past, .practice-go > button";
  await onAll("the verdict", within(parts));
  await button(page, "Play it again").click();
  await playTurn(page, []);
  await expect(lines(page).first()).toContainText("Ended the turn");
  await onAll("a turn without a move", within(parts));
  await button(page, "Choose other turns").click();
  await button(page, "Leave the trainer").click();
  await onAll("the start screen", within(".setup > .segmented, .setup-start, .setup-train > button, .setup-first, .setup-seed, .setup-deck, .setup-cards, .menu button"));
});

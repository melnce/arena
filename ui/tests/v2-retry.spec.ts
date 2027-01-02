/** A match that is over is taken back and played on: how it ended stays, and a retry that goes on is a match of its own. */
import { expect, test, type Page } from "@playwright/test";
import type { CaptureReview, GameCapture, ReviewedTurn } from "../src/captures.ts";
import { actionPlayer } from "../src/legal.ts";
import type { LogStep, NeutralAction } from "../src/types.ts";
import { itsOwn, ofBoth } from "../v2/src/model/retry.ts";
import { openTable, playOut, SCREENS, startMatch, takeBack } from "./v2-helpers.ts";
import { inRecord, lookAway, openHistory, played, putAway, record, retried, reviewed } from "./v2-records.ts";

test.use({ timezoneId: "Europe/Zurich" });

const result = (page: Page) => page.locator(".dialog--result");
const reason = (page: Page) => result(page).locator(".dialog-body > p").first();
const undoTheEnd = (page: Page) => result(page).getByRole("button", { name: "Undo" }).click();
const endTurn = (page: Page) => page.locator(".dial-button").click();
const score = (page: Page) => page.locator(".history-head p");
/** What the match history says of each match: how it ended, how long it was, and what it cost. */
const told = (page: Page) =>
  page.locator(".past").evaluateAll((all) => all.map((line) => [...line.querySelectorAll(".past-ending, .past-facts > span")].map((el) => el.textContent)));

const DECKS = { deckA: "meta-abyss-aggro", deckB: "meta-rune-spell", mode: "vs-bot" } as const;

const onTable = (page: Page) => page.evaluate(() => window.__arena2!.match.onTable!);
const steps = (page: Page) => page.evaluate(() => window.__arena2!.actions());

/** All there is in the record, in the order in which it was begun. */
async function kept(page: Page, count: number): Promise<GameCapture[]> {
  await expect.poll(async () => (await inRecord(page)).length).toBe(count);
  return (await inRecord(page)).map(({ capture }) => capture).sort((a, b) => a.created.localeCompare(b.created));
}

/** Until your turn with this number begins you make the moves of this log, or those of the quick bot. */
const playTo = (page: Page, turn: number, like: LogStep[] = []) =>
  page.evaluate(
    async ([turn, like]) => {
      const { match, act, botAction, actions, full } = window.__arena2!;
      while (!match.humanMayAct || full()!.turn < turn) {
        const at = actions().length;
        if (match.humanMayAct) act((like[at] as NeutralAction) ?? botAction("h0", String(at)));
        else await new Promise((go) => setTimeout(go, 5));
      }
    },
    [turn, like] as const,
  );

test("how a match ended stays in the record, and what is played after that is a match of its own once it goes on", async ({ page }) => {
  test.setTimeout(240_000);
  const errors = await openTable(page);
  await startMatch(page, { ...DECKS, seed: "15" });
  await playOut(page, "random");
  const [lost] = (await kept(page, 1)) as [GameCapture];
  expect(lost).toMatchObject({ final: true, winner: "b", session_id: (await onTable(page)).id });
  expect(lost).not.toHaveProperty("retry");

  // Taken back it is only looked back on.
  await undoTheEnd(page);
  await takeBack(page, 6);
  expect(await onTable(page)).toEqual({ id: null, over: false });
  await lookAway(page);

  // From turn 4 on there is a better way.
  const from = await takeBack(page, 4);
  await playOut(page);
  await expect(page.getByRole("dialog", { name: "You win" })).toBeVisible();
  await expect(reason(page)).toHaveText("Lethal, retry from turn 4");
  await expect(page.locator(".result-review")).toHaveText("");
  const [still, won] = (await kept(page, 2)) as [GameCapture, GameCapture];
  expect(still, "the match itself is as it was").toEqual(lost);
  expect(won).toMatchObject({ final: true, winner: "a", game_id: lost.game_id, retry: { of: lost.session_id, from } });
  expect(won.session_id).not.toBe(lost.session_id);
  expect(won.actions).toEqual(await steps(page));
  expect(won.actions.slice(0, from)).toEqual(lost.actions.slice(0, from));
  expect(won.actions[from]).not.toEqual(lost.actions[from]);
  // What was noted of moves that have been taken back is gone with them.
  const bots = won.actions.flatMap((step, ply) => (actionPlayer(step as NeutralAction) === "b" ? [ply] : []));
  expect(won.bot_meta.map(({ ply }) => ply)).toEqual(bots);

  // A retry that is over stays like any other match. Won within the same turn, the next one is kept too.
  await undoTheEnd(page);
  const last = await takeBack(page, 6);
  await page.evaluate(() => {
    const { act, legal } = window.__arena2!;
    act(legal().find((action) => "attack" in action && action.attack.target === "leader"));
  });
  await playOut(page);
  const quick = (await kept(page, 3))[2]!;
  expect(quick).toMatchObject({ final: true, winner: "a", retry: { of: won.session_id, from: last } });

  // What is played from here on has most in common with the first of them.
  await undoTheEnd(page);
  await takeBack(page, 4);
  await playTo(page, 5, lost.actions);
  expect(await onTable(page), "the same moves once more are not another way").toEqual({ id: null, over: false });
  const parting = (await steps(page)).length;
  await endTurn(page);
  await playTo(page, 6);
  const { id, retry } = await onTable(page);
  expect(retry).toEqual({ of: lost.session_id, from: parting });

  // Whoever leaves now has left a match.
  await page.evaluate(() => window.__arena2!.match.leave());
  const all = await kept(page, 4);
  expect(all.slice(0, 3)).toEqual([lost, won, quick]);
  expect(all[3]).toMatchObject({ session_id: id, final: false, winner: null, retry });
  await openHistory(page, 4);
  expect(await told(page)).toEqual([
    ["Leftretry", "Turn 5 only", "Quick"],
    ["Wonretry", "Turn 6 only", "Quick"],
    ["Wonretry", "Turn 4 to 6", "Quick"],
    ["Lost", "6 turns, you first", "Quick"],
  ]);
  await expect(score(page)).toHaveText("You won 0 of 1, 0 %");
  expect(errors).toEqual([]);
});

test("a retry that is lost at once is only tried out, and the result says so on every screen", async ({ page }) => {
  test.setTimeout(120_000);
  const errors = await openTable(page);
  await startMatch(page, { ...DECKS, seed: "15" });
  await playOut(page, "random");
  const [lost] = (await kept(page, 1)) as [GameCapture];
  await undoTheEnd(page);
  const from = await takeBack(page, 6);
  await endTurn(page);
  await playOut(page);
  expect(await onTable(page)).toEqual({ id: null, over: true, retry: { of: lost.session_id, from } });
  await expect(reason(page)).toHaveText("Lethal, retry from turn 6");
  const note = page.locator(".result-review");
  await expect(note).toHaveText("This retry is too short for the match history.");
  for (const [width, height] of SCREENS) {
    await page.setViewportSize({ width, height });
    for (const text of [reason(page), note]) await expect(text, `${width}x${height}`).toBeInViewport({ ratio: 1 });
    const overflow = await result(page).locator(".dialog-body").evaluate((el) => el.scrollHeight - el.clientHeight);
    expect(overflow, `${width}x${height}`).toBeLessThan(2);
  }

  // Neither now nor with the next match does it go into the record.
  await lookAway(page);
  await page.getByRole("button", { name: "Rematch" }).click();
  await expect(result(page)).toHaveCount(0);
  await playTo(page, 2);
  await lookAway(page);
  const [still, next] = await kept(page, 2);
  expect(still).toEqual(lost);
  expect(next).toMatchObject({ final: false });
  expect(next).not.toHaveProperty("retry");
  expect(errors).toEqual([]);
});

test("the history says from which turn on it is a retry, and counts only once what is in both matches", async ({ page }) => {
  await page.clock.setFixedTime("2026-12-29T12:00:00.000Z");
  const errors = await openTable(page);
  const costs = (by: Record<number, number>) => (turn: number) => ({ cost: by[turn] ?? 0 });
  const match = record({ ...played(5), winner: "b", created: "2026-12-29T09:00:00.000Z" }, 1);
  const again = { ...retried(match, 5, 2), created: "2026-12-29T09:20:00.000Z" };
  const atLast = { ...match, winner: "a" as const, created: "2026-12-29T09:40:00.000Z", session_id: "session003", retry: { of: "session001", from: 88 } };
  await putAway(page, [reviewed(match, costs({ 3: 0.2, 5: 0.3 })), reviewed(again, costs({ 3: 0.2, 5: 0.1, 6: 0.15 })), atLast]);
  await openHistory(page, 3);
  expect(await told(page)).toEqual([
    ["Wonretry", "Turn 8 only", "Quick"],
    ["Lostretry", "Turn 5 to 8", "Turn 6: -15 %"],
    ["Lost", "8 turns, you first", "Turn 5: -30 %"],
  ]);
  await expect(score(page)).toHaveText("You won 0 of 1, 0 %");

  await page.getByRole("tab", { name: "Costly turns" }).click();
  const turns = await page.locator(".costly").evaluateAll((all) => all.map((row) => [...row.querySelectorAll(".costly-loss, .costly-where b, .costly-when")].map((el) => el.textContent)));
  expect(turns).toEqual([
    ["-30 %", "Turn 5", "Today, 10:00, lost"],
    ["-20 %", "Turn 3", "Today, 10:00, lost"],
    ["-15 %", "Turn 6", "Today, 10:20, retry lost"],
    ["-10 %", "Turn 5", "Today, 10:20, retry lost"],
  ]);
  expect(errors).toEqual([]);
});

test("what of a review belongs to the retry, and what to both matches", () => {
  const decision = (turn: number, at: number, length: number, more: Partial<ReviewedTurn> = {}) =>
    ({ turn, at, human: Array.from({ length }, () => ({ confirm: { player: "a" } })), human_luck: null, ...more }) as ReviewedTurn;
  // Turn 4 ends with step 25. In turn 5 step 32 was luck, and with 36 it ends.
  const turns = [decision(4, 20, 5), decision(5, 30, 6, { human_luck: 2 }), decision(5, 33, 3, { after: 32 })];
  const review = { mulligan: { at: 1, cost: 0, human: [], bot: [] }, turns } as Partial<CaptureReview> as CaptureReview;
  const parted = (from: number) => {
    const [own, both] = [itsOwn, ofBoth].map((part) => part(review, { of: "", from }));
    return { own: own!.turns.map(({ at }) => at), both: both!.turns.map(({ at }) => at), hand: [own!.mulligan != null, both!.mulligan != null] };
  };
  expect(parted(20), "with the first move of a turn").toEqual({ own: [20, 30, 33], both: [], hand: [false, true] });
  expect(parted(25), "only its end came at another time").toEqual({ own: [20, 30, 33], both: [], hand: [false, true] });
  expect(parted(32), "other luck").toEqual({ own: [30, 33], both: [20], hand: [false, true] });
  expect(parted(34), "after the luck: what led to it was the same, but not how the turn went on").toEqual({ own: [33], both: [20], hand: [false, true] });
  expect(parted(37), "only the bot played in another way").toEqual({ own: [], both: [20, 30, 33], hand: [false, true] });
  expect(parted(1), "from the opening hand on").toEqual({ own: [20, 30, 33], both: [], hand: [true, false] });
});

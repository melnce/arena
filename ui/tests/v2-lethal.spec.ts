/** A win that was there and was not taken: what counts as one, and that it is said wherever a review is read. */
import { expect, test, type Page } from "@playwright/test";
import type { Game } from "../pkg/arena_wasm.js";
import type { CaptureReview, GameCapture } from "../src/captures.ts";
import { humanTurnsFromLog, makeGameFromLog, missedLethals, missesLethal } from "../src/review-driver.ts";
import type { LogStep, NeutralAction } from "../src/types.ts";
import { costlyRows, costlyTurns, decisionsOf, reviewRecord, reviewTable, type TurnReview } from "../v2/src/model/review.ts";
import { openTable } from "./v2-helpers.ts";
import { inRecord, openHistory, played, putAway, record, reviewed, server } from "./v2-records.ts";

const button = (page: Page, name: string) => page.getByRole("button", { name, exact: true });
const keyOf = ({ game_id, session_id }: GameCapture) => `${game_id}-${session_id}`;
const missedIn = ({ turns }: CaptureReview) => turns.filter((t) => t.missed_lethal).map(({ turn }) => turn);

/** A match you won, only that you ended the turn in which you did instead of playing it. Then the quick bot goes on for both. */
function letSlip(seed: number, n = 1): { match: GameCapture; turn: number } {
  const match = record(played(seed, "meta-abyss-aggro", "meta-rune-spell"), n);
  expect(match.winner).toBe("a");
  const log = [match.seed, JSON.stringify(match.deckA), JSON.stringify(match.deckB), "a"] as const;
  const { startAt, turn } = humanTurnsFromLog(...log, match.actions, "a").at(-1)!;
  const actions: LogStep[] = [...match.actions.slice(0, startAt), { end_turn: { player: "a" } }];
  const game = makeGameFromLog(...log, actions);
  while (game.phase() !== "terminal") {
    const action = JSON.parse(game.botAction("h0", String(5000 + actions.length - startAt - 1))) as NeutralAction;
    game.apply(JSON.stringify(action));
    actions.push(action);
  }
  const winner = game.winner() as "a" | "b";
  game.free();
  return { match: { ...match, actions, winner }, turn };
}

/** With a review from before 30 December 2026: nothing cost anything, by the word of the bot of that time. */
function reviewedBefore(match: GameCapture): GameCapture {
  const { review, ...rest } = reviewed(match, () => ({}));
  return { ...rest, review: { ...review!, turns: review!.turns.map(({ missed_lethal: _, ...turn }) => turn) } };
}

test("it was certain, and the turn went by without a win", () => {
  /** `win` wins, `maybe` does with even luck, `drain` at the end of the turn, `blunder` loses. With odd luck there is no `lucky` move. */
  const table = (luck = 2, winner: string | null = null, drains = false): Game =>
    ({
      clone: () => table(luck, winner, drains),
      reseed: (seed: string) => void (luck = Number(seed)),
      apply: (json: string) => {
        const [move] = Object.keys(JSON.parse(json));
        if (winner || (move === "lucky" && luck % 2)) throw new Error("illegal");
        if (move === "win" || (move === "maybe" && luck % 2 === 0) || (move === "end_turn" && drains)) winner = "a";
        if (move === "blunder") winner = "b";
        drains ||= move === "drain";
        return "[]";
      },
      phase: () => (winner ? "terminal" : "main"),
      winner: () => winner,
      free: () => {},
    }) as unknown as Game;
  const misses = (his: string, bots: string) => {
    const [you, bot] = [his, bots].map((line) => line.split(" ").filter(Boolean).map((move) => ({ [move]: {} }) as unknown as LogStep));
    return missesLethal(table(), you!, bot!, "a");
  };
  expect(misses("", "win")).toBe(true);
  expect(misses("trade", "trade win")).toBe(true);
  expect(misses("trade", "trade")).toBe(false);
  // He won in another way, or by luck. That is good enough.
  expect(misses("trade win", "win")).toBe(false);
  expect(misses("maybe", "win")).toBe(false);
  // Lost at once is no win, neither for him nor for the bot.
  expect(misses("blunder", "win")).toBe(true);
  expect(misses("trade", "blunder")).toBe(false);
  // The bot's line needed luck, for the win itself or for a move on the way.
  expect(misses("trade", "maybe")).toBe(false);
  expect(misses("trade", "lucky win")).toBe(false);
  // Damage at the end of the turn is in time.
  expect(misses("trade", "drain")).toBe(true);
  expect(misses("drain", "win")).toBe(false);
});

test("the review names it first, and marks it whatever it cost", () => {
  const turn = (turn: number, cost: number, more: Partial<TurnReview> = {}): TurnReview => ({
    turn, startAt: 10 * turn, after: null, same: false, cost, error: 0.01, deals: 64, missedLethal: false,
    you: [], better: [], hisSteps: [], botActions: [], hisLuck: null, botLuck: null, ...more,
  });
  const lethal = { missedLethal: true };
  const read = (turns: TurnReview[], all = true) => reviewTable(null, turns, all).heading.replaceAll("\u00a0", " ");
  expect(read([turn(5, 0), turn(6, 0, lethal), turn(7, 0)])).toBe("You missed lethal in turn 6. No other costly decision");
  expect(read([turn(6, 0.01, lethal)], false)).toBe("You missed lethal in turn 6. No other costly decision so far");
  expect(read([turn(6, 0.46, lethal)])).toBe("You missed lethal in turn 6. Your most expensive decision: turn 6 (-46 %)");

  const long = [
    turn(4, 0.12),
    turn(6, 0),
    turn(6, 0, { ...lethal, startAt: 62, after: 61 }), // after luck: it has a row of its own for this
    turn(6, 0, { startAt: 64, after: 63 }),
    turn(7, 0.3, lethal),
    turn(7, 0.02, { ...lethal, startAt: 72, after: 71 }),
    turn(8, 0, lethal),
    turn(9, -0.05),
  ];
  expect(read(long)).toBe(
    "You missed lethal in turns 6, 7 and 8. Your most expensive decisions: turn 4 (-12 %), turn 7 (-30 %), turn 7 after luck (-2 %)",
  );
  const { rows } = reviewTable(null, long, true);
  expect(rows.map(({ startAt, cost, note }) => [startAt, cost, note])).toEqual([
    [40, "-12 %", undefined],
    [60, "even", undefined],
    [62, "even", "missed lethal"],
    [70, "-30 %", "missed lethal"],
    [72, "-2 %", "missed lethal"],
    [80, "even", "missed lethal"],
    [90, "+5 %", "better than the bot"],
  ]);

  // The game record holds it, and the lists that are made from it say it first.
  const review = { policy: "h0", created: "", total: 5, ...reviewRecord(null, long) };
  expect(decisionsOf(review).map((d) => d.missedLethal)).toEqual(long.map((d) => d.missedLethal));
  expect([...costlyTurns(review)]).toEqual([[6, "missed lethal"], [7, "missed lethal"], [8, "missed lethal"], [4, "-12 %"]]);
  expect(costlyRows(review).map(({ startAt }) => startAt)).toEqual([40, 62, 70, 72, 80]);
});

test.describe("on a tablet", () => {
  test.use({ viewport: { width: 1180, height: 820 }, hasTouch: true, timezoneId: "Europe/Zurich" });

  test("you ended the turn and won later: the review says what you missed, and so does the match history", async ({ page }) => {
    test.setTimeout(120_000);
    const errors = await openTable(page);
    const { match, turn } = letSlip(2);
    expect(match.winner).toBe("a");
    await putAway(page, [match]);
    await page.evaluate(() => window.__arena2!.quickReviews());
    await openHistory(page, 1);
    await page.locator(".past").click();
    await button(page, "Review my turns").click();
    await page.waitForFunction(() => window.__arena2!.review.whole, null, { timeout: 90_000 });
    const marked = page.locator(".review tbody tr", { has: page.locator(".missed-lethal") });
    await expect(marked).toHaveCount(1);
    await expect(marked.locator("td").first()).toHaveText(`Turn ${turn}`);
    await expect(page.locator(".review h2")).toHaveText(new RegExp(`^You missed lethal in turn\\s${turn}\\. `));

    await button(page, "Close").click();
    await expect(page.locator(".turns").getByRole("button", { name: `Your turn ${turn}, missed lethal` })).toBeVisible();
    const { total } = (await page.evaluate(() => window.__arena2!.review.state.get().turns))!;
    const kept = async () => (await inRecord(page))[0]!.capture.review?.turns ?? [];
    await expect.poll(async () => new Set((await kept()).map((t) => t.turn)).size).toBe(total);
    for (const { turn: n, missed_lethal } of await kept()) expect(missed_lethal, `turn ${n}`).toBe(n === turn);
    await button(page, "Match history").click();
    await expect(page.locator(".past-costly")).toHaveText(`Turn ${turn}: missed lethal`);
    expect(errors).toEqual([]);
  });

  test("a review from before says it too, once it has been looked for", async ({ page }) => {
    const errors = await openTable(page);
    const [won, lost] = [letSlip(2, 1), letSlip(6, 2)];
    expect([won.match.winner, lost.match.winner]).toEqual(["a", "b"]);
    // In the third there was nothing to miss.
    const old = [won.match, lost.match, record(played(5, "meta-abyss-aggro", "meta-rune-spell"), 3)].map(reviewedBefore);
    const alone = old.map(({ seed, deckA, deckB, actions, review }) => {
      const log = { seed, deckA: JSON.stringify(deckA), deckB: JSON.stringify(deckB), first: "a", actions, human: "a" } as const;
      return review!.turns.filter((_, i) => missedLethals(log, review!.turns)[i]).map(({ turn }) => turn);
    });
    expect(alone).toEqual([[won.turn], [lost.turn], []]);

    const requests = await server(page, []);
    await page.reload();
    await page.waitForFunction(() => window.__arena2 != null);
    await putAway(page, old);
    await openHistory(page, 3);
    const notes = page.locator(".past-facts > span:last-child");
    await expect(notes).toHaveText(["Nothing costly", `Turn ${lost.turn}: missed lethal`, `Turn ${won.turn}: missed lethal`]);
    await expect(page.getByRole("button", { name: /^Missed lethal/ })).toHaveCount(0);

    // The record keeps it, and it is no reason to send the matches up again.
    const known = async () => new Map((await inRecord(page)).map((kept) => [keyOf(kept.capture), kept]));
    await expect.poll(async () => [...(await known()).values()].every(({ capture }) => capture.review!.turns.every((t) => t.missed_lethal != null))).toBe(true);
    for (const [i, before] of old.entries()) {
      const { uploaded, capture } = (await known()).get(keyOf(before))!;
      expect(missedIn(capture.review!)).toEqual(alone[i]);
      const as = ({ missed_lethal: _, ...turn }: CaptureReview["turns"][number]) => turn;
      expect([uploaded, { ...capture, review: { ...capture.review!, turns: capture.review!.turns.map(as) } }]).toEqual([true, before]);
    }

    // Of the costly turns these are the only ones here, and they can be looked at alone.
    await page.getByRole("tab", { name: "Costly turns" }).click();
    const rows = page.locator(".costly");
    await expect(rows).toHaveCount(2);
    await expect(rows.locator(".costly-loss")).toHaveText(["even", "even"]);
    await expect(rows.locator(".missed-lethal")).toHaveCount(2);
    await putAway(page, [reviewed(record(played(6), 4), (turn) => ({ cost: turn === 3 ? 0.2 : 0 }))]);
    await button(page, "Close").click();
    await button(page, "Match history").click();
    await expect(rows.locator(".costly-loss")).toHaveText(["-20 %", "even", "even"]);
    const only = page.getByRole("button", { name: /^Missed lethal/ });
    await expect(only).toHaveText("Missed lethal (2)");
    await only.click();
    await expect(rows).toHaveCount(2);
    await expect(page.locator(".history-head p")).toHaveText("2 turns");
    await page.getByRole("radio", { name: "Won" }).click();
    await expect(rows).toHaveCount(1);
    await expect(only).toHaveText("Missed lethal (1)");
    await page.getByLabel("Your deck").selectOption({ label: "Pirate Sword (1)" });
    await page.getByRole("radio", { name: "All" }).click();
    await expect(page.locator(".history-empty")).toHaveText("No missed lethal here.");
    await only.click();
    await expect(rows.locator(".costly-loss")).toHaveText(["-20 %"]);
    await expect(only).toHaveCount(0);

    // The match history has no such switch, whatever was chosen here.
    await page.getByLabel("Your deck").selectOption("");
    await only.click();
    await page.getByRole("tab", { name: "Match history" }).click();
    await expect(page.locator(".past")).toHaveCount(4);
    await expect(only).toHaveCount(0);
    await page.getByRole("tab", { name: "Costly turns" }).click();

    // Seen on the table, the bot's line wins.
    await page.locator(`.costly[data-turn^="${keyOf(won.match)}"]`).getByRole("button", { name: "Watch what the bot would play" }).click();
    await page.getByRole("button", { name: "To the end" }).click();
    expect(await page.evaluate(() => window.__arena2!.full()!.winner)).toBe("a");
    expect(requests.filter((request) => request.method() === "POST")).toEqual([]);
    expect(errors).toEqual([]);
  });

  test("a match with a review from before, opened by its address: it says so on the table and in the review", async ({ page }) => {
    const errors = await openTable(page);
    const { match, turn } = letSlip(2);
    await putAway(page, [reviewedBefore(match)]);
    await page.goto(`/?localbot=0&match=${keyOf(match)}`);
    await expect(page.locator(".turns").getByRole("button", { name: `Your turn ${turn}, missed lethal` })).toBeVisible();
    await button(page, "Review my turns").click();
    await expect(page.locator(".review h2")).toHaveText(new RegExp(`^You missed lethal in turn\\s${turn}\\. No other costly decision$`));
    await expect(page.locator(".review tbody tr", { has: page.locator(".missed-lethal") }).locator("td").nth(1)).toHaveText("even Missed lethal");
    expect(errors).toEqual([]);
  });
});

/** The match history: the list, a match looked through again, another line taken from it, and its review. */
import { readFileSync } from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { expect, test, type Page } from "@playwright/test";
import type { Game } from "../pkg/arena_wasm.js";
import type { GameCapture } from "../src/captures.ts";
import { LATEST } from "../src/patches.ts";
import { humanTurnsFromLog, reviewTurn, type Decision } from "../src/review-driver.ts";
import { QUICK_REVIEW } from "../src/review-spec.ts";
import type { LogStep, PositionLog } from "../src/types.ts";
import { inOrder } from "../v2/src/model/deal.ts";
import { allShown, fillCorners, finger, layoutFaults, openTable, playOut, pointOn, SCREENS, startMatch, tableHash } from "./v2-helpers.ts";
import { inRecord, openHistory, played, positions, putAway, record, reviewed, server } from "./v2-records.ts";

const button = (page: Page, name: string) => page.getByRole("button", { name, exact: true });
const lines = (page: Page) => page.locator(".past");
const turns = (page: Page) => page.locator(".turn");
const at = (page: Page) => page.evaluate(() => window.__arena2?.match.state.get().played.length ?? -1);

/** Reroll in the middle of a turn, and once more as a later one begins. */
function newLuck(_: unknown, log: readonly LogStep[]): string | null {
  const rolled = log.filter((step) => "reseed" in step).length;
  return (rolled === 0 && log.length === 25) || (rolled === 1 && log.length > 40 && "end_turn" in log.at(-1)!) ? "99" : null;
}

/** A match that was left after the opening hands. The bot had sent back all four cards, which it would hardly do again. */
function allSentBack(): GameCapture {
  const match = played(5);
  const theirs: LogStep = { mulligan: { player: "b", swap: [true, true, true, true] } };
  return record({ ...match, actions: [match.actions[0]!, theirs], winner: null, final: false }, 9);
}

test.describe("on a tablet", () => {
  test.use({ viewport: { width: 1180, height: 820 }, hasTouch: true, timezoneId: "Europe/Zurich" });

  test("the list: the latest first, by day, with names for decks that have left the menu, and a score for what is looked for", async ({ page }) => {
    await page.clock.setFixedTime("2026-06-15T12:00:00.000Z");
    const errors = await openTable(page);
    const [won, lost] = [played(1), played(2, "meta-abyss-midrange", "wgp-forest-combo")];
    won.winner = "a";
    lost.winner = "b";
    await putAway(page, [
      record({ ...won, created: "2025-12-31T22:15:00.000Z", policy: "h0:strong" }, 1),
      record({ ...lost, created: "2026-06-14T12:00:00.000Z", policy: "h0:nodes=1,hres=2" }, 2),
      record({ ...lost, created: "2026-06-15T11:00:00.000Z", policy: "h0:nodes=1,plans=2" }, 3),
      record({ ...won, created: "2025-12-31T22:45:00.000Z", actions: won.actions.slice(0, 30), winner: null, final: false }, 4),
      // Of two lists nobody has a name for, one says itself what it was called.
      record({ ...won, created: "2025-12-31T23:30:00.000Z", deckA: { ...won.deckA, "10001110": 1 }, deckAId: "import-My pirates" }, 5),
      record({ ...won, created: "2025-12-30T12:00:00.000Z", deckB: { ...won.deckB, "10001110": 1 } }, 6),
    ]);
    await openHistory(page);
    // Whether a comma follows the weekday is up to the browser.
    const days = ["Today", "Yesterday", /^Thursday,? 1 January$/, /^Wednesday,? 31 December 2025$/, /^Tuesday,? 30 December 2025$/];
    await expect(page.locator(".history-days h3")).toHaveText(days);
    const told = lines(page).evaluateAll((all) =>
      all.map((line) => [...line.querySelectorAll(".past-ending, .past-deck > span")].map((el) => el.textContent)),
    );
    expect(await told).toEqual([
      ["Lost", "Midrange Abyss", "Combo Forest"],
      ["Lost", "Midrange Abyss", "Combo Forest"],
      ["Won", "My pirates", "Combo Forest"],
      ["Left", "Pirate Sword", "Combo Forest"],
      ["Won", "Pirate Sword", "Combo Forest"],
      ["Won", "Pirate Sword", "Forestcraft"],
    ]);
    await expect(page.locator(".history-head p")).toHaveText("You won 3 of 5, 60 %");
    for (const i of [0, 1]) await expect(lines(page).nth(i).locator(".past-facts")).toContainText("Max");
    await expect(lines(page).nth(4).locator(".past-facts")).toHaveText(/^23:15\d+ turns, you firstFull strength$/);

    await page.getByLabel("The bot’s deck").selectOption({ label: "Combo Forest (5)" });
    await page.getByRole("radio", { name: "Won" }).click();
    await expect(page.locator(".history-head p")).toHaveText("You won 2 of 2, 100 %");
    await expect(lines(page)).toHaveCount(2);
    await page.getByLabel("Your deck").selectOption({ label: "Midrange Abyss (2)" });
    await expect(page.locator(".history-days")).toHaveText("No such match.");
    await page.keyboard.press("Escape");
    await expect(page.getByRole("dialog")).toHaveCount(0);
    await expect(button(page, "Start match")).toBeVisible();
    expect(errors).toEqual([]);
  });

  test("the list and its score are those of the latest patch, and earlier matches are there when asked for", async ({ page }) => {
    await page.clock.setFixedTime("2027-01-10T12:00:00.000Z");
    const errors = await openTable(page);
    const [won, lost] = [played(1), played(2, "meta-abyss-midrange", "wgp-forest-combo")];
    won.winner = "a";
    lost.winner = "b";
    // Until the record named the patch, the time did.
    const before = (created: string) => ({ created, patch: undefined });
    const earlier = [
      record({ ...won, ...before("2026-12-26T15:24:00.000Z") }, 1),
      record({ ...lost, ...before("2026-12-24T10:33:00.000Z") }, 2),
      record({ ...lost, ...before("2026-12-24T10:32:00.000Z") }, 3),
      record({ ...lost, ...before("2026-10-12T20:00:00.000Z") }, 4),
    ];
    const now = [
      record({ ...won, created: "2027-01-09T10:00:00.000Z" }, 5),
      record({ ...won, created: "2027-01-09T11:00:00.000Z" }, 6),
      record({ ...lost, created: "2027-01-09T12:00:00.000Z" }, 7),
      // Played on a newer page than this one, with cards it does not know.
      record({ ...lost, created: "2027-01-09T13:00:00.000Z", patch: "2999-01-01" }, 8),
      // Played on a page that was still open from before the patch.
      record({ ...lost, created: "2027-01-09T14:00:00.000Z", patch: "2026-11-26" }, 9),
    ];
    const patch = page.getByLabel("Patch");
    const score = page.locator(".history-head p");
    const name = LATEST.set ? `Set ${LATEST.set}: ${LATEST.name}` : /^Patch of/;

    await putAway(page, earlier);
    await openHistory(page, 0);
    await expect(page.locator(".history-days")).toHaveText("No match on this patch yet. The earlier ones are in the list above.");
    await expect(patch.locator("option:checked")).toHaveText(/ \(0\)$/);
    await expect(score).toHaveText("");
    await page.keyboard.press("Escape");

    await putAway(page, now);
    await openHistory(page, 4);
    await expect(score).toHaveText("You won 2 of 4, 50 %");
    await expect(patch.locator("option:checked")).toContainText(name);
    const [, ...others] = await patch.locator("option").allTextContents();
    expect(others).toEqual(["Patch of 26 November 2026 (3)", "Set 10: Deicide in Nacreheim (1)", "Patch of 29 September 2026 (1)", "All patches (9)"]);

    // A deck is still looked for on the other patch, if it was played there.
    await expect(page.getByLabel("Your deck").locator("option")).toHaveText(["Any deck", "Midrange Abyss (2)", "Pirate Sword (2)"]);
    await page.getByLabel("Your deck").selectOption({ label: "Pirate Sword (2)" });
    await expect(score).toHaveText("You won 2 of 2, 100 %");
    await patch.selectOption({ label: "Patch of 26 November 2026 (3)" });
    await expect(page.getByLabel("Your deck")).toHaveValue("Pirate Sword");
    await expect(score).toHaveText("You won 1 of 1, 100 %");
    await patch.selectOption({ label: "Set 10: Deicide in Nacreheim (1)" });
    await expect(page.getByLabel("Your deck")).toHaveValue("");
    await expect(score).toHaveText("You won 0 of 1, 0 %");
    await patch.selectOption({ label: "All patches (9)" });
    await expect(lines(page)).toHaveCount(9);
    await expect(score).toHaveText("You won 3 of 9, 33 %");

    // It stays so while the page is open, and begins with the latest again after that.
    await lines(page).last().click();
    await openHistory(page, 9);
    await expect(lines(page).last()).toHaveAttribute("aria-current", "true");
    await page.keyboard.press("Escape");
    await page.reload();
    await openHistory(page, 4);
    expect((await inRecord(page)).length).toBe(9);

    // Nothing to choose while there is only one patch.
    await page.evaluate(() => indexedDB.deleteDatabase("arena-captures"));
    await page.reload();
    await openTable(page);
    await putAway(page, now.slice(0, 4));
    await openHistory(page, 4);
    await expect(patch).toHaveCount(0);
    expect(errors).toEqual([]);
  });

  test("ranked matches are marked and counted for themselves, and one that somebody gave up says so", async ({ page }) => {
    await page.clock.setFixedTime("2027-01-01T12:00:00.000Z");
    const errors = await openTable(page);
    const lost = [1, 2, 3, 4, 5].map((seed) => played(seed)).find(({ winner }) => winner === "b")!;
    const fourth = positions(lost).turns.filter(({ seat }) => seat === "a")[3]!;
    // In the middle of your turn.
    const begun = { ...lost, actions: lost.actions.slice(0, fourth.from + 1) };
    const ranked = { source: "ranked", policy: "ranked", strong: "" } as const;
    const theyLeft = record({ ...begun, ...ranked, winner: "a", conceded: "b", created: "2026-12-31T17:04:00.000Z" }, 1);
    const youLeft = record({ ...begun, ...ranked, conceded: "a", created: "2026-12-31T16:57:00.000Z" }, 2);
    const toTheEnd = record({ ...lost, ...ranked, created: "2026-12-31T16:23:00.000Z" }, 3);
    const earlier = record({ ...lost, patch: "2026-10-28", created: "2026-11-02T10:00:00.000Z" }, 4);
    const score = page.locator(".history-head p");
    const only = button(page, "Ranked (3)");

    // There is nothing to choose between while there is only one kind.
    await putAway(page, [reviewed(theyLeft, (turn) => ({ cost: turn === 2 ? 0.1 : 0 })), youLeft, toTheEnd, earlier]);
    await openHistory(page, 3);
    await expect(score).toHaveText("You won 1 of 3, 33 %");
    await expect(only).toHaveCount(0);
    await page.keyboard.press("Escape");

    await putAway(page, [record({ ...lost, created: "2027-01-01T08:00:00.000Z" }, 5)]);
    await openHistory(page, 4);
    await expect(score).toHaveText("You won 0 % of 1, ranked 33 % of 3");
    await expect(page.locator(".past-ending")).toHaveText(["Lost", "Wonranked", "Lostranked", "Lostranked"]);
    await expect(lines(page).nth(0).locator(".past-facts")).toHaveText(/^09:00.*Quick$/);
    await expect(lines(page).nth(1).locator(".past-facts")).toHaveText("18:044 turns, you firstTurn 2: -10 %");
    await expect(lines(page).nth(2).locator(".past-facts")).toHaveText("17:574 turns, you firstNot reviewed yet");
    await only.click();
    await expect(lines(page)).toHaveCount(3);
    await expect(score).toHaveText("You won 1 of 3, 33 %");
    await page.getByRole("tab", { name: "Costly turns" }).click();
    await expect(page.locator(".costly-when")).toHaveText(["Yesterday, 18:04, won ranked"]);
    await page.getByRole("tab", { name: "Match history" }).click();
    // Where there are none of them, they are not looked for.
    await page.getByLabel("Patch").selectOption({ label: "Set 10: Deicide in Nacreheim (1)" });
    await expect(lines(page)).toHaveCount(1);
    await page.getByLabel("Patch").selectOption({ label: "All patches (5)" });
    await expect(lines(page)).toHaveCount(5);

    // The other side is no bot here, and that nobody's leader fell is no change of the rules.
    for (const [n, said] of [
      [1, "They gave up"],
      [2, "You gave up"],
      [3, "You lose"],
    ] as const) {
      await lines(page).nth(n).click();
      await expect(button(page, "The opponent’s turn 1")).toBeVisible();
      expect(await page.locator(".toast").textContent()).toBe(""); // at once: it would go by itself
      await expect(button(page, "Their hand")).toBeVisible();
      await turns(page).last().click();
      while (await button(page, "One turn on").isEnabled()) await button(page, "One turn on").click();
      await expect(page.locator(".dial-button")).toContainText(said);
      await expect(page.locator(".feed")).toContainText("Opponent, turn");
      if (n < 3) {
        // From there on you play the bot.
        await button(page, "Take over").click();
        await expect(page.locator(".dial-button")).toContainText("End turn");
        await expect(page.locator(".feed")).toContainText("Bot, turn 3");
        await button(page, "Back to the match").click();
      }
      await button(page, "Match history").click();
    }
    expect(errors).toEqual([]);
  });

  test("a match is looked through move by move, turn by turn and by itself, and the record stays as it is", async ({ page }) => {
    test.setTimeout(180_000);
    const sent = await server(page, []);
    const errors = await openTable(page);
    const match = record(played(3, undefined, undefined, undefined, newLuck));
    const { hashes: all, turns: spans } = positions(match);
    // New luck is no move. It goes with the one after it.
    const hashes = all.filter((_, i) => i === 0 || !("reseed" in match.actions[i - 1]!));
    expect(hashes.length).toBe(all.length - 2);
    await putAway(page, [match]);
    const before = await inRecord(page);
    await openHistory(page);
    await lines(page).first().click();

    // Every position the match had, from the opening hands to its end, and back.
    await expect(turns(page)).toHaveCount(spans.length);
    for (const hash of hashes.slice(0, -1)) {
      expect(await tableHash(page)).toBe(hash);
      await button(page, "One move on").click();
    }
    expect(await tableHash(page)).toBe(hashes.at(-1));
    await expect(page.locator(".dial-button")).toContainText(match.winner === "a" ? "You win" : "The bot wins");
    await expect(page.locator(".dial-button")).toBeDisabled();
    await expect(page.locator(".dialog--result")).toHaveCount(0);
    for (const hash of hashes.slice(0, -1).reverse()) {
      await button(page, "One move back").click();
      expect(await tableHash(page)).toBe(hash);
    }

    // By turns: with the buttons and on the line, where yours are below it.
    for (const { from } of spans.slice(1)) {
      await button(page, "One turn on").click();
      expect(await at(page)).toBe(from);
    }
    const [third, fourth] = [spans[3]!, spans[4]!];
    const name = `${third.seat === "a" ? "Your" : "The bot’s"} turn ${third.turn}`;
    await button(page, name).click();
    expect(await at(page)).toBe(third.from);
    await expect(button(page, name)).toHaveAttribute("aria-current", "step");
    await expect(button(page, name)).toHaveAttribute("data-side", third.seat === "a" ? "bottom" : "top");
    await button(page, "One move on").click();
    await button(page, "One turn back").click();
    expect(await at(page)).toBe(third.from);
    await button(page, "One turn back").click();
    expect(await at(page)).toBe(spans[2]!.from);

    // By itself, until it is paused.
    await page.locator(".dial-button").click();
    await expect.poll(() => at(page), { timeout: 20_000 }).toBeGreaterThan(spans[2]!.from + 1);
    await page.locator(".dial-button").click();
    const paused = await at(page);
    await page.waitForTimeout(900);
    expect(await at(page)).toBe(paused);

    // With the keyboard.
    await page.evaluate(() => (document.activeElement as HTMLElement).blur());
    await button(page, `${fourth.seat === "a" ? "Your" : "The bot’s"} turn ${fourth.turn}`).focus();
    await page.keyboard.press("Enter");
    await page.keyboard.press("ArrowRight");
    expect(await at(page)).toBe(fourth.from + 1);
    await page.keyboard.press("Shift+ArrowLeft");
    expect(await at(page)).toBe(fourth.from);
    await page.keyboard.press("ArrowLeft");
    expect(await at(page)).toBe(fourth.from - 1);

    await button(page, "Match history").click();
    await expect(lines(page).first()).toHaveAttribute("aria-current", "true");
    expect(await inRecord(page)).toEqual(before);
    expect(sent.filter((request) => request.method() === "POST")).toEqual([]);
    expect(errors).toEqual([]);
  });

  test("the log of a match has been read before anyone leaps to its end", async ({ page }) => {
    const errors = await openTable(page);
    const match = record(played(8));
    await putAway(page, [match]);
    await openHistory(page);
    await lines(page).first().click();
    const asked = await page.evaluate(async () => {
      const { match } = window.__arena2!;
      const engine = Object.getPrototypeOf(match.session!.game) as Game;
      const { full } = engine;
      let asked = 0;
      engine.full = function () {
        asked++;
        return full.call(this);
      };
      const quiet = async () => {
        for (let before = -1; before < asked; await new Promise((go) => setTimeout(go, 300))) before = asked;
      };
      await quiet();
      asked = 0;
      match.goTo(match.session!.future.length);
      await quiet();
      return asked;
    });
    expect(await at(page)).toBe(match.actions.length);
    expect(asked).toBeLessThan(5);
    // It says what the log of the same moves says at a table where they have just been made.
    const moves = () => page.locator(".feed .move").allTextContents();
    const [, , ...told] = await moves();
    expect(told.length).toBeGreaterThan(20);
    const { seed, deckA, deckB, actions } = match;
    const log: PositionLog = { v: 1, kind: "replay-log", seed, deckA, deckB, deckAId: "", deckBId: "", first: "a", actions };
    await page.evaluate((log) => window.__arena2!.load(log), log);
    expect(await moves()).toEqual(told);
    expect(errors).toEqual([]);
  });

  test("matches played on other devices come over, once, also for a link that names one", async ({ page }) => {
    const [mine, theirs] = [record(played(6), 1), record(played(7, "wgp-rune-spell"), 2)];
    const older = record({ ...played(7), created: "2026-10-02T10:00:00.000Z" }, 3);
    const requests = await server(page, [mine, theirs, older]);
    const errors = await openTable(page);
    await putAway(page, [mine]);
    await openHistory(page);
    await expect(lines(page)).toHaveCount(3);
    await expect(lines(page).first()).toContainText("Spell Rune");
    await expect(lines(page).last()).toContainText("Pirate Sword");
    const asked = () => requests.map((r) => [r.method(), new URL(r.url()).searchParams.getAll("name").length]);
    expect(asked()).toEqual([["GET", 0], ["GET", 2]]);
    for (const request of requests) expect(request.headers()["x-capture-key"]).toBe("test-key");

    // They are here now, and nothing of them goes up again.
    await page.keyboard.press("Escape");
    await openHistory(page);
    await expect.poll(() => asked().length).toBe(3);
    await page.waitForTimeout(300);
    expect(asked()).toEqual([["GET", 0], ["GET", 2], ["GET", 0]]);
    expect((await inRecord(page)).map((r) => r.uploaded)).toEqual([true, true, true]);

    // Another device has not even seen the list yet.
    await page.evaluate(() => indexedDB.deleteDatabase("arena-captures"));
    await page.goto(`/?localbot=0&match=${theirs.game_id}-${theirs.session_id}&at=5`);
    await expect.poll(() => at(page), { timeout: 30_000 }).toBe(5);
    expect(await tableHash(page)).toBe(positions(theirs).hashes[5]);
    expect(errors).toEqual([]);
  });

  test("a finger drawn along the line goes through the match, and a tap on a card reads it", async ({ page }) => {
    await openTable(page);
    const match = record(played(4));
    const { hashes, turns: spans } = positions(match);
    await putAway(page, [match]);
    await openHistory(page);
    const hand = await finger(page);
    const line = (await lines(page).first().boundingBox())!;
    await hand.tap({ x: line.x + 200, y: line.y + 20 });
    await expect(turns(page).first()).toBeVisible();
    const box = (await page.locator(".turns").boundingBox())!;
    const y = box.y + box.height / 2;
    const seen = await page.evaluate(() => {
      const seen: number[] = [];
      window.__arena2!.match.state.subscribe(() => seen.push(window.__arena2!.match.state.get().played.length));
      (window as unknown as { seen: number[] }).seen = seen;
    });
    expect(seen).toBeUndefined();
    await hand.drag({ x: box.x + 4, y }, { x: box.x + box.width - 1, y });
    const passed = await page.evaluate(() => (window as unknown as { seen: number[] }).seen);
    expect(new Set(passed).size).toBeGreaterThan(3);
    expect(passed).toEqual([...passed].sort((a, b) => a - b));
    expect(await at(page)).toBe(match.actions.length);
    // Letting go is not a tap on the turn it began or ended on.
    await page.waitForTimeout(200);
    expect(await tableHash(page)).toBe(hashes.at(-1));

    const yours = spans.find(({ seat, turn }) => seat === "a" && turn === 4)!;
    const piece = (await button(page, "Your turn 4").boundingBox())!;
    await hand.tap({ x: piece.x + piece.width / 2, y });
    await expect.poll(() => at(page)).toBe(yours.from);
    // In a match being played, this tap would play the card.
    await hand.tap(await pointOn(page, "hand:a:0"));
    await expect(page.locator(".reader")).toBeVisible();
    expect(await at(page)).toBe(yours.from);
  });

  test("the bot’s hand lies open or not, and the choice is kept", async ({ page }) => {
    await openTable(page);
    await putAway(page, [allSentBack()]);
    await openHistory(page);
    await lines(page).first().click();
    const bots = page.locator('.hand[data-side="top"]');
    await expect(bots.locator(".card")).toHaveCount(4);
    const names = await bots.locator(".card").evaluateAll((all) => all.map((el) => el.getAttribute("aria-label")!.split(",")[0]));
    await expect(page.locator(".feed .move")).toHaveCount(0);
    await button(page, "One turn on").click();
    // The log of a replay begins with what was sent back.
    await expect(page.locator(".feed-turn").nth(1)).toHaveText("Bot, opening hand");
    const theirs = page.locator(".feed .move").nth(1);
    for (const name of names) await expect(theirs).toContainText(name!);
    await button(page, "Bot’s hand").click();
    await expect(theirs).toHaveText(/^Sent back\s*→ 4 of 4 cards$/);
    await expect(bots.locator("[data-card], [data-ref], img")).toHaveCount(0);
    await expect(bots.locator(".card-back")).not.toHaveCount(0);
    await button(page, "Match history").click();
    await lines(page).first().click();
    await expect(bots.locator(".card-back")).toHaveCount(4);
    await expect(button(page, "Bot’s hand")).toHaveAttribute("aria-pressed", "false");
  });
});

test.describe("on a tablet, from one point of a match", () => {
  test.use({ viewport: { width: 1180, height: 820 }, hasTouch: true });

  test("taking over plays on against the bot, back to the match leaves it as it was, and neither is recorded", async ({ page }) => {
    const errors = await openTable(page);
    const [match, odd] = [record(played(5), 10), allSentBack()];
    const { hashes, turns: spans } = positions(match);
    await putAway(page, [match, odd]);
    const before = await inRecord(page);
    await openHistory(page);
    await lines(page).first().click();
    const yours = spans.find(({ seat, turn }) => seat === "a" && turn === 3)!;
    await button(page, "Your turn 3").click();
    await button(page, "Take over").click();
    expect(await tableHash(page)).toBe(hashes[yours.from]);
    await expect(page.locator(".turns")).toHaveCount(0);
    // You pass, and the bot plays its turn by itself.
    await page.locator(".dial-button").click();
    await page.waitForFunction(() => window.__arena2!.match.humanMayAct, null, { timeout: 60_000 });
    const { turn, active } = await page.evaluate(() => window.__arena2!.full()!);
    expect([turn, active]).toEqual([4, "a"]);
    // Taken back, that is undone in one go, and then your moves of the match itself.
    await button(page, "Undo").click();
    expect(await tableHash(page)).toBe(hashes[yours.from]);
    const last = spans.find(({ seat, turn }) => seat === "a" && turn === 2)!.to - 1;
    await button(page, "Undo").click();
    expect(await tableHash(page)).toBe(hashes[last]);

    // Played to its end, the way back is in the result, and there is nothing of it to review.
    await playOut(page, "random");
    const result = page.locator(".dialog--result .dialog-actions button");
    await expect(result).toHaveText(["Back to the match", "See the table", "Undo"]);
    await result.first().click();
    expect(await tableHash(page)).toBe(hashes[yours.from]);
    await expect(page.locator(".turns")).toBeVisible();

    // Taken over where the bot is to move, the bot goes on.
    await button(page, "The bot’s turn 3").click();
    await button(page, "Take over").click();
    await page.waitForFunction(() => window.__arena2!.match.humanMayAct, null, { timeout: 60_000 });
    await button(page, "Back to the match").click();
    expect(await tableHash(page)).toBe(hashes[spans.find(({ seat, turn }) => seat === "b" && turn === 3)!.from]);

    // From the opening hands on, you may swap otherwise, but the bot's swap stays what it was, also when it is next.
    await button(page, "Match history").click();
    await lines(page).last().click();
    for (const next of ["yours", "the bot’s"]) {
      if (next === "the bot’s") await button(page, "One move on").click();
      await button(page, "Take over").click();
      if (next === "yours") {
        await expect(page.locator(".opening-card")).toHaveCount(4);
        await page.locator(".opening-card").nth(1).click();
        await button(page, "Send back 1 card").click();
      }
      await page.waitForFunction(() => window.__arena2!.full()!.turn === 1);
      const swaps = await page.evaluate(() => window.__arena2!.actions().filter((a) => "mulligan" in a && a.mulligan.player === "b"));
      expect(swaps, next).toEqual([odd.actions[1]]);
      await button(page, "Back to the match").click();
    }
    await button(page, "Match history").click();
    expect(await inRecord(page)).toEqual(before);
    expect(errors).toEqual([]);
  });

  test("a turn opened from the review can be played at once, and the way back leads to the review", async ({ page }) => {
    const errors = await openTable(page);
    const match = record(played(5), 10);
    const { hashes, turns: spans } = positions(match);
    await putAway(page, [match]);
    await page.evaluate(() => {
      window.__arena2!.quickReviews();
      window.__arena2!.settings.change({ bot: "h0" });
    });
    await openHistory(page);
    await lines(page).first().click();
    await button(page, "Review my turns").click();
    const row = page.locator(".review tbody tr", { has: page.locator("td:first-child", { hasText: /^Turn 2/ }) }).first();
    await row.getByRole("button", { name: "Open" }).click({ timeout: 60_000 });

    // It is your move, without another press.
    const { from } = spans.find(({ seat, turn }) => seat === "a" && turn === 2)!;
    await expect(page.locator(".review, .turns")).toHaveCount(0);
    expect(await tableHash(page)).toBe(hashes[from]);
    expect(await page.evaluate(() => window.__arena2!.match.humanMayAct)).toBe(true);
    expect(new URL(page.url()).searchParams.get("match")).toBe(`${match.game_id}-${match.session_id}`);
    // One step on is what was played then.
    await button(page, "Redo").click();
    expect(await at(page)).toBeGreaterThan(from);
    expect(await tableHash(page)).toBe(hashes[await at(page)]);
    await button(page, "Undo").click();
    // You pass, and the bot plays its turn by itself.
    await page.locator(".dial-button").click();
    await page.waitForFunction(() => window.__arena2!.match.humanMayAct, null, { timeout: 60_000 });
    const { turn, active } = await page.evaluate(() => window.__arena2!.full()!);
    expect([turn, active]).toEqual([3, "a"]);

    await button(page, "Back to review").click();
    await expect(page.locator('.review tr[aria-current="true"] td:first-child')).toHaveText(/^Turn 2/);
    await button(page, "Close").click();
    await expect(page.locator(".turns")).toBeVisible();
    expect(await tableHash(page)).toBe(hashes[from]);
    // From there on "Take over" leads back to the match itself.
    await button(page, "Take over").click();
    await button(page, "Back to the match").click();
    await expect(page.locator(".review")).toHaveCount(0);
    await button(page, "Match history").click();
    expect((await inRecord(page)).map(({ capture }) => capture.actions)).toEqual([match.actions]);
    expect(errors).toEqual([]);
  });

  test("a match from before a change of rules is played by its own, as far as they are still known, and is reviewed by them", async ({ page }) => {
    test.setTimeout(240_000);
    // Not in fixtures/: the engine pins the hashes of every match in there (recording_action_hashes.rs).
    const file = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "match-under-old-rules.json");
    const match = { ...(JSON.parse(readFileSync(file, "utf8")) as GameCapture), final: true };
    const old = record(match, 1);
    // One move of it that nobody could have made then or now.
    const nonsense: LogStep = { attack: { player: "a", attacker_slot: 4, target: "leader" } };
    const actions = match.actions.map((step, i) => (i === 30 ? nonsense : step));
    const broken = record({ ...match, actions, created: "2026-10-10T12:00:00.000Z" }, 2);
    const { hashes, turns: spans } = positions(old, "as_recorded");
    expect(positions(old).hashes.at(-1)).not.toBe(hashes.at(-1));
    const requests = await server(page, []);
    const sent = () => requests.filter((r) => r.method() === "POST").map((r) => r.postDataJSON() as GameCapture);
    const errors = await openTable(page);
    await putAway(page, [old, broken]);
    await openHistory(page);
    await lines(page).nth(1).click();
    await expect(page.locator(".toast")).toHaveText(/^The rules have changed since this match\. It can be shown up to turn \d+\.$/);
    await turns(page).last().click();
    for (let left = 30 - (await at(page)); left > 0; left--) await button(page, "One move on").click();
    await expect(page.locator(".dial-button")).toContainText("Cut short");
    expect(await tableHash(page)).toBe(hashes[30]);
    // As much of it can be reviewed as there is of whole turns.
    await page.evaluate(() => window.__arena2!.quickReviews());
    await button(page, "Review my turns").click();
    const whole = spans.filter(({ seat, to }) => seat === "a" && to <= 30).length;
    await expect.poll(() => page.evaluate(() => window.__arena2!.review.state.get().turns?.total), { timeout: 60_000 }).toBe(whole);
    await button(page, "Close").click();

    await button(page, "Match history").click();
    await lines(page).first().click();
    await turns(page).last().click();
    while (await button(page, "One move on").isEnabled()) await button(page, "One move on").click();
    await expect(page.locator(".dial-button")).toContainText("You win");
    expect(await tableHash(page)).toBe(hashes.at(-1));

    // It has not been reviewed. It is now, and the review goes into the record with it.
    await button(page, "Review my turns").click();
    const progress = page.locator(".review-progress");
    await expect(progress).toHaveText(/^(\d+) of \1 turns$/, { timeout: 200_000 });
    const rows = await page.locator(".review tbody tr").allTextContents();
    // The rules part before this turn of yours. It was judged by its own, as the review finds without the page.
    const today = positions(old).hashes;
    const [deckA, deckB] = [JSON.stringify(old.deckA), JSON.stringify(old.deckB)];
    const log = { seed: old.seed, deckA, deckB, first: old.first, actions: old.actions, human: "a", boundaryDeaths: "as_recorded" } as const;
    const late = humanTurnsFromLog(old.seed, deckA, deckB, old.first, old.actions, "a", "as_recorded").find(({ startAt }) => today[startAt] !== hashes[startAt])!;
    const alone: Decision[] = [];
    for await (const d of reviewTurn(log, late, { ...QUICK_REVIEW, poolAt: async () => null, abort: () => false })) alone.push(d);
    const facts = ({ startAt, cost, error, deals }: Decision) => ({ startAt, cost, error, deals });
    const inPage = await page.evaluate(() => window.__arena2!.review.state.get().turns!.rows as unknown as Decision[]);
    expect(inPage.filter(({ turn }) => turn === late.turn).map(facts)).toEqual(alone.map(facts));
    await expect.poll(() => sent().length).toBe(1);
    expect(sent()[0]).toMatchObject({ session_id: old.session_id, actions: old.actions });

    // One of its turns is where it is played on, by the same rules, and where the match is afterwards. What cost much
    // is marked on the line.
    const row = page.locator(".review tbody tr", { has: page.locator("td:first-child", { hasText: /^Turn 3/ }) }).first();
    await row.getByRole("button", { name: "Open" }).click();
    await expect(page.locator(".review")).toHaveCount(0);
    const { from } = spans.find(({ seat, turn }) => seat === "a" && turn === 3)!;
    expect(await at(page)).toBe(from);
    expect(await page.evaluate(() => window.__arena2!.match.session!.cfg.boundaryDeaths)).toBe("as_recorded");
    await button(page, "Back to review").click();
    await button(page, "Close").click();
    expect(await tableHash(page)).toBe(hashes[from]);
    const costly = await page.locator(".turn[data-costly]").evaluateAll((all) => all.map((el) => el.getAttribute("aria-label")));
    expect(costly.length).toBeGreaterThan(0);

    // After a reload the match is there again, and its review at once: this bot would look at it for minutes.
    await page.reload();
    await expect(turns(page)).toHaveCount(spans.length, { timeout: 30_000 });
    expect(await page.locator(".turn[data-costly]").evaluateAll((all) => all.map((el) => el.getAttribute("aria-label")))).toEqual(costly);
    await button(page, "Review my turns").click();
    await expect(progress).toHaveText(/^(\d+) of \1 turns$/, { timeout: 5_000 });
    expect(await page.locator(".review tbody tr").allTextContents()).toEqual(rows);
    await button(page, "Close").click();
    await button(page, "Match history").click();
    await expect(lines(page).first().locator(".past-costly")).toHaveText(/^(Turn \d+|Opening hand): -\d+ %$/);
    expect(sent().length).toBe(1);
    expect(errors).toEqual([]);
  });

  test("the match just over can be watched at once, and a link opens a match at any point", async ({ page }) => {
    test.setTimeout(120_000);
    await openTable(page);
    await startMatch(page, { deckA: "wgp-sword-pirate", deckB: "wgp-forest-combo", seed: "7", mode: "vs-bot" });
    await playOut(page, "h0");
    const [end, length] = [await tableHash(page), await at(page)];
    await button(page, "Watch replay").click();
    await expect(turns(page).first()).toHaveAttribute("aria-current", "step");
    expect(await at(page)).toBe(0);
    const address = new URL(page.url());
    expect(address.searchParams.get("match")).toMatch(/^7-[0-9a-f]{8}-[0-9a-z]{10}$/);
    expect(address.searchParams.has("seed")).toBe(false);

    // Another line of it never takes its place in the record, also when the page is left in the middle of it.
    const before = await inRecord(page);
    expect(before.map(({ capture }) => capture.actions.length)).toEqual([length]);
    const leave = () => page.evaluate(() => window.dispatchEvent(new Event("pagehide")));
    await button(page, "Your turn 3").click();
    await button(page, "Take over").click();
    await page.locator(".dial-button").click();
    await page.waitForFunction(() => window.__arena2!.match.humanMayAct, null, { timeout: 60_000 });
    await leave();
    await playOut(page, "random");
    await leave();
    await page.waitForTimeout(500);
    expect((await inRecord(page)).map(({ capture }) => capture)).toEqual(before.map(({ capture }) => capture));
    await page.locator(".dialog--result .dialog-actions button").first().click();

    await page.goto(`${address}&at=${length}`);
    await expect(turns(page).first()).toBeVisible({ timeout: 30_000 });
    await expect.poll(() => tableHash(page)).toBe(end);
    await button(page, "Match history").click();
    await expect(lines(page)).toHaveCount(1);
    await expect(lines(page).first()).toContainText("Pirate Sword");
    expect(new URL(page.url()).searchParams.has("match")).toBe(false);
    await page.goto("/?localbot=0&match=1-00000000-0000000000");
    await expect(page.locator(".toast")).toHaveText("That match is not in the record of this device.");
  });
});

/** Every piece evolved: their marks stick out of the frame, and the light of the super-evolved ones reaches further still. */
const evolveAll = (page: Page) =>
  page.evaluate(() => {
    const { state } = window.__arena2!.match;
    const { snap } = structuredClone(state.get());
    for (const { field } of Object.values(snap!.full.players)) {
      field.forEach((card, i) => card && Object.assign(card, { evolved: true, super_evolved: i % 2 === 0 }));
    }
    state.set({ snap });
  });

/** Runs in the page: the turns on the line whose number is covered, or that cannot be pressed there or in their middle. */
function turnFaults(): string[] {
  const apart = (a: DOMRect, b: DOMRect) => a.right <= b.left || b.right <= a.left || a.bottom <= b.top || b.bottom <= a.top;
  const marks = [...document.querySelectorAll(".piece :is(.stat, .piece-counter, .piece-evolved)")].map((el) => el.getBoundingClientRect());
  return [...document.querySelectorAll(".turn")].flatMap((turn) => {
    const [whole, number] = [turn, turn.firstElementChild!].map((el) => el.getBoundingClientRect());
    const pressed = [whole!, number!].map((r) => document.elementFromPoint(r.x + r.width / 2, r.y + r.height / 2)?.closest(".turn"));
    return [
      ...(marks.every((mark) => apart(mark, number!)) ? [] : ["is covered"]),
      ...(pressed.every((el) => el === turn) ? [] : ["cannot be pressed"]),
    ].map((fault) => `${turn.getAttribute("aria-label")} ${fault}`);
  });
}

for (const open of [true, false]) {
  test(`with the bot's hand ${open ? "open" : "closed"}, on every screen all of a replay is in view and nothing covers anything`, async ({ page }) => {
    test.setTimeout(120_000);
    await openTable(page);
    // A late turn with full boards and nine cards in one hand, long before the match ends.
    const { actions, ...match } = played(1002, "wgp-rune-test-subject", "meta-haven-evo", "b");
    await page.evaluate(
      ([match, actions, open]) => {
        const { settings, match: table } = window.__arena2!;
        settings.change({ replayBotHand: open });
        const { seed, deckA, deckB } = match;
        const cfg = { seed: BigInt(seed), deckA, deckB, deckAId: "", deckBId: "", first: "b" as const, mode: "replay" as const };
        table.replay({ id: null, cfg: { ...cfg, humanSide: "a", hideBotHand: true, policyA: "h0", policyB: "h0" }, actions });
        table.goTo(115);
      },
      [match, actions, open] as const,
    );
    await expect(page.locator(".piece")).toHaveCount(10);
    for (const stage of ["replay", "taken over"]) {
      if (stage === "taken over") await page.evaluate(() => window.__arena2!.match.takeOver());
      await allShown(page);
      await fillCorners(page);
      await evolveAll(page);
      await expect(page.locator(".piece-evolved")).toHaveCount(10);
      for (const [width, height] of SCREENS) {
        await page.setViewportSize({ width, height });
        expect(await page.evaluate(layoutFaults), `${stage}, ${width} × ${height}`).toEqual([]);
        expect(await page.evaluate(turnFaults), `${stage}, ${width} × ${height}`).toEqual([]);
        // The way back is there too, in the menu or among the tools.
        const back = stage === "replay" ? "Match history" : "Back to the match";
        await expect(button(page, back), `${stage}, ${width} × ${height}`).toBeVisible();
      }
    }
  });
}

test("on every screen the list keeps to its lines", async ({ page }) => {
  await openTable(page);
  const lost = { ...played(1, "s11-portal-puppet-artifact", "s11bot-portal-extinction"), winner: "b" as const, patch: "2026-10-28" };
  // With both kinds there is one more thing to choose, and a second score.
  const deal = { ...lost, seed: inOrder(1n).toString(), odds: { won: 24, of: 24, policy: "h0" } };
  const some = [deal, { ...lost, final: false }, { ...lost, source: "ranked" as const }];
  await putAway(page, Array.from({ length: 70 }, (_, n) => record(some[n % 3]!, n)));
  await openHistory(page, 0);
  await page.getByLabel("Patch").selectOption({ label: "Set 10: Deicide in Nacreheim (70)" });
  for (const [width, height] of SCREENS) {
    await page.setViewportSize({ width, height });
    const faults = await page.evaluate(() => {
      const out: string[] = [];
      const inside = (el: Element, box: Element) => {
        if (el.getClientRects().length === 0) return; // not on this screen
        const [a, b] = [el.getBoundingClientRect(), box.getBoundingClientRect()];
        if (a.left < b.left - 1 || a.right > b.right + 1 || a.top < b.top - 1 || a.bottom > b.bottom + 1) out.push(`${el.className || el.textContent} sticks out`);
      };
      const list = document.querySelector(".history-days")!;
      for (const el of document.querySelectorAll(".history-head :not(option), .history-filters :is(span, select, button), .dialog-actions .button")) inside(el, document.querySelector(".history")!);
      const [heading, patch, score] = [".history-views", "select", "p"].map((el) => document.querySelector(`.history-head ${el}`)!.getBoundingClientRect());
      const besideHeading = innerWidth > 600 ? [patch!, score!] : [score!];
      if (besideHeading.some((el) => el.top > heading!.bottom)) out.push("the heading takes one line more");
      if (list.clientHeight < innerHeight * 0.4) out.push("the list is too low");
      if (list.scrollWidth > list.clientWidth) out.push("the list is too wide");
      for (const line of [...document.querySelectorAll(".past")].slice(0, 4)) {
        for (const el of line.querySelectorAll(".past-ending, .past-deck, .past-deck > span, .past-facts > *")) inside(el, line);
        for (const side of line.querySelectorAll(".past-deck")) inside(side.lastElementChild!, side);
        for (const note of line.querySelectorAll(".past-ending small")) inside(note, note.parentElement!);
      }
      return out;
    });
    expect(faults, `${width} × ${height}`).toEqual([]);
  }
  await expect(lines(page).filter({ hasText: "winnable" })).toHaveCount(20);
  // It grows as you go down, to the last match.
  await expect(lines(page)).toHaveCount(60);
  await page.locator(".history-days").evaluate((el) => (el.scrollTop = el.scrollHeight));
  await expect(lines(page)).toHaveCount(70);
});

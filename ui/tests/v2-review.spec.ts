/** "Review my turns": your opening hand and every turn against the bot's, the way to one of them and back. */
import { expect, test, type Locator, type Page } from "@playwright/test";
import type { MoveLine } from "../v2/src/model/log.ts";
import {
  alignSwap,
  compareDecision,
  compareLines,
  reviewRecord,
  reviewTable,
  swapText,
  type Compared,
  type MulliganReview,
  type Swap,
  type TurnReview,
} from "../v2/src/model/review.ts";
import { humanTurnsFromLog, makeGameFromLog } from "../src/review-driver.ts";
import { hasRow } from "../src/review-values.ts";
import type { FullState, LogStep } from "../src/types.ts";
import { deck, playMatch } from "./v2-engine.ts";
import { advance, finger, openTable, playOut, startMatch, tableHash } from "./v2-helpers.ts";

const button = (page: Page, name: string) => page.getByRole("button", { name, exact: true });

/** First seed where a turn cannot be replayed without per-turn luck (main after the PR #283 networks). */
const REROLLED_MATCH_SEED_START = 4;

/** Seeds to try, starting at {@link REROLLED_MATCH_SEED_START} and wrapping, so later bot networks still find a fit. */
function rerolledMatchSeeds(): number[] {
  const start = REROLLED_MATCH_SEED_START;
  return [
    ...Array.from({ length: 61 - start }, (_, i) => start + i),
    ...Array.from({ length: start - 1 }, (_, i) => i + 1),
  ];
}

/** A match with new luck after your first move of each turn. One of those turns cannot be made with the old luck. */
function rerolledMatch(deckA: string, deckB: string): { seed: number; log: LogStep[] } {
  for (const seed of rerolledMatchSeeds()) {
    let turn = 0;
    const luck = ({ phase, active, turn: now }: FullState, log: readonly LogStep[]) => {
      if (phase !== "main" || active !== "a" || turn === now || !log.length || "end_turn" in log.at(-1)!) return null;
      turn = now;
      return String(seed * 1000 + now);
    };
    let log: LogStep[] = [];
    for (const step of playMatch(deckA, deckB, seed, luck)) log = [...step.log];
    const match = [String(seed), deck(deckA), deck(deckB), "a", log] as const;
    for (const { startAt, actions } of humanTurnsFromLog(...match, "a")) {
      const game = makeGameFromLog(...match, startAt);
      try {
        for (const action of actions) game.apply(JSON.stringify(action));
      } catch {
        return { seed, log };
      } finally {
        game.free();
      }
    }
  }
  throw new Error("no such match came up");
}

let rerolledMatchReady: { seed: number; log: LogStep[] };

test.beforeAll(() => {
  test.setTimeout(120_000);
  rerolledMatchReady = rerolledMatch("wgp-sword-pirate", "wgp-forest-combo");
});

/** Until the bot has made its moves. */
const yourMove = (page: Page) => page.waitForFunction(() => window.__arena2!.match.humanMayAct, null, { timeout: 60_000 });

/** A finished match against the bot, you on side a, with this swap of your opening hand. */
async function finishedMatch(
  page: Page,
  { deckA = "wgp-sword-pirate", first = "a" as "a" | "b", swap = [true, false, false, true] as Swap } = {},
) {
  await startMatch(page, { deckA, deckB: "wgp-forest-combo", seed: "4242", first });
  if (first === "b") await advance(page, 1);
  const hand = await page.evaluate(() => window.__arena2!.full()!.players.a.hand.map((c) => c.name));
  await page.evaluate((swap) => window.__arena2!.act({ mulligan: { player: "a", swap } }), swap);
  await advance(page, 400);
  await page.evaluate(() => {
    window.__arena2!.quickReviews();
    window.__arena2!.armBot("a", "h0");
    window.__arena2!.settings.change({ bot: "h0" });
  });
  return { hand, end: await tableHash(page) };
}

test.describe("on a tablet", () => {
  test.use({ viewport: { width: 1180, height: 820 }, hasTouch: true });

  test("the review begins with the opening hand, and shows every turn move by move", async ({ page }) => {
    test.setTimeout(180_000);
    const errors = await openTable(page);
    const { hand } = await finishedMatch(page, { swap: [false, false, false, true] });
    const logged = await yourTurnsInTheLog(page);
    await button(page, "Review my turns").click();

    const row = page.locator(".review tbody tr").first();
    await expect(row.locator("td").first()).toHaveText("Mulligan");
    const [yours, bots] = [row.getByRole("img").first(), row.getByRole("img").last()];
    await expect(yours).toHaveAttribute("aria-label", `Sent back ${hand[3]}`);
    await expect(yours.locator("[data-read]")).toHaveCount(4);
    await expect(yours.locator("[data-back]")).toHaveCount(1);
    // Its choice for this hand, and 9 % better (128 deals; the test looks at 32).
    await expect(row.locator("td").nth(1)).toHaveText(/^-\d+ %$/, { timeout: 60_000 });
    const botSwap = await page.evaluate(() => window.__arena2!.review.state.get().mulligan!.bots);
    await expect(bots).toHaveAttribute("aria-label", swapText(hand, botSwap));
    await expect(bots.locator("[data-back]")).toHaveCount(botSwap.filter(Boolean).length);
    await expect(page.locator(".review h2")).toHaveText(/^Your most expensive decision so far: mulligan/);

    // The turns follow, and the heading counts the opening hand among the costly decisions.
    await expect(page.locator(".review-progress")).toHaveText(/^(\d+) of \1 turns$/, { timeout: 120_000 });
    const costs = await page.locator(".review tbody tr").evaluateAll((rows) =>
      rows.map((r) => ({
        what: r.children[0]!.textContent!.replace(/^[MT]/, (first) => first.toLowerCase()),
        cost: r.children[1]!.firstChild!.textContent!,
        marked: r.hasAttribute("data-expensive"),
      })),
    );
    const paid = costs.filter((c) => c.cost.startsWith("-")).sort((a, b) => parseInt(a.cost) - parseInt(b.cost));
    expect(costs.filter((c) => c.marked).length).toBe(Math.min(3, paid.length));
    const heading = (await page.locator(".review h2").textContent())!.replaceAll("\u00a0", " ");
    for (const c of costs.filter((c) => c.marked)) expect(heading).toContain(`${c.what} (${c.cost})`);
    expect(heading).not.toContain("so far");

    // One line for each move, yours and the bot's, with the card that makes it. A die where luck ends the decision.
    const decisions = (await page.evaluate(() => window.__arena2!.review.state.get().turns!.rows)).filter(hasRow);
    const told = (cell: Locator) =>
      cell.locator(".move").evaluateAll((moves) =>
        moves.map((m) => [m.querySelector("b")!.textContent, !!m.querySelector('[aria-label="Luck"]'), m.hasAttribute("data-later")]),
      );
    const inWords = (moves: Compared[]) => moves.map(({ who, luck, later }) => [who.name || "Extra play point", !!luck, !!later]);
    await expect(page.locator(".review tbody tr")).toHaveCount(1 + decisions.length);
    for (const [i, { same, you, better }] of decisions.entries()) {
      const cells = page.locator(".review tbody tr").nth(i + 1).locator("td");
      expect([await told(cells.nth(2)), await told(cells.nth(3))]).toEqual(same ? [[], []] : [inWords(you), inWords(better)]);
      if (same) await expect(cells.nth(2)).toContainText("The same as the bot");
      // Every line with a move in it can be watched, yours also when the bot has the same.
      const watch = [...(you.length ? ["you played"] : []), ...(!same && better.length ? ["the bot would play"] : [])];
      const buttons = page.locator(".review tbody tr").nth(i + 1).getByRole("button", { name: /^Watch/ });
      expect(await buttons.evaluateAll((all) => all.map((b) => b.getAttribute("aria-label")))).toEqual(watch.map((what) => `Watch what ${what}`));
    }
    expect(decisions.some(({ you }) => you.some((m) => m.luck) && you.some((m) => m.later))).toBe(true);
    expect(await tellsWhatTheLogTells(page, logged)).toBeGreaterThan(2);
    expect(decisions.some((t) => t.you.some((m) => m.only) && t.better.some((m) => m.only))).toBe(true);

    // Every card in it can be read: pointed at, or tapped. A finger scrolls the list and reads nothing.
    const strips = page.locator(".review .move[data-read]");
    const reader = page.locator(".reader");
    const last = strips.last();
    await last.scrollIntoViewIfNeeded();
    await last.locator("b").hover();
    await expect(reader.locator(".tooltip-header-name")).toHaveText((await last.locator("b").textContent())!);
    const [text, strip] = [(await reader.boundingBox())!, (await last.boundingBox())!];
    // Right beside it, on whichever side has the room.
    expect(Math.min(Math.abs(text.x + text.width - strip.x), Math.abs(text.x - strip.x - strip.width))).toBeLessThan(12);
    await page.locator(".review h2").hover();
    await expect(reader).toHaveCount(0);
    const touch = await finger(page);
    const list = page.locator(".review-rows");
    const at = (await list.boundingBox())!;
    const down = await list.evaluate((el) => el.scrollTop);
    await touch.drag({ x: at.x + 300, y: at.y + 120 }, { x: at.x + 300, y: at.y + 420 });
    await expect.poll(() => list.evaluate((el) => el.scrollTop)).toBeLessThan(down - 150);
    await expect(reader).toHaveCount(0);
    const target = page.locator(".review .card-name").first();
    await target.scrollIntoViewIfNeeded();
    const box = (await target.boundingBox())!;
    const name = { x: box.x + box.width / 2, y: box.y + box.height / 2 };
    await touch.tap(name);
    await expect(reader.locator(".tooltip-header-name")).toHaveText((await target.textContent())!);
    await touch.tap(name);
    await expect(reader).toHaveCount(0);
    expect(errors).toEqual([]);
  });
});

for (const { first, swap, name } of [
  { first: "a", swap: [false, false, false, true], name: "going first" },
  { first: "b", swap: [true, true, true, true], name: "going second" },
] as { first: "a" | "b"; swap: Swap; name: string }[]) {
  test(`your opening hand again, ${name}`, async ({ page }) => {
    const errors = await openTable(page);
    const { hand, end } = await finishedMatch(page, { first, swap });
    const played = await page.evaluate(() => window.__arena2!.actions());
    const dealt = page.locator(".opening-card");
    const actions = () => page.evaluate(() => window.__arena2!.actions());
    await button(page, "Review my turns").click();
    await page.locator(".review tbody tr").first().getByRole("button", { name: "Open" }).click();

    // The hand as it was dealt, nothing marked, nothing to undo.
    const names = () => dealt.locator(".card-image-name").allTextContents();
    await expect(page.locator('.opening-card[aria-pressed="false"]')).toHaveCount(4);
    expect(await names()).toEqual(hand);
    const buttons = page.locator(".dialog--hand .dialog-actions button");
    await expect(buttons).toHaveText(["Keep this hand", "Ask the bot"]);
    const before = await tableHash(page);
    await page.keyboard.press("Control+z");
    expect(await tableHash(page)).toBe(before);

    // Swapped differently. The bot's own hand is not yours to swap: it does what it did.
    await dealt.nth(1).click();
    await buttons.first().click();
    await expect(page.locator(".dialog--hand")).toHaveCount(0);
    await yourMove(page);
    expect(await page.evaluate(() => window.__arena2!.full()!.turn)).toBe(1);
    const bots = played.findIndex((a) => "mulligan" in a && a.mulligan.player === "b");
    expect((await actions())[bots]).toEqual(played[bots]);
    const mine: Swap = [false, true, false, false];
    expect((await actions())[1 - bots]).toEqual({ mulligan: { player: "a", swap: mine } });

    // One step back is your opening hand again, one step on is your first turn.
    const turn = await tableHash(page);
    await button(page, "Undo").click();
    expect(await names()).toEqual(hand);
    await page.keyboard.press("Control+y");
    expect(await tableHash(page)).toBe(turn);

    // The way back is there even while the opening hand covers the table.
    await button(page, "Undo").click();
    await expect(dealt).toHaveCount(4);
    await button(page, "Back to review").click();
    await expect(page.locator('.review tr[aria-current="true"] td:first-child')).toHaveText("Mulligan");
    expect(await tableHash(page)).toBe(end);
    expect(errors).toEqual([]);
  });
}

test("the opening hand is still in reach after a match of more than 200 moves", async ({ page }) => {
  await openTable(page);
  await startMatch(page, { deckA: "wgp-sword-pirate", deckB: "wgp-forest-combo", seed: "4242" });
  await advance(page, 2);
  // The bonus play point can be taken and given back as often as you like.
  const moves = await page.evaluate(() => {
    const { act, legal, actions } = window.__arena2!;
    act(legal().find((a) => "end_turn" in a)!);
    for (let n = 0; n < 220; n++) act(legal().find((a) => "bonus_pp" in a)!);
    return actions().length;
  });
  expect(moves).toBe(223);
  await advance(page, 400);
  await page.evaluate(() => {
    window.__arena2!.quickReviews();
    window.__arena2!.armBot("a", "h0");
  });
  await button(page, "Review my turns").click();
  await page.locator(".review tbody tr").first().getByRole("button", { name: "Open" }).click();
  await expect(page.locator(".opening-card")).toHaveCount(4);
  expect(await page.evaluate(() => window.__arena2!.actions().length)).toBe(0);
});

test("new luck in the middle of a turn: the review tells the turn as it went, and finishes", async ({ page }) => {
  test.setTimeout(180_000);
  const [deckA, deckB] = ["wgp-sword-pirate", "wgp-forest-combo"];
  const errors = await openTable(page);
  const { seed, log } = rerolledMatchReady;
  await page.evaluate(
    ({ seed, actions, a, b }) => {
      const [deckA, deckB] = [JSON.parse(a), JSON.parse(b)];
      window.__arena2!.load({ v: 1, kind: "replay-log", seed, deckA, deckB, first: "a", actions });
      window.__arena2!.quickReviews();
      window.__arena2!.armBot("a", "h0");
    },
    { seed: String(seed), actions: log, a: deck(deckA), b: deck(deckB) },
  );
  expect(
    await page.evaluate(() => ({
      phase: window.__arena2!.full()?.phase ?? null,
      busy: window.__arena2!.playback.state.get().busy,
      mode: window.__arena2!.match.session?.cfg.mode ?? null,
    })),
  ).toEqual({ phase: "terminal", busy: false, mode: "vs-bot" });
  const logged = await yourTurnsInTheLog(page);
  const result = page.locator(".dialog--result");
  // Inside the result dialog, not the page's whole accessibility tree: a long
  // feed makes that lookup slow, and a hotseat heading here would mean the
  // dialog never painted vs-bot.
  await expect(result.locator("h1")).toHaveText(/You win|The bot wins|Draw/);
  await result.getByRole("button", { name: "Review my turns", exact: true }).click();
  await expect(page.locator(".review-progress")).toHaveText(/^(\d+) of \1 turns$/, { timeout: 150_000 });
  await expect(page.locator(".toast")).not.toHaveAttribute("data-shown");
  expect(await tellsWhatTheLogTells(page, logged)).toBeGreaterThan(2);
  expect(errors).toEqual([]);
});

test("a loaded match that the bot finished still offers a review", async ({ page }) => {
  const [deckA, deckB] = ["wgp-sword-pirate", "wgp-forest-combo"];
  let log: LogStep[] = [];
  for (const step of playMatch(deckA, deckB, 2)) log = [...step.log];
  const last = log.at(-1) as { attack?: { player: string } };
  expect(last.attack?.player, "this seed is one the bot finished").toBe("b");
  await openTable(page);
  await page.evaluate(
    ({ seed, actions, a, b }) => {
      window.__arena2!.load({ v: 1, kind: "replay-log", seed, deckA: JSON.parse(a), deckB: JSON.parse(b), first: "a", actions });
    },
    { seed: "2", actions: log, a: deck(deckA), b: deck(deckB) },
  );
  const result = page.locator(".dialog--result");
  await expect(result.locator("h1")).toHaveText(/Blue wins|Red wins|Draw/);
  await expect(result.getByRole("button", { name: "Review my turns", exact: true })).toHaveCount(0);
  await page.evaluate(() => window.__arena2!.armBot("a", "h0"));
  await expect(result.locator("h1")).toHaveText(/You win|The bot wins|Draw/);
  await expect(result.getByRole("button", { name: "Review my turns", exact: true })).toBeVisible();
});

test("undo and redo at the end of a match against the bot lead back to the review", async ({ page }) => {
  test.setTimeout(180_000);
  await openTable(page);
  await startMatch(page, { deckA: "wgp-sword-pirate", deckB: "wgp-forest-combo", seed: "7", mode: "vs-bot" });
  await page.evaluate(async () => {
    const { match, act, botAction, full, actions } = window.__arena2!;
    while (full()!.phase !== "terminal") {
      if (match.humanMayAct) act(botAction("h0", String(actions().length)));
      else await new Promise((go) => setTimeout(go, 5));
    }
  });
  const result = page.locator(".dialog--result");
  await expect(button(page, "Review my turns")).toBeVisible();
  await result.getByRole("button", { name: "Undo", exact: true }).click();
  await expect(result).toHaveCount(0);
  await button(page, "Redo").click();
  await expect(button(page, "Review my turns")).toBeVisible();
});

/** By turn: what the log beside the table says you did. */
const yourTurnsInTheLog = (page: Page) =>
  page.evaluate(() => {
    const turns: Record<string, string[]> = {};
    let mine: string[] | null = null;
    for (const line of document.querySelectorAll(".feed li")) {
      const turn = line.matches(".feed-turn") ? line.textContent!.match(/^(.*), turn (\d+)$/) : null;
      if (turn) mine = turn[1] === "You" ? (turns[turn[2]!] = []) : null;
      else mine?.push(line.textContent!);
    }
    return turns;
  });

/** The review's "You played" is the log's account of the same turn, or of the rest of it. Returns how many turns it told. */
async function tellsWhatTheLogTells(page: Page, logged: Record<string, string[]>): Promise<number> {
  const rows = await page.locator(".review tbody tr").evaluateAll((rows) =>
    rows.slice(1).map((r) => ({
      turn: r.children[0]!.textContent!.match(/^Turn (\d+)/)![1]!,
      whole: !r.children[0]!.textContent!.includes("after"),
      you: [...r.children[2]!.querySelectorAll(".move")].map((m) => m.textContent!),
      text: r.children[2]!.textContent!,
    })),
  );
  const told = rows.filter((r) => !r.text.endsWith("The same as the bot"));
  for (const { turn, whole, you } of told) {
    const turnInTheLog = logged[turn]!;
    if (!whole) expect(you.length, `turn ${turn}`).toBeLessThan(turnInTheLog.length);
    expect(you, `turn ${turn}`).toEqual(whole ? turnInTheLog : turnInTheLog.slice(turnInTheLog.length - you.length));
  }
  return told.filter((r) => r.whole).length;
}

test("copies of a card, the marks and the heading of the review", () => {
  const swap = (bits: string) => [...bits].map((b) => b === "1") as Swap;
  // Which of two copies goes back is no difference: it is shown where you sent one back.
  expect(alignSwap(["x", "x", "y", "z"], swap("1000"), swap("0100"))).toEqual(swap("0100"));
  expect(alignSwap(["x", "x", "y", "z"], swap("1010"), swap("0001"))).toEqual(swap("1010"));
  expect(alignSwap(["x", "y", "x", "x"], swap("1010"), swap("0011"))).toEqual(swap("0011"));
  expect(alignSwap(["x", "y", "x", "x"], swap("1111"), swap("0000"))).toEqual(swap("1111"));

  const mulligan = (cost: number | null): MulliganReview => ({ startAt: 0, cards: [], yours: swap("0000"), bots: swap("0001"), cost });
  const turn = (turn: number, cost: number, more: Partial<TurnReview> = {}): TurnReview => ({
    turn, startAt: 10 * turn, after: null, same: false, cost, error: 0.01, deals: 64, missedLethal: false,
    you: [], better: [], hisSteps: [], botActions: [], hisLuck: null, botLuck: null, ...more,
  });
  const read = (...args: Parameters<typeof reviewTable>) => {
    const { heading, rows } = reviewTable(...args);
    return [heading.replaceAll("\u00a0", " "), ...rows.filter((r) => r.expensive).map((r) => r.turn)];
  };
  expect(read(null, [], false)).toEqual(["Your decisions, compared with the bot’s"]);
  expect(read(mulligan(null), [], false)).toEqual(["Your decisions, compared with the bot’s"]);
  expect(read(mulligan(0.01), [turn(1, 0)], false)).toEqual(["No costly decision so far"]);
  expect(read(mulligan(0.01), [turn(1, 0), turn(2, -0.05)], true)).toEqual(["No costly decision"]);
  expect(read(mulligan(0.06), [turn(1, -0.05)], false)).toEqual(["Your most expensive decision so far: mulligan (-6 %)", 0]);
  expect(read(mulligan(0.06), [turn(1, -0.05), turn(2, 0.01)], true)).toEqual(["Your most expensive decision: mulligan (-6 %)", 0]);
  expect(read(mulligan(0.03), [turn(1, 0.04), turn(2, 0.02), turn(3, 0.2), turn(4, 0.05)], true)).toEqual([
    "Your most expensive decisions: turn 1 (-4 %), turn 3 (-20 %), turn 4 (-5 %)", 1, 3, 4,
  ]);
  expect(reviewTable(mulligan(-0.05), [], true).rows[0]).toMatchObject({ cost: "+5 %", note: "better than the bot" });
  // The game record names every decision that says "better than the bot".
  expect(reviewRecord(mulligan(-0.05), [turn(1, -0.01), turn(2, -0.3), turn(3, 0.2)]).better).toEqual([0, 2]);
  expect(reviewRecord(mulligan(null), [turn(1, 0)])).toMatchObject({ better: [], mulligan: null });

  // After luck in the same turn comes another decision, named after the move that luck had a part in.
  const lucky = (name: string) => [{ key: 0, seat: "a", act: "play", form: null, who: { name }, at: [], only: false, luck: true }] as Compared[];
  const long = [
    turn(7, 0.03, { you: lucky("Missile") }),
    turn(7, 0, { startAt: 72, after: 71, you: lucky("Missile") }),
    turn(7, 0.1, { startAt: 74, after: 73, you: lucky("Fairy") }),
    turn(7, -0.04, { startAt: 76, after: 75 }),
    turn(8, 0, {}),
  ];
  expect(reviewTable(null, long, true).rows.map(({ turn, after, cost }) => [turn, after, cost])).toEqual([
    [7, null, "-3 %"],
    [7, "the 2nd Missile", "-10 %"], // the decision after the first one cost nothing: it has no row
    [7, "Fairy", "+4 %"],
    [8, null, "even"],
  ]);
  expect(read(null, long, true)).toEqual(["Your most expensive decisions: turn 7 (-3 %), turn 7 after the 2nd Missile (-10 %)", 7, 7]);
  // The game record has them all, and names a turn once.
  const record = reviewRecord(null, [...long, turn(7, -0.05, { startAt: 78, after: 77 })]);
  expect(record.turns.map(({ at, after }) => [at, after])).toEqual([[70, null], [72, 71], [74, 73], [76, 75], [80, null], [78, 77]]);
  expect(record.better).toEqual([7]);
});

test("two lines of play: marked is what only one of them has, or has at another place", () => {
  const line = (moves: string) =>
    [...moves].map((name, key): MoveLine => ({ key, seat: "a", act: "play", form: null, who: { name }, at: [] }));
  // Capitals are marked.
  const read = (you: string, better: string) => {
    const { you: a, better: b } = compareLines(line(you), line(better));
    return [a, b].map((moves) => moves.map(({ who, only }) => (only ? who.name.toUpperCase() : who.name)).join(""));
  };
  expect(read("abc", "abc")).toEqual(["abc", "abc"]);
  expect(read("abc", "axc")).toEqual(["aBc", "aXc"]);
  expect(read("abcd", "acdb")).toEqual(["aBcd", "acdB"]);
  expect(read("", "ab")).toEqual(["", "AB"]);
  expect(read("aab", "ab")).toEqual(["aAb", "ab"]);
  // The same card on another target is another move.
  const aimed = (name: string): MoveLine[] => [{ ...line("a")[0]!, at: [{ name }] }];
  expect(compareLines(aimed("x"), aimed("y")).you[0]!.only).toBe(true);
});

test("luck in a line: it ends what is compared", () => {
  const line = (moves: string) =>
    [...moves].map((name, i): MoveLine => ({ key: 2 * i, seat: "a", act: "play", form: null, who: { name }, at: [] }));
  // Capitals are marked, * is luck, what follows it is in brackets.
  const read = (you: string, better: string, luck: { you: number | null; better: number | null }) => {
    const tell = (moves: Compared[]) =>
      moves.map(({ who: { name }, only, luck, later }) => (later ? `(${name})` : (only ? name.toUpperCase() : name) + (luck ? "*" : ""))).join("");
    const lines = compareDecision(line(you), line(better), luck);
    return [tell(lines.you), tell(lines.better)];
  };
  expect(read("abc", "abx", { you: null, better: null })).toEqual(["abC", "abX"]);
  expect(read("abcd", "abd", { you: 2, better: null })).toEqual(["ab*(c)(d)", "abD"]);
  // Step 3 picks a target for the move of step 2.
  expect(read("abcd", "axcd", { you: 3, better: 0 })).toEqual(["aB*(c)(d)", "a*(x)(c)(d)"]);
  expect(read("ab", "ab", { you: 2, better: 2 })).toEqual(["ab*", "ab*"]);
});

test("from the review into a turn and back to the review", async ({ page }) => {
  test.setTimeout(180_000);
  const errors = await openTable(page);
  const { end } = await finishedMatch(page, { deckA: "wgp-rune-test-subject" }); // luck has a part in most of its turns
  const actions = () => page.evaluate(() => window.__arena2!.actions());
  const match = await actions();
  const rows = page.locator(".review tbody tr");
  const marked = page.locator('.review tr[aria-current="true"] td:first-child');
  const table = () => page.evaluate(() => ({ turn: window.__arena2!.full()!.turn, active: window.__arena2!.full()!.active }));

  await button(page, "Review my turns").click();
  // Straight into the first turn, while the others are still being looked at.
  await rows.nth(1).getByRole("button", { name: "Open" }).click();
  await expect(page.locator(".review")).toHaveCount(0);
  expect(await table()).toEqual({ turn: 1, active: "a" });
  // One step on is what was played then.
  const { length: begin } = await actions();
  await button(page, "Redo").click();
  const { length: on } = await actions();
  expect(on).toBeGreaterThan(begin);
  expect(await actions()).toEqual(match.slice(0, on));
  await button(page, "Undo").click();
  expect((await actions()).length).toBe(begin);
  // Played differently this time. The bot answers by itself, and Redo knows no more.
  await page.locator(".dial-button").click();
  await yourMove(page);
  expect(await table()).toEqual({ turn: 2, active: "a" });
  await expect(button(page, "Redo")).toBeDisabled();
  await button(page, "Back to review").click();
  await expect(marked).toHaveText("Turn 1");
  expect(await tableHash(page)).toBe(end);

  // The review goes on where it stopped, and nothing in it is lost.
  await expect(page.locator(".review-progress")).toHaveText(/^(\d+) of \1 turns$/, { timeout: 120_000 });
  const turns = await rows.locator("td:first-child").allTextContents();
  expect(turns.length).toBeGreaterThan(3);

  // A decision that follows luck in the same turn: the table is as it was after that luck.
  const later = await page.evaluate(() => {
    const { review } = window.__arena2!;
    const turns = review.state.get().turns!;
    const later = turns.rows.find(({ after }) => after != null)!;
    // As if it had been costly: only then has it a row.
    review.state.set({ turns: { ...turns, rows: turns.rows.map((r) => (r === later ? { ...r, cost: 0.2 } : r)) } });
    return later;
  });
  const row = rows.filter({ has: page.locator("td:first-child small") }).first();
  const name = `Turn ${later.turn} after `;
  await expect(row.locator("td:first-child")).toHaveText(new RegExp(`^${name}`));
  await row.getByRole("button", { name: "Open" }).click();
  expect(await table()).toEqual({ turn: later.turn, active: "a" });
  expect((await actions()).length).toBe(later.startAt);
  await button(page, "Back to review").click();
  expect(await tableHash(page)).toBe(end);
  await expect(rows.locator("td:first-child")).toHaveText(turns);

  // Another turn, played out to the end this time: the result knows the way back too.
  await rows.last().getByRole("button", { name: "Open" }).click();
  expect(turns.at(-1)).toMatch(new RegExp(`^Turn ${(await table()).turn}\\b`));
  await playOut(page);
  const result = page.locator(".dialog--result");
  await expect(result.getByRole("button")).toHaveText(["Back to review", "See the table", "Undo"]);
  await result.getByRole("button", { name: "Back to review" }).click();
  await expect(marked).toHaveText(turns.at(-1)!);
  await expect(marked).toBeInViewport();
  expect(await rows.locator("td:first-child").allTextContents()).toEqual(turns);

  // Closed, the finished match is as it was; a new one has nothing to do with its review.
  await button(page, "Close").click();
  expect(await tableHash(page)).toBe(end);
  await expect(button(page, "Back to review")).toHaveCount(0);
  await expect(button(page, "Review my turns")).toBeVisible();
  await button(page, "Same seed again").click();
  const [about, now] = await page.evaluate(() => [window.__arena2!.review.state.get().of, window.__arena2!.match.onTable!.id]);
  expect(now).not.toBe(about);
  expect(errors).toEqual([]);
});

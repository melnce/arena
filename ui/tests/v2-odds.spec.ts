/** How often the bot wins a deal that was lost: who plays it out and when, and where that is said. */
import { expect, test, type Page } from "@playwright/test";
import { Game, mixSeed } from "../pkg/arena_wasm.js";
import type { GameCapture, Odds } from "../src/captures.ts";
import { dealSeed } from "../src/review-driver.ts";
import { DEAL_SPEC, REVIEW_SPEC } from "../src/review-spec.ts";
import type { FullState } from "../src/types.ts";
import type { Hooks } from "../v2/src/app/debug.ts";
import { inOrder, keepsOrder } from "../v2/src/model/deal.ts";
import { chanceOf, inPercent, TRIES, wantsOdds } from "../v2/src/model/odds.ts";
import { deck, loadEngine } from "./v2-engine.ts";
import { openTable, playOut, SCREENS, startMatch } from "./v2-helpers.ts";
import { inRecord, openHistory, played, putAway, record, server } from "./v2-records.ts";

const button = (page: Page, name: string) => page.getByRole("button", { name, exact: true });
const result = (page: Page) => page.locator(".dialog--result");
const verdict = (page: Page) => page.locator(".result-chance");
/** A deal for each number. */
const dealOf = (n: number) => inOrder(BigInt(n) << 24n);
/** Two decks whose matches are over soon. */
const DECKS = { deckA: "meta-abyss-aggro", deckB: "meta-rune-spell", mode: "vs-bot", seed: dealOf(7).toString() } as const;
/** The quick bot plays both sides of a deal, and you have lost it. */
const lostDeal = (n: number) => ({ ...played(Number(dealOf(n)), DECKS.deckA, DECKS.deckB), winner: "b" as const });
const LONG = { timeout: 120_000 };

/** `deal`: the seed of the match that begins with it. `staff`: so many workers are there for it. */
type Turn = { deal?: string; policy: string; botsTurn: boolean; reviewed: number; staff: number };
type Watched = { turns: Turn[]; upTo(turns: number): void };

/** Writes down every turn that bots play in a deal. After so many of them the workers hear of no other. */
const watchTurns = (page: Page) =>
  page.addInitScript(() => {
    const turns: Turn[] = [];
    const staff = new Set<Worker>();
    const held: Array<() => void> = [];
    let limit = Infinity;
    const upTo = (many: number) => {
      limit = many;
      for (const send of held.splice(0)) send();
    };
    Object.assign(window, { turns, upTo } satisfies Watched);
    window.Worker = class extends Worker {
      override terminate(): void {
        staff.delete(this);
        super.terminate();
      }
      override postMessage(message: { type?: string; match?: { seed: string }; policy?: string }): void {
        if (message.type !== "playTurn") return super.postMessage(message);
        staff.add(this);
        const send = () => {
          if (turns.length >= limit) return void held.push(send);
          const { match, review } = window.__arena2!;
          const playing = match.session != null && match.session.game.phase() !== "terminal";
          const reviewed = review.state.get().turns?.rows.length ?? 0;
          const botsTurn = playing && !match.humanMayAct;
          turns.push({ deal: message.match?.seed, policy: message.policy!, botsTurn, reviewed, staff: staff.size });
          super.postMessage(message);
        };
        send();
      }
    };
  });
const turns = (page: Page) => page.evaluate(() => (window as unknown as Watched).turns);
const upTo = (page: Page, many: number) => page.evaluate((n) => (window as unknown as Watched).upTo(n), many);
const begun = async (page: Page, seed?: string) => (await turns(page)).filter(({ deal }) => deal && deal === (seed ?? deal)).length;

/** As on the site, only with a quick look at each decision, and with `tries` of each deal by this bot. */
async function openArena(page: Page, tries = 4, policy = "random", cores: number | null = 1): Promise<string[]> {
  await watchTurns(page);
  await page.addInitScript(
    ([tries, policy, cores]) => {
      if (localStorage.getItem("arena2.autoReview") === null) localStorage.setItem("arena2.autoReview", "1");
      Object.defineProperty(window, "__arena2", {
        configurable: true,
        set(hooks: Hooks) {
          Object.defineProperty(window, "__arena2", { value: hooks });
          hooks.quickReviews(cores);
          Object.assign(hooks.odds.effort, { tries, policy });
        },
      });
    },
    [tries, policy, cores] as const,
  );
  const errors = await openTable(page);
  page.on("console", (m) => /^(no review of match|the deal of match)/.test(m.text()) && errors.push(m.text()));
  return errors;
}

const onTable = (page: Page) => page.evaluate(() => window.__arena2!.match.onTable!.id!);
const waiting = (page: Page) => page.evaluate(() => window.__arena2!.backlog.state.get().waiting);
const kept = async (page: Page, id: string) => (await inRecord(page)).find(({ capture }) => capture.session_id === id)?.capture;
const oddsOf = async (page: Page, id: string) => (await kept(page, id))?.odds;

/** You lose this match, on your second turn at the latest all of it is lost. */
async function lose(page: Page): Promise<string> {
  await startMatch(page, DECKS);
  await playOut(page, "first-legal");
  await expect(page.getByRole("heading", { name: "The bot wins" })).toBeVisible();
  return onTable(page);
}

/** The same by the engine alone: one bot for both sides, only the other side swaps what it swapped in the match. */
function playedOut({ seed, deckA, deckB, first, actions, humanSide: you }: GameCapture, tries: number, policy: string): Odds {
  loadEngine();
  const known = actions.find((step) => "mulligan" in step && step.mulligan.player !== you)!;
  let won = 0;
  for (let n = 0; n < tries; n++) {
    const game = new Game(seed, JSON.stringify(deckA), JSON.stringify(deckB), first);
    for (let move = 0; game.phase() !== "terminal"; move++) {
      const swaps = game.phase() === "mulligan" && game.acting() !== you;
      game.apply(swaps ? JSON.stringify(known) : game.botAction(policy, mixSeed(dealSeed(seed, n), String(move))));
    }
    won += game.winner() === you ? 1 : 0;
    game.free();
  }
  return { won, of: tries, policy };
}

test("a lost deal is worth what the small bot makes of it, a won or a ranked one is not asked about", () => {
  const chances = Array.from({ length: TRIES + 1 }, (_, won) => chanceOf({ won, of: TRIES }));
  expect(chances.every((chance, won) => won === 0 || chance > chances[won - 1]!), "the more it wins the better").toBe(true);
  expect([0, 12, 24].map((won) => inPercent(chanceOf({ won, of: 24 }))), "it is surer than it should be").toEqual([10, 50, 90]);
  const match = record(lostDeal(1));
  expect(wantsOdds(match)).toBe(true);
  expect(wantsOdds({ ...match, humanSide: "b" }), "won").toBe(false);
  expect(wantsOdds({ ...match, final: false, winner: null }), "left").toBe(false);
  expect(wantsOdds({ ...match, winner: null }), "a draw").toBe(false);
  expect(wantsOdds({ ...match, source: "ranked" })).toBe(false);
  expect(wantsOdds({ ...match, retry: { of: "session000", from: 9 } }), "the same deal once more").toBe(false);
  expect(wantsOdds({ ...match, seed: "1" }), "the next time other cards come").toBe(false);
});

test("a new match is a deal: with the same seed the same cards come in the same order, whatever is played", async ({ page }) => {
  loadEngine();
  const list = deck("s11-abyss-midrange"); // nothing in it puts a card back or searches the deck
  const play = (seed: bigint, policy: string) => {
    const game = new Game(seed, list, list, "a");
    for (const player of ["a", "b"]) game.apply(JSON.stringify({ mulligan: { player, swap: [true, false, false, true] } }));
    for (let move = 0; game.turn() < 6 && game.phase() !== "terminal"; move++) {
      game.apply(policy === "pass" ? JSON.stringify({ end_turn: { player: game.acting() } }) : game.botAction(policy, String(move)));
    }
    const left = (["a", "b"] as const).map((who) => (JSON.parse(game.full()) as FullState).players[who].deck.map(({ id }) => id));
    game.free();
    return left;
  };
  // Who has drawn more has fewer cards left, but the same at the end.
  const same = (seed: bigint) => {
    const [passed, played] = [play(seed, "pass"), play(seed, "h0")];
    return passed.every((a, i) => a.slice(-played[i]!.length).join() === played[i]!.slice(-a.length).join());
  };
  const numbers = [1, 2, 3, 4, 5, 6, 7, 8];
  expect(numbers.filter((n) => !same(dealOf(n)))).toEqual([]);
  expect(numbers.filter((n) => !same(BigInt(n))).length, "other seeds deal other cards as soon as luck is used").toBeGreaterThan(3);

  await openTable(page);
  const seeds = await page.evaluate(() => {
    const { match } = window.__arena2!;
    const seed = () => match.session!.cfg.seed.toString();
    match.startFromSettings(null);
    const first = seed();
    match.rematch(true);
    const again = seed();
    match.rematch(false);
    const next = seed();
    match.startFromSettings(7n);
    return [first, again, next, seed()];
  });
  expect(seeds.map((seed) => keepsOrder(BigInt(seed)))).toEqual([true, true, true, false]);
  expect(seeds[1]).toBe(seeds[0]);
  expect(new Set(seeds).size).toBe(3);
  expect(seeds[3]).toBe("7");
});

test("the small bot has the networks and the tables of the served one", () => {
  const of = (spec: string, key: string) => new RegExp(`[:,]${key}=([^,]+)`).exec(spec)?.[1];
  for (const key of ["net", "order", "oorder", "hand", "mull", "mulls", "mullcards", "xrules", "roundbot"]) {
    expect(of(DEAL_SPEC, key), key).toBe(of(REVIEW_SPEC, key));
  }
  expect(of(DEAL_SPEC, "net")).toBeDefined();
});

test("after a lost match bots play its deal out before the review, and the result, the list and the record say how it went", async ({ page }) => {
  test.setTimeout(240_000);
  const requests = await server(page, []);
  const errors = await openArena(page, 12);
  await upTo(page, 30);
  const id = await lose(page);
  await expect(verdict(page)).toHaveText(/^The bot tries this deal with your cards: [1-9]\d* of 12$/, LONG);
  expect((await turns(page)).every(({ reviewed }) => reviewed === 0), "nobody waits for the review").toBe(true);
  expect(await oddsOf(page, id)).toBeUndefined();
  await upTo(page, Infinity);

  await expect(verdict(page)).toContainText("of the time", LONG);
  const match = (await kept(page, id))!;
  const odds = playedOut(match, 12, "random");
  expect(odds.won, "a deal that can go either way").toBeGreaterThan(0);
  expect(odds.won).toBeLessThan(12);
  expect(match.odds).toEqual(odds);
  const percent = inPercent(chanceOf(odds));
  await expect(verdict(page)).toHaveText(`With your cards the bot wins this deal about ${percent} % of the time.`);

  // It goes up with the review.
  await expect.poll(() => waiting(page), LONG).toEqual([]);
  const sent = () => requests.filter((r) => r.method() === "POST").map((r) => r.postDataJSON() as GameCapture);
  await expect.poll(() => sent().at(-1)?.review != null).toBe(true);
  expect(sent().at(-1)!.odds).toEqual(odds);

  await button(page, "Change decks").click();
  await openHistory(page, 1);
  await expect(page.locator(".past-ending")).toHaveText(`Lostwinnable ${percent} %`);

  // Lost once more, this deal is known.
  const before = await begun(page);
  expect(before).toBe(12);
  await button(page, "Close").click();
  await lose(page);
  await expect(verdict(page)).toHaveText(`With your cards the bot wins this deal about ${percent} % of the time.`);
  await expect.poll(() => waiting(page), LONG).toEqual([]);
  expect(await begun(page)).toBe(before);
  await button(page, "Change decks").click();
  await openHistory(page, 2);
  await expect(page.locator(".past-ending")).toHaveText([`Lostwinnable ${percent} %`, `Lostwinnable ${percent} %`]);
  expect(errors).toEqual([]);
});

test("the bot of the next match and an open review go first, and then it goes on from where it was", async ({ page }) => {
  test.setTimeout(240_000);
  const errors = await openArena(page, 12);
  await page.evaluate(() => window.__arena2!.settings.change({ bot: "h0" }));
  await upTo(page, 30);
  const id = await lose(page);
  await expect(verdict(page)).toHaveText(/: [1-9]\d* of 12$/, LONG);
  const soFar = await page.evaluate(() => window.__arena2!.odds.state.get().played);

  // Whoever looks at the review waits for that.
  await button(page, "Review my turns").click();
  await upTo(page, Infinity);
  await expect(page.locator(".review-progress")).toHaveText(/^(\d+) of \1 turns$/, LONG);
  expect(await begun(page), "only what was being played when the review came").toBeLessThan(soFar + 3);
  expect(await oddsOf(page, id)).toBeUndefined();
  await upTo(page, (await turns(page)).length + 60);
  await button(page, "Close").click();
  await expect.poll(async () => (await page.evaluate(() => window.__arena2!.odds.state.get())).played, LONG).toBeGreaterThan(soFar);

  // So does the bot of the next match. What is over by then goes before both of them.
  await button(page, "Rematch").click();
  await upTo(page, Infinity);
  await playOut(page);
  await expect(result(page)).toBeVisible();
  await button(page, "Change decks").click();
  await expect.poll(async () => await oddsOf(page, id), LONG).toBeDefined();
  expect((await turns(page)).filter(({ botsTurn }) => botsTurn), "while the bot is to move").toEqual([]);
  expect(await oddsOf(page, id)).toEqual(playedOut((await kept(page, id))!, 12, "random"));
  const { seed } = (await kept(page, id))!;
  expect(await begun(page, seed), "no try was played twice, but for those that were interrupted").toBeLessThanOrEqual(12 + 3);
  expect(errors).toEqual([]);
});

test("beside the next match it has half of the processor, and without its workers it goes on with others", async ({ page }) => {
  test.setTimeout(180_000);
  await page.addInitScript(() => Object.defineProperty(navigator, "hardwareConcurrency", { get: () => 4 }));
  const errors = await openArena(page, 24, "random", null);
  await upTo(page, 60);
  const id = await lose(page);
  await expect.poll(async () => (await turns(page)).at(-1)?.staff, LONG).toBe(4);
  await expect.poll(async () => (await turns(page)).length, LONG).toBe(60);
  await button(page, "Rematch").click();
  await expect(result(page)).toBeHidden();
  await upTo(page, 90);
  await expect.poll(async () => (await turns(page)).length, LONG).toBe(90);
  expect((await turns(page)).slice(70).map(({ staff }) => staff)).toEqual(Array(20).fill(2));

  await page.evaluate(() => window.__arena2!.review.stop());
  await upTo(page, Infinity);
  await expect.poll(async () => await oddsOf(page, id), LONG).toBeDefined();
  const match = (await kept(page, id))!;
  expect(match.odds).toEqual(playedOut(match, 24, "random"));
  expect(await begun(page, match.seed)).toBeLessThanOrEqual(24 + 4 + 2);
  expect(errors).toEqual([]);
});

test("after a match that was won nobody asks, nor when reviews are switched off", async ({ page }) => {
  test.setTimeout(180_000);
  await openArena(page);
  await startMatch(page, { ...DECKS, policyB: "first-legal", seed: dealOf(10).toString() });
  await playOut(page, "h0");
  await expect(page.getByRole("heading", { name: "You win" })).toBeVisible();
  await expect.poll(() => waiting(page), LONG).toEqual([]);
  await expect(verdict(page)).toHaveCount(0);
  await page.evaluate(() => window.__arena2!.settings.change({ autoReview: false }));
  const id = await lose(page);
  await expect.poll(async () => (await kept(page, id))?.final).toBe(true);
  await button(page, "Change decks").click();
  await openHistory(page, 2);
  await page.waitForTimeout(1000);
  await expect(page.locator(".past-ending")).toHaveText(["Lost", "Won"]);
  expect(await turns(page)).toEqual([]);
});

test("who goes to a trainer meanwhile has its workers, and the deal goes on afterwards", async ({ page }) => {
  test.setTimeout(180_000);
  const errors = await openArena(page, 12);
  await upTo(page, 30);
  const id = await lose(page);
  await expect.poll(async () => (await turns(page)).length, LONG).toBe(30);
  await button(page, "Change decks").click();
  await page.evaluate(() => (window.__arena2!.trainer.effort = { deals: { few: 2, enough: 2, sure: 4, many: 4 }, cores: 1 }));
  await button(page, "Practise mulligans").click();
  await upTo(page, Infinity);
  await page.waitForFunction(() => window.__arena2!.trainer.atRest, null, LONG);
  expect(await page.evaluate(() => window.__arena2!.trainer.state.get().hands.map(({ failed }) => failed))).toEqual([false]);
  expect((await turns(page)).length, "at most the one that was on its way").toBeLessThanOrEqual(31);
  await page.evaluate(() => window.__arena2!.trainer.leave());
  await expect.poll(async () => await oddsOf(page, id), LONG).toEqual(playedOut((await kept(page, id))!, 12, "random"));
  expect(errors).toEqual([]);
});

test("in the list every match of a deal has it, and only those that were lost", async ({ page }) => {
  const errors = await openArena(page);
  const [lost, other] = [lostDeal(6), lostDeal(15)];
  const odds = { won: 9, of: 12, policy: "random" };
  await putAway(page, [
    record({ ...lostDeal(25), patch: "2026-10-28", odds }, 1),
    record(other, 2),
    record(lost, 3),
    record({ ...lost, source: "ranked" }, 4),
    record({ ...lost, winner: "a" }, 5),
    record({ ...lost, winner: null, final: false }, 6),
    record({ ...lost, retry: { of: "session003", from: 8 } }, 7),
    record({ ...lost, odds }, 8),
    record({ ...played(15, DECKS.deckA, DECKS.deckB), winner: "b", odds }, 9),
  ]);
  await openHistory(page, 8);
  const endings = page.locator(".past-ending");
  const winnable = `Lostwinnable ${inPercent(chanceOf(odds))} %`;
  await expect(endings).toHaveText(["Lost", winnable, "Lostretry", "Left", "Won", "Lostranked", winnable, "Lost"]);
  await expect(endings.nth(1).locator("small")).toHaveAttribute("title", /^With your cards the bot wins this deal about \d+ % of the time\.$/);
  await page.getByLabel("Patch").selectOption({ label: "All patches (9)" });
  await expect(endings.last()).toHaveText(winnable);
  // Nobody has just lost one of them.
  await page.waitForTimeout(3500);
  expect(await turns(page)).toEqual([]);
  expect(errors).toEqual([]);
});

test("a deal that cannot be played holds up neither the next one nor the review", async ({ page }) => {
  test.setTimeout(180_000);
  const errors = await openArena(page);
  const [lost, broken] = [lostDeal(6), { ...lostDeal(6), seed: dealOf(99).toString(), deckB: { "1": 40 } }];
  await putAway(page, [record(lost, 1), record(broken, 2)]);
  await page.evaluate(() => window.__arena2!.backlog.add("session001", "session002"));
  await expect.poll(async () => await oddsOf(page, "session001"), LONG).toEqual(playedOut(record(lost), 4, "random"));
  await expect.poll(() => waiting(page), LONG).toEqual([]);
  expect(await oddsOf(page, "session002")).toBeUndefined();
  expect(errors.join()).toContain("the deal of match session002 was not played out");
});

test("the bot for it plays in the page as it does alone", async ({ page }) => {
  test.setTimeout(180_000);
  const errors = await openArena(page, 2, DEAL_SPEC);
  const id = await lose(page);
  await expect(verdict(page)).toContainText("of the time", LONG);
  const match = (await kept(page, id))!;
  expect(match.odds).toEqual(playedOut(match, 2, DEAL_SPEC));
  expect(errors).toEqual([]);
});

test("on every screen the result has a place for it, and no button moves when it comes", async ({ page }) => {
  await openArena(page);
  await lose(page);
  await expect(verdict(page)).toContainText("of the time", LONG);
  for (const [width, height] of SCREENS) {
    await page.setViewportSize({ width, height });
    const faults = await page.evaluate(() => {
      const note = document.querySelector<HTMLElement>(".result-chance")!;
      const body = document.querySelector(".dialog--result .dialog-body")!;
      const shown = note.textContent;
      const tops = ["", "The bot tries this deal with your cards: 12 of 48", "With your cards the bot wins this deal about 100 % of the time."].map((text) => {
        note.textContent = text;
        return document.querySelector(".dialog--result .button")!.getBoundingClientRect().top;
      });
      const { left, right, top, bottom } = note.getBoundingClientRect();
      const fits = left >= 0 && right <= innerWidth && top >= 0 && bottom <= innerHeight && body.scrollHeight <= body.clientHeight + 1;
      note.textContent = shown;
      return [...(fits ? [] : ["it does not fit"]), ...(new Set(tops).size === 1 ? [] : [`the buttons move: ${tops}`])];
    });
    expect(faults, `${width} × ${height}`).toEqual([]);
  }
});

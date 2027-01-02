/** Every match is reviewed by itself: when that begins, what goes first, and that nobody who plays notices it. */
import { expect, test, type Page } from "@playwright/test";
import type { GameCapture } from "../src/captures.ts";
import { Room } from "../src/room.ts";
import { makeGameFromLog, reviewBotSeed } from "../src/review-driver.ts";
import { QUICK_OPENING_SPEC } from "../src/review-spec.ts";
import type { NeutralAction } from "../src/types.ts";
import type { Hooks } from "../v2/src/app/debug.ts";
import { nextReview } from "../v2/src/model/backlog.ts";
import { needsReview } from "../v2/src/model/history.ts";
import { ofBoth } from "../v2/src/model/retry.ts";
import { alignSwap, MULLIGAN, type Swap } from "../v2/src/model/review.ts";
import { loadEngine } from "./v2-engine.ts";
import { openTable, playOut, SCREENS, startMatch, tableHash, takeBack } from "./v2-helpers.ts";
import { inRecord, lookAway, openHistory, played, positions, putAway, record, reviewed, server } from "./v2-records.ts";

const button = (page: Page, name: string) => page.getByRole("button", { name, exact: true });
const result = (page: Page) => page.locator(".dialog--result");
/** Two decks whose matches are over soon, and so are their reviews. */
const DECKS = { deckA: "meta-abyss-aggro", deckB: "meta-rune-spell", mode: "vs-bot" } as const;
/** Up to three matches of five turns each. */
const older = (count: number) => [6, 15, 25].slice(0, count).map((seed, i) => record(played(seed, DECKS.deckA, DECKS.deckB), i + 1));

type Job = {
  review: boolean;
  botsTurn: boolean;
  playing: boolean;
  /** So many of a review's jobs ran then, and so many workers it had. */
  atOnce: number;
  staff: number;
  /** The worker is to hold the match as it was after so many steps. */
  at?: number;
};
type Watched = {
  jobs: Job[];
  reviewers: Set<Worker>;
  /** A review finds so many decisions. Then its workers hear nothing more until it may find more of them. */
  upTo(decisions: number): void;
};

/** Writes down every job of the workers: whose it is, and when it was given. */
const watchJobs = (page: Page) =>
  page.addInitScript(() => {
    const jobs: Job[] = [];
    const running = new Map<number, Worker>();
    const reviewers = new Set<Worker>();
    const held: Array<() => void> = [];
    let limit = Infinity;
    const enough = () => (window.__arena2!.review.state.get().turns?.rows.length ?? 0) >= limit;
    const upTo = (decisions: number) => {
      limit = decisions;
      for (const send of held.splice(0)) send();
    };
    Object.assign(window, { jobs, reviewers, upTo } satisfies Watched);
    window.Worker = class extends Worker {
      constructor(...how: ConstructorParameters<typeof Worker>) {
        super(...how);
        // The first to hear of an answer. Whoever waits for it sends the next job at once.
        this.addEventListener("message", ({ data }) => running.delete(data.id));
        // A worker that is sent home gives none.
        this.addEventListener("error", () => running.forEach((worker, id) => worker === this && running.delete(id)));
      }
      override terminate(): void {
        reviewers.delete(this);
        super.terminate();
      }
      override postMessage(message: { id?: number; type?: string; policy?: string; actions?: unknown[] }): void {
        const { id, type, policy, actions } = message;
        if (type === "prepare" && policy !== "h0") reviewers.add(this);
        const review = reviewers.has(this);
        if (id != null) {
          const { match } = window.__arena2!;
          const playing = match.session != null && match.session.game.phase() !== "terminal";
          if (review) running.set(id, this);
          const botsTurn = playing && !match.humanMayAct;
          jobs.push({ review, playing, botsTurn, atOnce: running.size, staff: reviewers.size, at: type === "prepare" ? actions?.length : undefined });
        }
        const send = () => void (review && enough() ? held.push(send) : super.postMessage(message));
        send();
      }
    };
  });
const jobsGiven = (page: Page) => page.evaluate(() => (window as unknown as Watched).jobs);
const upTo = (page: Page, decisions: number) => page.evaluate((n) => (window as unknown as Watched).upTo(n), decisions);

/** Matches are reviewed by themselves as on the site, only with a quick look at each decision. */
async function openArena(page: Page, cores: number | null = 1): Promise<string[]> {
  await watchJobs(page);
  await page.addInitScript((cores) => {
    if (localStorage.getItem("arena2.autoReview") === null) localStorage.setItem("arena2.autoReview", "1");
    // Before anything has begun, also when the page is opened again.
    Object.defineProperty(window, "__arena2", {
      configurable: true,
      set(hooks: Hooks) {
        Object.defineProperty(window, "__arena2", { value: hooks });
        hooks.quickReviews(cores);
      },
    });
  }, cores);
  const errors = await openTable(page);
  page.on("console", (m) => m.text().startsWith("no review of match") && errors.push(m.text()));
  return errors;
}

const looksAt = (page: Page) =>
  page.evaluate(() => {
    const { of, working, open, turns } = window.__arena2!.review.state.get();
    return { of, working, open, decisions: turns?.rows.length ?? 0 };
  });
const onTable = (page: Page) => page.evaluate(() => window.__arena2!.match.onTable!.id!);
const waiting = (page: Page) => page.evaluate(() => window.__arena2!.backlog.state.get().waiting);
/** The match in the record of this browser. */
const kept = async (page: Page, id: string) => (await inRecord(page)).find(({ capture }) => capture.session_id === id)?.capture;
const decisionsIn = async (page: Page, id: string) => (await kept(page, id))?.review?.turns.length ?? 0;
const isDone = async (page: Page, id: string) => {
  const match = await kept(page, id);
  return !!match && !needsReview(match);
};

/** The matches that are looked at from now on, one after the other. */
async function watchOrder(page: Page): Promise<() => Promise<string[]>> {
  await page.evaluate(() => {
    const { review } = window.__arena2!;
    const order: string[] = [];
    Object.assign(window, { order });
    review.state.subscribe(() => {
      const { of, working } = review.state.get();
      if (of && working && order.at(-1) !== of) order.push(of);
    });
  });
  return () => page.evaluate(() => (window as unknown as { order: string[] }).order);
}
const LONG = { timeout: 120_000 };
/** The review has come so far, with `upTo` before it no further. */
const found = async (page: Page, decisions: number) => {
  await expect.poll(async () => (await looksAt(page)).decisions, LONG).toBe(decisions);
};

test("which match goes next", () => {
  const idle = { of: null, open: false, working: false };
  const at = (of: string, more = {}) => ({ ...idle, of, working: true, ...more });
  expect(nextReview([], null, idle)).toBe(null);
  expect(nextReview(["old", "new"], null, idle), "the latest").toBe("new");
  expect(nextReview(["old", "new"], null, at("old")), "what has been begun is finished first").toBe("old");
  expect(nextReview(["old", "new"], null, at("asked for")), "also what does not wait here").toBe(null);
  expect(nextReview(["old", "new"], null, at("old", { open: true })), "somebody looks at one").toBe(null);
  expect(nextReview(["old"], null, { of: "x", open: true, working: false }), "or reads one").toBe(null);
  const [on, over] = [false, true].map((over) => ({ id: "here", over }));
  expect(nextReview(["old", "here"], on!, idle), "not the one that is being played").toBe("old");
  expect(nextReview(["here"], on!, at("here")), "nor when it goes on after its end").toBe(null);
  expect(nextReview(["here", "old"], over!, idle), "but first when it is over").toBe("here");
  expect(nextReview(["here", "old"], over!, at("old")), "even before one that has been begun").toBe("here");
  expect(nextReview(["old"], over!, { ...idle, of: "here" }), "its review stays at hand while it lies there").toBe(null);
  expect(nextReview(["old"], on!, { ...idle, of: "here" })).toBe("old");
  expect(nextReview(["old"], over!, { ...idle, of: "another" })).toBe("old");
  expect(nextReview(["old"], { id: null, over: true }, idle), "a match that is not in the record").toBe("old");
  expect(nextReview(["old", "was over"], { id: null, over: false }, at("was over")), "one that is taken back").toBe("was over");
});

test("a room lets in as many as it holds, in the order they came", async () => {
  const room = new Room();
  const log: string[] = [];
  const leave = new Map<string, () => void>();
  const enter = (name: string) =>
    room.use(() => {
      log.push(name);
      return new Promise<void>((go) => leave.set(name, go));
    });
  const settle = () => new Promise((go) => setTimeout(go));
  const [a, b] = [enter("a"), enter("b")];
  room.resize(1);
  const [c, d] = [enter("c"), enter("d")];
  await settle();
  expect(log.join("")).toBe("ab");
  leave.get("a")!();
  await a;
  await settle();
  expect(log.join(""), "b is still inside").toBe("ab");
  leave.get("b")!();
  await b;
  await settle();
  expect(log.join("")).toBe("abc");
  room.resize(0);
  leave.get("c")!();
  await c;
  const broken = room.use(() => Promise.reject(new Error("broken")));
  await settle();
  expect(log.join(""), "closed").toBe("abc");
  room.resize(1);
  await settle();
  expect(log.join("")).toBe("abcd");
  leave.get("d")!();
  await d;
  await expect(broken).rejects.toThrow("broken");
  expect(await room.use(async () => "whoever comes after a failure gets in")).toMatch(/gets in/);
});

test("when a match is over its review comes by itself, and the result says what it found", async ({ page }) => {
  test.setTimeout(240_000);
  const requests = await server(page, []);
  const errors = await openArena(page);
  await startMatch(page, { ...DECKS, seed: "7" });
  const id = await onTable(page);
  await page.evaluate(async () => {
    const { match, act, botAction, full, actions } = window.__arena2!;
    while (full()!.turn < 4) {
      if (match.humanMayAct) act(botAction("h0", String(actions().length)));
      else await new Promise((go) => setTimeout(go, 5));
    }
  });
  await lookAway(page);
  await expect.poll(() => waiting(page)).toEqual([id]);
  await page.waitForTimeout(3500);
  expect(await looksAt(page), "not before it is over").toMatchObject({ of: null, working: false });
  await playOut(page);
  const said = page.locator(".result-review");
  await expect(said).toHaveText("Reviewing the mulligan…");
  await expect(said).toHaveText(/^Reviewing turn \d+ of \d+…$/, LONG);
  await expect(page.locator(".review")).toHaveCount(0);
  await expect.poll(() => isDone(page, id), LONG).toBe(true);
  await expect.poll(() => waiting(page)).toEqual([]);
  await expect(said).toHaveText(/^(Your most expensive decision.*|No costly decision)$/);

  // The opening hand was judged in a worker: the choice is the one the bot makes on this thread.
  const { seed, deckA, deckB, first, actions, review } = (await kept(page, id))!;
  expect(actions).toEqual(await page.evaluate(() => window.__arena2!.actions()));
  loadEngine();
  const { at, human, bot } = review!.mulligan!;
  const game = makeGameFromLog(seed, JSON.stringify(deckA), JSON.stringify(deckB), first, actions, at);
  const { mulligan } = JSON.parse(game.botAction(QUICK_OPENING_SPEC, reviewBotSeed(seed, MULLIGAN))) as Extract<NeutralAction, { mulligan: unknown }>;
  const cards = (JSON.parse(game.full()) as { players: { a: { hand: { card: string }[] } } }).players.a.hand.map(({ card }) => card);
  game.free();
  expect(bot).toEqual(alignSwap(cards, mulligan.swap, human as Swap));

  // It went up with the match, once it was whole.
  const sent = () => requests.filter((r) => r.method() === "POST").map((r) => r.postDataJSON() as GameCapture);
  await expect.poll(() => sent().at(-1)?.review?.turns.length).toBe(review!.turns.length);
  expect(sent().map(({ final, review }) => [final, review != null])).toEqual([[false, false], [true, false], [true, true]]);

  // Whoever wants to see all of it has it at once, and with the same words.
  const heading = await said.textContent();
  await button(page, "Review my turns").click();
  await expect(page.locator(".review-progress")).toHaveText(/^(\d+) of \1 turns$/);
  await expect(page.locator(".review h2")).toHaveText(heading!);
  expect((await looksAt(page)).working).toBe(false);
  expect(errors).toEqual([]);
});

test("it goes on beside the next match, keeps out of the bot's way, and leaves the match as it is", async ({ page }) => {
  test.setTimeout(300_000);
  await page.addInitScript(() => Object.defineProperty(navigator, "hardwareConcurrency", { get: () => 4 }));
  const errors = await openArena(page, null);
  await page.evaluate(() => window.__arena2!.settings.change({ bot: "h0" }));
  await upTo(page, 1);
  await startMatch(page, { ...DECKS, seed: "7" });
  await playOut(page);
  const last = await onTable(page);
  await found(page, 1);
  // With other luck the next one may be over before turn 5.
  await button(page, "Same seed again").click();
  await expect(result(page)).toHaveCount(0);
  const now = await onTable(page);
  expect(now).not.toBe(last);
  await upTo(page, Infinity);

  // You take moves back and make them again, which makes the match forget the plans of its bot, and now and then the
  // end of your turn while the bot is thinking. In turn 5 you think for long.
  await page.evaluate(async () => {
    const { match, act, botAction, full, actions } = window.__arena2!;
    for (let ended = 0; full()!.turn < 5; ) {
      for (let n = 0; n < 6; n++) {
        await new Promise((go) => setTimeout(go, match.humanMayAct ? 20 : 5));
        if (!match.humanMayAct) break;
        match.undo();
        match.redo();
      }
      if (!match.humanMayAct) continue;
      const action = botAction("h0", String(actions().length));
      act(action);
      if ("end_turn" in action && ++ended % 2 === 0) match.undo();
    }
  });
  await expect.poll(() => isDone(page, last), LONG).toBe(true);
  expect(await onTable(page), "the same match all the time").toBe(now);
  await expect.poll(() => looksAt(page)).toMatchObject({ of: last, working: false, open: false });

  const jobs = await jobsGiven(page);
  const reviews = jobs.filter(({ review }) => review);
  const most = (playing: boolean) => Math.max(...reviews.filter((job) => job.playing === playing).map(({ atOnce }) => atOnce));
  expect(jobs.filter(({ review, botsTurn }) => !review && botsTurn).length).toBeGreaterThan(10);
  expect(reviews.filter(({ playing }) => playing).length).toBeGreaterThan(100);
  expect(reviews.filter(({ botsTurn }) => botsTurn).length, "while the bot is to move").toBe(0);
  expect([most(false), most(true)], "all cores for nobody else, half of them beside a match").toEqual([4, 2]);
  expect(reviews.at(-1)!.staff, "and no more workers than that").toBe(2);
  expect(await page.evaluate(() => (window as unknown as Watched).reviewers.size), "none when it is through").toBe(0);

  // It has found what it finds when nobody plays.
  const { review, ...match } = (await kept(page, last))!;
  await putAway(page, [{ ...match, session_id: "alone" }]);
  await page.evaluate(() => window.__arena2!.backlog.add("alone"));
  await expect.poll(() => isDone(page, "alone"), LONG).toBe(true);
  const { mulligan, turns } = (await kept(page, "alone"))!.review!;
  expect({ mulligan: review!.mulligan, turns: review!.turns }).toEqual({ mulligan, turns });

  // The match on the table is what the engine alone makes of it.
  const { deckA, deckB } = (await kept(page, last))!;
  const { seed, first, actions } = await page.evaluate(() => {
    const { cfg, actions } = window.__arena2!.match.session!;
    return { seed: cfg.seed.toString(), first: cfg.first, actions };
  });
  expect(await tableHash(page)).toBe(positions({ seed, deckA, deckB, first, actions }).hashes.at(-1));
  expect(errors).toEqual([]);
});

test("the speed test measures the device without it", async ({ page }) => {
  test.setTimeout(240_000);
  const errors = await openArena(page);
  // Enough to do until the end of the test.
  const matches = [1, 2, 3].map((seed) => record(played(seed), seed));
  await putAway(page, matches);
  await page.evaluate((ids) => window.__arena2!.backlog.add(...ids), matches.map(({ session_id }) => session_id));
  const reviews = async () => (await jobsGiven(page)).map(({ review }) => review);
  await expect.poll(async () => (await reviews()).length, LONG).toBeGreaterThan(0);
  await button(page, "Settings").click();
  await page.getByText("Speed test").click();
  const said = page.locator("#benchOutput");
  const run = async (spec: string) => {
    await page.evaluate((spec) => history.replaceState(null, "", `/?localbot=0&benchspec=${spec}`), spec);
    await button(page, "Run").click();
  };

  const before = (await reviews()).length;
  await run("h0");
  await expect(said).toContainText("fingerprint", LONG);
  // Nobody else has anything to do here.
  const jobs = (await reviews()).slice(before);
  const measured = jobs.slice(jobs.indexOf(false), jobs.lastIndexOf(false));
  expect(measured.length).toBeGreaterThan(20);
  expect(measured.filter((review) => review).length).toBe(0);
  const goesOn = async () => {
    const { length } = await reviews();
    await expect.poll(async () => (await reviews()).slice(length).filter((review) => review).length).toBeGreaterThan(20);
  };
  await goesOn();

  // Broken off, it holds nobody up.
  await run("h0:nodes=50000");
  await expect(said).toContainText("1 core: position", LONG);
  await page.getByLabel("Processor cores for the bot").selectOption("1");
  await expect(said).toHaveText(/^error/, LONG);
  await goesOn();
  expect(await waiting(page)).not.toEqual([]);
  expect(errors).toEqual([]);
});

test("what was not finished goes on when the arena is opened again", async ({ page }) => {
  test.setTimeout(240_000);
  const errors = await openArena(page);
  await upTo(page, 3);
  await startMatch(page, { ...DECKS, seed: "7" });
  await playOut(page);
  const id = await onTable(page);
  await expect.poll(() => decisionsIn(page, id), LONG).toBe(3);
  await button(page, "Change decks").click();
  const before = (await kept(page, id))!.review!;
  expect(needsReview((await kept(page, id))!)).toBe(true);
  await page.addInitScript(() => {
    // How much of it is known when it is taken up.
    const poll = setInterval(() => {
      const turns = window.__arena2?.review.state.get().turns;
      if (!turns) return;
      clearInterval(poll);
      Object.assign(window, { takenUpWith: turns.rows.length });
    }, 5);
  });
  await page.reload();
  await expect.poll(() => isDone(page, id), LONG).toBe(true);
  const { turns } = (await kept(page, id))!.review!;
  expect(turns.slice(0, before.turns.length)).toEqual(before.turns);
  expect(await page.evaluate(() => (window as unknown as { takenUpWith: number }).takenUpWith)).toBeGreaterThanOrEqual(before.turns.length);
  await expect.poll(() => waiting(page)).toEqual([]);
  // Nothing has been put in anybody's way for it.
  await expect(page.locator(".review")).toHaveCount(0);
  await expect(button(page, "Start match")).toBeVisible();
  expect(errors).toEqual([]);
});

test("it can be looked at meanwhile, and goes on when it is closed or one of its turns is opened", async ({ page }) => {
  test.setTimeout(240_000);
  const errors = await openArena(page);
  await upTo(page, 1);
  await startMatch(page, { ...DECKS, seed: "7" });
  await playOut(page);
  const id = await onTable(page);
  await found(page, 1);
  await button(page, "Review my turns").click();
  expect(await looksAt(page)).toEqual({ of: id, working: true, open: true, decisions: 1 });
  await expect(page.locator(".review-progress")).toHaveText(/^Looking at turn \d+ of \d+$/);
  await button(page, "Close").click();
  await expect(page.locator(".review")).toHaveCount(0);
  await upTo(page, 3);
  await found(page, 3);

  await button(page, "Review my turns").click();
  const row = page.locator(".review tbody tr").nth(2);
  const turn = await row.locator("td").first().textContent();
  await row.getByRole("button", { name: "Open" }).click();
  await expect(page.locator(".review")).toHaveCount(0);
  expect(await page.evaluate(() => window.__arena2!.match.humanMayAct)).toBe(true);
  expect(await isDone(page, id)).toBe(false);
  await upTo(page, Infinity);
  await expect.poll(() => isDone(page, id), LONG).toBe(true);
  await button(page, "Back to review").first().click();
  await expect(page.locator(".review-progress")).toHaveText(/^(\d+) of \1 turns$/);
  await expect(page.locator(".review tbody tr[aria-current] td").first()).toHaveText(turn!);
  const looked = (await jobsGiven(page)).flatMap(({ review, at }) => (review && at != null ? [at] : []));
  expect(looked.length).toBeGreaterThan(4);
  expect(looked, "nothing was begun twice").toEqual([...new Set(looked)]);
  expect(errors).toEqual([]);
});

test("an older match that somebody opens is finished as well, and a replay has the marks of its own match meanwhile", async ({ page }) => {
  test.setTimeout(180_000);
  const errors = await openArena(page);
  const [unknown, other] = older(2) as [GameCapture, GameCapture];
  await putAway(page, [unknown, reviewed(other, (turn) => ({ cost: turn === 3 ? 0.2 : 0 }))]);
  await upTo(page, 1);
  await openHistory(page, 2); // the latest first
  await page.locator(".past").nth(1).click();
  await expect.poll(() => onTable(page)).toBe(unknown.session_id);
  await button(page, "Review my turns").click();
  await found(page, 1);
  await button(page, "Close").click();
  await button(page, "Match history").click();
  await page.locator(".past").first().click();
  await expect.poll(() => onTable(page)).toBe(other.session_id);
  expect(await looksAt(page)).toEqual({ of: unknown.session_id, working: true, open: false, decisions: 1 });
  const marks = page.locator(".turn[data-costly]");
  const itsOwn = async () => {
    await expect(marks).toHaveCount(1);
    await expect(marks).toHaveAttribute("aria-label", "Your turn 3, -20 %");
  };
  await itsOwn();
  await upTo(page, Infinity);
  await expect.poll(() => isDone(page, unknown.session_id), LONG).toBe(true);
  await itsOwn();
  expect(errors).toEqual([]);
});

test("the match just played goes first, then the ones asked for in the list, whatever is played meanwhile", async ({ page }) => {
  test.setTimeout(300_000);
  const errors = await openArena(page);
  const before = older(3);
  await putAway(page, before);
  await upTo(page, 2);
  const order = await watchOrder(page);
  await openHistory(page, 3);
  await page.getByRole("tab", { name: "Costly turns" }).click();
  const note = page.locator(".unreviewed");
  await expect(note).toHaveText("3 matches have not been reviewed yet. Review them");
  await page.waitForTimeout(3500);
  expect(await looksAt(page), "older ones only when somebody asks").toMatchObject({ of: null, working: false });
  await button(page, "Review them").click();
  await expect(note).toContainText(/Looking at (the mulligan|turn \d+ of \d+)\. You can play meanwhile\.Stop$/);
  await found(page, 2);
  await button(page, "Close").click();

  const [oldest, middle, latest] = before.map(({ session_id }) => session_id) as [string, string, string];
  await startMatch(page, { ...DECKS, seed: "7" });
  await playOut(page, "random");
  const id = await onTable(page);
  await expect.poll(async () => (await looksAt(page)).of, LONG).toBe(id);
  expect(await order(), "one has been begun, and is interrupted").toEqual([latest, id]);
  expect(await decisionsIn(page, latest)).toBe(2);
  expect(await waiting(page)).toEqual([oldest, middle, latest, id]);
  await upTo(page, Infinity);
  await expect.poll(() => isDone(page, id), LONG).toBe(true);
  // Until the table is left its review stays at hand.
  await page.waitForTimeout(500);
  expect((await looksAt(page)).of).toBe(id);
  await button(page, "Change decks").click();
  for (const one of [latest, middle, oldest]) await expect.poll(() => isDone(page, one), LONG).toBe(true);
  await expect.poll(() => waiting(page)).toEqual([]);
  expect(await order(), "the latest first").toEqual([latest, id, latest, middle, oldest]);
  expect(errors).toEqual([]);
});

test("taken back after its end, a match is reviewed all the same, and a retry of it as far as it is new", async ({ page }) => {
  test.setTimeout(300_000);
  const errors = await openArena(page);
  await startMatch(page, { ...DECKS, seed: "15" });
  await upTo(page, 2);
  await playOut(page, "random");
  const lost = await onTable(page);
  await found(page, 2);
  await result(page).getByRole("button", { name: "Undo" }).click();
  await takeBack(page, 4);
  await page.waitForTimeout(1000);
  expect(await looksAt(page), "it goes on").toEqual({ of: lost, working: true, open: false, decisions: 2 });
  await upTo(page, Infinity);
  await expect.poll(() => isDone(page, lost), LONG).toBe(true);

  // A better way from here on.
  const before = (await jobsGiven(page)).length;
  await playOut(page);
  const won = await onTable(page);
  expect(won).not.toBe(lost);
  await expect.poll(() => isDone(page, won), LONG).toBe(true);
  await expect(page.locator(".result-review")).toHaveText(/^(Your most expensive decision.*|No costly decision)$/);
  const [first, { retry, review }] = [(await kept(page, lost))!, (await kept(page, won))!];
  const known = ofBoth(first.review!, retry!);
  expect(known.turns.map(({ turn }) => turn)).toEqual(expect.arrayContaining([1, 2, 3]));
  expect(review!.turns.slice(0, known.turns.length)).toEqual(known.turns);
  expect(review!.mulligan).toEqual(known.mulligan);
  const looked = (await jobsGiven(page)).slice(before).flatMap(({ review, at }) => (review && at !== undefined ? [at] : []));
  expect(Math.min(...looked), "nothing that is known").toBe(retry!.from);
  await expect.poll(() => waiting(page)).toEqual([]);
  expect(errors).toEqual([]);
});

test("switched off, no match is reviewed unless somebody asks, and then only while it is open", async ({ page }) => {
  test.setTimeout(240_000);
  const errors = await openArena(page);
  await upTo(page, 1);
  await startMatch(page, { ...DECKS, seed: "7" });
  await playOut(page);
  const id = await onTable(page);
  await found(page, 1);
  await button(page, "See the table").click();
  await button(page, "Settings").click();
  const toggle = page.getByRole("checkbox", { name: /^Review every match when it is over/ });
  await expect(toggle).toBeChecked();
  await toggle.uncheck();
  // What has been found by then is kept.
  await expect.poll(async () => (await looksAt(page)).working).toBe(false);
  await expect.poll(() => waiting(page)).toEqual([]);
  await page.keyboard.press("Escape");
  await page.locator(".result-tab").click();
  await expect(page.locator(".result-review")).toHaveText("");
  expect(await decisionsIn(page, id)).toBe(1);

  await upTo(page, 2);
  await button(page, "Review my turns").click();
  await found(page, 2);
  await button(page, "Close").click();
  expect((await looksAt(page)).working).toBe(false);

  await page.reload();
  await page.waitForFunction(() => window.__arena2?.match.session != null);
  await playOut(page, "random");
  const next = await onTable(page);
  await expect.poll(async () => (await kept(page, next)) != null).toBe(true);
  await page.waitForTimeout(3500);
  expect([await waiting(page), await decisionsIn(page, next), await decisionsIn(page, id)]).toEqual([[], 0, 2]);
  expect((await looksAt(page)).of).toBe(null);
  expect(errors).toEqual([]);
});

test("one that cannot be reviewed, or brings the page down, keeps nobody waiting", async ({ page }) => {
  test.setTimeout(240_000);
  const [good, bad, other] = older(3) as [GameCapture, GameCapture, GameCapture];
  const nonsense = { attack: { player: "a", attacker_slot: 4, target: "leader" } } as const;
  const broken = { ...other, actions: other.actions.map((step, i) => (i === 20 ? nonsense : step)) };
  await page.addInitScript((queue) => localStorage.getItem("arena2.toReview") ?? localStorage.setItem("arena2.toReview", queue), JSON.stringify({
    // The latest comes last and goes first. `session002` has been begun three times without anybody closing the page.
    [good.session_id]: 0, [bad.session_id]: 3, [broken.session_id]: 0, nowhere: 0,
  }));
  const errors = await openArena(page);
  const order = await watchOrder(page);
  await upTo(page, 1);
  await putAway(page, [good, bad, broken]);
  await expect.poll(() => waiting(page), { timeout: 15_000 }).toEqual([good.session_id]);
  await expect.poll(async () => (await looksAt(page)).of).toBe(good.session_id);
  const tries = () => page.evaluate((id) => JSON.parse(localStorage.getItem("arena2.toReview")!)[id] as number, good.session_id);
  // Counted as long as the page is in front: whoever closes it has not lost it to a crash.
  await expect.poll(tries).toBe(1);
  const show = (hidden: boolean) =>
    page.evaluate((hidden) => {
      Object.defineProperty(document, "hidden", { configurable: true, get: () => hidden });
      document.dispatchEvent(new Event("visibilitychange"));
    }, hidden);
  await show(true);
  expect(await tries()).toBe(0);
  await show(false);
  expect(await tries()).toBe(1);
  await upTo(page, Infinity);
  await expect.poll(() => isDone(page, good.session_id), LONG).toBe(true);
  await expect.poll(() => waiting(page)).toEqual([]);
  expect(await order(), "nothing was looked at in vain").toEqual([good.session_id]);
  expect(errors).toEqual([]);
});

test("without workers it never holds up the page, unless somebody waits for it", async ({ page }) => {
  test.setTimeout(180_000);
  await page.addInitScript(() => {
    window.Worker = class extends Worker {
      constructor(_url: string | URL, options?: WorkerOptions) {
        super("data:text/javascript,throw 'no worker'", options);
      }
    };
  });
  await openArena(page);
  await startMatch(page, { ...DECKS, seed: "7" });
  await playOut(page);
  const id = await onTable(page);
  await expect.poll(async () => (await kept(page, id))?.final, LONG).toBe(true);
  await page.waitForTimeout(3500);
  await expect.poll(() => waiting(page), LONG).toEqual([]);
  expect((await looksAt(page)).decisions).toBe(0);
  await expect(page.locator(".result-review")).toHaveText("");
  await button(page, "Review my turns").click();
  await expect.poll(async () => (await looksAt(page)).decisions, LONG).toBeGreaterThan(0);
});

test("the result keeps its place on every screen, with and without a word about the review", async ({ page }) => {
  await openArena(page);
  await startMatch(page, { ...DECKS, seed: "7" });
  await playOut(page);
  await expect(result(page)).toBeVisible();
  const heading = "Your most expensive decisions: mulligan (-12 %), turn 7 after Mysterian Missile (-10 %), turn 10 after the 2nd Mysterian Missile (-18 %)";
  for (const [width, height] of SCREENS) {
    await page.setViewportSize({ width, height });
    const [without, withIt] = await page.evaluate((heading) => {
      const note = document.querySelector<HTMLElement>(".result-review")!;
      const top = () => document.querySelector(".dialog--result .button")!.getBoundingClientRect().top;
      const shown = note.textContent;
      note.textContent = "";
      const without = top();
      note.textContent = "Reviewing turn 3 of 9…";
      const withIt = top();
      note.textContent = shown;
      return [without, withIt] as const;
    }, heading);
    expect(withIt, `${width}x${height}: the buttons stay where they are`).toBe(without);
    const body = await page.locator(".dialog--result .dialog-body").evaluate((el, heading) => {
      const note = el.querySelector<HTMLElement>(".result-review")!;
      const shown = note.textContent;
      note.textContent = heading;
      const { left, right, top, bottom } = note.getBoundingClientRect();
      const fits = left >= 0 && right <= innerWidth && top >= 0 && bottom <= innerHeight && el.scrollHeight <= el.clientHeight + 1;
      note.textContent = shown;
      return fits;
    }, heading);
    expect(body, `${width}x${height}: the longest heading`).toBe(true);
  }
});

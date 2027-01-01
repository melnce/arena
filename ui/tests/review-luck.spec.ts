/** Luck in "Review my turns": it ends a decision, and how it fell counts for nobody. */
import { expect, test } from "@playwright/test";
import {
  costOf,
  humanTurnsFromLog,
  judge,
  makeGameFromLog,
  planOf,
  reviewTurn,
  reviewValueSeed,
  type Decision,
  type Look,
  type ReviewLog,
} from "../src/review-driver.ts";
import { FULL_REVIEW, judgeSpec, QUICK_REVIEW, thinkingJudgeSpec } from "../src/review-spec.ts";
import { careful, isEven, lead, unpackPlayedOn } from "../src/review-values.ts";
import type { LogStep, NeutralAction } from "../src/types.ts";
import { deck, loadEngine, playMatch } from "./v2-engine.ts";
import { openTable } from "./v2-helpers.ts";

const [RUNE, FOREST] = ["wgp-rune-test-subject", "wgp-forest-combo"];
/** The quick bot of these tests plays a turn on as it was planned. Its judge thinks again after luck. */
const JUDGE = `${QUICK_REVIEW.spec},planadapt=2`;

const logOf = (seed: number, actions: LogStep[]): ReviewLog => ({
  seed: String(seed),
  deckA: deck(RUNE),
  deckB: deck(FOREST),
  first: "a",
  actions,
  human: "a",
});

function positionAfter({ seed, deckA, deckB, first }: ReviewLog, actions: LogStep[]) {
  return makeGameFromLog(seed, deckA, deckB, first, actions);
}

function hashAfter(log: ReviewLog, actions: LogStep[]): string {
  const game = positionAfter(log, actions);
  const hash = game.hash();
  game.free();
  return hash;
}

/** The decisions of the last turn in the log, without workers. */
async function decisionsIn(log: ReviewLog): Promise<Decision[]> {
  const span = humanTurnsFromLog(log.seed, log.deckA, log.deckB, log.first, log.actions, log.human).at(-1)!;
  const found: Decision[] = [];
  const how = { ...QUICK_REVIEW, poolAt: async () => null, abort: () => false };
  for await (const decision of reviewTurn(log, span, how)) found.push(decision);
  return found;
}

/** This line with new luck in its last step: two ways it may end, neither as with the old luck. Null if it has not so many. */
function twoLucks(before: ReviewLog, line: LogStep[]): [LogStep[], LogStep[]] | null {
  const ends = new Map([[hashAfter(before, [...before.actions, ...line]), line]]);
  for (let n = 1; n <= 30 && ends.size < 3; n++) {
    const steps = [...line.slice(0, -1), { reseed: String(n) }, line.at(-1)!];
    const end = hashAfter(before, [...before.actions, ...steps]);
    if (!ends.has(end)) ends.set(end, steps);
  }
  const [, a, b] = ends.values();
  return a && b ? [a, b] : null;
}

/** What the first decision of this turn must cost when the lines go on like this from here. */
function costFrom(here: ReviewLog, turn: number, his: LogStep[], bot: LogStep[]): Pick<Decision, "cost" | "error"> {
  const game = positionAfter(here, here.actions);
  const [a, b] = [bot, his].map((line) =>
    Array.from({ length: QUICK_REVIEW.deals.most }, (_, n) =>
      unpackPlayedOn(game.roundsLookWorld(JUDGE, planOf(game, line), reviewValueSeed(here.seed, turn), (1 << 20) + n)),
    ),
  );
  game.free();
  const { by, error } = lead(a!, b!);
  return { cost: careful(by, error), error };
}

const endTurn = { end_turn: { player: "a" } } as NeutralAction;

/** Positions at the start of your turns, from the bot's own matches. */
function* turnStarts(): Generator<ReviewLog> {
  loadEngine();
  for (let seed = 1; seed <= 20; seed++) {
    let log: LogStep[] = [];
    for (const step of playMatch(RUNE, FOREST, seed)) log = [...step.log];
    const { seed: s, deckA, deckB, first, human } = logOf(seed, log);
    for (const { startAt } of humanTurnsFromLog(s, deckA, deckB, first, log, human)) yield logOf(seed, log.slice(0, startAt));
  }
}

test("the bot's own play with other luck costs nothing, and what follows is the next decision", async () => {
  test.setTimeout(240_000);
  let found = 0;
  for (const start of turnStarts()) {
    // What the bot plays here, up to the first step that luck has a part in.
    const [{ botActions, botLuck }] = (await decisionsIn({ ...start, actions: [...start.actions, endTurn] })) as [Decision];
    // New luck before the first step would belong to the time before the turn.
    const lucks = botLuck ? twoLucks(start, botActions.slice(0, botLuck + 1)) : null;
    if (!lucks) continue;
    for (const line of lucks) {
      const [first, second] = await decisionsIn({ ...start, actions: [...start.actions, ...line, endTurn] });
      const at = start.actions.length;
      expect(first).toMatchObject({ startAt: at, after: null, cost: 0, deals: 0, hisLuck: line.length - 1, botLuck });
      if (second) expect(second).toMatchObject({ startAt: at + line.length, after: at + line.length - 1 });
    }
    if (++found === 2) return;
  }
  throw new Error("luck had no part in the bot's play");
});

test("luck that fell alike is no difference: only what follows it is judged", async () => {
  test.setTimeout(240_000);
  let found = 0;
  for (const start of turnStarts()) {
    const [{ turn, botActions, botLuck }] = (await decisionsIn({ ...start, actions: [...start.actions, endTurn] })) as [Decision];
    if (botLuck == null || botActions.length === botLuck + 1) continue;
    // The same turn to its end is the bot's own: one decision, and nothing to it.
    const whole = await decisionsIn({ ...start, actions: [...start.actions, ...botActions, endTurn] });
    expect(whole).toEqual([expect.objectContaining({ same: true, cost: 0, deals: 0, hisLuck: null, botLuck: null })]);

    // Ended right after its first luck, the rest of the bot's line is missing. Both are played on from there.
    const here = { ...start, actions: [...start.actions, ...botActions.slice(0, botLuck + 1)] };
    const cut = await decisionsIn({ ...here, actions: [...here.actions, endTurn] });
    expect(cut).toEqual([expect.objectContaining({ hisLuck: null, ...costFrom(here, turn, [], botActions.slice(botLuck + 1)) })]);
    if (++found === 2) return;
  }
  throw new Error("luck had no part in the bot's play");
});

test("the judge thinks again after luck, whatever the served bot does", () => {
  const notJudge = (key: string) =>
    !["planadapt=", "endcap=", "endsd=", "planopen="].some((own) => key.startsWith(own));
  for (const bot of [
    FULL_REVIEW.spec,
    "h0:nodes=1,planadapt=1,depth=3",
    "h0:nodes=1,planadapt=2",
    "h0:nodes=1,endcap=5,endsd=27",
    "h0:nodes=1,planopen=1",
  ]) {
    const keys = judgeSpec(bot).split(",");
    expect(keys.filter((key) => key.startsWith("planadapt="))).toEqual(["planadapt=2"]);
    expect(keys.filter((key) => key.startsWith("endcap="))).toEqual([]);
    expect(keys.filter((key) => key.startsWith("endsd="))).toEqual([]);
    expect(keys.filter((key) => key.startsWith("planopen="))).toEqual([]);
    expect(keys.filter(notJudge)).toEqual(bot.split(",").filter(notJudge));
  }
  expect(judgeSpec(QUICK_REVIEW.spec)).toBe(JUDGE);
  expect(judgeSpec(FULL_REVIEW.spec).includes("endcap=")).toBe(false);
  // The longer games of the first three turns are as good for the judge as for the bot.
  expect(judgeSpec(FULL_REVIEW.spec)).toContain(",earlycap=7");
});

test("the judge for lines with luck is the same one with a bot that thinks, and more games in each deal", () => {
  const spec = thinkingJudgeSpec(FULL_REVIEW.spec);
  expect(spec).toBe(`${judgeSpec(FULL_REVIEW.spec)},finbot=h0-finish-v1`);
  // After the first three turns `earlycap` no longer applies; capped deals there need not pack as whole-game counts.
  const starts = turnStarts();
  for (let n = 0; n < 3; n++) starts.next();
  const start = starts.next().value!;
  const game = positionAfter(start, start.actions);
  try {
    // A turn that is ended at once leaves nothing to think about.
    const won = Array.from({ length: 8 }, (_, n) => {
      const deal = game.roundsLookWorld(spec, planOf(game, []), "7", (1 << 20) + n);
      return unpackPlayedOn(deal).result * FULL_REVIEW.thinking!.games!;
    });
    // Whole numbers of games (the engine rounds to half a percent), and it plays no fewer than the page believes.
    for (const games of won) expect(Math.abs(games - Math.round(games))).toBeLessThan(0.1);
    expect(won.some((games) => Math.round(games) % 2 === 1)).toBe(true);
  } finally {
    game.free();
  }
});

test("a line that may look worse only because of its luck is judged once more, by the bot that thinks", async () => {
  const effort = { spec: QUICK_REVIEW.spec, deals: { first: 16, most: 16 }, thinking: { first: 8, most: 8 } };
  /** Of eight deals `his` and `bot` win so many: by the quick judge, and by the thinking one. */
  const ask = async (quick: number[], thought: number[], luck: { his: boolean; bot: boolean }, how: typeof effort | typeof QUICK_REVIEW = effort) => {
    const asked: string[] = [];
    const look = (spec: string, nth: number): Look => {
      expect(spec).toBe(nth === 0 ? judgeSpec(how.spec) : thinkingJudgeSpec(how.spec));
      return async (plans, worlds) => {
        expect(plans).toEqual(["his", "bot"]);
        asked.push(nth === 0 ? "quick" : "thinking");
        // Won and lost, and the word after four half-turns says so too.
        return worlds.map((_, n) => (nth === 0 ? quick : thought).map((wins) => (n % 8 < wins ? 440 : -440)));
      };
    };
    return { ...(await judge(["his", "bot"], luck, how, look)), asked };
  };
  const [none, his, bot] = [{ his: false, bot: false }, { his: true, bot: false }, { his: false, bot: true }];
  // His line looks worse, and luck has a part in it: with some thinking it is as good.
  expect(await ask([1, 7], [6, 6], his)).toMatchObject({ cost: 0, deals: 8, asked: ["quick", "thinking"] });
  // "Better than the bot", but only as long as nobody thinks after the bot's luck.
  expect(await ask([7, 1], [6, 6], bot)).toMatchObject({ cost: 0, deals: 8, asked: ["quick", "thinking"] });
  // It stands.
  const stands = await ask([1, 7], [1, 7], his);
  expect(stands.asked).toEqual(["quick", "thinking"]);
  expect(stands.cost).toBeGreaterThan(0.2);
  // The luck is in the line that looks better: it would only look better still. Or there is none, or nothing to it.
  for (const luck of [bot, none]) expect((await ask([1, 7], [6, 6], luck)).asked).toEqual(["quick"]);
  for (const luck of [his, none]) expect((await ask([7, 1], [6, 6], luck)).asked).toEqual(["quick"]);
  expect(await ask([4, 4], [1, 7], { his: true, bot: true })).toMatchObject({ cost: 0, asked: ["quick"] });
  // The reviews of the tests have no such judge.
  expect((await ask([1, 7], [6, 6], his, QUICK_REVIEW)).asked).toEqual(["quick"]);
});

test("the bot that thinks is asked only where there are workers for it", async () => {
  test.setTimeout(240_000);
  // Nobody else plays on a single deal.
  const how = { ...QUICK_REVIEW, thinking: { first: 1, most: 1 }, poolAt: async () => null, abort: () => false };
  for (const start of turnStarts()) {
    const game = positionAfter(start, start.actions);
    const legal = JSON.parse(game.legal()) as NeutralAction[];
    game.free();
    const action = legal.find((action) => !("end_turn" in action) && twoLucks(start, [action]) != null);
    if (!action) continue;
    const { seed, deckA, deckB, first, human } = start;
    const log = { ...start, actions: [...start.actions, action, endTurn] };
    const span = humanTurnsFromLog(seed, deckA, deckB, first, log.actions, human).at(-1)!;
    for await (const { cost, deals, hisLuck } of reviewTurn(log, span, how)) {
      expect([0, QUICK_REVIEW.deals.most]).toContain(deals);
      if (cost > 0 && hisLuck != null) return; // with workers it would have been asked here
    }
  }
  throw new Error("no line with luck looked worse");
});

/** What the judge says of ending the `nth` of your turns at once, in the deals that five half-turns do not decide. */
function longDeals(nth: number): number[] {
  const judge = judgeSpec(FULL_REVIEW.spec);
  const short = `${judge.replace(",earlycap=7", "")},endcap=5`;
  const starts = turnStarts();
  for (let n = 1; n < nth; n++) starts.next();
  const start = starts.next().value!;
  const game = positionAfter(start, start.actions);
  try {
    const plan = planOf(game, []);
    const seed = reviewValueSeed(start.seed, nth);
    return Array.from({ length: 24 }, (_, n) => (1 << 20) + n)
      .filter((world) => Math.round(game.roundsLookWorld(short, plan, seed, world) / 400) >= 2)
      .map((world) => unpackPlayedOn(game.roundsLookWorld(judge, plan, seed, world)).result);
  } finally {
    game.free();
  }
}

test("the judge of FULL_REVIEW plays a long game to a winner, but not in the first three turns", () => {
  test.setTimeout(120_000);
  loadEngine();
  expect(judgeSpec(FULL_REVIEW.spec).includes("endcap=")).toBe(false);
  const decided = (result: number) => result === 0 || result === 1;
  const fourth = longDeals(4);
  expect(fourth.length).toBeGreaterThan(0);
  expect(fourth.every(decided)).toBe(true);
  // There the networks are asked after seven half-turns.
  expect(longDeals(1).some((result) => !decided(result))).toBe(true);
});

test("deals are played until the cost is clear", async () => {
  /** Two lines, his winning four of ten deals and the bot's more. In three of four deals they share their luck. */
  const judgeDeals = async (more: number, ms?: number) => {
    let seed = 7;
    const random = () => (seed = (seed * 48271) % 2147483647) / 2147483647;
    let dealt = 0;
    const look = async (plans: string[], worlds: number[]) => {
      expect(plans).toEqual(["his", "bot"]);
      return worlds.map((world) => {
        expect(world).toBe((1 << 20) + dealt++);
        const [luck, apart] = [random(), random() < 0.25];
        return [0.4, 0.4 + more].map((chance) => {
          const won = (apart ? random() : luck) < chance ? 1 : -1;
          return won * (400 + 60 * random());
        });
      });
    };
    const judged = await costOf("his", "bot", look, { ...FULL_REVIEW.deals, ms });
    expect(judged.deals).toBe(dealt);
    return judged;
  };
  const [nothing, little, some, much] = [await judgeDeals(0), await judgeDeals(0.04), await judgeDeals(0.2), await judgeDeals(0.4)];
  expect(nothing.cost).toBe(0);
  // It looks like something, but not surely: only that takes all the deals there are. Here too little of it is left.
  expect(little).toMatchObject({ cost: 0, deals: FULL_REVIEW.deals.most });
  expect(nothing.deals).toBeLessThan(little.deals);
  // Unless that takes too long.
  expect((await judgeDeals(0.04, 0)).deals).toBe(FULL_REVIEW.deals.first);
  // The larger it is, the sooner it is clear.
  expect(some.deals).toBeLessThan(nothing.deals);
  expect(much.deals).toBeLessThan(some.deals);
  expect(Math.abs(some.cost + some.error - 0.2)).toBeLessThan(2 * some.error);
  expect(Math.abs(much.cost + much.error - 0.4)).toBeLessThan(2 * much.error);
  // Two errors make it clear, and one of them is taken off.
  for (const { cost, error } of [some, much]) expect(cost).toBeGreaterThan(error);
});

test("another play costs the same whichever way luck fell", async () => {
  test.setTimeout(240_000);
  let found = 0;
  for (const start of turnStarts()) {
    const game = positionAfter(start, start.actions);
    const legal = JSON.parse(game.legal()) as NeutralAction[];
    game.free();
    const action = legal.find((action) => !("end_turn" in action) && twoLucks(start, [action]) != null);
    if (!action) continue;
    const lucks = twoLucks(start, [action])!;
    const [a, b] = await Promise.all(
      lucks.map(async (line) => (await decisionsIn({ ...start, actions: [...start.actions, ...line, endTurn] }))[0]!),
    );
    expect([a!.cost, a!.error, a!.deals]).toEqual([b!.cost, b!.error, b!.deals]);
    if (a!.deals === 0) continue; // it was the bot's own play
    expect(a!.deals).toBe(QUICK_REVIEW.deals.most);
    expect(a).toMatchObject(costFrom(start, a!.turn, [action], a!.botActions));
    if (++found === 2) return;
  }
  throw new Error("luck had no part in anything");
});

test("the workers come to the same numbers as the driver without them, also when stopped within a turn", async ({ page }) => {
  test.setTimeout(240_000);
  loadEngine();
  let actions: LogStep[] = [];
  for (const step of playMatch(RUNE, FOREST, 5)) actions = [...step.log];
  const log = logOf(5, actions);
  await openTable(page);
  const inPage = await page.evaluate(async ({ seed, deckA, deckB, actions }) => {
    const { load, quickReviews, armBot, review, match } = window.__arena2!;
    load({ v: 1, kind: "replay-log", seed, deckA: JSON.parse(deckA), deckB: JSON.parse(deckB), first: "a", actions });
    quickReviews();
    armBot("a", "h0");
    // Closed when luck has just ended a decision and the next one of the same turn is being looked at.
    const withinATurn = new Promise<void>((go) => {
      const stop = review.state.subscribe(() => {
        if (review.state.get().turns?.rows.at(-1)?.hisLuck == null) return;
        stop();
        go();
      });
    });
    void review.open(match.session!);
    await withinATurn;
    review.stop();
    await review.open(match.session!);
    return review.state.get().turns!;
  }, log);
  const spans = humanTurnsFromLog(log.seed, log.deckA, log.deckB, log.first, actions, "a");
  const here: Decision[] = [];
  for (const span of spans) {
    const how = { ...QUICK_REVIEW, poolAt: async () => null, abort: () => false };
    for await (const decision of reviewTurn(log, span, how)) here.push(decision);
  }
  const told = ({ turn, startAt, after, hisSteps, botActions, hisLuck, botLuck, same, cost, error, deals }: Omit<Decision, "ms">) => ({
    turn, startAt, after, hisSteps, botActions, hisLuck, botLuck, same, cost, error, deals,
  });
  expect(inPage.rows.map(told)).toEqual(here.map(told));
  expect(inPage).toMatchObject({ done: spans.length, total: spans.length, running: false });
  for (const { cost, error } of here) expect(cost === 0 || !isEven(cost + Math.sign(cost) * error, error)).toBe(true);
  // Luck cut some of these turns in pieces, each beginning where the one before ended.
  expect(here.length).toBeGreaterThan(spans.length);
  here.forEach(({ after, startAt, turn }, i) => {
    if (after == null) return;
    const before = here[i - 1]!;
    expect({ turn, after, startAt }).toEqual({ turn: before.turn, after: before.startAt + before.hisLuck!, startAt: after + 1 });
  });
});

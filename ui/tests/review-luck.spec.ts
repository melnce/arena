/** Luck in "Review my turns": it ends a decision, and how it fell counts for nobody. */
import { expect, test } from "@playwright/test";
import {
  costOf,
  humanTurnsFromLog,
  makeGameFromLog,
  planOf,
  reviewTurn,
  reviewValueSeed,
  type Decision,
  type ReviewLog,
} from "../src/review-driver.ts";
import { FULL_REVIEW, judgeSpec, QUICK_REVIEW } from "../src/review-spec.ts";
import { isEven, lead, unpackPlayedOn } from "../src/review-values.ts";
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
  return { cost: isEven(by, error) ? 0 : by, error };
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
    !key.startsWith("planadapt=") && !key.startsWith("endcap=") && !key.startsWith("endsd=");
  for (const bot of [
    FULL_REVIEW.spec,
    "h0:nodes=1,planadapt=1,depth=3",
    "h0:nodes=1,planadapt=2",
    "h0:nodes=1,endcap=5,endsd=27",
  ]) {
    const keys = judgeSpec(bot).split(",");
    expect(keys.filter((key) => key.startsWith("planadapt="))).toEqual(["planadapt=2"]);
    expect(keys.filter((key) => key.startsWith("endcap="))).toEqual([]);
    expect(keys.filter((key) => key.startsWith("endsd="))).toEqual([]);
    expect(keys.filter(notJudge)).toEqual(bot.split(",").filter(notJudge));
  }
  expect(judgeSpec(QUICK_REVIEW.spec)).toBe(JUDGE);
  expect(judgeSpec(FULL_REVIEW.spec).includes("endcap=")).toBe(false);
});

test("the judge of FULL_REVIEW plays a game longer than five half-turns to a winner", () => {
  loadEngine();
  const judge = judgeSpec(FULL_REVIEW.spec);
  expect(judge.includes("endcap=")).toBe(false);
  const capped = `${judge},endcap=5`;
  const start = turnStarts().next().value;
  expect(start).toBeDefined();
  const game = positionAfter(start!, start!.actions);
  const plan = planOf(game, []);
  const seed = reviewValueSeed(start!.seed, 1);
  try {
    for (let n = 0; n < 48; n++) {
      const world = (1 << 20) + n;
      const packedCap = game.roundsLookWorld(capped, plan, seed, world);
      const tagCap = Math.round(packedCap / 400);
      if (tagCap < 2) continue;
      const deal = unpackPlayedOn(game.roundsLookWorld(judge, plan, seed, world));
      expect(deal.result === 0 || deal.result === 1).toBe(true);
      return;
    }
    throw new Error("no deal lasted longer than five half-turns under endcap=5");
  } finally {
    game.free();
  }
});

test("deals are played until the cost is clear", async () => {
  /** Two lines, his winning four of ten deals and the bot's more. In three of four deals they share their luck. */
  const judge = async (more: number) => {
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
    const judged = await costOf("his", "bot", look, FULL_REVIEW.deals);
    expect(judged.deals).toBe(dealt);
    return judged;
  };
  const [nothing, little, some, much] = [await judge(0), await judge(0.04), await judge(0.2), await judge(0.4)];
  expect(nothing.cost).toBe(0);
  // It looked like something, but not surely: only that takes all the deals there are.
  expect(little.deals).toBe(FULL_REVIEW.deals.most);
  expect(nothing.deals).toBeLessThan(little.deals);
  expect(little.cost).toBeCloseTo(0.03, 1);
  // The larger it is, the sooner it is clear.
  expect(some.deals).toBeLessThan(nothing.deals);
  expect(much.deals).toBeLessThan(some.deals);
  expect(Math.abs(some.cost - 0.2)).toBeLessThan(2 * some.error);
  expect(Math.abs(much.cost - 0.4)).toBeLessThan(2 * much.error);
  for (const { cost, error } of [little, some, much]) expect(cost).toBeGreaterThan(2 * error);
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
  for (const { cost, error } of here) expect(cost === 0 || !isEven(cost, error)).toBe(true);
  // Luck cut some of these turns in pieces, each beginning where the one before ended.
  expect(here.length).toBeGreaterThan(spans.length);
  here.forEach(({ after, startAt, turn }, i) => {
    if (after == null) return;
    const before = here[i - 1]!;
    expect({ turn, after, startAt }).toEqual({ turn: before.turn, after: before.startAt + before.hisLuck!, startAt: after + 1 });
  });
});

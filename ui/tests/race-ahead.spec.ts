import { expect, test, type Page } from "@playwright/test";

const PLANS = [[{ t: "A" }], [{ t: "B" }]];

function lookBatches(): Array<{
  stage: number;
  planSeed: string;
  plans: unknown[][];
  tasks: Array<{ stage: number; plan: number; world: number }>;
}> {
  return [
    {
      stage: 0,
      planSeed: "1",
      plans: PLANS,
      tasks: [
        { stage: 0, plan: 0, world: 0 },
        { stage: 0, plan: 1, world: 0 },
        { stage: 0, plan: 0, world: 1 },
        { stage: 0, plan: 1, world: 1 },
      ],
    },
    {
      stage: 0,
      planSeed: "1",
      plans: PLANS,
      tasks: [
        { stage: 0, plan: 0, world: 2 },
        { stage: 0, plan: 1, world: 2 },
        { stage: 0, plan: 0, world: 3 },
        { stage: 0, plan: 1, world: 3 },
      ],
    },
  ];
}

function roundsBatches(): Array<{
  stage: number;
  planSeed: string;
  plans: unknown[][];
  tasks: Array<{ stage: number; plan: number; world: number }>;
}> {
  return [
    {
      stage: 2,
      planSeed: "9",
      plans: PLANS,
      tasks: [
        { stage: 2, plan: 0, world: 0 },
        { stage: 2, plan: 1, world: 0 },
        { stage: 2, plan: 0, world: 1 },
        { stage: 2, plan: 1, world: 1 },
      ],
    },
    {
      stage: 2,
      planSeed: "9",
      plans: PLANS,
      tasks: [
        { stage: 2, plan: 0, world: 2 },
        { stage: 2, plan: 1, world: 2 },
      ],
    },
  ];
}

async function boot(page: Page) {
  await page.goto("/?localbot=0&botcores=4");
  await expect(page.locator("#bundleMeta")).toContainText("cards", { timeout: 30_000 });
}

async function runFake(
  page: Page,
  opts: {
    W: number;
    home?: number;
    ahead?: boolean;
    sabotage?: boolean;
    failAhead?: boolean;
    endAfter?: number;
    batches?: ReturnType<typeof lookBatches>;
    worldDelayMs?: number[];
    aheadDelayMs?: number[];
    policy?: string;
  },
) {
  return page.evaluate(async (o) => {
    window.__arena!.setLookAheadEnabled(o.ahead !== false);
    window.__arena!.setSabotageLookAhead(!!o.sabotage);
    try {
      return await window.__arena!.runLookAheadFakePool({
        W: o.W,
        home: o.home,
        policy: o.policy ?? "h0:plans=8,planw=6,rounds=2,roundw=8",
        worldDelayMs: o.worldDelayMs ?? [90, 8, 8, 8, 8, 8, 8, 8],
        aheadDelayMs: o.aheadDelayMs ?? [90, 8, 8, 8, 8, 8, 8, 8],
        batches: o.batches!,
        endAfter: o.endAfter,
        failAhead: o.failAhead,
      });
    } finally {
      window.__arena!.setLookAheadEnabled(true);
      window.__arena!.setSabotageLookAhead(false);
    }
  }, { ...opts, batches: opts.batches ?? lookBatches() });
}

test("look-ahead fake pool: same values, limits, home idle", async ({ page }) => {
  await boot(page);
  const off = await runFake(page, { W: 4, home: 0, ahead: false });
  const on = await runFake(page, { W: 4, home: 0, ahead: true });
  expect(on.provided).toEqual(off.provided);
  expect(on.action).toEqual(off.action);
  expect(on.ahead).toBeGreaterThan(0);
  expect(on.aheadUsed).toBeGreaterThan(0);
  expect(on.aheadUsed).toBeLessThanOrEqual(on.ahead);

  const aheadStarts = on.started.filter((s) => s.ahead);
  expect(aheadStarts.length).toBe(on.ahead);
  expect(aheadStarts.every((s) => s.worker !== 0)).toBe(true);
  expect(aheadStarts.every((s) => s.world >= 2 && s.world <= 5)).toBe(true);
  expect(aheadStarts.some((s) => s.world > 5)).toBe(false);

  const one = await runFake(page, { W: 1, home: 0, ahead: true });
  expect(one.provided).toEqual(off.provided);
  expect(one.ahead).toBe(0);
  expect(one.started.every((s) => !s.ahead)).toBe(true);

  const roundsOff = await runFake(page, { W: 4, home: 0, ahead: false, batches: roundsBatches() });
  const roundsOn = await runFake(page, { W: 4, home: 0, ahead: true, batches: roundsBatches() });
  expect(roundsOn.provided).toEqual(roundsOff.provided);
  expect(roundsOn.ahead).toBeGreaterThan(0);
  expect(roundsOn.started.filter((s) => s.ahead).every((s) => s.kind === "roundsLookWorld")).toBe(
    true,
  );
  expect(roundsOn.started.filter((s) => s.ahead).every((s) => s.worker !== 0)).toBe(true);
});

test("look-ahead returns at once when the race ends; next decision is right", async ({ page }) => {
  await boot(page);
  const rejections: string[] = [];
  await page.exposeFunction("reportLookAheadRejection", (msg: string) => {
    rejections.push(msg);
  });
  await page.evaluate(() => {
    window.addEventListener("unhandledrejection", (ev) => {
      void (window as unknown as { reportLookAheadRejection: (m: string) => void }).reportLookAheadRejection(
        String(ev.reason),
      );
    });
  });

  const first = await runFake(page, {
    W: 4,
    home: 0,
    ahead: true,
    endAfter: 1,
    aheadDelayMs: [90, 8, 8, 8, 250, 250, 250, 250],
  });
  expect(first.ms).toBeLessThan(180);
  expect(first.ahead).toBeGreaterThan(0);
  expect(first.provided).toHaveLength(1);

  const otherPlans = [[{ t: "C" }], [{ t: "D" }]];
  const secondBatches = lookBatches().map((b) => ({ ...b, plans: otherPlans, planSeed: "2" }));
  const second = await runFake(page, { W: 4, home: 0, ahead: true, batches: secondBatches });
  const secondOff = await runFake(page, {
    W: 4,
    home: 0,
    ahead: false,
    batches: secondBatches,
  });
  expect(second.provided).toEqual(secondOff.provided);
  expect(second.action).toEqual(secondOff.action);

  await page.waitForTimeout(400);
  expect(rejections).toEqual([]);
});

test("look-ahead sabotage changes the used values", async ({ page }) => {
  await boot(page);
  const clean = await runFake(page, { W: 4, home: 0, ahead: true, sabotage: false });
  const sabotaged = await runFake(page, { W: 4, home: 0, ahead: true, sabotage: true });
  expect(sabotaged.aheadUsed).toBeGreaterThan(0);
  expect(JSON.stringify(sabotaged.provided)).not.toEqual(JSON.stringify(clean.provided));
  expect(sabotaged.action).not.toEqual(clean.action);

  const failed = await runFake(page, { W: 4, home: 0, ahead: true, failAhead: true });
  expect(failed.provided).toEqual(clean.provided);
});

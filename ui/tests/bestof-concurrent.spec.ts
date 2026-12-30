import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { expect, test } from "@playwright/test";
import { bodyFromLog, boot, readServeSpecs, type ReplayLog } from "./pool-determinism-helpers.ts";

const here = path.dirname(fileURLToPath(import.meta.url));
const FIX = path.resolve(here, "fixtures/pool-determinism-captures.json");

type CapturePos = ReplayLog & { id: string; botSeed: string };

const captures: CapturePos[] = (
  JSON.parse(fs.readFileSync(FIX, "utf8")) as { positions: CapturePos[] }
).positions;
const specs = readServeSpecs();
const CHEAP =
  specs.strongNoPlans
    .replace(/nodes=\d+/, "nodes=4000")
    .replace(/k=\d+/, "k=4")
    .replace(/threads=\d+/, "threads=1") + ",bestof=2";

async function decide(
  page: import("@playwright/test").Page,
  query: string,
  pos: CapturePos,
  policy: string,
  cores: number,
  sabotage = false,
) {
  await boot(page, query);
  if (sabotage) {
    await page.evaluate(() => window.__arena!.setSabotageSwapPlanSeeds(true));
  }
  const body = await bodyFromLog(page, pos);
  return page.evaluate(
    async ({ body: b, policy: pol, botSeed: seed, cores: n }) => {
      const out = await window.__arena!.benchDecideAtPosition(b, pol, seed, n, { forcePool: true });
      return {
        action: JSON.parse(out.actionJson),
        ms: out.ms,
        trace: window.__arena!.lastBestofTrace(),
        counters: window.__arena!.lastBestofCounters(),
        timing: window.__arena!.lastBestofTiming(),
      };
    },
    { body, policy, botSeed: pos.botSeed, cores },
  );
}

test("concurrent plans match serial; sabotage swap seeds diverges", async ({ page }) => {
  test.setTimeout(480_000);
  const pos = captures[0];
  expect(pos).toBeTruthy();
  const serial = await decide(page, "localbot=0&botcores=2&bestofseq=1", pos, CHEAP, 2);
  const parallel = await decide(page, "localbot=0&botcores=2", pos, CHEAP, 2);
  console.log(
    "cheap timing serial",
    JSON.stringify({ ms: serial.ms, counters: serial.counters, timing: serial.timing }),
  );
  console.log(
    "cheap timing parallel W=2",
    JSON.stringify({ ms: parallel.ms, counters: parallel.counters, timing: parallel.timing }),
  );
  expect(parallel.action, "concurrent vs serial").toEqual(serial.action);
  expect(parallel.trace?.plans?.length, "built plans").toBeGreaterThan(0);
  expect(parallel.counters, "counters match").toEqual(serial.counters);
  expect(parallel.trace?.kept, "kept plan").toEqual(serial.trace?.kept);
  const followed =
    (serial.counters?.steps_followed ?? 0) + (parallel.counters?.steps_followed ?? 0);
  if (serial.trace?.via === "need_plan" || serial.trace?.via === "follow") {
    expect(
      (serial.counters?.steps_followed ?? 0) + (serial.counters?.plans ?? 0),
      "plans built or followed",
    ).toBeGreaterThan(0);
  }
  void followed;

  const w1 = await decide(page, "localbot=0&botcores=1", pos, CHEAP, 1);
  console.log(
    "cheap timing W=1",
    JSON.stringify({ ms: w1.ms, counters: w1.counters, timing: w1.timing }),
  );
  expect(w1.action, "W=1 concurrent vs serial").toEqual(serial.action);

  const sabotaged = await decide(page, "localbot=0&botcores=2", pos, CHEAP, 2, true);
  // The new nets can keep the same two candidates on captures[0]; try further
  // captures until swapped seeds change the list (the hook, not a serving pin).
  let samePlans = JSON.stringify(sabotaged.trace?.plans) === JSON.stringify(parallel.trace?.plans);
  if (samePlans) {
    for (const other of captures.slice(1, 6)) {
      const base = await decide(page, "localbot=0&botcores=2", other, CHEAP, 2);
      const swapped = await decide(page, "localbot=0&botcores=2", other, CHEAP, 2, true);
      if (JSON.stringify(swapped.trace?.plans) !== JSON.stringify(base.trace?.plans)) {
        samePlans = false;
        break;
      }
    }
  }
  expect(samePlans, "swapping plan seeds must change the candidate list").toBe(false);
});

test("turn guard during lockstep stops at step boundary (no drain)", async ({ page }) => {
  test.setTimeout(180_000);
  const pos = captures[0];
  expect(pos).toBeTruthy();
  const guardAfterSteps = 1;
  await boot(page, "localbot=0&botcores=2");
  await page.evaluate((n) => window.__arena!.setTestGuardAfterPlanSteps(n), guardAfterSteps);
  const body = await bodyFromLog(page, pos);
  const conc = await page.evaluate(
    async ({ body: b, policy: pol, botSeed: seed, guardAfter }) => {
      const out = await window.__arena!.benchDecideAtPosition(b, pol, seed, 2, { forcePool: true });
      return {
        action: JSON.parse(out.actionJson),
        trace: window.__arena!.lastBestofTrace(),
        counters: window.__arena!.lastBestofCounters(),
        timing: window.__arena!.lastBestofTiming(),
        guardAfter,
      };
    },
    { body, policy: CHEAP, botSeed: pos.botSeed, guardAfter: guardAfterSteps },
  );

  const planSteps = conc.timing?.planSteps ?? [];
  const maxStepByPlan = new Map<number, number>();
  for (const s of planSteps) {
    maxStepByPlan.set(s.plan, Math.max(maxStepByPlan.get(s.plan) ?? -1, s.step));
  }
  for (const [plan, maxStep] of maxStepByPlan) {
    expect(
      maxStep,
      `plan ${plan} must not run steps at or after guard boundary ${guardAfterSteps}`,
    ).toBeLessThan(guardAfterSteps);
  }

  const incomplete = (conc.trace?.plans ?? []).filter((p) => !p.complete);
  for (const p of incomplete) {
    expect(Number.isFinite(p.value), `incomplete plan ${p.plan} must not be judged`).toBe(false);
  }
  expect(conc.trace?.via, "incomplete plans must not be installed for follow").not.toBe("follow");
  if (conc.trace?.via === "need_plan") {
    const kept = conc.trace.plans.find((p) => p.plan === conc.trace!.kept);
    expect(kept?.complete, "followed plan must be complete").toBe(true);
  }
});

test("turn guard keeps plan 0 when already complete before guard fires", async ({ page }) => {
  test.setTimeout(600_000);
  // First candidate found locally with plan1Steps > plan0Steps > 0 under CHEAP.
  const FIRST_CANDIDATE = {
    id: "14955212515883225083-5ce21003-ply47",
    botSeed: "14955212515883225111",
  };
  const SEED_OFFSETS = 8;

  await boot(page, "localbot=0&botcores=2");

  const seedAt = (base: string, offset: number) => String(BigInt(base) + BigInt(offset));
  const baselineFor = async (pos: CapturePos, botSeed: string) => {
    const body = await bodyFromLog(page, pos);
    return page.evaluate(
      async ({ body: b, policy: pol, botSeed: seed }) => {
        window.__arena!.setTestGuardAfterPlanSteps(0);
        await window.__arena!.benchDecideAtPosition(b, pol, seed, 2, { forcePool: true });
        const timing = window.__arena!.lastBestofTiming();
        const stepsByPlan = [0, 1].map((plan) => {
          const planSteps = (timing?.planSteps ?? []).filter((s) => s.plan === plan);
          return planSteps.length ? Math.max(...planSteps.map((s) => s.step)) + 1 : 0;
        });
        return { plan0Steps: stepsByPlan[0] ?? 0, plan1Steps: stepsByPlan[1] ?? 0, body: b };
      },
      { body, policy: CHEAP, botSeed },
    );
  };

  const queue: { pos: CapturePos; botSeed: string }[] = [];
  const firstPos = captures.find((c) => c.id === FIRST_CANDIDATE.id);
  if (firstPos) {
    queue.push({ pos: firstPos, botSeed: FIRST_CANDIDATE.botSeed });
  }
  for (const pos of captures) {
    for (let d = 0; d < SEED_OFFSETS; d++) {
      const botSeed = seedAt(pos.botSeed, d);
      if (firstPos && pos.id === firstPos.id && botSeed === FIRST_CANDIDATE.botSeed) continue;
      queue.push({ pos, botSeed });
    }
  }

  const tried: string[] = [];
  let hit:
    | {
        pos: CapturePos;
        botSeed: string;
        plan0Steps: number;
        plan1Steps: number;
        body: Awaited<ReturnType<typeof bodyFromLog>>;
      }
    | undefined;
  for (const cand of queue) {
    const steps = await baselineFor(cand.pos, cand.botSeed);
    tried.push(
      `${cand.pos.id} seed=${cand.botSeed} plan0=${steps.plan0Steps} plan1=${steps.plan1Steps}`,
    );
    if (steps.plan1Steps > steps.plan0Steps && steps.plan0Steps > 0) {
      hit = { pos: cand.pos, botSeed: cand.botSeed, ...steps };
      break;
    }
  }
  expect(
    hit,
    `no capture/seed with plan1Steps > plan0Steps > 0; tried:\n${tried.join("\n")}`,
  ).toBeTruthy();
  const { pos, botSeed, plan0Steps, plan1Steps, body } = hit!;
  console.log(
    `found plan1>plan0: id=${pos.id} botSeed=${botSeed} plan0=${plan0Steps} plan1=${plan1Steps}`,
  );

  expect(plan0Steps, "plan 0 baseline steps").toBeGreaterThan(0);
  expect(plan1Steps, "plan 1 baseline steps").toBeGreaterThan(plan0Steps);

  const guardAfterSteps = plan0Steps;
  await page.evaluate((n) => window.__arena!.setTestGuardAfterPlanSteps(n), guardAfterSteps);
  const conc = await page.evaluate(
    async ({ body: b, policy: pol, botSeed: seed }) => {
      const out = await window.__arena!.benchDecideAtPosition(b, pol, seed, 2, { forcePool: true });
      return {
        trace: window.__arena!.lastBestofTrace(),
        timing: window.__arena!.lastBestofTiming(),
      };
    },
    { body, policy: CHEAP, botSeed },
  );

  const plan0 = conc.trace?.plans?.find((p) => p.plan === 0);
  expect(plan0?.complete, "plan 0 finished before guard boundary").toBe(true);
  expect(Number.isFinite(plan0?.value), "plan 0 judged").toBe(true);
  const plan1 = conc.trace?.plans?.find((p) => p.plan === 1);
  expect(plan1?.complete, "plan 1 still incomplete when guard fires").toBe(false);

  const planSteps = conc.timing?.planSteps ?? [];
  const stepsAfterGuard = planSteps.filter((s) => s.step >= guardAfterSteps);
  expect(stepsAfterGuard.length, "no plan jobs at/after guard step boundary").toBe(0);
  const complete = (conc.trace?.plans ?? []).filter((p) => p.complete);
  expect(complete.map((p) => p.plan), "only finished plans kept complete").toContain(0);
});
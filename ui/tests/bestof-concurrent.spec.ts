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
const CHEAP = specs.strong
  .replace(/nodes=\d+/, "nodes=4000")
  .replace(/k=\d+/, "k=4")
  .replace(/threads=\d+/, "threads=1")
  + (specs.strong.includes("bestof=") ? "" : ",bestof=2");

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
  test.setTimeout(300_000);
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
  const samePlans = JSON.stringify(sabotaged.trace?.plans) === JSON.stringify(parallel.trace?.plans);
  expect(samePlans, "swapping plan seeds must change the candidate list").toBe(false);
});

test("turn guard during lockstep keeps the first plan (drain)", async ({ page }) => {
  test.setTimeout(180_000);
  const pos = captures[0];
  expect(pos).toBeTruthy();
  await boot(page, "localbot=0&botcores=2");
  await page.evaluate(() => window.__arena!.setTestGuardAfterPlanSteps(1));
  const body = await bodyFromLog(page, pos);
  const conc = await page.evaluate(
    async ({ body: b, policy: pol, botSeed: seed }) => {
      const out = await window.__arena!.benchDecideAtPosition(b, pol, seed, 2, { forcePool: true });
      return {
        action: JSON.parse(out.actionJson),
        trace: window.__arena!.lastBestofTrace(),
        counters: window.__arena!.lastBestofCounters(),
      };
    },
    { body, policy: CHEAP, botSeed: pos.botSeed },
  );
  const complete = (conc.trace?.plans ?? []).filter((p) => p.complete);
  expect(complete.length, "drained plan 0 should still be complete").toBeGreaterThanOrEqual(1);
  expect(complete[0]?.plan, "keeper is plan 0").toBe(0);
});

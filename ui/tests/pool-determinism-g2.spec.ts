import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { expect, test } from "@playwright/test";
import { bodyFromLog, boot, poolAction } from "./pool-determinism-helpers.ts";

const FIXTURE = path.resolve(
  path.dirname(fileURLToPath(import.meta.url)),
  "fixtures/g2-ply70-pool-mismatch.json",
);

type G2Fixture = {
  seed: string;
  deckA: Record<string, number>;
  deckB: Record<string, number>;
  first: string;
  policy: string;
  botSeed: string;
  actions: unknown[];
  capturedAction: unknown;
};

const fixture = JSON.parse(fs.readFileSync(FIXTURE, "utf8")) as G2Fixture;

/** Class (a): recorded at ply 70 under the pre-E47 order (first diff is
 * `end_turn` at action 41 of 70). Load with the recording switch; do not re-pin. */
const RECORDED: typeof fixture & { boundaryDeaths: "as_recorded" } = {
  ...fixture,
  boundaryDeaths: "as_recorded",
};

/** Native H0 / sequential wasm BestofHost kept Magachiyo (plan 1). */
const MAGACHIYO = { play: { card: "10914110", hand_pos: 1, player: "b" } };
const ASSASSIN = { play: { card: "10912110", hand_pos: 6, player: "b" } };

test.describe("G2 ply 70 as_recorded load", () => {
  test("bench body keeps as_recorded across evaluate", async ({ page }) => {
    await boot(page, "localbot=0&botcores=1");
    const body = await bodyFromLog(page, RECORDED);
    const seen = await page.evaluate((b) => {
      const rec = b as { boundaryDeaths?: string };
      return { keys: Object.keys(b), bd: rec.boundaryDeaths ?? null };
    }, body);
    expect(seen.bd, JSON.stringify(seen)).toBe("as_recorded");
  });

  test("as_recorded load keeps pre-E47 cemetery flags", async ({ page }) => {
    await boot(page, "localbot=0&botcores=1");
    const body = await bodyFromLog(page, RECORDED);
    expect(body.boundaryDeaths, "body must carry the recording switch").toBe("as_recorded");
    const sick = await page.evaluate(() => {
      const full = window.__arena!.full() as {
        players: { a: { cemetery: Array<{ flags: { summoning_sick: boolean } }> } };
      };
      return full.players.a.cemetery.map((c) => c.flags.summoning_sick);
    });
    // Live E47 leaves cemetery[5,6,9,10] summoning_sick; the recording does not.
    expect(sick[5]).toBe(false);
    expect(sick[6]).toBe(false);
    expect(sick[9]).toBe(false);
    expect(sick[10]).toBe(false);
  });
});

test.describe("G2 ply 70 pool vs native", () => {
  test.skip(!!process.env.CI, "Max+bestof=2 at ply 70; run locally with chromium-pool-determinism");
  test.setTimeout(4_000_000);

  for (const cores of [1, 4, 8]) {
    const runs = Number(process.env.G2_POOL_RUNS ?? "1");
    test(`botcores=${cores} × ${runs} equals Magachiyo`, async ({ page }) => {
      const rows: unknown[] = [];
      for (let run = 0; run < runs; run++) {
        const decided = await poolAction(page, RECORDED, fixture.policy, fixture.botSeed, cores);
        const trace = decided.trace as {
          via: string;
          kept: number | null;
          plans: Array<{
            plan: number;
            value: number;
            complete: boolean;
            firstAction: unknown;
            steps: unknown[];
          }>;
        } | null;
        rows.push({
          cores,
          run,
          ms: decided.ms,
          action: decided.action,
          trace,
        });
        console.log(
          JSON.stringify({
            cores,
            run,
            ms: decided.ms,
            action: decided.action,
            via: trace?.via,
            kept: trace?.kept,
            plans: trace?.plans.map((p) => ({
              plan: p.plan,
              value: p.value,
              complete: p.complete,
              first: p.firstAction,
              nSteps: p.steps.length,
            })),
          }),
        );
        expect(decided.action, `cores=${cores} run=${run}`).toEqual(MAGACHIYO);
        expect(decided.action).not.toEqual(ASSASSIN);
        expect(trace?.via).toBe("need_plan");
        expect(trace?.kept).toBe(1);
        expect(trace?.plans).toHaveLength(2);
        expect(trace!.plans[0]!.firstAction).toEqual({ hand: 6, t: "Play" });
        expect(trace!.plans[1]!.firstAction).toEqual({ hand: 1, t: "Play" });
        expect(trace!.plans[0]!.value).toBeCloseTo(14.153, 2);
        expect(trace!.plans[1]!.value).toBeCloseTo(29.734, 2);
      }
      const out = path.resolve("/opt/cursor/artifacts", `g2-ply70-cores${cores}.json`);
      fs.mkdirSync(path.dirname(out), { recursive: true });
      fs.writeFileSync(out, JSON.stringify(rows, null, 2));
    });
  }
});

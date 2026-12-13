import fs from "node:fs";
import path from "node:path";
import { expect, test } from "@playwright/test";
import { boot, readServeSpecs } from "./pool-determinism-helpers.ts";
import { openSettings } from "./helpers.ts";

const WORLD_SPLIT_SPEC =
  "h0:nodes=4000,k=8,horizon=3,tkill=10000,tkroll=8,hbcheck=2000,fuseguard=1,okill=8,hbk=16,alloc=world,threads=8";

type BenchJson = {
  pool: { medianMs: number; maxMs: number; totalSec: number };
  oneCore: { medianMs: number; maxMs: number };
  spec: string;
};

async function runBench(
  page: import("@playwright/test").Page,
  spec: string,
  cores: number,
): Promise<BenchJson> {
  await boot(page, `localbot=0&botcores=${cores}&benchspec=${encodeURIComponent(spec)}`);
  await openSettings(page);
  await page.locator("#benchRunBtn").click();
  await expect(page.locator("#benchOutput")).toContainText("speed-up:", { timeout: 600_000 });
  const json = (await page.evaluate(() => window.__arena!.benchResult())) as BenchJson | null;
  if (!json) throw new Error("benchResult missing");
  return json;
}

test.describe("pool per-decision bench", () => {
  test.skip(!!process.env.CI, "timing; run chromium-pool-determinism locally");
  test.setTimeout(1_800_000);

  test("WORLD_SPLIT and Max-no-bestof at botcores=4 and 8", async ({ page }) => {
    const { maxNoBestof } = readServeSpecs();
    const rows: unknown[] = [];
    for (const cores of [4, 8] as const) {
      for (const [label, spec] of [
        ["WORLD_SPLIT", WORLD_SPLIT_SPEC],
        ["Max-no-bestof", maxNoBestof],
      ] as const) {
        const json = await runBench(page, spec, cores);
        rows.push({ cores, label, spec, json });
        console.log(
          JSON.stringify({
            cores,
            label,
            poolMedianMs: json.pool.medianMs,
            poolMaxMs: json.pool.maxMs,
            oneCoreMedianMs: json.oneCore.medianMs,
          }),
        );
        expect(json.pool.medianMs).toBeGreaterThan(0);
      }
    }
    const out = path.resolve("/opt/cursor/artifacts", "pool-determinism-bench.json");
    fs.mkdirSync(path.dirname(out), { recursive: true });
    fs.writeFileSync(out, JSON.stringify(rows, null, 2));
  });
});

import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { expect, test } from "@playwright/test";
import { openSettings } from "./helpers.ts";

const servePath = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "../../py/serve.py");
const serveText = fs.readFileSync(servePath, "utf8");
const strongM = serveText.match(/^DEFAULT_STRONG = "(.*)"$/m);
const maxM = serveText.match(/^DEFAULT_MAX = "(.*)"$/m);
if (!strongM || !maxM) throw new Error("serve policies missing");
const STRONG = strongM[1];
const MAX = maxM[1];

type BenchJson = {
  pool: { medianMs: number; maxMs: number; totalSec: number };
  oneCore: { medianMs: number; maxMs: number };
  spec: string;
  peakHeap: number | null;
  afterHeap: number | null;
};

async function runBench(page: import("@playwright/test").Page, spec: string): Promise<BenchJson> {
  await page.goto(`/?localbot=0&botcores=4&benchspec=${encodeURIComponent(spec)}`);
  await expect(page.locator("#bundleMeta")).toContainText("cards", { timeout: 30_000 });
  await openSettings(page);
  const peakHeap = await page.evaluate(() => {
    const perf = performance as Performance & { memory?: { usedJSHeapSize: number } };
    return perf.memory?.usedJSHeapSize ?? null;
  });
  await page.locator("#benchRunBtn").click();
  await expect(page.locator("#benchOutput")).toContainText("speed-up:", { timeout: 600_000 });
  const json = (await page.evaluate(() => window.__arena!.benchResult())) as BenchJson;
  if (!json) throw new Error("benchResult missing");
  const afterHeap = await page.evaluate(() => {
    const perf = performance as Performance & { memory?: { usedJSHeapSize: number } };
    return perf.memory?.usedJSHeapSize ?? null;
  });
  return { ...json, peakHeap, afterHeap };
}

test("browser bench: strong vs max (4 cores, interleaved twice)", async ({ page }) => {
  test.skip(!!process.env.CI, "owner calibration; run locally and attach max_level_browser_timing.json");
  test.setTimeout(900_000);
  const runs: Array<{ label: string; run: number; json: BenchJson }> = [];
  const schedule = [
    { label: "strong", spec: STRONG, run: 1 },
    { label: "max", spec: MAX, run: 1 },
    { label: "strong", spec: STRONG, run: 2 },
    { label: "max", spec: MAX, run: 2 },
  ] as const;
  for (const item of schedule) {
    const json = await runBench(page, item.spec);
    runs.push({ label: item.label, run: item.run, json });
  }
  const out = path.resolve(
    path.dirname(fileURLToPath(import.meta.url)),
    "../../tools/research/max_level_browser_timing.json",
  );
  fs.writeFileSync(out, JSON.stringify({ runs }, null, 2));
  const medians = runs.map((r) => r.json.pool.medianMs);
  expect(Math.min(...medians)).toBeGreaterThan(0);
});

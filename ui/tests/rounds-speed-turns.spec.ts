import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { expect, test } from "@playwright/test";
import { bodyFromLog, boot, readServeSpecs } from "./pool-determinism-helpers.ts";

const here = path.dirname(fileURLToPath(import.meta.url));
const FIXTURE = path.resolve(here, "fixtures/pool-determinism-captures.json");
const gated = process.env.ROUNDS_BENCH === "1";

type CapturePos = {
  id: string;
  seed: string;
  deckA: Record<string, number>;
  deckB: Record<string, number>;
  first: string;
  actions: unknown[];
  botSeed: string;
  humanSide?: "a" | "b";
};

test("rounds browser timing table (1/4/8 workers)", async ({ page }) => {
  test.skip(!gated, "set ROUNDS_BENCH=1");
  test.setTimeout(10_800_000);
  const { strong, max } = readServeSpecs();
  const spec3 = strong
    .replace("endpts=h0-endpts-v1", "endpts=h0-endpts-v2")
    .concat(",hand=h0-hand-v1,plans=16,planw=24,planin=12,planoopen=3,planhres=1600");
  const spec4 = `${spec3},rounds=2,roundw=64,roundbot=h0-quick-v1`;
  let spec5 = spec4
    .replace(/oopen=\d+/, "oopen=3")
    .replace(/plans=\d+/, "plans=24")
    .replace(/planw=\d+/, "planw=32")
    .replace(/roundw=\d+/, "roundw=128");
  if (!/hres=/.test(spec5)) {
    spec5 = spec5.replace("deal=block", "deal=block,hres=1600");
  } else {
    spec5 = spec5.replace(/hres=\d+/, "hres=1600");
  }
  const rows: Array<[string, string]> = [
    ["1 served strong", strong],
    ["2 served Max", max],
    ["3 strong+plans+endpts-v2", spec3],
    ["4 +rounds=2,roundw=64", spec4],
    ["5 oopen=3,hres=1600,plans=24,planw=32,roundw=128", spec5],
  ];
  const { positions } = JSON.parse(fs.readFileSync(FIXTURE, "utf8")) as {
    positions: CapturePos[];
  };
  const sample = positions.slice(0, 12);
  expect(sample.length, "need 12 turns").toBeGreaterThanOrEqual(12);
  const lines: string[] = [];
  lines.push("rounds browser timing (s/turn): mean / longest");
  for (const [name, policy] of rows) {
    const cells: string[] = [];
    for (const cores of [1, 4, 8]) {
      await boot(page, `localbot=0&botcores=${cores}`);
      const secs: number[] = [];
      for (const pos of sample) {
        const body = await bodyFromLog(page, pos);
        const out = await page.evaluate(
          async ({ body: b, policy: pol, seed, cores: n, side }) => {
            const t0 = performance.now();
            const played = await window.__arena!.benchPlayBotTurn(b, pol, seed, n, side);
            return { ms: performance.now() - t0, n: played.decisions.length };
          },
          {
            body,
            policy,
            seed: pos.botSeed,
            cores,
            side: pos.humanSide === "a" ? "b" : "a",
          },
        );
        expect(out.n, `${name} ${pos.id} decisions`).toBeGreaterThan(0);
        secs.push(out.ms / 1000);
      }
      const mean = secs.reduce((a, b) => a + b, 0) / secs.length;
      const longest = Math.max(...secs);
      cells.push(`${mean.toFixed(3)} / ${longest.toFixed(3)}`);
    }
    const line = `${name.padEnd(48)}  1w ${cells[0]}  4w ${cells[1]}  8w ${cells[2]}`;
    lines.push(line);
    console.log(line);
  }
  fs.mkdirSync("/tmp/rounds-bench", { recursive: true });
  fs.writeFileSync("/tmp/rounds-bench/table.txt", lines.join("\n") + "\n");
  console.log(lines.join("\n"));
});

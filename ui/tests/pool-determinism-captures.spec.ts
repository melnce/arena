import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { expect, test } from "@playwright/test";
import { nativeAction, poolAction, readServeSpecs } from "./pool-determinism-helpers.ts";

const FIXTURE = path.resolve(
  path.dirname(fileURLToPath(import.meta.url)),
  "fixtures/pool-determinism-captures.json",
);

type CapturePos = {
  id: string;
  seed: string;
  deckA: Record<string, number>;
  deckB: Record<string, number>;
  first: string;
  ply: number;
  botSeed: string;
  actions: unknown[];
};

const { positions } = JSON.parse(fs.readFileSync(FIXTURE, "utf8")) as { positions: CapturePos[] };
const specs = readServeSpecs();

test.describe("capture pool vs native", () => {
  test.skip(!!process.env.CI, "20 Max + Full decisions × pool 1/4/8; run chromium-pool-determinism locally");
  test.setTimeout(10_800_000);

  for (const [label, policy] of [
    ["Max without bestof", specs.maxNoBestof],
    ["Full strength without plans", specs.strongNoPlans],
  ] as const) {
    test(`${label}: 20 captures identical at pool 1/4/8 and native`, async ({ page }) => {
      expect(positions.length).toBe(20);
      const rows: unknown[] = [];
      for (const pos of positions) {
        const native = await nativeAction(page, pos, policy, pos.botSeed);
        const byCores: Record<number, unknown> = {};
        for (const cores of [1, 4, 8]) {
          const decided = await poolAction(page, pos, policy, pos.botSeed, cores);
          byCores[cores] = { action: decided.action, ms: decided.ms };
          expect(decided.action, `${pos.id} pool ${cores} vs native`).toEqual(native);
        }
        rows.push({ id: pos.id, native, byCores });
        console.log(JSON.stringify({ id: pos.id, native, ms: Object.fromEntries(
          Object.entries(byCores).map(([k, v]) => [k, (v as { ms: number }).ms]),
        ) }));
      }
      const out = path.resolve(
        "/opt/cursor/artifacts",
        `pool-determinism-captures-${label.replace(/\s+/g, "-").toLowerCase()}.json`,
      );
      fs.mkdirSync(path.dirname(out), { recursive: true });
      fs.writeFileSync(out, JSON.stringify(rows, null, 2));
    });
  }
});

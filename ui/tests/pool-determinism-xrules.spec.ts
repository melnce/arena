import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { expect, test } from "@playwright/test";
import { nativeAction, poolAction, readServeSpecs } from "./pool-determinism-helpers.ts";

const here = path.dirname(fileURLToPath(import.meta.url));
const THESTAE_FIX = path.resolve(here, "fixtures/pool-determinism-thestae1.json");
const CAPTURE_FIX = path.resolve(here, "fixtures/pool-determinism-captures.json");

type CapturePos = {
  id: string;
  seed: string;
  deckA: Record<string, number>;
  deckB: Record<string, number>;
  first: string;
  ply?: number;
  botSeed: string;
  actions: unknown[];
};

const thestae: CapturePos[] = (
  JSON.parse(fs.readFileSync(THESTAE_FIX, "utf8")) as { positions: CapturePos[] }
).positions;
const captures: CapturePos[] = (
  JSON.parse(fs.readFileSync(CAPTURE_FIX, "utf8")) as { positions: CapturePos[] }
).positions;
const specs = readServeSpecs();

/** Same family as `ui/tests/bot-pool.spec.ts` WORLD_SPLIT_SPEC, plus the served key. */
const WORLD_SPLIT_XRULES =
  "h0:nodes=4000,k=8,horizon=3,tkill=10000,tkroll=8,hbcheck=2000,fuseguard=1,okill=8,hbk=16,alloc=world,threads=8,xrules=thestae1";

const mixed: CapturePos[] = [...thestae.slice(0, 3), ...captures.slice(0, 2)];

test("WORLD_SPLIT + xrules=thestae1: one-copy + captures identical at pool 1/4/8 and native", async ({
  page,
}) => {
  test.setTimeout(360_000);
  expect(thestae.length).toBeGreaterThanOrEqual(1);
  const sample = [...thestae.slice(0, 2), ...captures.slice(0, 1)];
  for (const pos of sample) {
    const native = await nativeAction(page, pos, WORLD_SPLIT_XRULES, pos.botSeed);
    for (const cores of [1, 4, 8]) {
      const decided = await poolAction(page, pos, WORLD_SPLIT_XRULES, pos.botSeed, cores);
      expect(decided.action, `${pos.id} pool ${cores}`).toEqual(native);
    }
  }
});

test.describe("served Full / Max + xrules=thestae1 pool vs native", () => {
  test.skip(
    !!process.env.CI,
    "Full/Max × pool 1/4/8 including one-copy; run chromium-pool-determinism locally",
  );
  test.setTimeout(10_800_000);

  for (const [label, policy] of [
    ["Full strength without plans", specs.strongNoPlans],
    ["Max without bestof", specs.maxNoBestof],
  ] as const) {
    test(`${label}: one-copy + captures identical at pool 1/4/8 and native`, async ({
      page,
    }) => {
      expect(specs.strong).toContain(
        "xrules=thestae1+pp4+keep1+combo3+cevo+shymmevo+corder+depths+depthsgo",
      );
      expect(specs.max).toContain(
        "xrules=thestae1+pp4+keep1+combo3+cevo+shymmevo+corder+depths+depthsgo",
      );
      expect(mixed.length).toBeGreaterThanOrEqual(3);
      const rows: unknown[] = [];
      for (const pos of mixed) {
        const native = await nativeAction(page, pos, policy, pos.botSeed);
        const byCores: Record<number, unknown> = {};
        for (const cores of [1, 4, 8]) {
          const decided = await poolAction(page, pos, policy, pos.botSeed, cores);
          byCores[cores] = { action: decided.action, ms: decided.ms };
          expect(decided.action, `${pos.id} pool ${cores} vs native`).toEqual(native);
        }
        rows.push({ id: pos.id, native, byCores });
        console.log(
          JSON.stringify({
            id: pos.id,
            native,
            ms: Object.fromEntries(
              Object.entries(byCores).map(([k, v]) => [k, (v as { ms: number }).ms]),
            ),
          }),
        );
      }
      const out = path.resolve(
        "/opt/cursor/artifacts",
        `pool-determinism-xrules-${label.replace(/\s+/g, "-").toLowerCase()}.json`,
      );
      fs.mkdirSync(path.dirname(out), { recursive: true });
      fs.writeFileSync(out, JSON.stringify(rows, null, 2));
    });
  }

  test("Max + plans/rounds: one-copy decision identical at pool 1/4/8", async ({ page }) => {
    expect(specs.max).toContain("plans=24");
    expect(specs.max).toContain("rounds=2");
    expect(specs.max).toContain(
      "xrules=thestae1+pp4+keep1+combo3+cevo+shymmevo+corder+depths+depthsgo",
    );
    const pos = thestae[0];
    expect(pos).toBeTruthy();
    let baseline: unknown | null = null;
    const byCores: Record<number, { action: unknown; ms: number }> = {};
    for (const cores of [1, 4, 8]) {
      const decided = await poolAction(page, pos, specs.max, pos.botSeed, cores);
      byCores[cores] = { action: decided.action, ms: decided.ms };
      if (baseline == null) baseline = decided.action;
      else expect(decided.action, `cores=${cores}`).toEqual(baseline);
    }
    const out = path.resolve("/opt/cursor/artifacts", "pool-determinism-xrules-max-bestof.json");
    fs.mkdirSync(path.dirname(out), { recursive: true });
    fs.writeFileSync(out, JSON.stringify({ id: pos.id, baseline, byCores }, null, 2));
  });
});

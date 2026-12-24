import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { expect, test } from "@playwright/test";
import { boot, bodyFromLog, type ReplayLog } from "./pool-determinism-helpers.ts";

const FIXTURE = path.resolve(
  path.dirname(fileURLToPath(import.meta.url)),
  "fixtures/pool-determinism-captures.json",
);

type CapturePos = ReplayLog & {
  id: string;
  botSeed: string;
  humanSide?: "a" | "b";
};

const { positions } = JSON.parse(fs.readFileSync(FIXTURE, "utf8")) as { positions: CapturePos[] };

const PLANS_SPEC =
  "h0:nodes=400,k=2,alloc=world,threads=1,horizon=1,deal=block,tt=0,plans=8,planw=4,planin=12";

test("plans: 10 positions identical at pool 1/2/8 including follow", async ({ page }) => {
  test.setTimeout(900_000);
  const sample = positions.slice(0, 10);
  expect(sample.length).toBe(10);
  let followed = 0;
  for (const pos of sample) {
    const actionsByCores: unknown[][] = [];
    const viasByCores: string[][] = [];
    for (const cores of [1, 2, 8]) {
      await boot(page, `localbot=0&botcores=${cores}`);
      const body = await bodyFromLog(page, pos);
      const out = await page.evaluate(
        async ({ body: b, policy, seed, cores: n, side }) => {
          return window.__arena!.benchPlayBotTurn(b, policy, seed, n, side);
        },
        {
          body,
          policy: PLANS_SPEC,
          seed: pos.botSeed,
          cores,
          side: pos.humanSide === "a" ? "b" : "a",
        },
      );
      actionsByCores.push(out.decisions.map((d) => d.action));
      viasByCores.push(out.decisions.map((d) => d.via));
    }
    expect(actionsByCores[1], `${pos.id} pool 2`).toEqual(actionsByCores[0]);
    expect(actionsByCores[2], `${pos.id} pool 8`).toEqual(actionsByCores[0]);
    if (viasByCores[0]!.includes("follow")) followed += 1;
  }
  expect(followed, "need a followed step across the 10 positions").toBeGreaterThan(0);
});

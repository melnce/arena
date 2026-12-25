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

const SPEC =
  "h0:nodes=400,k=2,alloc=world,threads=1,horizon=1,deal=block,tt=0,plans=8,planw=8,planin=12,rounds=2,roundw=8,roundp=8,roundin=12,roundbot=h0-quick-v1,roundavg=3-4,endw=64,endcost=0.002,endnodes=100,planbonus=1,planvar=1,planvarp=4";

test("end stage: 8 positions identical at pool 1/3/8", async ({ page }) => {
  test.setTimeout(900_000);
  const sample = positions.slice(0, 8);
  expect(sample.length).toBe(8);
  for (const pos of sample) {
    const actionsByCores: unknown[][] = [];
    for (const cores of [1, 3, 8]) {
      await boot(page, `localbot=0&botcores=${cores}`);
      const body = await bodyFromLog(page, pos);
      const out = await page.evaluate(
        async ({ body: b, policy, seed, cores: n, side }) => {
          return window.__arena!.benchPlayBotTurn(b, policy, seed, n, side);
        },
        {
          body,
          policy: SPEC,
          seed: pos.botSeed,
          cores,
          side: pos.humanSide === "a" ? "b" : "a",
        },
      );
      actionsByCores.push(out.decisions.map((d) => d.action));
    }
    expect(actionsByCores[1], `${pos.id} pool 3`).toEqual(actionsByCores[0]);
    expect(actionsByCores[2], `${pos.id} pool 8`).toEqual(actionsByCores[0]);
  }
});

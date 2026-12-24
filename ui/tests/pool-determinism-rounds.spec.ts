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

const LIGHT =
  "h0:nodes=400,k=2,alloc=world,threads=1,horizon=1,deal=block,tt=0,plans=8,planw=4,planin=12,rounds=2,roundw=8,roundp=8,roundin=12,roundbot=h0-quick-v1";
const SPEC4 =
  "h0:nodes=80,horizon=3,k=2,tkill=0,tkroll=0,hbcheck=0,fuseguard=1,okill=0,hbk=0,alloc=world,threads=1,lostrank=0,order=h0-order-v59,oorder=h0-order-v59,oopen=1,onext=0,osteps=12,deal=block,net=h0-value-v106,mull=leaf,mulls=256,mullcards=h0-mullcards-v1,endpts=h0-endpts-v2,xrules=thestae1+pp4+keep1+combo3,hand=h0-hand-v1,plans=16,planw=24,planin=12,planoopen=3,planhres=1600,rounds=2,roundw=64,roundbot=h0-quick-v1";

test("rounds: 10 positions identical at pool 1/2/8 including follow", async ({ page }) => {
  test.setTimeout(900_000);
  const sample = positions.slice(0, 10);
  expect(sample.length).toBe(10);
  let followed = 0;
  let fullN = 0;
  for (const pos of sample) {
    const spec = fullN < 4 ? SPEC4 : LIGHT;
    if (fullN < 4) fullN += 1;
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
          policy: spec,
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
  expect(fullN, "need 4 complete-spec positions").toBeGreaterThanOrEqual(4);
  expect(followed, "need a followed step across the 10 positions").toBeGreaterThan(0);
});

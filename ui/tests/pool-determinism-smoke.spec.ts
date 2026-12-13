import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { expect, test } from "@playwright/test";
import { nativeAction, poolAction } from "./pool-determinism-helpers.ts";

/** Same family as `ui/tests/bot-pool.spec.ts` WORLD_SPLIT_SPEC. */
const WORLD_SPLIT_SPEC =
  "h0:nodes=4000,k=8,horizon=3,tkill=10000,tkroll=8,hbcheck=2000,fuseguard=1,okill=8,hbk=16,alloc=world,threads=8";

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

test("WORLD_SPLIT_SPEC: three capture prefixes identical at pool 1/4/8 and native", async ({
  page,
}) => {
  test.setTimeout(360_000);
  const sample = positions.slice(0, 3);
  expect(sample.length).toBe(3);
  for (const pos of sample) {
    const native = await nativeAction(page, pos, WORLD_SPLIT_SPEC, pos.botSeed);
    for (const cores of [1, 4, 8]) {
      const decided = await poolAction(page, pos, WORLD_SPLIT_SPEC, pos.botSeed, cores);
      expect(decided.action, `${pos.id} pool ${cores}`).toEqual(native);
    }
  }
});

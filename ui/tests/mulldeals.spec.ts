/** `mulldeals`: the bot plays the best swaps of its opening hand on before it chooses one. */
import { expect, test } from "@playwright/test";
import { decidePlans, drivePlansJobOnGame, planFollower } from "../src/plans-driver.ts";
import { stripPlanFollowKeys } from "../src/policy-labels.ts";
import type { NeutralAction } from "../src/types.ts";
import { createWasmGame } from "../src/wasm-game.ts";
import { deck, loadEngine } from "./v2-engine.ts";
import { openTable } from "./v2-helpers.ts";

const [HAVEN, FOREST] = [deck("s11-haven-elana"), deck("s11-forest-tempo")];
/** The served opening hand with 32 deals (after eight of them only the best four swaps go on), and a small search
 * behind it. */
const PLAYED_ON =
  "h0:nodes=8,horizon=3,k=1,alloc=world,threads=1,deal=block,order=h0-order-v60,oorder=h0-order-v60,oopen=1,ocut=1,onext=0,net=h0-value-v112,mull=leaf,mulls=256,mullcards=h0-mullcards-v4,mulldeals=32,endpts=h0-endpts-v7,hand=h0-hand-v2,plans=2,planw=1,rounds=3,roundavg=4-4,roundw=1,roundbot=h0-quick-v9,rsync=1";

function openingHand(seed: number) {
  loadEngine();
  return createWasmGame(String(seed), HAVEN, FOREST, "a", undefined);
}

test("the workers' way comes to the same swap as thinking on one thread", async () => {
  test.setTimeout(120_000);
  const swaps = new Set<string>();
  for (const seed of [1, 2, 3, 4]) {
    const game = openingHand(seed);
    const here = JSON.parse(game.botAction(PLAYED_ON, String(seed))) as NeutralAction;
    expect(drivePlansJobOnGame(game, PLAYED_ON, String(seed)).action).toEqual(here);
    let tasks = 0;
    const pool = {
      job: async ({ policy, botSeed }: { policy?: string; botSeed?: string }) => {
        tasks++;
        return drivePlansJobOnGame(game, policy!, botSeed!);
      },
    };
    const host = planFollower(PLAYED_ON);
    expect(await decidePlans({ policy: PLAYED_ON, seed: String(seed), game, pool, host })).toEqual(here);
    expect(tasks).toBe(1);
    host.free();
    swaps.add(JSON.stringify(here));
    game.free();
  }
  expect(swaps.size).toBeGreaterThan(1);
});

test("without workers it is the network's word alone: nobody waits on the page's own thread", () => {
  const plain = stripPlanFollowKeys(PLAYED_ON);
  expect(plain).not.toContain("mulldeals");
  expect(plain).toContain("mull=leaf,mulls=256,mullcards=h0-mullcards-v4");
  const game = openingHand(1);
  expect(JSON.parse(game.botAction(plain, "1"))).toHaveProperty("mulligan");
  game.free();
});

test("at the table the opening hand is work for the workers, but only if it is played on", async ({ page }) => {
  test.setTimeout(120_000);
  await openTable(page);
  const taken = (spec: string) =>
    page.evaluate(
      async ({ spec, deckA, deckB }) => {
        const { load, armBot, match, lastBotWorkerStep } = window.__arena2!;
        load({ v: 1, kind: "replay-log", seed: "2", deckA: JSON.parse(deckA), deckB: JSON.parse(deckB), first: "a", actions: [] });
        let thought = false;
        const stop = match.state.subscribe(() => {
          if (match.state.get().thinkingSince != null) thought = true;
        });
        armBot("b", spec);
        while (match.session!.actions.length === 0) await new Promise((r) => setTimeout(r, 20));
        stop();
        return { thought, action: match.session!.actions[0], ...lastBotWorkerStep() };
      },
      { spec, deckA: HAVEN, deckB: FOREST },
    );
  const played = await taken(PLAYED_ON);
  expect(played).toMatchObject({ thought: true, backend: "worker" });
  expect(played.action).toHaveProperty("mulligan");
  expect((await taken(stripPlanFollowKeys(PLAYED_ON))).thought).toBe(false);
});

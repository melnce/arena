import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { expect, test } from "@playwright/test";
import { boot, poolAction, readServeSpecs } from "./pool-determinism-helpers.ts";

const FIXTURE = path.resolve(
  path.dirname(fileURLToPath(import.meta.url)),
  "fixtures/pool-determinism-bestof-turns.json",
);

type TurnFix = {
  id: string;
  seed: string;
  deckA: Record<string, number>;
  deckB: Record<string, number>;
  first: string;
  humanSide: "a" | "b";
  botSeqAtStart: number;
  prefixLen: number;
  expectedSteps: number;
  actions: unknown[];
};

const { turns } = JSON.parse(fs.readFileSync(FIXTURE, "utf8")) as { turns: TurnFix[] };
const { max } = readServeSpecs();

async function playBotTurn(
  page: import("@playwright/test").Page,
  turn: TurnFix,
  cores: number,
): Promise<{ actions: unknown[]; ms: number[] }> {
  const actions = [...turn.actions];
  const out: unknown[] = [];
  const ms: number[] = [];
  let botSeq = turn.botSeqAtStart;
  for (let step = 0; step < 40; step++) {
    await boot(page, `localbot=0&botcores=${cores}`);
    const info = await page.evaluate(
      (log) => {
        window.__arena!.loadLog({
          v: 1,
          kind: "replay-log",
          seed: String(log.seed),
          deckA: log.deckA,
          deckB: log.deckB,
          first: log.first,
          actions: log.actions,
        });
        const tc = document.getElementById("turnCounter");
        return {
          phase: tc?.getAttribute("data-phase") ?? "",
          acting: tc?.getAttribute("data-acting") ?? "",
        };
      },
      { ...turn, actions },
    );
    if (info.phase === "terminal" || info.acting === turn.humanSide) break;
    const botSeed = String(BigInt(turn.seed) + BigInt(botSeq));
    const decided = await poolAction(
      page,
      { ...turn, actions },
      max,
      botSeed,
      cores,
    );
    out.push(decided.action);
    ms.push(decided.ms);
    actions.push(decided.action);
    botSeq += 1;
  }
  return { actions: out, ms };
}

test.describe("Max + bestof=2 complete turns", () => {
  test.skip(!!process.env.CI, "3 full Max+bestof=2 turns × pool 1/4/8; run chromium-pool-determinism locally");
  test.setTimeout(10_800_000);

  test("3 turns identical across pool 1/4/8", async ({ page }) => {
    expect(turns.length).toBe(3);
    const rows: unknown[] = [];
    for (const turn of turns) {
      let baseline: unknown[] | null = null;
      const byCores: Record<number, { actions: unknown[]; ms: number[] }> = {};
      for (const cores of [1, 4, 8]) {
        const played = await playBotTurn(page, turn, cores);
        byCores[cores] = played;
        expect(played.actions.length, `${turn.id} cores=${cores} empty turn`).toBeGreaterThan(0);
        if (baseline == null) baseline = played.actions;
        else expect(played.actions, `${turn.id} cores=${cores}`).toEqual(baseline);
      }
      rows.push({ id: turn.id, baseline, byCores });
      console.log(
        JSON.stringify({
          id: turn.id,
          n: baseline?.length,
          ms: Object.fromEntries(Object.entries(byCores).map(([k, v]) => [k, v.ms])),
        }),
      );
    }
    const out = path.resolve("/opt/cursor/artifacts", "pool-determinism-bestof-turns.json");
    fs.mkdirSync(path.dirname(out), { recursive: true });
    fs.writeFileSync(out, JSON.stringify(rows, null, 2));
  });
});

import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { expect, test } from "@playwright/test";
import { bodyFromLog, readServeSpecs } from "./pool-determinism-helpers.ts";

const here = path.dirname(fileURLToPath(import.meta.url));
const repo = path.resolve(here, "../..");
const FIX = path.resolve(here, "fixtures/max-speed-turns.json");
const gated = process.env.RACE_AHEAD_BENCH === "1";
const TABLE = "/tmp/race-ahead-bench/table.txt";
const LOG = "/tmp/race-ahead-bench/rows.jsonl";

type Turn = {
  path: string;
  seed: string;
  humanSide: string;
  bot: string;
  turn: number;
  start_ply: number;
  n_steps: number;
  forest: boolean;
};

function loadTurns(): Turn[] {
  if (!fs.existsSync(FIX)) return [];
  const raw = JSON.parse(fs.readFileSync(FIX, "utf8")) as { forest: Turn[] };
  return raw.forest ?? [];
}

function loadCap(t: Turn) {
  const fp = path.join(repo, t.path);
  if (!fs.existsSync(fp)) return null;
  return JSON.parse(fs.readFileSync(fp, "utf8")) as {
    seed: string;
    deckA: Record<string, number>;
    deckB: Record<string, number>;
    first: string;
    actions: unknown[];
    humanSide: string;
  };
}

function botSeedAtPly(cap: { seed: string; actions: unknown[] }, bot: string, ply: number): string {
  const base = BigInt(cap.seed);
  let seq = 0n;
  for (let i = 0; i < ply; i++) {
    const step = cap.actions[i] as Record<string, { player?: string } | undefined>;
    if (!step || step.reseed != null) continue;
    for (const v of Object.values(step)) {
      if (v && typeof v === "object" && v.player === bot) {
        seq += 1n;
        break;
      }
    }
  }
  return (base + seq).toString();
}

test("look-ahead forest[:8] Full/Max with and without ahead", async ({ page }) => {
  test.skip(!gated, "set RACE_AHEAD_BENCH=1");
  test.setTimeout(14_400_000);
  const { strong, max } = readServeSpecs();
  await page.goto("/old/?localbot=0&botcores=4");
  await expect(page.locator("#bundleMeta")).toContainText("cards", { timeout: 30_000 });
  const hw = (await page.evaluate(() => navigator.hardwareConcurrency ?? 0)) || 0;
  const coresList = hw > 0 && hw < 8 ? [4, 8] : [8];
  const rows: Array<{ name: string; policy: string; ahead: boolean; cores: number[] }> = [];
  for (const ahead of [false, true]) {
    rows.push({ name: `Full ${ahead ? "ahead" : "off"}`, policy: strong, ahead, cores: coresList });
    rows.push({ name: `Max ${ahead ? "ahead" : "off"}`, policy: max, ahead, cores: coresList });
  }
  const sample = loadTurns()
    .map((t) => ({ t, cap: loadCap(t) }))
    .filter((x): x is { t: Turn; cap: NonNullable<ReturnType<typeof loadCap>> } => x.cap != null)
    .slice(0, 8);
  expect(sample.length, "need 8 max-speed-turns captures").toBeGreaterThanOrEqual(8);
  fs.mkdirSync("/tmp/race-ahead-bench", { recursive: true });
  fs.writeFileSync(LOG, "");
  const header = `look-ahead forest[:8] browser pool; machine cores=${hw}; s/turn mean/longest; ahead used/started`;
  const lines: string[] = [header];
  fs.writeFileSync(TABLE, lines.join("\n") + "\n");
  for (const row of rows) {
    const cells: string[] = [];
    for (const cores of row.cores) {
      await page.goto(`/old/?localbot=0&botcores=${cores}`);
      await expect(page.locator("#bundleMeta")).toContainText("cards", { timeout: 30_000 });
      await page.evaluate((on) => window.__arena!.setLookAheadEnabled(on), row.ahead);
      const secs: number[] = [];
      let wallMs = 0;
      let aheadN = 0;
      let aheadUsed = 0;
      let lookMs = 0;
      let roundsMs = 0;
      for (const { t, cap } of sample) {
        const pos = {
          seed: String(cap.seed),
          deckA: cap.deckA,
          deckB: cap.deckB,
          first: cap.first,
          actions: (cap.actions as unknown[]).slice(0, t.start_ply),
          botSeed: botSeedAtPly(cap, t.bot, t.start_ply),
        };
        const body = await bodyFromLog(page, pos);
        const out = await page.evaluate(
          async ({ body: b, policy: pol, seed, cores: n, side }) => {
            const t0 = performance.now();
            const played = await window.__arena!.benchPlayBotTurn(b, pol, seed, n, side);
            const parts = played.decisions.reduce(
              (a, d) => ({
                look: a.look + (d.lookMs ?? 0),
                rounds: a.rounds + (d.roundsMs ?? 0),
                ahead: a.ahead + (d.ahead ?? 0),
                aheadUsed: a.aheadUsed + (d.aheadUsed ?? 0),
              }),
              { look: 0, rounds: 0, ahead: 0, aheadUsed: 0 },
            );
            return { ms: performance.now() - t0, n: played.decisions.length, parts };
          },
          { body, policy: row.policy, seed: pos.botSeed, cores, side: t.bot },
        );
        expect(out.n, `${row.name} ${t.path} t${t.turn}`).toBeGreaterThan(0);
        const s = out.ms / 1000;
        secs.push(s);
        wallMs += out.ms;
        lookMs += out.parts.look;
        roundsMs += out.parts.rounds;
        aheadN += out.parts.ahead;
        aheadUsed += out.parts.aheadUsed;
        fs.appendFileSync(
          LOG,
          JSON.stringify({
            spec: row.name,
            ahead: row.ahead,
            cores,
            path: t.path,
            turn: t.turn,
            s,
            lookMs: out.parts.look,
            roundsMs: out.parts.rounds,
            aheadN: out.parts.ahead,
            aheadUsed: out.parts.aheadUsed,
          }) + "\n",
        );
        console.log(
          `${row.name} ${cores}w t${t.turn} ${s.toFixed(3)}s look=${(out.parts.look / 1000).toFixed(2)} rounds=${(out.parts.rounds / 1000).toFixed(2)} ahead=${out.parts.aheadUsed}/${out.parts.ahead}`,
        );
      }
      const mean = secs.reduce((a, b) => a + b, 0) / secs.length;
      const longest = Math.max(...secs);
      const den = Math.max(1, wallMs);
      const used = aheadN > 0 ? ((100 * aheadUsed) / aheadN).toFixed(0) : "0";
      const cell = `${mean.toFixed(3)} / ${longest.toFixed(3)}  look=${((100 * lookMs) / den).toFixed(0)}% rounds=${((100 * roundsMs) / den).toFixed(0)}% ahead=${aheadUsed}/${aheadN} (${used}% used)`;
      cells.push(`${cores}w ${cell}`);
      console.log(`${row.name.padEnd(14)}  ${cores}w ${cell}`);
      fs.writeFileSync(TABLE, lines.concat([`${row.name}  ${cells.join("  ")}`]).join("\n") + "\n");
    }
    const line = `${row.name.padEnd(14)}  ${cells.join("  ")}`;
    lines.push(line);
    fs.writeFileSync(TABLE, lines.join("\n") + "\n");
    console.log(line);
  }
  console.log(lines.join("\n"));
});

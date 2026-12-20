import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { expect, test } from "@playwright/test";
import { bodyFromLog, readServeSpecs } from "./pool-determinism-helpers.ts";

const here = path.dirname(fileURLToPath(import.meta.url));
const repo = path.resolve(here, "../..");
const FIX = path.resolve(here, "fixtures/max-speed-turns.json");
const gated = process.env.ROUNDS_BENCH === "1";
const TABLE = "/tmp/rounds-bench/table.txt";
const LOG = "/tmp/rounds-bench/rows.jsonl";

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

async function bootLive(page: import("@playwright/test").Page, cores: number) {
  await page.goto(`/?localbot=0&botcores=${cores}`);
  await expect(page.locator("#bundleMeta")).toContainText("cards", { timeout: 30_000 });
}

test("rounds browser timing table (1/4/8 workers)", async ({ page }) => {
  test.skip(!gated, "set ROUNDS_BENCH=1");
  test.setTimeout(28_800_000);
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
  const sample = loadTurns()
    .map((t) => ({ t, cap: loadCap(t) }))
    .filter((x): x is { t: Turn; cap: NonNullable<ReturnType<typeof loadCap>> } => x.cap != null)
    .slice(0, 12);
  expect(sample.length, "need loaded max-speed-turns captures").toBeGreaterThanOrEqual(12);
  fs.mkdirSync("/tmp/rounds-bench", { recursive: true });
  fs.writeFileSync(LOG, "");
  const lines: string[] = [];
  lines.push(`rounds browser timing (${sample.length} whole own turns): mean / longest s/turn`);
  for (const [name, policy] of rows) {
    const cells: string[] = [];
    for (const cores of [1, 4, 8]) {
      await bootLive(page, cores);
      const secs: number[] = [];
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
            return { ms: performance.now() - t0, n: played.decisions.length };
          },
          {
            body,
            policy,
            seed: pos.botSeed,
            cores,
            side: t.bot,
          },
        );
        expect(out.n, `${name} ${t.path} t${t.turn} decisions`).toBeGreaterThan(0);
        const s = out.ms / 1000;
        secs.push(s);
        fs.appendFileSync(
          LOG,
          JSON.stringify({
            spec: name,
            cores,
            path: t.path,
            turn: t.turn,
            n_steps: t.n_steps,
            decisions: out.n,
            s,
          }) + "\n",
        );
        console.log(`${name} ${cores}w t${t.turn} ${out.n}ply ${s.toFixed(3)}s`);
      }
      const mean = secs.reduce((a, b) => a + b, 0) / secs.length;
      const longest = Math.max(...secs);
      cells.push(`${mean.toFixed(3)} / ${longest.toFixed(3)}`);
      const cell = `${name.padEnd(48)}  ${cores}w ${cells[cells.length - 1]}`;
      console.log(cell);
      fs.writeFileSync(TABLE, lines.concat([`${name}  ${cells.join("  ")}`]).join("\n") + "\n");
    }
    const line = `${name.padEnd(48)}  1w ${cells[0]}  4w ${cells[1]}  8w ${cells[2]}`;
    lines.push(line);
    fs.writeFileSync(TABLE, lines.join("\n") + "\n");
    console.log(line);
  }
  console.log(lines.join("\n"));
});

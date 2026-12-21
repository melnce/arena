import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { expect, test } from "@playwright/test";
import { FORMER_SERVED_MAX_BESTOF } from "../src/policy-labels.ts";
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

test("rounds browser timing: narrow/wide 1+8w, Max 8w", async ({ page }) => {
  test.skip(!gated, "set ROUNDS_BENCH=1");
  test.setTimeout(14_400_000);
  const { strong, max } = readServeSpecs();
  const narrow = strong
    .replace("endpts=h0-endpts-v1", "endpts=h0-endpts-v2")
    .concat(
      ",hand=h0-hand-v1,plans=16,planw=24,planin=12,planoopen=3,planhres=1600,rounds=2,roundw=64,roundbot=h0-quick-v1",
    );
  let wide = narrow
    .replace(/nodes=\d+/, "nodes=1024000")
    .replace(/plans=\d+/, "plans=24")
    .replace(/planw=\d+/, "planw=32")
    .replace(/roundw=\d+/, "roundw=128");
  if (!/beam=/.test(wide)) wide = wide.replace("deal=block", "deal=block,beam=12");
  else wide = wide.replace(/beam=\d+/, "beam=12");
  if (!/depth=/.test(wide)) wide = wide.replace("deal=block", "deal=block,depth=10");
  else wide = wide.replace(/depth=\d+/, "depth=10");
  const rows: Array<{ name: string; policy: string; cores: number[] }> = [
    { name: "narrow", policy: narrow, cores: [1, 8] },
    { name: "wide", policy: wide, cores: [1, 8] },
    { name: "today Max", policy: FORMER_SERVED_MAX_BESTOF, cores: [8] },
    { name: "live Max", policy: max, cores: [8] },
  ].filter((row) => {
    const want = process.env.ROUNDS_BENCH_SPECS;
    if (!want) return true;
    return want
      .split(",")
      .map((s) => s.trim())
      .includes(row.name);
  });
  const sample = loadTurns()
    .map((t) => ({ t, cap: loadCap(t) }))
    .filter((x): x is { t: Turn; cap: NonNullable<ReturnType<typeof loadCap>> } => x.cap != null)
    .slice(0, 8);
  expect(sample.length, "need 8 max-speed-turns captures").toBeGreaterThanOrEqual(8);
  fs.mkdirSync("/tmp/rounds-bench", { recursive: true });
  fs.writeFileSync(LOG, "");
  const lines: string[] = [];
  lines.push(`rounds browser timing (${sample.length} whole own turns): s/turn mean/longest; share search/look/rounds`);
  for (const row of rows) {
    const cells: string[] = [];
    for (const cores of row.cores) {
      await bootLive(page, cores);
      const secs: number[] = [];
      let searchMs = 0;
      let lookMs = 0;
      let roundsMs = 0;
      let wallMs = 0;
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
                search: a.search + (d.searchMs ?? 0),
                look: a.look + (d.lookMs ?? 0),
                rounds: a.rounds + (d.roundsMs ?? 0),
              }),
              { search: 0, look: 0, rounds: 0 },
            );
            return { ms: performance.now() - t0, n: played.decisions.length, parts };
          },
          {
            body,
            policy: row.policy,
            seed: pos.botSeed,
            cores,
            side: t.bot,
          },
        );
        expect(out.n, `${row.name} ${t.path} t${t.turn} decisions`).toBeGreaterThan(0);
        const s = out.ms / 1000;
        secs.push(s);
        wallMs += out.ms;
        searchMs += out.parts.search;
        lookMs += out.parts.look;
        roundsMs += out.parts.rounds;
        fs.appendFileSync(
          LOG,
          JSON.stringify({
            spec: row.name,
            cores,
            path: t.path,
            turn: t.turn,
            n_steps: t.n_steps,
            decisions: out.n,
            s,
            searchMs: out.parts.search,
            lookMs: out.parts.look,
            roundsMs: out.parts.rounds,
          }) + "\n",
        );
        console.log(
          `${row.name} ${cores}w t${t.turn} ${out.n}ply ${s.toFixed(3)}s search=${(out.parts.search / 1000).toFixed(2)} look=${(out.parts.look / 1000).toFixed(2)} rounds=${(out.parts.rounds / 1000).toFixed(2)}`,
        );
      }
      const mean = secs.reduce((a, b) => a + b, 0) / secs.length;
      const longest = Math.max(...secs);
      const den = Math.max(1, wallMs);
      const cell = `${mean.toFixed(3)} / ${longest.toFixed(3)}  search=${((100 * searchMs) / den).toFixed(0)}% look=${((100 * lookMs) / den).toFixed(0)}% rounds=${((100 * roundsMs) / den).toFixed(0)}%`;
      cells.push(`${cores}w ${cell}`);
      console.log(`${row.name.padEnd(12)}  ${cores}w ${cell}`);
      fs.writeFileSync(TABLE, lines.concat([`${row.name}  ${cells.join("  ")}`]).join("\n") + "\n");
    }
    const line = `${row.name.padEnd(12)}  ${cells.join("  ")}`;
    lines.push(line);
    fs.writeFileSync(TABLE, lines.join("\n") + "\n");
    console.log(line);
  }
  console.log(lines.join("\n"));
});

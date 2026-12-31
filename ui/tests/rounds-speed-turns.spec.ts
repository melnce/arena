import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { expect, test } from "@playwright/test";
import {
  FORMER_SERVED_MAX_BESTOF,
  FORMER_SERVED_MAX_PLANS,
  FORMER_SERVED_MAX_OKCHECK,
  FORMER_SERVED_MAX_ENDGAMES,
  FORMER_SERVED_MAX_RACE,
  FORMER_SERVED_STRONG_OCUT,
  FORMER_SERVED_STRONG_OKCHECK,
  FORMER_SERVED_STRONG_ENDGAMES,
  FORMER_SERVED_STRONG_PLANS,
  FORMER_SERVED_STRONG_RACE,
} from "../src/policy-labels.ts";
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
  await page.goto(`/old/?localbot=0&botcores=${cores}`);
  await expect(page.locator("#bundleMeta")).toContainText("cards", { timeout: 30_000 });
}

test("rounds browser timing: narrow/wide 1+8w, Max 8w", async ({ page }) => {
  test.skip(!gated, "set ROUNDS_BENCH=1");
  test.setTimeout(14_400_000);
  const { strong, max } = readServeSpecs();
  const narrow = strong;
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
    { name: "today Full", policy: FORMER_SERVED_STRONG_OCUT, cores: [8] },
    { name: "live Full", policy: strong, cores: [8] },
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

const x29bTimes = process.env.X29B_TIMES === "1";
const X29B_TABLE = "/tmp/x29b-times/table.txt";
const X29B_LOG = "/tmp/x29b-times/rows.jsonl";

function patchH0(spec: string, patches: Record<string, string>): string {
  const parts = spec
    .slice(3)
    .split(",")
    .map((p) => p.trim())
    .filter(Boolean);
  for (const [k, v] of Object.entries(patches)) {
    const i = parts.findIndex((p) => p.split("=")[0] === k);
    if (i >= 0) parts[i] = `${k}=${v}`;
    else parts.push(`${k}=${v}`);
  }
  return `h0:${parts.join(",")}`;
}

test("X29b Forest 8-worker browser pool times", async ({ page }) => {
  test.skip(!x29bTimes, "set X29B_TIMES=1");
  test.setTimeout(14_400_000);
  const { strong, max } = readServeSpecs();
  const a = patchH0(strong, {
    roundshare: "0.9/0.9/0.9/0.9/0.9",
    rounddrop: "0.1",
    roundeps: "0.2",
    roundgrow: "1",
    planrace: "1",
  });
  const rows: Array<{ name: string; policy: string }> = [
    { name: "Full", policy: strong },
    { name: "A", policy: a },
    { name: "A roundeps=0.3", policy: patchH0(a, { roundeps: "0.3" }) },
    { name: "A roundgrow=0", policy: patchH0(a, { roundgrow: "0" }) },
    { name: "A k=8,nodes=512000", policy: patchH0(a, { k: "8", nodes: "512000" }) },
    { name: "Max", policy: max },
    {
      name: "B",
      policy: patchH0(a, {
        k: "8",
        nodes: "2048000",
        beam: "16",
        depth: "12",
        roundw: "256",
        rounddrop: "0.05",
        roundeps: "0.1",
      }),
    },
  ];
  const b = rows[rows.length - 1]!.policy;
  rows.push({
    name: "B plans=40,…",
    policy: patchH0(b, {
      plans: "40",
      planw: "24",
      planin: "30",
      roundin: "30",
      roundp: "24",
      planvarp: "16",
    }),
  });
  const sample = loadTurns()
    .map((t) => ({ t, cap: loadCap(t) }))
    .filter((x): x is { t: Turn; cap: NonNullable<ReturnType<typeof loadCap>> } => x.cap != null)
    .slice(0, 8);
  expect(sample.length, "need 8 Forest captures").toBeGreaterThanOrEqual(8);
  fs.mkdirSync("/tmp/x29b-times", { recursive: true });
  fs.writeFileSync(X29B_LOG, "");
  const lines: string[] = [
    "X29b browser pool 8w (8 Forest turns): s/turn mean/longest; continuations from native; split serial/worlds/look/rounds on Full and A",
  ];
  await bootLive(page, 8);
  for (const row of rows) {
    const secs: number[] = [];
    let serialMs = 0;
    let worldsMs = 0;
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
        async ({ body: b, policy: pol, seed, side }) => {
          const t0 = performance.now();
          const played = await window.__arena!.benchPlayBotTurn(b, pol, seed, 8, side);
          const parts = played.decisions.reduce(
            (acc, d) => ({
              serial: acc.serial + (d.serialMs ?? 0),
              worlds: acc.worlds + (d.worldsMs ?? 0),
              look: acc.look + (d.lookMs ?? 0),
              rounds: acc.rounds + (d.roundsMs ?? 0),
            }),
            { serial: 0, worlds: 0, look: 0, rounds: 0 },
          );
          return { ms: performance.now() - t0, n: played.decisions.length, parts };
        },
        { body, policy: row.policy, seed: pos.botSeed, side: t.bot },
      );
      expect(out.n, `${row.name} ${t.path} t${t.turn} decisions`).toBeGreaterThan(0);
      const s = out.ms / 1000;
      secs.push(s);
      wallMs += out.ms;
      serialMs += out.parts.serial;
      worldsMs += out.parts.worlds;
      lookMs += out.parts.look;
      roundsMs += out.parts.rounds;
      fs.appendFileSync(
        X29B_LOG,
        JSON.stringify({
          spec: row.name,
          path: t.path,
          turn: t.turn,
          decisions: out.n,
          s,
          serialMs: out.parts.serial,
          worldsMs: out.parts.worlds,
          lookMs: out.parts.look,
          roundsMs: out.parts.rounds,
        }) + "\n",
      );
      console.log(
        `${row.name} t${t.turn} ${out.n}ply ${s.toFixed(3)}s serial=${(out.parts.serial / 1000).toFixed(2)} worlds=${(out.parts.worlds / 1000).toFixed(2)} look=${(out.parts.look / 1000).toFixed(2)} rounds=${(out.parts.rounds / 1000).toFixed(2)}`,
      );
    }
    const mean = secs.reduce((x, y) => x + y, 0) / secs.length;
    const longest = Math.max(...secs);
    const den = Math.max(1, wallMs);
    const split =
      row.name === "Full" || row.name === "A"
        ? `  serial=${((100 * serialMs) / den).toFixed(0)}% worlds=${((100 * worldsMs) / den).toFixed(0)}% look=${((100 * lookMs) / den).toFixed(0)}% rounds=${((100 * roundsMs) / den).toFixed(0)}%`
        : "";
    const line = `${row.name.padEnd(22)}  ${mean.toFixed(3)} / ${longest.toFixed(3)}${split}`;
    lines.push(line);
    fs.writeFileSync(X29B_TABLE, lines.join("\n") + "\n");
    console.log(line);
  }
  console.log(lines.join("\n"));
});

const x36Times = process.env.X36_TIMES === "1";
const X36_TABLE = "/tmp/x36-times/table.txt";
const X36_LOG = "/tmp/x36-times/rows.jsonl";

test("X36 8-worker Full/Max times: former plans vs policy-net race", async ({ page }) => {
  test.skip(!x36Times, "set X36_TIMES=1");
  test.setTimeout(14_400_000);
  const { strong, max } = readServeSpecs();
  const rows: Array<{ name: string; policy: string }> = [
    { name: "former Full", policy: FORMER_SERVED_STRONG_PLANS },
    { name: "new Full", policy: strong },
    { name: "former Max", policy: FORMER_SERVED_MAX_PLANS },
    { name: "new Max", policy: max },
  ].filter((row) => process.env.X36_ONLY !== "new" || row.name.startsWith("new "));
  const sample = loadTurns()
    .map((t) => ({ t, cap: loadCap(t) }))
    .filter((x): x is { t: Turn; cap: NonNullable<ReturnType<typeof loadCap>> } => x.cap != null)
    .slice(0, 8);
  expect(sample.length, "need 8 max-speed-turns captures").toBeGreaterThanOrEqual(8);
  fs.mkdirSync("/tmp/x36-times", { recursive: true });
  fs.writeFileSync(X36_LOG, "");
  const nproc = os.cpus().length;
  const lines: string[] = [
    `X36 browser pool 8w (8 Forest turns) machine cores=${nproc}: s/turn mean/longest; split serial/worlds/look/rounds/end; residual = wall − those (main-thread/provide)`,
  ];
  await bootLive(page, 8);
  for (const row of rows) {
    const secs: number[] = [];
    let serialMs = 0;
    let worldsMs = 0;
    let lookMs = 0;
    let roundsMs = 0;
    let endMs = 0;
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
        async ({ body: b, policy: pol, seed, side }) => {
          const t0 = performance.now();
          const played = await window.__arena!.benchPlayBotTurn(b, pol, seed, 8, side);
          const parts = played.decisions.reduce(
            (acc, d) => ({
              serial: acc.serial + (d.serialMs ?? 0),
              worlds: acc.worlds + (d.worldsMs ?? 0),
              look: acc.look + (d.lookMs ?? 0),
              rounds: acc.rounds + (d.roundsMs ?? 0),
              end: acc.end + (d.endMs ?? 0),
            }),
            { serial: 0, worlds: 0, look: 0, rounds: 0, end: 0 },
          );
          return { ms: performance.now() - t0, n: played.decisions.length, parts };
        },
        { body, policy: row.policy, seed: pos.botSeed, side: t.bot },
      );
      expect(out.n, `${row.name} ${t.path} t${t.turn} decisions`).toBeGreaterThan(0);
      const s = out.ms / 1000;
      secs.push(s);
      wallMs += out.ms;
      serialMs += out.parts.serial;
      worldsMs += out.parts.worlds;
      lookMs += out.parts.look;
      roundsMs += out.parts.rounds;
      endMs += out.parts.end;
      fs.appendFileSync(
        X36_LOG,
        JSON.stringify({
          spec: row.name,
          path: t.path,
          turn: t.turn,
          decisions: out.n,
          s,
          serialMs: out.parts.serial,
          worldsMs: out.parts.worlds,
          lookMs: out.parts.look,
          roundsMs: out.parts.rounds,
          endMs: out.parts.end,
        }) + "\n",
      );
      console.log(
        `${row.name} t${t.turn} ${out.n}ply ${s.toFixed(3)}s serial=${(out.parts.serial / 1000).toFixed(2)} worlds=${(out.parts.worlds / 1000).toFixed(2)} look=${(out.parts.look / 1000).toFixed(2)} rounds=${(out.parts.rounds / 1000).toFixed(2)} end=${(out.parts.end / 1000).toFixed(2)}`,
      );
    }
    const mean = secs.reduce((x, y) => x + y, 0) / secs.length;
    const longest = Math.max(...secs);
    const den = Math.max(1, wallMs);
    const residual = Math.max(0, wallMs - serialMs - worldsMs - lookMs - roundsMs - endMs);
    const perTurn = secs.map((s, i) => `t${sample[i]!.t.turn}=${s.toFixed(2)}`).join(" ");
    const line = `${row.name.padEnd(12)}  ${mean.toFixed(3)} / ${longest.toFixed(3)}  ${perTurn}  serial=${((100 * serialMs) / den).toFixed(0)}% worlds=${((100 * worldsMs) / den).toFixed(0)}% look=${((100 * lookMs) / den).toFixed(0)}% rounds=${((100 * roundsMs) / den).toFixed(0)}% end=${((100 * endMs) / den).toFixed(0)}% residual=${((100 * residual) / den).toFixed(0)}%`;
    lines.push(line);
    fs.writeFileSync(X36_TABLE, lines.join("\n") + "\n");
    console.log(line);
  }
  console.log(lines.join("\n"));
});

const okcheckTimes = process.env.OKCHECK_TIMES === "1";
const OKCHECK_TABLE = "/tmp/okcheck-times/table.txt";
const OKCHECK_LOG = "/tmp/okcheck-times/rows.jsonl";

test("okcheck ± browser 8-worker times (Full/Max)", async ({ page }) => {
  test.skip(!okcheckTimes, "set OKCHECK_TIMES=1");
  test.setTimeout(14_400_000);
  const { strong, max } = readServeSpecs();
  const rows: Array<{ name: string; policy: string }> = [
    { name: "Full off", policy: FORMER_SERVED_STRONG_RACE },
    { name: "Full on", policy: strong },
    { name: "Max off", policy: FORMER_SERVED_MAX_RACE },
    { name: "Max on", policy: max },
  ].filter((row) => {
    const want = process.env.OKCHECK_SPECS;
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
  fs.mkdirSync("/tmp/okcheck-times", { recursive: true });
  fs.writeFileSync(OKCHECK_LOG, "");
  const lines: string[] = [
    `okcheck browser 8w (${sample.length} forest turns, nproc=${os.cpus().length}): s/turn mean/longest`,
  ];
  await bootLive(page, 8);
  await page.evaluate(() => {
    window.__arena!.resetMaxTurnGuard();
    const t0 = Date.now();
    window.__arena!.setMaxTurnGuardClock(() => t0);
  });
  for (const row of rows) {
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
        async ({ body: b, policy: pol, seed, side }) => {
          const t0 = performance.now();
          const played = await window.__arena!.benchPlayBotTurn(b, pol, seed, 8, side);
          return { ms: performance.now() - t0, n: played.decisions.length };
        },
        { body, policy: row.policy, seed: pos.botSeed, side: t.bot },
      );
      expect(out.n, `${row.name} ${t.path} t${t.turn} decisions`).toBeGreaterThan(0);
      const s = out.ms / 1000;
      secs.push(s);
      fs.appendFileSync(
        OKCHECK_LOG,
        JSON.stringify({ spec: row.name, path: t.path, turn: t.turn, decisions: out.n, s }) + "\n",
      );
      console.log(`${row.name} t${t.turn} ${out.n}ply ${s.toFixed(3)}s`);
    }
    const mean = secs.reduce((a, b) => a + b, 0) / secs.length;
    const longest = Math.max(...secs);
    const line = `${row.name.padEnd(12)}  mean=${mean.toFixed(3)}s longest=${longest.toFixed(3)}s`;
    lines.push(line);
    fs.writeFileSync(OKCHECK_TABLE, lines.join("\n") + "\n");
    console.log(line);
  }
  console.log(lines.join("\n"));
});

const endTimes = process.env.END_TIMES === "1";
const END_TABLE = "/tmp/end-times/table.txt";
const END_LOG = "/tmp/end-times/rows.jsonl";

test("fewer practice games vs main browser 8-worker times (Full/Max)", async ({ page }) => {
  test.skip(!endTimes, "set END_TIMES=1");
  test.setTimeout(14_400_000);
  const { strong, max } = readServeSpecs();
  const rows: Array<{ name: string; policy: string }> = [
    { name: "Full main", policy: FORMER_SERVED_STRONG_ENDGAMES },
    { name: "Full now", policy: strong },
    { name: "Max main", policy: FORMER_SERVED_MAX_ENDGAMES },
    { name: "Max now", policy: max },
  ].filter((row) => {
    const want = process.env.END_SPECS;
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
  fs.mkdirSync("/tmp/end-times", { recursive: true });
  fs.writeFileSync(END_LOG, "");
  const lines: string[] = [
    `fewer practice games browser 8w (${sample.length} forest turns, nproc=${os.cpus().length}): s/turn mean/longest`,
  ];
  await bootLive(page, 8);
  await page.evaluate(() => {
    window.__arena!.resetMaxTurnGuard();
    const t0 = Date.now();
    window.__arena!.setMaxTurnGuardClock(() => t0);
  });
  for (const row of rows) {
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
        async ({ body: b, policy: pol, seed, side }) => {
          const t0 = performance.now();
          const played = await window.__arena!.benchPlayBotTurn(b, pol, seed, 8, side);
          return { ms: performance.now() - t0, n: played.decisions.length };
        },
        { body, policy: row.policy, seed: pos.botSeed, side: t.bot },
      );
      expect(out.n, `${row.name} ${t.path} t${t.turn} decisions`).toBeGreaterThan(0);
      const s = out.ms / 1000;
      secs.push(s);
      fs.appendFileSync(
        END_LOG,
        JSON.stringify({ spec: row.name, path: t.path, turn: t.turn, decisions: out.n, s }) + "\n",
      );
      console.log(`${row.name} t${t.turn} ${out.n}ply ${s.toFixed(3)}s`);
    }
    const mean = secs.reduce((a, b) => a + b, 0) / secs.length;
    const longest = Math.max(...secs);
    const line = `${row.name.padEnd(12)}  mean=${mean.toFixed(3)}s longest=${longest.toFixed(3)}s`;
    lines.push(line);
    fs.writeFileSync(END_TABLE, lines.join("\n") + "\n");
    console.log(line);
  }
  console.log(lines.join("\n"));
});


import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { expect, test } from "@playwright/test";
import { bodyFromLog, boot, readServeSpecs } from "./pool-determinism-helpers.ts";

const here = path.dirname(fileURLToPath(import.meta.url));
const repo = path.resolve(here, "../..");
const FIX = path.resolve(here, "fixtures/max-speed-turns.json");
const gated = process.env.MAX_SPEED_GATE === "1";
const LOG = "/tmp/max-speed-logs/gate-rows.jsonl";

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

type Decision = {
  action: unknown;
  ms: number;
  via: string;
  kept: number | null;
  counters: {
    plans: number;
    steps_followed: number;
    divergences: number;
    replans: number;
    planning_closed: boolean;
  } | null;
  planValues: Array<{ plan: number; value: number; complete: boolean }>;
};

type PlayedTurn = { ms: number; decisions: Decision[] };

function loadTurns(): { forest: Turn[]; other: Turn[] } {
  if (!fs.existsSync(FIX)) return { forest: [], other: [] };
  return JSON.parse(fs.readFileSync(FIX, "utf8")) as { forest: Turn[]; other: Turn[] };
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

function cheapMax(max: string): string {
  return max
    .replace(/nodes=\d+/, "nodes=8000")
    .replace(/hres=\d+/, "hres=200")
    .replace(/planhres=\d+/, "planhres=200");
}

function f32eq(a: number, b: number): boolean {
  if (Number.isNaN(a) && Number.isNaN(b)) return true;
  const buf = new ArrayBuffer(4);
  const f = new Float32Array(buf);
  const u = new Uint32Array(buf);
  f[0] = a;
  const ba = u[0];
  f[0] = b;
  return ba === u[0];
}

function appendLog(row: unknown) {
  fs.mkdirSync("/tmp/max-speed-logs", { recursive: true });
  fs.appendFileSync(LOG, JSON.stringify(row) + "\n");
}

async function bootOnce(page: import("@playwright/test").Page) {
  for (let attempt = 0; attempt < 3; attempt++) {
    try {
      await boot(page, "localbot=0&botcores=8");
      return;
    } catch (err) {
      console.log("boot retry", attempt + 1, String(err));
      if (attempt === 2) throw err;
    }
  }
}

async function playTurn(
  page: import("@playwright/test").Page,
  cap: NonNullable<ReturnType<typeof loadCap>>,
  ply: number,
  t: Turn,
  policy: string,
  cores: number,
  serial: boolean,
): Promise<PlayedTurn> {
  const pos = {
    seed: String(cap.seed),
    deckA: cap.deckA,
    deckB: cap.deckB,
    first: cap.first,
    actions: (cap.actions as unknown[]).slice(0, ply),
    botSeed: botSeedAtPly(cap, t.bot, ply),
  };
  const body = await bodyFromLog(page, pos);
  return page.evaluate(
    async ({ body: b, policy: pol, botSeed: seed, cores: n, bot: side, serial: seq }) => {
      window.__arena!.setForceSerialBestof(seq);
      try {
        return await window.__arena!.benchPlayBotTurn(b, pol, seed, n, side);
      } finally {
        window.__arena!.setForceSerialBestof(false);
      }
    },
    { body, policy, botSeed: pos.botSeed, cores, bot: t.bot, serial },
  );
}

function compareTurn(label: string, serial: PlayedTurn, got: PlayedTurn) {
  expect(got.decisions.length, `${label} n_decisions`).toBe(serial.decisions.length);
  expect(got.decisions.length, `${label} played at least one decision`).toBeGreaterThan(0);
  for (let i = 0; i < serial.decisions.length; i++) {
    const s = serial.decisions[i]!;
    const g = got.decisions[i]!;
    expect(g.action, `${label} d${i} action`).toEqual(s.action);
    expect(g.counters, `${label} d${i} counters`).toEqual(s.counters);
    expect(g.kept, `${label} d${i} kept`).toEqual(s.kept);
    expect(g.planValues.length, `${label} d${i} plans`).toBe(s.planValues.length);
    for (let p = 0; p < s.planValues.length; p++) {
      expect(g.planValues[p]!.complete, `${label} d${i} p${p} complete`).toBe(
        s.planValues[p]!.complete,
      );
      expect(
        f32eq(g.planValues[p]!.value, s.planValues[p]!.value),
        `${label} d${i} p${p} value ${g.planValues[p]!.value} vs ${s.planValues[p]!.value}`,
      ).toBe(true);
    }
  }
}

function tally(decisions: Decision[]) {
  const last = decisions[decisions.length - 1]?.counters;
  return {
    n: decisions.length,
    followed: last?.steps_followed ?? 0,
    divergences: last?.divergences ?? 0,
    replans: last?.replans ?? 0,
    closed: last?.planning_closed ?? false,
    plans: last?.plans ?? 0,
  };
}

function compactDecisions(decisions: Decision[]) {
  return decisions.map((d) => ({
    via: d.via,
    kept: d.kept,
    ms: d.ms,
    counters: d.counters,
    planValues: d.planValues,
  }));
}

function logRow(
  spec: string,
  t: Turn,
  w: number,
  seq: boolean,
  played: PlayedTurn,
) {
  const st = tally(played.decisions);
  appendLog({
    spec,
    path: t.path,
    turn: t.turn,
    forest: t.forest,
    W: w,
    seq,
    ms: played.ms,
    nDecisions: played.decisions.length,
    counters: st,
    decisions: compactDecisions(played.decisions),
  });
  return st;
}

test("max-speed gate: complete cheap turns serial vs concurrent", async ({ page }) => {
  test.skip(!gated, "set MAX_SPEED_GATE=1 (needs captures/ + minutes per turn)");
  test.setTimeout(10_800_000);
  fs.mkdirSync("/tmp/max-speed-logs", { recursive: true });
  if (!process.env.MAX_SPEED_KEEP_LOG) fs.writeFileSync(LOG, "");
  const specs = readServeSpecs();
  const cheap = cheapMax(specs.max);
  expect(cheap).toContain("nodes=8000");
  expect(cheap).toContain("k=16");
  expect(cheap).toContain("oopen=1");
  expect(cheap).toContain("plans=24");
  expect(cheap).toContain("rounds=2");
  expect(cheap).toContain("xrules=thestae1+pp4+keep1+combo3+cevo+shymmevo+corder+depths+depthsgo");
  const { forest, other } = loadTurns();
  expect(forest.length).toBeGreaterThanOrEqual(20);
  expect(other.length).toBeGreaterThanOrEqual(10);
  const nForest = Number(process.env.MAX_SPEED_N_FOREST ?? String(forest.length));
  const nOther = Number(process.env.MAX_SPEED_N_OTHER ?? String(other.length));
  const coresList = (process.env.MAX_SPEED_CORES ?? "1,7,8")
    .split(",")
    .map((s) => Number(s.trim()))
    .filter((n) => n >= 1);
  const sample = [...forest.slice(0, nForest), ...other.slice(0, nOther)];
  let followed = 0;
  let decisions = 0;
  let divergences = 0;
  let replans = 0;
  let closed = 0;

  await bootOnce(page);

  for (const t of sample) {
    const cap = loadCap(t);
    if (!cap) continue;
    const ply = t.start_ply;
    for (const w of coresList) {
      const label = `${t.path} t${t.turn} cheap W=${w}`;
      const serial = await playTurn(page, cap, ply, t, cheap, w, true);
      const conc = await playTurn(page, cap, ply, t, cheap, w, false);
      const st = logRow("cheap", t, w, true, serial);
      logRow("cheap", t, w, false, conc);
      console.log(
        "cheap",
        t.forest ? "forest" : "other",
        `t${t.turn}`,
        `W=${w}`,
        `serial=${Math.round(serial.ms)}ms`,
        `conc=${Math.round(conc.ms)}ms`,
        `decisions=${st.n}`,
        `followed=${st.followed}`,
        `replans=${st.replans}`,
        `div=${st.divergences}`,
      );
      compareTurn(label, serial, conc);
      followed += st.followed;
      decisions += st.n;
      divergences += st.divergences;
      replans += st.replans;
      if (st.closed) closed += 1;
    }
  }

  expect(followed, "steps followed across cheap turns").toBeGreaterThan(0);
  expect(decisions, "cheap decisions compared").toBeGreaterThan(0);
  const totals = { spec: "cheap", decisions, followed, divergences, replans, planning_closed: closed };
  appendLog({ totals });
  console.log("cheap gate totals", JSON.stringify(totals));
});

test("max-speed gate: complete Max turns serial vs concurrent", async ({ page }) => {
  test.skip(!gated, "set MAX_SPEED_GATE=1 (needs captures/ + minutes per turn)");
  test.setTimeout(10_800_000);
  const nMaxForest = Number(process.env.MAX_SPEED_MAX_FOREST ?? "6");
  test.skip(nMaxForest <= 0, "MAX_SPEED_MAX_FOREST=0");
  fs.mkdirSync("/tmp/max-speed-logs", { recursive: true });
  const specs = readServeSpecs();
  const { forest } = loadTurns();
  expect(forest.length).toBeGreaterThanOrEqual(6);
  const coresList = (process.env.MAX_SPEED_MAX_CORES ?? "8,7")
    .split(",")
    .map((s) => Number(s.trim()))
    .filter((n) => n >= 1);
  let followed = 0;
  let decisions = 0;
  let divergences = 0;
  let replans = 0;
  let closed = 0;

  await bootOnce(page);

  for (const t of forest.slice(0, nMaxForest)) {
    const cap = loadCap(t);
    if (!cap) continue;
    const ply = t.start_ply;
    for (const w of coresList) {
      const label = `${t.path} t${t.turn} MAX W=${w}`;
      const serial = await playTurn(page, cap, ply, t, specs.max, w, true);
      const conc = await playTurn(page, cap, ply, t, specs.max, w, false);
      const st = logRow("max", t, w, true, serial);
      logRow("max", t, w, false, conc);
      console.log(
        "max",
        `t${t.turn}`,
        `W=${w}`,
        `serial=${Math.round(serial.ms)}ms`,
        `conc=${Math.round(conc.ms)}ms`,
        `decisions=${st.n}`,
        `followed=${st.followed}`,
        `replans=${st.replans}`,
        `div=${st.divergences}`,
      );
      compareTurn(label, serial, conc);
      followed += st.followed;
      decisions += st.n;
      divergences += st.divergences;
      replans += st.replans;
      if (st.closed) closed += 1;
    }
  }

  expect(followed, "steps followed across Max turns").toBeGreaterThan(0);
  expect(decisions, "Max decisions compared").toBeGreaterThan(0);
  const totals = { spec: "max", decisions, followed, divergences, replans, planning_closed: closed };
  appendLog({ totals });
  console.log("max gate totals", JSON.stringify(totals));
});

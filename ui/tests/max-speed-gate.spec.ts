import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { expect, test } from "@playwright/test";
import { bodyFromLog, boot, readServeSpecs } from "./pool-determinism-helpers.ts";

const here = path.dirname(fileURLToPath(import.meta.url));
const repo = path.resolve(here, "../..");
const FIX = path.resolve(here, "fixtures/max-speed-turns.json");
const gated = process.env.MAX_SPEED_GATE === "1";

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

async function decideAt(
  page: import("@playwright/test").Page,
  query: string,
  cap: NonNullable<ReturnType<typeof loadCap>>,
  ply: number,
  bot: string,
  policy: string,
  cores: number,
) {
  await boot(page, query);
  const pos = {
    seed: String(cap.seed),
    deckA: cap.deckA,
    deckB: cap.deckB,
    first: cap.first,
    actions: (cap.actions as unknown[]).slice(0, ply),
    botSeed: botSeedAtPly(cap, bot, ply),
  };
  const body = await bodyFromLog(page, pos);
  return page.evaluate(
    async ({ body: b, policy: pol, botSeed: seed, cores: n }) => {
      const out = await window.__arena!.benchDecideAtPosition(b, pol, seed, n, { forcePool: true });
      return {
        action: JSON.parse(out.actionJson),
        ms: out.ms,
        trace: window.__arena!.lastBestofTrace(),
        counters: window.__arena!.lastBestofCounters(),
        timing: window.__arena!.lastBestofTiming(),
      };
    },
    { body, policy, botSeed: pos.botSeed, cores },
  );
}

test("max-speed gate: serial vs concurrent on listed turns", async ({ page }) => {
  test.skip(!gated, "set MAX_SPEED_GATE=1 (needs captures/ + minutes per Max turn)");
  test.setTimeout(3_600_000);
  const specs = readServeSpecs();
  const max = specs.max;
  const { forest, other } = loadTurns();
  expect(forest.length).toBeGreaterThanOrEqual(20);
  expect(other.length).toBeGreaterThanOrEqual(10);
  const nForest = Number(process.env.MAX_SPEED_N_FOREST ?? "2");
  const nOther = Number(process.env.MAX_SPEED_N_OTHER ?? "1");
  const coresList = (process.env.MAX_SPEED_CORES ?? "1,4")
    .split(",")
    .map((s) => Number(s.trim()))
    .filter((n) => n >= 1);
  const sample = [...forest.slice(0, nForest), ...other.slice(0, nOther)];
  let followed = 0;
  const rows: string[] = [];
  for (const t of sample) {
    const cap = loadCap(t);
    if (!cap) continue;
    const ply = t.start_ply;
    const serial = await decideAt(page, "localbot=0&botcores=1&bestofseq=1", cap, ply, t.bot, max, 1);
    rows.push(
      JSON.stringify({
        path: t.path,
        turn: t.turn,
        forest: t.forest,
        W: 1,
        seq: true,
        ms: serial.ms,
        via: serial.trace?.via,
        kept: serial.trace?.kept,
        counters: serial.counters,
        planningMs: serial.timing?.planningMs,
        followingMs: serial.timing?.followingMs,
        searchMs: serial.timing?.searchMs,
        judges: serial.timing?.judges,
      }),
    );
    for (const w of coresList) {
      const got = await decideAt(page, `localbot=0&botcores=${w}`, cap, ply, t.bot, max, w);
      expect(got.action, `${t.path} t${t.turn} W=${w}`).toEqual(serial.action);
      expect(got.counters, `counters W=${w}`).toEqual(serial.counters);
      expect(got.trace?.kept, `kept W=${w}`).toEqual(serial.trace?.kept);
      followed += got.counters?.steps_followed ?? 0;
      const timing = got.timing;
      rows.push(
        JSON.stringify({
          path: t.path,
          turn: t.turn,
          forest: t.forest,
          W: w,
          ms: got.ms,
          via: got.trace?.via,
          kept: got.trace?.kept,
          counters: got.counters,
          planningMs: timing?.planningMs,
          followingMs: timing?.followingMs,
          searchMs: timing?.searchMs,
          planSteps: timing?.planSteps?.map((s) => ({
            plan: s.plan,
            step: s.step,
            serialMs: s.serialMs,
            worldsMs: s.worldsMs,
            busyMs: s.busyMs,
            workers: s.workers,
            nWorlds: s.worldTimes.length,
            worldMin: s.worldTimes.length ? Math.min(...s.worldTimes) : 0,
            worldMax: s.worldTimes.length ? Math.max(...s.worldTimes) : 0,
            util:
              s.workers && s.worldsMs
                ? s.busyMs / (s.workers * s.worldsMs)
                : 0,
          })),
          judges: timing?.judges,
        }),
      );
    }
  }
  expect(followed, "at least one plan step followed").toBeGreaterThan(0);
  fs.writeFileSync("/tmp/max-speed-logs/gate-rows.jsonl", rows.join("\n") + "\n");
});

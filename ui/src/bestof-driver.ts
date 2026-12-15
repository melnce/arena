/** Browser whole-turn `bestof` driver. Plan logic lives in wasm `BestofHost`. */

import {
  BestofHost,
  rolloutDecisionSeed,
  rolloutSpec,
  type Game,
} from "../pkg/arena_wasm.js";
import type { NeutralAction } from "./types.ts";
import { decisionPolicyForMenu } from "./max-turn-guard.ts";

export type BestofJobTarget = {
  which?: "live" | "plan";
  planSlot?: number;
  skip?: number;
  policy?: string;
  botSeed?: string;
};

export type BestofJobResult = {
  action: NeutralAction;
  engineAction?: unknown;
  ms: number;
  serialMs?: number;
  worldsMs?: number;
  worldTimes?: number[];
  busyMs?: number;
  workers?: number;
};

export type BestofPool = {
  cores: number;
  job(target: BestofJobTarget): Promise<BestofJobResult>;
  /** Shared-world multi-job; falls back to serial `job` if omitted. */
  jobs?(targets: BestofJobTarget[]): Promise<BestofJobResult[]>;
  enterPlan(spec: string, planSeed: string, planSlot?: number): Promise<void>;
  applyPlanAction(actionJson: string, planSlot?: number): Promise<void>;
  planContinues(actions: number, planSlot?: number): Promise<boolean>;
  planJudge(spec: string, planSeed: string, planSlot?: number): Promise<number>;
  planJudgeTerminal?(spec: string, planSlot?: number): Promise<number | null>;
  planJudgeWorld?(
    spec: string,
    planSeed: string,
    world: number,
    planSlot?: number,
  ): Promise<number>;
  planJudgeReduce?(values: number[]): Promise<number>;
  planViewKey(planSlot?: number): Promise<string>;
};

/** Test-only: swap plan 0/1 seeds. Must stay `false` in production (Part C sabotage). */
export let SABOTAGE_SWAP_PLAN_SEEDS = false;

export function setSabotageSwapPlanSeeds(on: boolean): void {
  SABOTAGE_SWAP_PLAN_SEEDS = on;
}

/**
 * Test-only: after any in-flight plan has taken this many steps, pretend the
 * Max turn guard fired. 0 = off.
 */
let testGuardAfterPlanSteps = 0;

export function setTestGuardAfterPlanSteps(n: number): void {
  testGuardAfterPlanSteps = n;
}

/** Test-only: force the serial `buildCandidates` path without reloading `?bestofseq=1`. */
let forceSerialBestofFlag = false;

export function setForceSerialBestof(on: boolean): void {
  forceSerialBestofFlag = on;
}

function forceSerialBestof(): boolean {
  if (forceSerialBestofFlag) return true;
  try {
    return new URLSearchParams(location.search).get("bestofseq") === "1";
  } catch {
    return false;
  }
}

export function specBestofk(spec: string): number {
  if (spec !== "h0" && !spec.startsWith("h0:")) return 16;
  const m = /(?:^|,)bestofk=(\d+)/.exec(spec.startsWith("h0:") ? spec.slice(3) : "");
  return m ? Number(m[1]) : 16;
}

export type PlanStepTiming = {
  plan: number;
  step: number;
  serialMs: number;
  worldsMs: number;
  worldTimes: number[];
  busyMs: number;
  workers: number;
};

export type BestofTiming = {
  via: string;
  totalMs: number;
  planningMs: number;
  followingMs: number;
  searchMs: number;
  planSteps: PlanStepTiming[];
  judges: Array<{ plan: number; ms: number; worldTimes: number[]; parallel: boolean }>;
};

let lastTiming: BestofTiming | null = null;
let lastCounters: BestofCounters | null = null;

export function lastBestofTiming(): BestofTiming | null {
  return lastTiming;
}

export function lastBestofCounters(): BestofCounters | null {
  return lastCounters;
}

export type BestofHostOutcome =
  | { kind: "follow"; index: number; action: NeutralAction; engine_action?: unknown }
  | { kind: "need_plan"; plan_seed: string }
  | { kind: "search"; rng_skips: number };

export type BestofCounters = {
  plans: number;
  steps_followed: number;
  divergences: number;
  replans: number;
  planning_closed: boolean;
};

const hosts = new Map<string, BestofHost>();
let strippedLogged = false;
let thinking: { plan: number; n: number } | null = null;

export type BestofPlanTrace = {
  plan: number;
  firstAction: unknown;
  steps: Array<{ view_key: string; action: unknown }>;
  value: number;
  complete: boolean;
};

export type BestofDecisionTrace = {
  via: "follow" | "need_plan" | "search" | "closed_search" | "empty_plan_search";
  action: NeutralAction;
  plans: BestofPlanTrace[];
  kept: number | null;
};

let lastTrace: BestofDecisionTrace | null = null;

export function lastBestofTrace(): BestofDecisionTrace | null {
  return lastTrace;
}

export function bestofThinkingProgress(): { plan: number; n: number } | null {
  return thinking;
}

export function resetBestofDriver(): void {
  for (const h of hosts.values()) {
    try {
      h.free();
    } catch {
      /* ignore */
    }
  }
  hosts.clear();
  thinking = null;
  lastTrace = null;
  lastTiming = null;
  lastCounters = null;
}

export function specBestof(spec: string): number {
  if (spec !== "h0" && !spec.startsWith("h0:")) return 1;
  const m = /(?:^|,)bestof=(\d+)/.exec(spec.startsWith("h0:") ? spec.slice(3) : "");
  return m ? Number(m[1]) : 1;
}

export function stripBestofKeys(spec: string): string {
  const s = spec.trim();
  if (s === "h0" || !s.startsWith("h0:")) return s;
  const kept = s
    .slice(3)
    .split(",")
    .map((p) => p.trim())
    .filter((p) => p.length > 0)
    .filter((p) => {
      const key = p.split("=")[0];
      return key !== "bestof" && key !== "bestofk" && key !== "bestofre";
    });
  return kept.length === 0 ? "h0" : `h0:${kept.join(",")}`;
}

export function stripBestofForFallback(spec: string, why: string): string {
  const stripped = stripBestofKeys(spec);
  if (stripped !== spec && !strippedLogged) {
    strippedLogged = true;
    console.warn(`bestof stripped (${why}); using ${stripped}`);
  }
  return stripped;
}

function hostFor(side: string, spec: string): BestofHost {
  const key = `${side}\0${spec}`;
  let h = hosts.get(key);
  if (!h) {
    for (const [k, old] of [...hosts.entries()]) {
      if (k.startsWith(`${side}\0`)) {
        try {
          old.free();
        } catch {
          /* ignore */
        }
        hosts.delete(k);
      }
    }
    h = BestofHost.fromSpec(spec);
    hosts.set(key, h);
  }
  return h;
}

function parseOutcome(raw: string): BestofHostOutcome {
  const o = JSON.parse(raw) as BestofHostOutcome;
  if (o.kind !== "follow" && o.kind !== "need_plan" && o.kind !== "search") {
    throw new Error(`unknown bestof outcome ${raw}`);
  }
  return o;
}

export function hostCounters(side: string, spec: string): BestofCounters | null {
  const h = hosts.get(`${side}\0${spec}`);
  if (!h) return null;
  return JSON.parse(h.counters()) as BestofCounters;
}

function allowNewPlan(menuPolicy: string, phase: string): boolean {
  return decisionPolicyForMenu(menuPolicy, phase) === menuPolicy;
}

function wrapStop(
  stopAfterInFlight: () => boolean,
  maxPlanSteps: () => number,
): () => boolean {
  return () => {
    if (testGuardAfterPlanSteps > 0 && maxPlanSteps() >= testGuardAfterPlanSteps) return true;
    return stopAfterInFlight();
  };
}

function firstUnfinished(n: number, done: boolean[]): number | null {
  for (let i = 0; i < n; i++) if (!done[i]) return i;
  return null;
}

/**
 * Drop later lockstep plans; keep draining the lowest-index unfinished plan.
 * Without this, a Max-turn-guard fire mid-lockstep marks every plan incomplete, while
 * serial can already have a finished plan 0 (UI "plan 1") — a drop at W=1 and W>=4.
 */
function abortLaterPlans(n: number, done: boolean[], complete: boolean[], keeper: number): void {
  for (let i = 0; i < n; i++) {
    if (i === keeper || done[i]) continue;
    complete[i] = false;
    done[i] = true;
  }
}

function seedPlanIndex(i: number, n: number): number {
  if (SABOTAGE_SWAP_PLAN_SEEDS && n === 2 && (i === 0 || i === 1)) return 1 - i;
  return i;
}

async function judgeOnePlan(
  pool: BestofPool,
  spec: string,
  planSeed: string,
  slot: number,
  plan: number,
  timing: BestofTiming,
): Promise<number> {
  const t0 = performance.now();
  const value = await pool.planJudge(spec, planSeed, slot);
  timing.judges.push({
    plan,
    ms: performance.now() - t0,
    worldTimes: [],
    parallel: pool.cores > 1,
  });
  return value;
}

async function buildCandidatesSerial(
  pool: BestofPool,
  spec: string,
  planSeed: string,
  n: number,
  stopAfterInFlight: () => boolean,
  timing: BestofTiming,
): Promise<BestofPlanTrace[]> {
  const rspec = rolloutSpec(spec);
  const cands: BestofPlanTrace[] = [];
  let serialSteps = 0;
  const stop = wrapStop(stopAfterInFlight, () => serialSteps);
  for (let i = 0; i < n; i++) {
    if (stop() && cands.length > 0) break;
    if (stop() && i > 0) break;
    thinking = { plan: i + 1, n };
    const slot = i;
    await pool.enterPlan(spec, planSeed, slot);
    const steps: Array<{ view_key: string; action: unknown }> = [];
    let actions = 0;
    let complete = true;
    while (await pool.planContinues(actions, slot)) {
      if (stop() && actions > 0) {
        complete = false;
        break;
      }
      const viewKey = await pool.planViewKey(slot);
      const botSeed = rolloutDecisionSeed(planSeed, seedPlanIndex(i, n), actions);
      const decided = await pool.job({
        which: "plan",
        planSlot: slot,
        policy: rspec,
        botSeed,
        skip: 0,
      });
      if (!decided.engineAction) {
        throw new Error("plan job returned no engineAction");
      }
      steps.push({ view_key: viewKey, action: decided.engineAction });
      if (decided.worldTimes) {
        timing.planSteps.push({
          plan: i,
          step: actions,
          serialMs: decided.serialMs ?? 0,
          worldsMs: decided.worldsMs ?? 0,
          worldTimes: decided.worldTimes,
          busyMs: decided.busyMs ?? 0,
          workers: decided.workers ?? pool.cores,
        });
      }
      await pool.applyPlanAction(JSON.stringify(decided.engineAction), slot);
      actions += 1;
      serialSteps += 1;
    }
    if (!complete) {
      cands.push({
        plan: i,
        firstAction: steps[0]?.action ?? null,
        steps,
        value: Number.NaN,
        complete: false,
      });
      break;
    }
    const value = await judgeOnePlan(pool, spec, planSeed, slot, i, timing);
    cands.push({
      plan: i,
      firstAction: steps[0]?.action ?? null,
      steps,
      value,
      complete: true,
    });
  }
  return cands;
}

async function buildCandidatesConcurrent(
  pool: BestofPool,
  spec: string,
  planSeed: string,
  n: number,
  stopAfterInFlight: () => boolean,
  timing: BestofTiming,
): Promise<BestofPlanTrace[]> {
  const rspec = rolloutSpec(spec);
  const jobs = pool.jobs;
  if (!jobs || n <= 1) {
    return buildCandidatesSerial(pool, spec, planSeed, n, stopAfterInFlight, timing);
  }
  await Promise.all(
    Array.from({ length: n }, (_, i) => pool.enterPlan(spec, planSeed, i)),
  );
  const steps: Array<Array<{ view_key: string; action: unknown }>> = Array.from(
    { length: n },
    () => [],
  );
  const actions = new Array<number>(n).fill(0);
  const complete = new Array<boolean>(n).fill(true);
  const values = new Array<number>(n).fill(Number.NaN);
  const done = new Array<boolean>(n).fill(false);
  const stop = wrapStop(stopAfterInFlight, () => Math.max(0, ...actions));
  const active = () => {
    const out: number[] = [];
    for (let i = 0; i < n; i++) if (!done[i]) out.push(i);
    return out;
  };

  while (active().length > 0) {
    if (stop()) {
      const keeper = firstUnfinished(n, done);
      if (keeper == null) break;
      abortLaterPlans(n, done, complete, keeper);
      if (active().length === 0) break;
    }
    const continuing: number[] = [];
    const judging: number[] = [];
    for (const i of active()) {
      thinking = { plan: i + 1, n };
      if (await pool.planContinues(actions[i]!, i)) {
        continuing.push(i);
      } else {
        judging.push(i);
      }
    }
    // Search jobs and planJudge share the worker pool; never overlap them.
    if (continuing.length > 0) {
      if (stop()) {
        const keeper = firstUnfinished(n, done);
        if (keeper != null) abortLaterPlans(n, done, complete, keeper);
      }
      const still = continuing.filter((i) => !done[i]);
      if (still.length > 0) {
        const viewKeys = await Promise.all(still.map((i) => pool.planViewKey(i)));
        const targets: BestofJobTarget[] = still.map((i) => ({
          which: "plan" as const,
          planSlot: i,
          policy: rspec,
          botSeed: rolloutDecisionSeed(planSeed, seedPlanIndex(i, n), actions[i]!),
          skip: 0,
        }));
        const decided = await jobs(targets);
        for (let t = 0; t < still.length; t++) {
          const i = still[t]!;
          const d = decided[t];
          if (!d?.engineAction) throw new Error("plan job returned no engineAction");
          steps[i]!.push({ view_key: viewKeys[t]!, action: d.engineAction });
          if (d.worldTimes) {
            timing.planSteps.push({
              plan: i,
              step: actions[i]!,
              serialMs: d.serialMs ?? 0,
              worldsMs: d.worldsMs ?? 0,
              worldTimes: d.worldTimes,
              busyMs: d.busyMs ?? 0,
              workers: d.workers ?? pool.cores,
            });
          }
          await pool.applyPlanAction(JSON.stringify(d.engineAction), i);
          actions[i]! += 1;
        }
      }
    }
    for (const i of judging) {
      if (done[i]) continue;
      values[i] = await judgeOnePlan(pool, spec, planSeed, i, i, timing);
      done[i] = true;
    }
    if (active().length === 0) break;
    if (
      continuing.every((i) => done[i]) &&
      judging.every((i) => done[i])
    ) {
      break;
    }
  }

  return Array.from({ length: n }, (_, i) => ({
    plan: i,
    firstAction: steps[i]![0]?.action ?? null,
    steps: steps[i]!,
    value: values[i]!,
    complete: complete[i]! && Number.isFinite(values[i]!),
  }));
}

async function buildCandidates(
  pool: BestofPool,
  spec: string,
  planSeed: string,
  n: number,
  stopAfterInFlight: () => boolean,
  timing: BestofTiming,
): Promise<BestofPlanTrace[]> {
  if (forceSerialBestof() || n <= 1 || !pool.jobs) {
    return buildCandidatesSerial(pool, spec, planSeed, n, stopAfterInFlight, timing);
  }
  return buildCandidatesConcurrent(pool, spec, planSeed, n, stopAfterInFlight, timing);
}

export type DecideBestofOpts = {
  menuPolicy: string;
  searchFallbackPolicy: string;
  phase: string;
  side: string;
  seed: string;
  game: Game;
  pool: BestofPool;
};

export async function decideBestof(opts: DecideBestofOpts): Promise<NeutralAction> {
  const spec = opts.menuPolicy;
  const host = hostFor(opts.side, spec);
  const canPlan = allowNewPlan(opts.menuPolicy, opts.phase);
  thinking = null;
  lastTrace = null;
  const tAll = performance.now();
  const timing: BestofTiming = {
    via: "",
    totalMs: 0,
    planningMs: 0,
    followingMs: 0,
    searchMs: 0,
    planSteps: [],
    judges: [],
  };
  try {
    let outcome = parseOutcome(host.beginDecision(opts.game, opts.seed));
    for (let guard = 0; guard < 8; guard++) {
      if (outcome.kind === "follow") {
        lastTrace = { via: "follow", action: outcome.action, plans: [], kept: outcome.index ?? null };
        timing.via = "follow";
        timing.followingMs += performance.now() - tAll;
        return outcome.action;
      }
      if (outcome.kind === "need_plan") {
        if (!canPlan) {
          host.closePlanning();
          const tSearch = performance.now();
          const action = await searchLive(opts.pool, opts.searchFallbackPolicy, opts.seed, 0);
          timing.searchMs += performance.now() - tSearch;
          lastTrace = { via: "closed_search", action, plans: [], kept: null };
          timing.via = "closed_search";
          return action;
        }
        const n = host.bestof();
        const tPlan = performance.now();
        const cands = await buildCandidates(opts.pool, spec, outcome.plan_seed, n, () =>
          !allowNewPlan(opts.menuPolicy, opts.phase),
          timing,
        );
        timing.planningMs += performance.now() - tPlan;
        const complete = cands.filter((c) => c.complete && Number.isFinite(c.value));
        if (complete.length === 0) {
          host.closePlanning();
          const tSearch = performance.now();
          const action = await searchLive(opts.pool, opts.searchFallbackPolicy, opts.seed, 0);
          timing.searchMs += performance.now() - tSearch;
          lastTrace = { via: "empty_plan_search", action, plans: cands, kept: null };
          timing.via = "empty_plan_search";
          return action;
        }
        host.install(
          JSON.stringify(complete.map((c) => ({ steps: c.steps, value: c.value }))),
        );
        outcome = parseOutcome(host.resume(opts.game));
        if (outcome.kind === "follow") {
          const kept = keptPlanIndex(cands, outcome.action);
          lastTrace = { via: "need_plan", action: outcome.action, plans: cands, kept };
          timing.via = "need_plan";
          return outcome.action;
        }
        lastTrace = {
          via: outcome.kind === "search" ? "search" : "need_plan",
          action: (outcome as { action?: NeutralAction }).action as NeutralAction,
          plans: cands,
          kept: keptPlanIndex(cands, (outcome as { action?: NeutralAction }).action),
        };
        continue;
      }
      if (outcome.kind === "search") {
        const searchSpec = canPlan ? rolloutSpec(spec) : opts.searchFallbackPolicy;
        const skip = canPlan ? outcome.rng_skips : 0;
        const tSearch = performance.now();
        const action = await searchLive(opts.pool, searchSpec, opts.seed, skip);
        timing.searchMs += performance.now() - tSearch;
        if (!lastTrace) lastTrace = { via: "search", action, plans: [], kept: null };
        else lastTrace = { ...lastTrace, via: "search", action };
        timing.via = "search";
        return action;
      }
    }
    throw new Error("bestof driver loop exceeded");
  } finally {
    thinking = null;
    timing.totalMs = performance.now() - tAll;
    lastTiming = timing;
    lastCounters = hostCounters(opts.side, spec);
  }
}

function keptPlanIndex(
  cands: BestofPlanTrace[],
  action: NeutralAction | undefined,
): number | null {
  if (!action) return null;
  const key = JSON.stringify(action);
  for (let i = 0; i < cands.length; i++) {
    const first = cands[i]?.firstAction;
    if (first && JSON.stringify(first) === key) return i;
  }
  let bestI = 0;
  let bestV = Number.NEGATIVE_INFINITY;
  for (let i = 0; i < cands.length; i++) {
    const v = cands[i]!.value;
    if (v > bestV || (v === bestV && i < bestI)) {
      bestV = v;
      bestI = i;
    }
  }
  return cands.length ? bestI : null;
}

async function searchLive(
  pool: BestofPool,
  policy: string,
  seed: string,
  skip: number,
): Promise<NeutralAction> {
  const decided = await pool.job({
    which: "live",
    policy,
    botSeed: seed,
    skip,
  });
  return decided.action;
}

import { createWasmGame } from "./wasm-game.ts";
import BotWorker from "./bot-worker.ts?worker&inline";
import type {
  DecideReply,
  DecideRequest,
  EngineMessage,
  JobTarget,
  PoolJobReply,
  PrepareReply,
  PrepareRequest,
  WorkerOutbound,
} from "./bot-worker.ts";
import {
  bestofThinkingProgress,
  decideBestof,
  lastBestofCounters,
  lastBestofTiming,
  lastBestofTrace,
  resetBestofDriver,
  setSabotageSwapPlanSeeds,
  setForceSerialBestof,
  setTestGuardAfterPlanSteps,
  specBestof,
  specBestofk,
  type BestofJobResult,
  type BestofJobTarget,
  type BestofPool,
} from "./bestof-driver.ts";
import {
  decidePlans,
  decidePlansOnGame,
  isEndLookStage,
  isRoundsLookStage,
  lastPlansTrace,
  resetPlansDriver,
  specPlans,
} from "./plans-driver.ts";
import { loadedEngine } from "./engine.ts";
import { maxTurnGuardFired } from "./max-turn-guard.ts";
import { stripPlanFollowKeys } from "./policy-labels.ts";
import { Room } from "./room.ts";

export {
  bestofThinkingProgress,
  lastBestofCounters,
  lastBestofTiming,
  lastBestofTrace,
  lastPlansTrace,
  resetBestofDriver,
  resetPlansDriver,
  setSabotageSwapPlanSeeds,
  setForceSerialBestof,
  setTestGuardAfterPlanSteps,
  specBestofk,
  specPlans,
};
import {
  applyAction,
  botPolicyFor,
  runtimeBotPolicyFor,
  botStepWithSeed,
  isHumanActing,
  localBotRequestBody,
  nextBotSeed,
  type Session,
} from "./session.ts";
import type { EngineEvent, NeutralAction, PlayerId } from "./types.ts";

export type BotWorkerStepMeta = {
  stale?: boolean;
  error?: string;
  ms?: number;
  backend?: "worker" | "worker-retry" | "main";
};

export type BenchDecideBody = {
  seed: string;
  deckA: string;
  deckB: string;
  first: string;
  actions: import("./types.ts").LogStep[];
  hash: string;
  /** E47 recording switch; forwarded to wasm `Game` and pool workers. */
  boundaryDeaths?: string;
};

let lastMeta: BotWorkerStepMeta = {};
let workers: Worker[] = [];
let benchWorkers: Worker[] = [];
/** A review may go on while a match is played, and through everything that ends the work of the others. */
let reviewWorkers: Worker[] = [];
let benchNextRequestId = 1;
let workerGeneration = 0;
let pendingId: number | null = null;
/** Which `botStepWorker` call is in flight. `terminateBotWorker` does not clear this. */
let runningId: number | null = null;
let nextRequestId = 1;
let permanentError: string | null = null;
let consecutiveWorkerDecisionFailures = 0;
let failOnceArmed = false;
let thinking = false;
let poolBusy = 0;

let lookAheadEnabledFlag = true;
let sabotageLookAheadFlag = false;
/** Test-only: restore the old module-level epoch that makes a second drain stale the first. */
let sabotageSharedLookEpochFlag = false;
let sharedLookEpoch = 0;
export type LookAheadStats = { ahead: number; aheadUsed: number };

let lastLookAheadStats: LookAheadStats = { ahead: 0, aheadUsed: 0 };

export function setLookAheadEnabled(on: boolean): void {
  lookAheadEnabledFlag = on;
}

export function setSabotageLookAhead(on: boolean): void {
  sabotageLookAheadFlag = on;
}

export function setSabotageSharedLookEpoch(on: boolean): void {
  sabotageSharedLookEpochFlag = on;
  if (on) sharedLookEpoch = 0;
}

export function lastLookAhead(): LookAheadStats {
  return { ahead: lastLookAheadStats.ahead, aheadUsed: lastLookAheadStats.aheadUsed };
}

/** Per-pool worker readiness (in-flight roll, prepare, etc.) before the next message. */
const poolSlotReady = new WeakMap<Worker[], Promise<void>[]>();

function slotReadies(pool: Worker[]): Promise<void>[] {
  let ready = poolSlotReady.get(pool);
  if (!ready) {
    ready = [];
    poolSlotReady.set(pool, ready);
  }
  return ready;
}

function ensureSlotCount(pool: Worker[], count: number): void {
  const ready = slotReadies(pool);
  while (ready.length < count) ready.push(Promise.resolve());
}

function resetPoolSlotReadies(pool: Worker[]): void {
  poolSlotReady.delete(pool);
}

/**
 * Claim worker `workerIndex` exclusively: later jobs wait until `fn` finishes.
 * The claim is queued before awaiting the previous owner, so two callers cannot
 * both observe a resolved slot and post overlapping messages.
 */
async function withWorkerSlot<T>(
  pool: Worker[],
  workerIndex: number,
  fn: () => Promise<T>,
): Promise<T> {
  ensureSlotCount(pool, workerIndex + 1);
  const ready = slotReadies(pool);
  let release!: () => void;
  const held = new Promise<void>((resolve) => {
    release = resolve;
  });
  const prev = ready[workerIndex]!;
  ready[workerIndex] = prev.then(() => held);
  await prev;
  try {
    return await (pool === reviewWorkers ? reviewRoom.use(fn) : fn());
  } finally {
    release();
  }
}

/**
 * What a review may take of the processor. `half`: somebody plays meanwhile, and the table has to move smoothly.
 * `none`: a bot is to move. The jobs are short, so the review is out of its way at once, and goes on where it was.
 */
export type ReviewShare = "all" | "half" | "none";

const reviewRoom = new Room();
let reviewShare: ReviewShare = "all";
/** So many speed tests are running. They measure the device, not what a review leaves of it. */
let measuring = 0;

const coresFor = (share: ReviewShare): number =>
  share === "all" ? configuredBotCores() : Math.min(configuredBotCores(), Math.floor((navigator.hardwareConcurrency ?? 1) / 2));

export function giveReview(share: ReviewShare): void {
  reviewShare = share;
  reviewRoom.resize(share === "none" || measuring > 0 ? 0 : coresFor(share));
}

/** Nothing for a review until the returned function is called. */
export function holdReview(): () => void {
  measuring += 1;
  giveReview(reviewShare);
  return () => {
    measuring -= 1;
    giveReview(reviewShare);
  };
}

const BOT_CORES_STORAGE = "svwb.botCores";

function notifyThinkingChange(): void {
  window.dispatchEvent(new Event("arena-bot-backend"));
}

export function lastBotWorkerStepMeta(): BotWorkerStepMeta {
  return lastMeta;
}

export function isBotWorkerThinking(): boolean {
  return thinking;
}

function botWorkerQueryFlag(): string | null {
  try {
    return new URLSearchParams(location.search).get("botworker");
  } catch {
    return null;
  }
}

function botCoresQueryOverride(): number | null {
  try {
    const raw = new URLSearchParams(location.search).get("botcores");
    if (!raw) return null;
    const n = Number(raw);
    if (!Number.isFinite(n) || n < 1) return null;
    return Math.min(8, Math.floor(n));
  } catch {
    return null;
  }
}

export function autoBotCores(): number {
  const hw = navigator.hardwareConcurrency ?? 1;
  return Math.max(1, Math.min(8, hw));
}

export function configuredBotCores(): number {
  const q = botCoresQueryOverride();
  if (q != null) return q;
  try {
    const stored = localStorage.getItem(BOT_CORES_STORAGE);
    if (stored && stored !== "auto") {
      const n = Number(stored);
      if (Number.isFinite(n) && n >= 1) return Math.min(8, Math.floor(n));
    }
  } catch {
    /* ignore */
  }
  return autoBotCores();
}

export function persistBotCoresChoice(value: string): void {
  try {
    localStorage.setItem(BOT_CORES_STORAGE, value);
  } catch {
    /* ignore */
  }
}

function botSlowMainMs(): number {
  try {
    const raw = new URLSearchParams(location.search).get("botslowmain");
    if (!raw) return 0;
    const n = Number(raw);
    if (!Number.isFinite(n) || n <= 0) return 0;
    return Math.min(10_000, Math.floor(n));
  } catch {
    return 0;
  }
}

function botWorkerSpinMs(): number {
  try {
    const raw = new URLSearchParams(location.search).get("botworkerspin");
    if (!raw) return 0;
    const n = Number(raw);
    if (!Number.isFinite(n) || n <= 0) return 0;
    return Math.floor(n);
  } catch {
    return 0;
  }
}

function poolSabotageWorldSeed(): boolean {
  try {
    return new URLSearchParams(location.search).get("botpoolsabotage") === "worldseed";
  } catch {
    return false;
  }
}

export function poolSkipStaleTerminate(): boolean {
  try {
    return new URLSearchParams(location.search).get("botpoolsabotage") === "nostale";
  } catch {
    return false;
  }
}

export function botWorkerEnabled(): boolean {
  if (botWorkerQueryFlag() === "0") return false;
  if (consecutiveWorkerDecisionFailures >= 3) return false;
  return true;
}

/** Reset worker error badge and per-game fallback counter (new vs-bot session). */
export function resetBotWorkerGameState(): void {
  permanentError = null;
  consecutiveWorkerDecisionFailures = 0;
  failOnceArmed = botWorkerQueryFlag() === "failonce";
  resetBestofDriver();
  resetPlansDriver();
}

export function botWorkerState(): {
  enabled: boolean;
  alive: boolean;
  pending: boolean;
  generation: number;
  error: string | null;
} {
  return {
    enabled: botWorkerEnabled(),
    alive: workers.some((w) => w != null),
    pending: pendingId != null,
    generation: workerGeneration,
    error: permanentError,
  };
}

export function botPoolState(): {
  size: number;
  alive: number;
  busy: number;
  generation: number;
} {
  const alive = workers.filter((w) => w != null).length;
  return {
    size: configuredBotCores(),
    alive,
    busy: poolBusy,
    generation: workerGeneration,
  };
}

/** Workers that did not start or have crashed. They answer nothing, and say so only once. */
const lost = new WeakSet<Worker>();

/**
 * A worker needs nothing from the site: its code is part of the page, and it runs on the engine of the page.
 * When the site is updated, the files of the version that is still open are gone.
 */
function newWorker(): Worker {
  const w = new BotWorker();
  w.addEventListener("error", () => lost.add(w));
  w.postMessage({ type: "engine", engine: loadedEngine() } satisfies EngineMessage);
  return w;
}

/** So many workers, each of them alive. */
function fillPool(pool: Worker[], want: number): void {
  for (let i = 0; i < want; i++) {
    const w = pool[i];
    if (w && !lost.has(w)) continue;
    w?.terminate();
    pool[i] = newWorker();
  }
}

function ensureBenchWorkerPool(coreCount: number): void {
  fillPool(benchWorkers, coreCount);
}

function ensureWorkerPool(coreCount?: number): void {
  const want = coreCount ?? configuredBotCores();
  const hadWorkers = workers.some((w) => w != null);
  fillPool(workers, want);
  if (!hadWorkers && want > 0) workerGeneration += 1;
}

export function prewarmBotWorker(): void {
  if (!botWorkerEnabled()) return;
  ensureWorkerPool();
}

export function terminateBotWorker(): void {
  const gamePool = workers;
  for (const w of gamePool) {
    w?.terminate();
  }
  resetPoolSlotReadies(gamePool);
  // A speed test must not wait for them for ever: until it is over it holds up the reviews.
  const measured = benchWorkers;
  benchWorkers = [];
  measured.forEach(dismiss);
  workers = [];
  workerGeneration += 1;
  pendingId = null;
  thinking = false;
  poolBusy = 0;
  resetPlansDriver();
  notifyThinkingChange();
}

/** Whoever still waits for its answer hears that none will come. */
function dismiss(w: Worker): void {
  w.terminate();
  w.dispatchEvent(new Event("error"));
}

export function terminateReviewWorkers(): void {
  const gone = reviewWorkers;
  reviewWorkers = [];
  gone.forEach(dismiss);
}

/** The workers of a review, each holding this position. `cores`: as many as it may take now. */
export async function makeReviewPool(
  body: BenchDecideBody,
  spec: string,
  cores = coresFor(reviewShare),
): Promise<BestofPool> {
  const W = Math.max(1, cores);
  // Those that are too many beside a match go, and with them 100 MB each.
  reviewWorkers.splice(W).forEach(dismiss);
  fillPool(reviewWorkers, W);
  const pool = reviewWorkers;
  await preparePool(pool, W, () => benchNextRequestId++, body, spec, "0");
  return makeBestofPool(pool, W, false);
}

export function policyUsesWorker(policy: string): boolean {
  return policy === "h0" || policy.startsWith("h0:");
}

/** The network scores the sixteen swaps in no time. Played on as well, they are work for all cores. */
const playsSwapsOn = (policy: string): boolean => /[:,]mulldeals=[1-9]/.test(policy);

export function shouldUseBotWorker(s: Session): boolean {
  if (!botWorkerEnabled()) return false;
  const policy = botPolicyFor(s, s.game.acting() as PlayerId);
  if (s.game.phase() === "mulligan" && !playsSwapsOn(policy)) return false;
  return policyUsesWorker(policy);
}

function postAndWait<T extends WorkerOutbound>(
  worker: Worker,
  msg: object,
  expectId: number,
  match: (data: WorkerOutbound) => T | null,
): Promise<T> {
  if (lost.has(worker)) return Promise.reject(new Error("worker crashed"));
  return new Promise((resolve, reject) => {
    const onMessage = (ev: MessageEvent<WorkerOutbound>) => {
      const data = ev.data;
      if (data.id !== expectId) return;
      const hit = match(data);
      if (!hit) return;
      worker.removeEventListener("message", onMessage);
      worker.removeEventListener("error", onError);
      if (hit.type === "error") {
        reject(new Error(hit.message));
      } else {
        resolve(hit);
      }
    };
    const onError = () => {
      worker.removeEventListener("message", onMessage);
      worker.removeEventListener("error", onError);
      reject(new Error("worker crashed"));
    };
    worker.addEventListener("message", onMessage);
    worker.addEventListener("error", onError);
    worker.postMessage(msg);
  });
}

function trackPoolBusy(pool: Worker[]): { done: () => void } {
  if (pool !== workers) return { done: () => {} };
  poolBusy += 1;
  return { done: () => {
    poolBusy -= 1;
  } };
}

async function prepareWorker(
  pool: Worker[],
  workerIndex: number,
  id: number,
  body: BenchDecideBody,
  policy: string,
  botSeed: string,
  worldSeedBump: number,
): Promise<void> {
  await withWorkerSlot(pool, workerIndex, async () => {
    const w = pool[workerIndex]!;
    const req: PrepareRequest = {
      type: "prepare",
      id,
      seed: body.seed,
      deckA: body.deckA,
      deckB: body.deckB,
      first: body.first,
      actions: body.actions,
      hash: body.hash,
      policy,
      botSeed,
      worldSeedBump,
      boundaryDeaths: body.boundaryDeaths,
    };
    const busy = trackPoolBusy(pool);
    try {
      await postAndWait<PrepareReply>(w, req, id, (data) => {
        if (data.type === "prepared" || data.type === "error") return data as PrepareReply;
        return null;
      });
    } finally {
      busy.done();
    }
  });
}

async function poolJob<T extends PoolJobReply>(
  pool: Worker[],
  workerIndex: number,
  id: number,
  msg: object,
  match: (data: WorkerOutbound) => T | null,
): Promise<T> {
  return withWorkerSlot(pool, workerIndex, async () => {
    const w = pool[workerIndex]!;
    const busy = trackPoolBusy(pool);
    try {
      return await postAndWait<T>(w, msg, id, match);
    } finally {
      busy.done();
    }
  });
}

async function releaseWorker(pool: Worker[], workerIndex: number, id: number): Promise<void> {
  const w = pool[workerIndex];
  if (!w) return;
  try {
    await withWorkerSlot(pool, workerIndex, async () => {
      await postAndWait(w, { type: "release", id }, id, (data) => {
        if (data.type === "released" || data.type === "error") return data;
        return null;
      });
    });
  } catch {
    /* ignore release errors */
  }
}

type PoolDecideOpts = {
  workerPool?: Worker[];
  target?: JobTarget;
  /** Skip prepare (workers already hold this position). */
  prepared?: boolean;
};

function targetFields(target?: JobTarget): JobTarget {
  return {
    which: target?.which,
    planSlot: target?.planSlot,
    skip: target?.skip,
    policy: target?.policy,
    botSeed: target?.botSeed,
    carriedPlan: target?.carriedPlan,
  };
}

function homeWorkerFor(fields: JobTarget, W: number): number {
  const slot = fields.planSlot ?? 0;
  return Math.max(0, slot) % Math.max(1, W);
}

function stepMatch(data: WorkerOutbound): PoolJobReply | null {
  if (data.type === "step" || data.type === "decided" || data.type === "error") return data;
  return null;
}

function outcomeMatch(data: WorkerOutbound): PoolJobReply | null {
  if (data.type === "outcome" || data.type === "error") return data;
  return null;
}

type JobUntilWorlds =
  | { kind: "done"; result: BestofJobResult; pendingKillRoll: Promise<PoolJobReply> | null }
  | {
      kind: "worlds";
      budgets: number[];
      fields: JobTarget;
      home: number;
      serialMs: number;
      pendingKillRoll: Promise<PoolJobReply> | null;
      startT0: number;
    };

async function jobUntilWorlds(
  pool: Worker[],
  home: number,
  W: number,
  allocId: () => number,
  fields: JobTarget,
  startT0: number,
): Promise<JobUntilWorlds> {
  const startMsgId = allocId();
  let pendingKillRoll: Promise<PoolJobReply> | null = null;
  let start = await poolJob(
    pool,
    home,
    startMsgId,
    { type: "h0JobStart", id: startMsgId, ...fields },
    stepMatch,
  );

  while (start.type === "step") {
    const step = JSON.parse(start.stepJson) as {
      step: string;
      roll?: boolean;
      budgets?: number[];
    };
    if (step.step === "kill") {
      const detMsgId = allocId();
      const detP = poolJob(pool, home, detMsgId, { type: "h0KillDet", id: detMsgId, ...fields }, outcomeMatch);
      let rollOutcome: string | null = null;
      let rollP: Promise<PoolJobReply> | null = null;
      const rollWorker = W > 1 ? (home + 1) % W : home;
      if (step.roll && W > 1 && rollWorker !== home) {
        const rollMsgId = allocId();
        rollP = poolJob(pool, rollWorker, rollMsgId, { type: "h0KillRoll", id: rollMsgId, ...fields }, outcomeMatch);
        pendingKillRoll = rollP;
        rollP.then(
          (roll) => {
            if (roll.type === "outcome") rollOutcome = roll.outcomeJson;
          },
          () => {}, // Whoever needs it waits for it below, and hears of it there.
        );
      }
      const det = await detP;
      if (det.type !== "outcome") throw new Error("kill det failed");
      const feedDetId = allocId();
      start = await poolJob(
        pool,
        home,
        feedDetId,
        { type: "h0JobKillDet", id: feedDetId, outcome: det.outcomeJson, ...fields },
        stepMatch,
      );
      const needsRoll =
        start.type === "step" && (JSON.parse(start.stepJson) as { step: string }).step === "await_roll";
      if (needsRoll && step.roll) {
        if (!rollOutcome) {
          if (rollP) {
            const roll = await rollP;
            pendingKillRoll = null;
            if (roll.type !== "outcome") throw new Error("kill roll failed");
            rollOutcome = roll.outcomeJson;
          } else {
            const rollMsgId = allocId();
            const roll = await poolJob(
              pool,
              home,
              rollMsgId,
              { type: "h0KillRoll", id: rollMsgId, ...fields },
              outcomeMatch,
            );
            if (roll.type !== "outcome") throw new Error("kill roll failed");
            rollOutcome = roll.outcomeJson;
          }
        }
        const feedRollId = allocId();
        start = await poolJob(
          pool,
          home,
          feedRollId,
          { type: "h0JobKillRoll", id: feedRollId, outcome: rollOutcome, ...fields },
          stepMatch,
        );
      }
      continue;
    }
    if (step.step === "await_roll") {
      const rollMsgId = allocId();
      const roll = await poolJob(
        pool,
        home,
        rollMsgId,
        { type: "h0KillRoll", id: rollMsgId, ...fields },
        outcomeMatch,
      );
      if (roll.type !== "outcome") throw new Error("await_roll failed");
      const feedRollId = allocId();
      start = await poolJob(
        pool,
        home,
        feedRollId,
        { type: "h0JobKillRoll", id: feedRollId, outcome: roll.outcomeJson, ...fields },
        stepMatch,
      );
      continue;
    }
    if (step.step === "worlds" && step.budgets) {
      return {
        kind: "worlds",
        budgets: step.budgets,
        fields,
        home,
        serialMs: performance.now() - startT0,
        pendingKillRoll,
        startT0,
      };
    }
    if (step.step === "tasks") {
      // An opening hand whose best swaps are played on (`mulldeals`): there is no search before that.
      const first = JSON.parse(start.stepJson) as LookStep;
      const serialMs = performance.now() - startT0;
      const result = await drainLookTasks(pool, home, W, allocId, fields, first, startT0, serialMs, 0, [], 0);
      return { kind: "done", result, pendingKillRoll };
    }
    throw new Error(`unexpected job step ${step.step}`);
  }

  if (start.type !== "decided") throw new Error("pool decide failed");
  return {
    kind: "done",
    result: {
      action: start.action,
      engineAction: start.engineAction,
      ...restValue(start),
      ms: performance.now() - startT0,
      serialMs: performance.now() - startT0,
      worldsMs: 0,
      worldTimes: [],
      busyMs: 0,
      workers: W,
    },
    pendingKillRoll,
  };
}

async function runSharedWorlds(
  pool: Worker[],
  W: number,
  allocId: () => number,
  tasks: Array<{ r: number; budget: number; fields: JobTarget; jobIndex: number }>,
): Promise<{ outcomes: unknown[][]; times: number[][]; busyMs: number; wallMs: number }> {
  const byJob = new Map<number, unknown[]>();
  const timesByJob = new Map<number, number[]>();
  for (const t of tasks) {
    if (!byJob.has(t.jobIndex)) byJob.set(t.jobIndex, []);
    if (!timesByJob.has(t.jobIndex)) timesByJob.set(t.jobIndex, []);
  }
  let next = 0;
  let busyMs = 0;
  const t0 = performance.now();
  await Promise.all(
    Array.from({ length: W }, async (_, wi) => {
      while (true) {
        const i = next++;
        if (i >= tasks.length) break;
        const t = tasks[i]!;
        const msgId = allocId();
        const tw = performance.now();
        const out = await poolJob(
          pool,
          wi,
          msgId,
          { type: "h0JobWorld", id: msgId, r: t.r, budget: t.budget, ...t.fields },
          outcomeMatch,
        );
        const dt = performance.now() - tw;
        busyMs += dt;
        if (out.type !== "outcome") throw new Error("world failed");
        const outs = byJob.get(t.jobIndex)!;
        const times = timesByJob.get(t.jobIndex)!;
        outs[t.r] = JSON.parse(out.outcomeJson);
        times[t.r] = dt;
      }
    }),
  );
  const jobIds = [...byJob.keys()].sort((a, b) => a - b);
  const maxJob = jobIds.length ? jobIds[jobIds.length - 1]! : -1;
  const outcomes: unknown[][] = [];
  const times: number[][] = [];
  for (let j = 0; j <= maxJob; j++) {
    outcomes[j] = byJob.get(j) ?? [];
    times[j] = timesByJob.get(j) ?? [];
  }
  return { outcomes, times, busyMs, wallMs: performance.now() - t0 };
}

type LookStep = {
  step: string;
  action?: import("./types.ts").NeutralAction;
  engine_action?: unknown;
  rest?: unknown[];
  value?: number | null;
  stage?: number;
  plan_seed?: number | string;
  plans?: unknown[][];
  tasks?: Array<{ stage: number; plan: number; world: number }>;
};

const LOOK_AHEAD_WORLDS = 8;
const DEFAULT_PLANW = 24;
const DEFAULT_ROUNDW = 64;

export type LookKind = "plansLookWorld" | "roundsLookWorld";

export type LookStartRec = {
  worker: number;
  kind: LookKind;
  world: number;
  planJson: string;
  planSeed: string;
  ahead: boolean;
};

function specLookWorldLimit(spec: string, rounds: boolean): number {
  const key = rounds ? "roundw" : "planw";
  const fallback = rounds ? DEFAULT_ROUNDW : DEFAULT_PLANW;
  const body = spec.startsWith("h0:") ? spec.slice(3) : spec === "h0" ? "" : spec;
  const m = new RegExp(`(?:^|,)${key}=(\\d+)`).exec(body);
  const n = m ? Number(m[1]) : fallback;
  return Number.isFinite(n) && n > 0 ? Math.floor(n) : fallback;
}

function lookCacheKey(kind: LookKind, planSeed: string, world: number, planJson: string): string {
  return `${kind}\0${planSeed}\0${world}\0${planJson}`;
}

function sabotageAheadValue(v: number): number {
  return v + 999;
}

type LookCacheEntry = {
  promise: Promise<number>;
  ahead: boolean;
  used: boolean;
  status: "pending" | "ok" | "fail";
  value?: number;
};

type DrainLookCoreOpts = {
  W: number;
  home: number;
  policy: string;
  first: LookStep;
  startT0: number;
  serialMs: number;
  worldsMs: number;
  worldTimes: number[];
  busyMs: number;
  abort: () => boolean;
  runLook: (
    worker: number,
    kind: LookKind,
    planJson: string,
    planSeed: string,
    world: number,
    ahead: boolean,
  ) => Promise<number>;
  provide: (
    values: number[],
    abort: boolean,
  ) => Promise<
    | {
        kind: "decided";
        action: BestofJobResult["action"];
        engineAction?: unknown;
        rest?: unknown[];
        value?: number | null;
      }
    | { kind: "step"; step: LookStep }
  >;
  onStart?: (rec: LookStartRec) => void;
};

async function drainLookTasksCore(opts: DrainLookCoreOpts): Promise<BestofJobResult> {
  const W = Math.max(1, opts.W);
  const home = Math.max(0, opts.home) % W;
  const epoch = sabotageSharedLookEpochFlag ? ++sharedLookEpoch : 0;
  const cache = new Map<string, LookCacheEntry>();
  const stats: LookAheadStats = { ahead: 0, aheadUsed: 0 };
  let decisionDone = false;
  let lookMs = 0;
  let roundsMs = 0;
  let endMs = 0;

  function stale(): boolean {
    return sabotageSharedLookEpochFlag && epoch !== sharedLookEpoch;
  }

  type Batch = {
    plans: unknown[][];
    planSeed: string;
    tasks: NonNullable<LookStep["tasks"]>;
    kind: LookKind;
    values: number[];
    queue: number[];
    remaining: number;
    allowAhead: boolean;
    finished: boolean;
    highestWorld: number;
    livePlans: number[];
    aheadWorld: number;
    aheadPlan: number;
    worldLimit: number;
    done: Promise<void>;
    resolve: () => void;
    reject: (err: unknown) => void;
    failed: unknown;
  };

  let current: Batch | null = null;
  let wakePark: (() => void) | null = null;

  function wake(): void {
    const w = wakePark;
    wakePark = null;
    w?.();
  }

  function park(): Promise<void> {
    if (decisionDone) return Promise.resolve();
    return new Promise<void>((resolve) => {
      const prev = wakePark;
      wakePark = () => {
        prev?.();
        resolve();
      };
    });
  }

  function startLook(
    worker: number,
    kind: LookKind,
    planJson: string,
    planSeed: string,
    world: number,
    ahead: boolean,
    key: string,
  ): Promise<number> {
    const entry: LookCacheEntry = {
      promise: Promise.resolve(0),
      ahead,
      used: false,
      status: "pending",
    };
    const p = (async () => {
      try {
        opts.onStart?.({ worker, kind, world, planJson, planSeed, ahead });
        let v = await opts.runLook(worker, kind, planJson, planSeed, world, ahead);
        if (stale()) throw new Error("look stale");
        if (ahead && sabotageLookAheadFlag) v = sabotageAheadValue(v);
        entry.status = "ok";
        entry.value = v;
        return v;
      } catch (err) {
        entry.status = "fail";
        if (ahead) cache.delete(key);
        throw err;
      }
    })();
    entry.promise = p;
    cache.set(key, entry);
    if (ahead) stats.ahead += 1;
    void p.catch(() => {});
    return p;
  }

  function markUsed(entry: LookCacheEntry): void {
    if (entry.ahead && !entry.used) {
      entry.used = true;
      stats.aheadUsed += 1;
    }
  }

  function onFilled(batch: Batch): void {
    batch.remaining -= 1;
    if (batch.remaining <= 0 && !batch.finished) {
      batch.allowAhead = false;
      batch.finished = true;
      batch.resolve();
      wake();
    }
  }

  function failBatch(err: unknown): void {
    const batch = current;
    if (decisionDone) return;
    if (!batch || batch.failed) return;
    batch.failed = err;
    batch.allowAhead = false;
    if (!batch.finished) {
      batch.finished = true;
      batch.reject(err);
    }
    wake();
  }

  function attachPending(batch: Batch, i: number, entry: LookCacheEntry, key: string): void {
    void entry.promise.then(
      (v) => {
        if (batch.failed || batch.finished) return;
        markUsed(entry);
        batch.values[i] = v;
        onFilled(batch);
      },
      () => {
        cache.delete(key);
        if (batch.failed || batch.finished || decisionDone) return;
        batch.queue.push(i);
        wake();
      },
    );
  }

  const loops = Array.from({ length: W }, (_, k) =>
    (async () => {
      while (!decisionDone) {
        const batch = current;
        if (!batch || batch.finished || batch.failed) {
          await park();
          continue;
        }
        const i = batch.queue.shift();
        if (i != null) {
          const t = batch.tasks[i]!;
          const planJson = JSON.stringify(batch.plans[t.plan] ?? []);
          const kind: LookKind = isRoundsLookStage(t.stage)
            ? "roundsLookWorld"
            : batch.kind;
          const key = lookCacheKey(kind, batch.planSeed, t.world, planJson);
          const hit = cache.get(key);
          if (hit && hit.status !== "fail") {
            if (hit.status === "ok" && hit.value != null) {
              markUsed(hit);
              batch.values[i] = hit.value;
              onFilled(batch);
            } else {
              attachPending(batch, i, hit, key);
            }
            continue;
          }
          try {
            const v = await startLook(k, kind, planJson, batch.planSeed, t.world, false, key);
            if (decisionDone) return;
            if (stale()) return;
            if (batch.failed) return;
            if (!batch.finished) {
              batch.values[i] = v;
              onFilled(batch);
            }
          } catch (err) {
            if (decisionDone) return;
            if (stale()) return;
            failBatch(err);
            return;
          }
          continue;
        }
        if (k === home || W <= 1 || !lookAheadEnabledFlag || !batch.allowAhead) {
          await park();
          continue;
        }
        let aheadTask: { planJson: string; world: number; key: string } | null = null;
        const maxAheadWorld = Math.min(batch.worldLimit - 1, batch.highestWorld + LOOK_AHEAD_WORLDS);
        while (batch.allowAhead && batch.aheadWorld <= maxAheadWorld) {
          if (batch.aheadPlan >= batch.livePlans.length) {
            batch.aheadPlan = 0;
            batch.aheadWorld += 1;
            continue;
          }
          const plan = batch.livePlans[batch.aheadPlan]!;
          batch.aheadPlan += 1;
          const planJson = JSON.stringify(batch.plans[plan] ?? []);
          const key = lookCacheKey(batch.kind, batch.planSeed, batch.aheadWorld, planJson);
          if (cache.has(key)) continue;
          aheadTask = { planJson, world: batch.aheadWorld, key };
          break;
        }
        if (!aheadTask || !batch.allowAhead) {
          await park();
          continue;
        }
        try {
          await startLook(
            k,
            batch.kind,
            aheadTask.planJson,
            batch.planSeed,
            aheadTask.world,
            true,
            aheadTask.key,
          );
        } catch {
          /* failed ahead is forgotten */
        }
      }
    })(),
  );
  for (const loop of loops) {
    void loop.catch((err) => {
      failBatch(err);
    });
  }

  try {
    let step = opts.first;
    while (step.step === "tasks" && step.tasks && step.plans) {
      const plans = step.plans;
      const planSeed = String(step.plan_seed ?? "0");
      const tasks = step.tasks;
      const endStage =
        tasks.some((t) => isEndLookStage(t.stage)) || isEndLookStage(step.stage);
      const roundsLook =
        tasks.some((t) => isRoundsLookStage(t.stage)) || isRoundsLookStage(step.stage);
      const roundsStage = !endStage && roundsLook;
      const kind: LookKind = roundsLook ? "roundsLookWorld" : "plansLookWorld";
      const livePlans: number[] = [];
      for (const t of tasks) {
        if (!livePlans.includes(t.plan)) livePlans.push(t.plan);
      }
      const highestWorld = tasks.length ? Math.max(...tasks.map((t) => t.world)) : -1;
      let resolve!: () => void;
      let reject!: (err: unknown) => void;
      const done = new Promise<void>((res, rej) => {
        resolve = res;
        reject = rej;
      });
      const batch: Batch = {
        plans,
        planSeed,
        tasks,
        kind,
        values: new Array(tasks.length),
        queue: [],
        remaining: tasks.length,
        allowAhead: lookAheadEnabledFlag && W > 1,
        finished: false,
        highestWorld,
        livePlans,
        aheadWorld: highestWorld + 1,
        aheadPlan: 0,
        worldLimit: specLookWorldLimit(opts.policy, kind === "roundsLookWorld"),
        done,
        resolve,
        reject,
        failed: undefined,
      };
      current = batch;
      for (let i = 0; i < tasks.length; i++) {
        const t = tasks[i]!;
        const planJson = JSON.stringify(plans[t.plan] ?? []);
        const taskKind: LookKind = isRoundsLookStage(t.stage ?? step.stage)
          ? "roundsLookWorld"
          : "plansLookWorld";
        const key = lookCacheKey(taskKind, planSeed, t.world, planJson);
        const hit = cache.get(key);
        if (hit && hit.status === "ok" && hit.value != null) {
          markUsed(hit);
          batch.values[i] = hit.value;
          batch.remaining -= 1;
        } else if (hit && hit.status === "pending") {
          attachPending(batch, i, hit, key);
        } else {
          if (hit && hit.status === "fail") cache.delete(key);
          batch.queue.push(i);
        }
      }
      const tBatch = performance.now();
      if (batch.remaining <= 0) {
        batch.allowAhead = false;
        batch.finished = true;
        batch.resolve();
      } else {
        wake();
        await batch.done;
      }
      const batchMs = performance.now() - tBatch;
      if (endStage) endMs += batchMs;
      else if (roundsStage) roundsMs += batchMs;
      else lookMs += batchMs;
      const abort = opts.abort();
      const provided = await opts.provide(batch.values, abort);
      if (provided.kind === "decided") {
        return {
          action: provided.action,
          engineAction: provided.engineAction,
          rest: provided.rest,
          value: provided.value,
          ms: performance.now() - opts.startT0,
          serialMs: opts.serialMs,
          worldsMs: opts.worldsMs,
          worldTimes: opts.worldTimes,
          busyMs: opts.busyMs,
          lookMs,
          roundsMs,
          endMs,
          workers: W,
          ahead: stats.ahead,
          aheadUsed: stats.aheadUsed,
        };
      }
      step = provided.step;
    }
    throw new Error(`unexpected look step ${JSON.stringify(step)}`);
  } finally {
    decisionDone = true;
    if (current && !current.finished) {
      current.allowAhead = false;
      current.finished = true;
      if (!current.failed) {
        current.failed = new Error("look drain ended");
        current.reject(current.failed);
      }
    }
    wake();
    lastLookAheadStats = { ahead: stats.ahead, aheadUsed: stats.aheadUsed };
  }
}

function restValue(reply: {
  rest?: unknown[];
  value?: number | null;
}): Pick<BestofJobResult, "rest" | "value"> {
  return { rest: reply.rest, value: reply.value };
}

async function drainLookTasks(
  pool: Worker[],
  home: number,
  W: number,
  allocId: () => number,
  fields: JobTarget,
  first: LookStep,
  startT0: number,
  serialMs: number,
  worldsMs: number,
  worldTimes: number[],
  busyMs: number,
): Promise<BestofJobResult> {
  const menu = fields.policy ?? "";
  return drainLookTasksCore({
    W,
    home,
    policy: menu,
    first,
    startT0,
    serialMs,
    worldsMs,
    worldTimes,
    busyMs,
    abort: () => maxTurnGuardFired(menu),
    runLook: async (worker, kind, planJson, planSeed, world) => {
      const msgId = allocId();
      const reply = await poolJob(
        pool,
        worker,
        msgId,
        {
          type: kind,
          id: msgId,
          planJson,
          planSeed,
          world,
          ...fields,
        },
        (data) => (data.type === "planJudgeWorld" || data.type === "error" ? data : null),
      );
      if (reply.type !== "planJudgeWorld") throw new Error("plans look world failed");
      return reply.value;
    },
    provide: async (values, abort) => {
      const provideId = allocId();
      const provided = await poolJob(
        pool,
        home,
        provideId,
        {
          type: "h0JobProvideTasks",
          id: provideId,
          values: JSON.stringify(values),
          abort,
          ...fields,
        },
        stepMatch,
      );
      if (provided.type === "decided") {
        return {
          kind: "decided",
          action: provided.action,
          engineAction: provided.engineAction,
          ...restValue(provided),
        };
      }
      if (provided.type !== "step") throw new Error("provide_tasks failed");
      return { kind: "step", step: JSON.parse(provided.stepJson) as LookStep };
    },
  });
}

function fakeLookValue(planJson: string, world: number): number {
  let h = 0;
  for (let i = 0; i < planJson.length; i++) h = (h * 31 + planJson.charCodeAt(i)) | 0;
  return h + world;
}

export type FakeLookBatch = {
  stage: number;
  planSeed: string;
  plans: unknown[][];
  tasks: Array<{ stage: number; plan: number; world: number }>;
};

export type FakeLookPoolOpts = {
  W: number;
  home?: number;
  policy: string;
  worldDelayMs?: number[];
  aheadDelayMs?: number[];
  batches: FakeLookBatch[];
  endAfter?: number;
  failAhead?: boolean;
};

export type FakeLookPoolResult = {
  provided: number[][];
  started: LookStartRec[];
  ahead: number;
  aheadUsed: number;
  ms: number;
  action: import("./types.ts").NeutralAction;
};

/** Test-only: drain scripted look batches on a delayed fake pool (no workers). */
export async function runLookAheadFakePool(opts: FakeLookPoolOpts): Promise<FakeLookPoolResult> {
  const W = Math.max(1, opts.W);
  const home = opts.home ?? 0;
  const started: LookStartRec[] = [];
  const provided: number[][] = [];
  let batchIx = 0;
  const first = opts.batches[0];
  if (!first) throw new Error("runLookAheadFakePool needs a batch");
  const firstStep: LookStep = {
    step: "tasks",
    stage: first.stage,
    plan_seed: first.planSeed,
    plans: first.plans,
    tasks: first.tasks,
  };
  const t0 = performance.now();
  const result = await drainLookTasksCore({
    W,
    home,
    policy: opts.policy,
    first: firstStep,
    startT0: t0,
    serialMs: 0,
    worldsMs: 0,
    worldTimes: [],
    busyMs: 0,
    abort: () => false,
    onStart: (rec) => started.push(rec),
    runLook: async (_worker, _kind, planJson, _planSeed, world, ahead) => {
      const table = ahead ? opts.aheadDelayMs : opts.worldDelayMs;
      const ms = table?.[world] ?? opts.worldDelayMs?.[world] ?? 5;
      if (ms > 0) await new Promise<void>((r) => window.setTimeout(r, ms));
      if (ahead && opts.failAhead) throw new Error("ahead failed");
      return fakeLookValue(planJson, world);
    },
    provide: async (values) => {
      provided.push(values.slice());
      batchIx += 1;
      const decide = (vals: number[]) => {
        const mode = Math.round(vals.reduce((a, b) => a + b, 0));
        return {
          kind: "decided" as const,
          action: { choose: { player: "a" as const, option: { mode } } },
        };
      };
      if (opts.endAfter != null && batchIx >= opts.endAfter) {
        return decide(values);
      }
      const next = opts.batches[batchIx];
      if (!next) {
        return decide(values);
      }
      return {
        kind: "step",
        step: {
          step: "tasks",
          stage: next.stage,
          plan_seed: next.planSeed,
          plans: next.plans,
          tasks: next.tasks,
        },
      };
    },
  });
  return {
    provided,
    started,
    ahead: result.ahead ?? 0,
    aheadUsed: result.aheadUsed ?? 0,
    ms: result.ms,
    action: result.action,
  };
}

async function finishJob(
  pool: Worker[],
  home: number,
  allocId: () => number,
  fields: JobTarget,
  outcomes: unknown[],
  startT0: number,
  serialMs: number,
  worldsMs: number,
  worldTimes: number[],
  busyMs: number,
  W: number,
  pendingKillRoll: Promise<PoolJobReply> | null,
): Promise<BestofJobResult> {
  const finishId = allocId();
  const start = await poolJob(
    pool,
    home,
    finishId,
    { type: "h0JobFinish", id: finishId, outcomes: JSON.stringify(outcomes), ...fields },
    stepMatch,
  );
  void pendingKillRoll;
  if (start.type === "decided") {
    return {
      action: start.action,
      engineAction: start.engineAction,
      ...restValue(start),
      ms: performance.now() - startT0,
      serialMs,
      worldsMs,
      worldTimes,
      busyMs,
      workers: W,
    };
  }
  if (start.type !== "step") throw new Error("pool decide failed");
  const parsed = JSON.parse(start.stepJson) as LookStep;
  if (parsed.step === "tasks") {
    return drainLookTasks(
      pool,
      home,
      W,
      allocId,
      fields,
      parsed,
      startT0,
      serialMs,
      worldsMs,
      worldTimes,
      busyMs,
    );
  }
  throw new Error(`unexpected job finish ${start.stepJson}`);
}

async function drivePreparedH0Job(
  pool: Worker[],
  W: number,
  allocId: () => number,
  target?: JobTarget,
): Promise<BestofJobResult> {
  const t0 = performance.now();
  const fields = targetFields(target);
  const home = homeWorkerFor(fields, W);
  const phase = await jobUntilWorlds(pool, home, W, allocId, fields, t0);
  if (phase.kind === "done") {
    void phase.pendingKillRoll;
    lastLookAheadStats = {
      ahead: phase.result.ahead ?? 0,
      aheadUsed: phase.result.aheadUsed ?? 0,
    };
    return phase.result;
  }
  const tasks = phase.budgets.map((budget, r) => ({
    r,
    budget,
    fields: phase.fields,
    jobIndex: 0,
  }));
  const worlds = await runSharedWorlds(pool, W, allocId, tasks);
  for (let r = 0; r < phase.budgets.length; r++) {
    if (worlds.outcomes[0]?.[r] == null) throw new Error(`missing world ${r}`);
  }
  const result = await finishJob(
    pool,
    home,
    allocId,
    phase.fields,
    worlds.outcomes[0]!,
    t0,
    phase.serialMs,
    worlds.wallMs,
    worlds.times[0] ?? [],
    worlds.busyMs,
    W,
    phase.pendingKillRoll,
  );
  lastLookAheadStats = { ahead: result.ahead ?? 0, aheadUsed: result.aheadUsed ?? 0 };
  return result;
}

async function driveConcurrentH0Jobs(
  pool: Worker[],
  W: number,
  allocId: () => number,
  targets: BestofJobTarget[],
): Promise<BestofJobResult[]> {
  if (targets.length === 0) return [];
  if (targets.length === 1) {
    return [await drivePreparedH0Job(pool, W, allocId, targets[0])];
  }
  const t0 = performance.now();
  const phases = await Promise.all(
    targets.map((target) => {
      const fields = targetFields(target);
      const home = homeWorkerFor(fields, W);
      return jobUntilWorlds(pool, home, W, allocId, fields, t0);
    }),
  );
  const tasks: Array<{ r: number; budget: number; fields: JobTarget; jobIndex: number }> = [];
  for (let j = 0; j < phases.length; j++) {
    const phase = phases[j]!;
    if (phase.kind === "worlds") {
      for (let r = 0; r < phase.budgets.length; r++) {
        tasks.push({ r, budget: phase.budgets[r]!, fields: phase.fields, jobIndex: j });
      }
    }
  }
  const worlds =
    tasks.length > 0
      ? await runSharedWorlds(pool, W, allocId, tasks)
      : { outcomes: [] as unknown[][], times: [] as number[][], busyMs: 0, wallMs: 0 };
  const results = await Promise.all(
    phases.map((phase, j) => {
      if (phase.kind === "done") {
        void phase.pendingKillRoll;
        return Promise.resolve(phase.result);
      }
      const outs = worlds.outcomes[j] ?? [];
      for (let r = 0; r < phase.budgets.length; r++) {
        if (outs[r] == null) throw new Error(`missing world ${r} job ${j}`);
      }
      return finishJob(
        pool,
        phase.home,
        allocId,
        phase.fields,
        outs,
        phase.startT0,
        phase.serialMs,
        worlds.wallMs,
        worlds.times[j] ?? [],
        worlds.busyMs,
        W,
        phase.pendingKillRoll,
      );
    }),
  );
  return results;
}

async function runPoolDecide(
  body: BenchDecideBody,
  policy: string,
  botSeed: string,
  spinMs: number,
  coreCount?: number,
  opts?: PoolDecideOpts,
): Promise<NeutralActionHolder> {
  const W = coreCount ?? configuredBotCores();
  const pool = opts?.workerPool ?? workers;
  const gamePool = pool === workers;
  const allocId = () => (gamePool ? nextRequestId++ : benchNextRequestId++);
  if (gamePool) ensureWorkerPool(W);
  else ensureBenchWorkerPool(W);
  const sabotage = poolSabotageWorldSeed();
  if (gamePool) poolBusy = W;
  try {
  if (spinMs > 0) {
    const end = performance.now() + spinMs;
    while (performance.now() < end) {
      await new Promise<void>((r) => window.setTimeout(r, 40));
    }
  }

  if (!opts?.prepared) {
    await Promise.all(
      Array.from({ length: W }, (_, i) =>
        prepareWorker(
          pool,
          i,
          allocId(),
          body,
          policy,
          botSeed,
          sabotage && i > 0 ? 1 : 0,
        ),
      ),
    );
  }

  const decided = await drivePreparedH0Job(pool, W, allocId, opts?.target);
  if (!gamePool && !opts?.prepared) {
    await Promise.all(
      Array.from({ length: W }, (_, i) => releaseWorker(pool, i, allocId())),
    );
  }
  return decided;
  } finally {
    if (gamePool) poolBusy = 0;
  }
}

type NeutralActionHolder = BestofJobResult;

function planReplyOk(data: WorkerOutbound): PoolJobReply | null {
  if (
    data.type === "planOk" ||
    data.type === "planContinues" ||
    data.type === "planJudge" ||
    data.type === "planJudgeTerminal" ||
    data.type === "planJudgeWorld" ||
    data.type === "planViewKey" ||
    data.type === "planHash" ||
    data.type === "error"
  ) {
    return data;
  }
  return null;
}

function makeBestofPool(pool: Worker[], W: number, gamePool: boolean): BestofPool {
  const allocId = () => (gamePool ? nextRequestId++ : benchNextRequestId++);
  return {
    cores: W,
    job(target) {
      return drivePreparedH0Job(pool, W, allocId, target);
    },
    jobs(targets) {
      return driveConcurrentH0Jobs(pool, W, allocId, targets);
    },
    async enterPlan(spec, planSeed, planSlot) {
      await Promise.all(
        Array.from({ length: W }, (_, i) => {
          const id = allocId();
          return poolJob(
            pool,
            i,
            id,
            { type: "enterPlan", id, spec, planSeed, planSlot },
            planReplyOk,
          );
        }),
      );
    },
    async applyPlanAction(actionJson, planSlot) {
      await Promise.all(
        Array.from({ length: W }, (_, i) => {
          const id = allocId();
          return poolJob(
            pool,
            i,
            id,
            { type: "applyPlanAction", id, actionJson, planSlot },
            planReplyOk,
          );
        }),
      );
    },
    async planContinues(actions, planSlot) {
      const id = allocId();
      const reply = await poolJob(
        pool,
        0,
        id,
        { type: "planContinues", id, actions, planSlot },
        planReplyOk,
      );
      if (reply.type !== "planContinues") throw new Error("planContinues failed");
      return reply.continues;
    },
    async planJudge(spec, planSeed, planSlot) {
      const termId = allocId();
      const term = await poolJob(
        pool,
        0,
        termId,
        { type: "planJudgeTerminal", id: termId, spec, planSlot },
        planReplyOk,
      );
      if (term.type === "planJudgeTerminal" && term.value != null && Number.isFinite(term.value)) {
        return term.value;
      }
      const k = specBestofk(spec);
      if (W > 1 && k > 1) {
        const values = new Array<number>(k);
        let next = 0;
        await Promise.all(
          Array.from({ length: W }, async (_, wi) => {
            while (true) {
              const w = next++;
              if (w >= k) break;
              const id = allocId();
              const reply = await poolJob(
                pool,
                wi,
                id,
                { type: "planJudgeWorld", id, spec, planSeed, world: w, planSlot },
                planReplyOk,
              );
              if (reply.type !== "planJudgeWorld") throw new Error("planJudgeWorld failed");
              values[w] = reply.value;
            }
          }),
        );
        const reduceId = allocId();
        const reduced = await poolJob(
          pool,
          0,
          reduceId,
          { type: "planJudgeReduce", id: reduceId, values },
          planReplyOk,
        );
        if (reduced.type !== "planJudge") throw new Error("planJudgeReduce failed");
        return reduced.value;
      }
      const id = allocId();
      const reply = await poolJob(
        pool,
        0,
        id,
        { type: "planJudge", id, spec, planSeed, planSlot },
        planReplyOk,
      );
      if (reply.type !== "planJudge") throw new Error("planJudge failed");
      return reply.value;
    },
    async planViewKey(planSlot) {
      const id = allocId();
      const reply = await poolJob(
        pool,
        0,
        id,
        { type: "planViewKey", id, planSlot },
        planReplyOk,
      );
      if (reply.type !== "planViewKey") throw new Error("planViewKey failed");
      return reply.viewKey;
    },
    async copyPlanFromLive(planSlot) {
      await Promise.all(
        Array.from({ length: W }, (_, i) => {
          const id = allocId();
          return poolJob(
            pool,
            i,
            id,
            { type: "copyPlanFromLive", id, planSlot },
            planReplyOk,
          );
        }),
      );
    },
    async planHash(planSlot) {
      const id = allocId();
      const reply = await poolJob(
        pool,
        0,
        id,
        { type: "planHash", id, planSlot },
        planReplyOk,
      );
      if (reply.type !== "planHash") throw new Error("planHash failed");
      return reply.hash;
    },
    async lookWorlds(spec, plans, planSeed, worlds) {
      const values: number[][] = worlds.map(() => []);
      let next = 0;
      // On a tablet the workers are not equally fast: each takes the next world when it is done.
      await Promise.all(
        Array.from({ length: W }, async (_, i) => {
          while (next < worlds.length) {
            const n = next++;
            for (const planJson of plans) {
              const id = allocId();
              const reply = await poolJob(
                pool,
                i,
                id,
                { type: "roundsLookWorld", id, planJson, planSeed, world: worlds[n], policy: spec },
                (data) => (data.type === "planJudgeWorld" || data.type === "error" ? data : null),
              );
              if (reply.type !== "planJudgeWorld") throw new Error("look world failed");
              values[n]!.push(reply.value);
            }
          }
        }),
      );
      return values;
    },
  };
}

async function preparePoolForDecide(
  pool: Worker[],
  W: number,
  body: BenchDecideBody,
  policy: string,
  botSeed: string,
  gamePool: boolean,
): Promise<void> {
  const allocId = () => (gamePool ? nextRequestId++ : benchNextRequestId++);
  if (gamePool) ensureWorkerPool(W);
  else ensureBenchWorkerPool(W);
  await preparePool(pool, W, allocId, body, policy, botSeed);
}

async function preparePool(
  pool: Worker[],
  W: number,
  allocId: () => number,
  body: BenchDecideBody,
  policy: string,
  botSeed: string,
): Promise<void> {
  const sabotage = poolSabotageWorldSeed();
  await Promise.all(
    Array.from({ length: W }, (_, i) =>
      prepareWorker(pool, i, allocId(), body, policy, botSeed, sabotage && i > 0 ? 1 : 0),
    ),
  );
}

async function runSingleWorkerDecide(
  body: BenchDecideBody,
  policy: string,
  botSeed: string,
  id: number,
  fail: boolean,
  spinMs: number,
  workerPool?: Worker[],
): Promise<NeutralActionHolder> {
  const pool = workerPool ?? workers;
  if (pool === workers) ensureWorkerPool();
  else ensureBenchWorkerPool(1);
  const w = pool[0]!;
  const req: DecideRequest = {
    type: "decide",
    id,
    ...body,
    policy,
    botSeed,
    spinMs,
    fail,
  };
  const reply = await postAndWait<DecideReply>(w, req, id, (data) => {
    if (data.type === "decided" || data.type === "error") return data as DecideReply;
    return null;
  });
  if (reply.type === "error") throw new Error(reply.message);
  return { action: reply.action, ms: reply.ms, engineAction: undefined };
}

function showBotBusyOverlay(): void {
  let el = document.getElementById("botBusyOverlay");
  if (!el) {
    el = document.createElement("div");
    el.id = "botBusyOverlay";
    el.innerHTML = `<div class="bot-busy-card">Bot is thinking — slow mode</div>`;
    document.body.appendChild(el);
  }
  el.style.display = "flex";
}

function hideBotBusyOverlay(): void {
  const el = document.getElementById("botBusyOverlay");
  if (el) el.style.display = "none";
}

async function paintBotBusyOverlay(): Promise<void> {
  await new Promise<void>((resolve) => requestAnimationFrame(() => resolve()));
  await new Promise<void>((resolve) => window.setTimeout(resolve, 0));
}

type MainFallbackOpts = {
  isCurrent?: () => boolean;
  /** Applied to `lastMeta` when a main-thread decision succeeds (clears prior decision meta). */
  metaOnSuccess?: BotWorkerStepMeta;
};

type MainFallbackSnap = {
  hash: string;
  actions: number;
  botSeq: number;
};

function snapshotMainFallback(s: Session): MainFallbackSnap {
  return {
    hash: s.game.hash(),
    actions: s.actions.length,
    botSeq: s.botSeq,
  };
}

function mainFallbackStale(s: Session, snap: MainFallbackSnap, opts?: MainFallbackOpts): boolean {
  if (opts?.isCurrent && !opts.isCurrent()) return true;
  try {
    if (
      s.game.hash() !== snap.hash ||
      s.actions.length !== snap.actions ||
      s.botSeq !== snap.botSeq
    ) {
      return true;
    }
  } catch {
    return true;
  }
  if (s.game.phase() === "terminal" || isHumanActing(s)) return true;
  return false;
}

export async function botStepMainFallback(
  s: Session,
  seed: bigint,
  opts?: MainFallbackOpts,
): Promise<EngineEvent[]> {
  const snap = snapshotMainFallback(s);
  if (mainFallbackStale(s, snap, opts)) {
    lastMeta = { stale: true };
    return [];
  }
  showBotBusyOverlay();
  await paintBotBusyOverlay();
  const slow = botSlowMainMs();
  if (slow > 0) await new Promise<void>((r) => window.setTimeout(r, slow));
  if (mainFallbackStale(s, snap, opts)) {
    hideBotBusyOverlay();
    lastMeta = { stale: true };
    return [];
  }
  try {
    const acting = s.game.acting() as PlayerId;
    const menu = botPolicyFor(s, acting);
    if (specPlans(menu) > 0) {
      const action = decidePlansOnGame(s.game, menu, seed.toString(), acting);
      lastMeta = opts?.metaOnSuccess ?? { backend: "main" };
      return applyAction(s, action, { human: false });
    }
    const events = botStepWithSeed(s, seed);
    lastMeta = opts?.metaOnSuccess ?? { backend: "main" };
    return events;
  } finally {
    hideBotBusyOverlay();
  }
}

type WorkerDecideResult = {
  action: import("./types.ts").NeutralAction;
  ms: number;
  backend: "worker" | "worker-retry";
  error?: string;
};

function forcedWorkerFailure(): Error {
  return new Error("forced worker failure (test)");
}

async function workerDecideOnce(
  body: BenchDecideBody,
  policy: string,
  botSeed: string,
  spinMs: number,
  W: number,
  requestId: number,
  alwaysFail: boolean,
  poolFailOnce: boolean,
): Promise<NeutralActionHolder> {
  if (alwaysFail) throw forcedWorkerFailure();
  if (poolFailOnce) {
    failOnceArmed = false;
    throw forcedWorkerFailure();
  }
  if (W <= 1 && specBestof(policy) <= 1 && specPlans(policy) <= 0) {
    return runSingleWorkerDecide(body, policy, botSeed, requestId, false, spinMs);
  }
  return runPoolDecide(body, policy, botSeed, spinMs, W);
}

async function decideInWorker(
  body: BenchDecideBody,
  policy: string,
  botSeed: string,
  spinMs: number,
): Promise<WorkerDecideResult> {
  const W = configuredBotCores();
  const alwaysFail = botWorkerQueryFlag() === "fail";
  let decisionError: string | undefined;

  const attempt = async (retry: boolean): Promise<WorkerDecideResult> => {
    ensureWorkerPool(W);
    const poolFailOnce = !retry && failOnceArmed && W > 1;
    const id = nextRequestId++;
    try {
      const decided = await workerDecideOnce(
        body,
        policy,
        botSeed,
        spinMs,
        W,
        id,
        alwaysFail,
        poolFailOnce,
      );
      return {
        action: decided.action,
        ms: decided.ms,
        backend: retry ? "worker-retry" : "worker",
        error: retry ? decisionError : undefined,
      };
    } catch (err) {
      const message = err instanceof Error ? err.message : String(err);
      decisionError = message;
      permanentError = message;
      terminateBotWorker();
      throw err;
    }
  };

  try {
    return await attempt(false);
  } catch {
    try {
      return await attempt(true);
    } catch {
      terminateBotWorker();
      ensureWorkerPool(1);
      const id = nextRequestId++;
      try {
        const decided =
          specBestof(policy) > 1 || specPlans(policy) > 0
            ? await runPoolDecide(body, policy, botSeed, spinMs, 1)
            : await runSingleWorkerDecide(body, policy, botSeed, id, alwaysFail, spinMs);
        return {
          action: decided.action,
          ms: decided.ms,
          backend: "worker-retry",
          error: decisionError,
        };
      } catch (err) {
        const message = err instanceof Error ? err.message : String(err);
        permanentError = message;
        terminateBotWorker();
        throw new Error(decisionError ?? message);
      }
    }
  }
}

async function decideBestofWithRetry(
  s: Session,
  body: BenchDecideBody,
  menu: string,
  seed: string,
): Promise<WorkerDecideResult> {
  const W = Math.max(1, configuredBotCores());
  const searchFallback = stripPlanFollowKeys(__SERVED_STRONG__);
  const attempt = async (retry: boolean, cores: number): Promise<WorkerDecideResult> => {
    ensureWorkerPool(cores);
    poolBusy = cores;
    try {
      await preparePoolForDecide(workers, cores, body, stripBestofKeysHeld(menu), seed, true);
      const api = makeBestofPool(workers, cores, true);
      const t0 = performance.now();
      const action = await decideBestof({
        menuPolicy: menu,
        searchFallbackPolicy: searchFallback,
        phase: s.game.phase(),
        side: s.game.acting(),
        seed,
        game: s.game,
        pool: api,
      });
      return {
        action,
        ms: performance.now() - t0,
        backend: retry ? "worker-retry" : "worker",
      };
    } catch (err) {
      const message = err instanceof Error ? err.message : String(err);
      permanentError = message;
      terminateBotWorker();
      throw err;
    } finally {
      poolBusy = 0;
    }
  };
  try {
    return await attempt(false, W);
  } catch {
    try {
      return await attempt(true, W);
    } catch {
      terminateBotWorker();
      try {
        return await attempt(true, 1);
      } catch (err) {
        const message = err instanceof Error ? err.message : String(err);
        throw new Error(message);
      }
    }
  }
}

function stripBestofKeysHeld(spec: string): string {
  return stripPlanFollowKeys(spec);
}

async function decidePlansWithRetry(
  s: Pick<Session, "game">,
  body: BenchDecideBody,
  menu: string,
  seed: string,
): Promise<WorkerDecideResult> {
  const W = Math.max(1, configuredBotCores());
  const attempt = async (retry: boolean, cores: number): Promise<WorkerDecideResult> => {
    ensureWorkerPool(cores);
    poolBusy = cores;
    try {
      if (!retry && failOnceArmed && cores > 1) {
        failOnceArmed = false;
        throw forcedWorkerFailure();
      }
      await preparePoolForDecide(workers, cores, body, menu, seed, true);
      const api = makeBestofPool(workers, cores, true);
      const t0 = performance.now();
      const action = await decidePlans({
        policy: menu,
        seed,
        game: s.game,
        side: s.game.acting(),
        pool: api,
      });
      return {
        action,
        ms: performance.now() - t0,
        backend: retry ? "worker-retry" : "worker",
      };
    } catch (err) {
      const message = err instanceof Error ? err.message : String(err);
      permanentError = message;
      terminateBotWorker();
      throw err;
    } finally {
      poolBusy = 0;
    }
  };
  try {
    return await attempt(false, W);
  } catch {
    try {
      return await attempt(true, W);
    } catch {
      terminateBotWorker();
      try {
        return await attempt(true, 1);
      } catch (err) {
        const message = err instanceof Error ? err.message : String(err);
        throw new Error(message);
      }
    }
  }
}

/** The bot's swap of a match in which you still choose yours. */
let swapAhead: { s: Session; seed: string; decided: Promise<WorkerDecideResult | null> } | null = null;

/**
 * You go first, so you choose your opening hand first. The bot need not wait for that: it does not see what you do, so
 * its swap is the one it finds if you keep all four.
 */
export function thinkSwapAhead(s: Session): void {
  const you = s.cfg.humanSide;
  const menu = botPolicyFor(s, you === "a" ? "b" : "a");
  const yoursComesFirst = s.game.phase() === "mulligan" && s.actions.length === 0 && s.game.acting() === you;
  if (s.cfg.mode !== "vs-bot" || !yoursComesFirst) return;
  if (!botWorkerEnabled() || !policyUsesWorker(menu) || !playsSwapsOn(menu) || specPlans(menu) === 0) return;

  const keep: NeutralAction = { mulligan: { player: you, swap: [false, false, false, false] } };
  const game = s.game.clone();
  game.apply(JSON.stringify(keep));
  const seed = (s.cfg.seed + BigInt(s.botSeq)).toString();
  const body = toBenchBody(localBotRequestBody({ ...s, game, actions: [keep] }, menu, seed));

  if (runningId != null) terminateBotWorker();
  ensureWorkerPool();
  const id = nextRequestId++;
  runningId = id;
  thinking = true;
  notifyThinkingChange();
  const reviewGoesOn = holdReview();
  const decided = decidePlansWithRetry({ game }, body, menu, seed)
    .catch(() => null)
    .finally(() => {
      reviewGoesOn();
      game.free();
      if (runningId !== id) return;
      runningId = null;
      thinking = false;
      notifyThinkingChange();
    });
  swapAhead = { s, seed, decided };
}

export async function botStepWorker(
  s: Session,
  opts?: { isCurrent?: () => boolean },
): Promise<EngineEvent[]> {
  const seed = nextBotSeed(s);
  const acting = s.game.acting() as PlayerId;
  const menu = botPolicyFor(s, acting);
  const policy =
    specBestof(menu) > 1 ? menu : runtimeBotPolicyFor(s);
  lastMeta = {};

  const ahead = swapAhead;
  swapAhead = null;
  const known = ahead?.s === s && ahead.seed === seed.toString() && s.game.phase() === "mulligan" ? ahead.decided : null;
  // Workers hold one position at a time. A new decision never shares the old pool.
  if (runningId != null && !known) terminateBotWorker();
  ensureWorkerPool();
  const id = nextRequestId++;
  runningId = id;
  pendingId = id;
  thinking = true;
  notifyThinkingChange();

  const sentHash = s.game.hash();
  const sentActions = s.actions.length;
  const sentBotSeq = s.botSeq;
  const mine = () => runningId === id;

  const dropStale = (): boolean => {
    if (opts?.isCurrent && !opts.isCurrent()) {
      if (mine()) lastMeta = { stale: true };
      return true;
    }
    try {
      if (
        s.game.hash() !== sentHash ||
        s.actions.length !== sentActions ||
        s.botSeq !== sentBotSeq
      ) {
        if (mine()) lastMeta = { stale: true };
        return true;
      }
    } catch {
      if (mine()) lastMeta = { stale: true };
      return true;
    }
    return false;
  };

  const body = toBenchBody(localBotRequestBody(s, policy, seed.toString()));
  const spinMs = botWorkerSpinMs();

  return new Promise<EngineEvent[]>((resolve) => {
    let settled = false;
    let pollTimer: number | null = null;

    const finish = (events: EngineEvent[]) => {
      if (settled) return;
      settled = true;
      if (pollTimer != null) window.clearInterval(pollTimer);
      if (mine()) {
        pendingId = null;
        thinking = false;
        runningId = null;
        notifyThinkingChange();
      }
      resolve(events);
    };

    const onStale = () => {
      if (mine() && !poolSkipStaleTerminate()) terminateBotWorker();
      finish([]);
    };

    pollTimer = window.setInterval(() => {
      if (dropStale()) onStale();
    }, 200);

    void (async () => {
      try {
        const decided =
          (await known) ??
          (specBestof(menu) > 1
            ? await decideBestofWithRetry(s, body, menu, seed.toString())
            : specPlans(menu) > 0
              ? await decidePlansWithRetry(s, body, menu, seed.toString())
              : await decideInWorker(body, policy, seed.toString(), spinMs));
        if (dropStale()) {
          onStale();
          return;
        }
        consecutiveWorkerDecisionFailures = 0;
        lastMeta = {
          ms: typeof decided.ms === "number" && Number.isFinite(decided.ms) ? decided.ms : undefined,
          backend: decided.backend,
          error: decided.error,
        };
        const events = applyAction(s, decided.action, { human: false });
        finish(events);
      } catch (err) {
        if (!mine()) {
          finish([]);
          return;
        }
        const message = err instanceof Error ? err.message : String(err);
        if (dropStale()) {
          onStale();
          return;
        }
        consecutiveWorkerDecisionFailures += 1;
        if (pollTimer != null) {
          window.clearInterval(pollTimer);
          pollTimer = null;
        }
        const events = await botStepMainFallback(s, seed, {
          isCurrent: opts?.isCurrent,
          metaOnSuccess: { backend: "main", error: message },
        });
        if (lastMeta.stale) {
          onStale();
          return;
        }
        finish(events);
      }
    })();
  });
}

/** Bench helper: run one bot decision at a replayed position (pool or single worker). */
function toBenchBody(body: ReturnType<typeof localBotRequestBody>): BenchDecideBody {
  const { policy: _p, botSeed: _b, ...rest } = body;
  return rest;
}

export async function benchDecideAtPosition(
  body: BenchDecideBody,
  policy: string,
  botSeed: string,
  cores: number,
  opts?: { forcePool?: boolean },
): Promise<{ actionJson: string; ms: number }> {
  if (specPlans(policy) > 0 && specBestof(policy) <= 1) {
    resetPlansDriver();
    const game = createWasmGame(
      body.seed,
      body.deckA,
      body.deckB,
      body.first,
      body.boundaryDeaths,
    );
    try {
      for (const step of body.actions) {
        if ("reseed" in step && (step as { reseed?: unknown }).reseed != null) {
          game.reseed((step as { reseed: string | number }).reseed);
        } else {
          const raw = JSON.parse(JSON.stringify(step)) as Record<string, unknown>;
          delete raw.value;
          delete raw.bot_value;
          game.apply(JSON.stringify(raw));
        }
      }
      const W = Math.max(1, cores);
      ensureBenchWorkerPool(W);
      await preparePoolForDecide(benchWorkers, W, body, policy, botSeed, false);
      const api = makeBestofPool(benchWorkers, W, false);
      const t0 = performance.now();
      const action = await decidePlans({
        policy,
        seed: botSeed,
        game,
        side: game.acting(),
        pool: api,
      });
      const ms = performance.now() - t0;
      const allocId = () => benchNextRequestId++;
      await Promise.all(
        Array.from({ length: W }, (_, i) => releaseWorker(benchWorkers, i, allocId())),
      );
      return { actionJson: JSON.stringify(action), ms };
    } finally {
      game.free();
    }
  }
  if (specBestof(policy) > 1) {
    resetBestofDriver();
    const game = createWasmGame(
      body.seed,
      body.deckA,
      body.deckB,
      body.first,
      body.boundaryDeaths,
    );
    try {
      if (
        body.boundaryDeaths &&
        body.boundaryDeaths !== "rulebook" &&
        game.boundaryDeaths() !== body.boundaryDeaths
      ) {
        throw new Error(
          `E47 Game.boundaryDeaths=${game.boundaryDeaths()} body=${body.boundaryDeaths}`,
        );
      }
      for (const step of body.actions) {
        if ("reseed" in step && (step as { reseed?: unknown }).reseed != null) {
          game.reseed((step as { reseed: string | number }).reseed);
        } else {
          const raw = JSON.parse(JSON.stringify(step)) as Record<string, unknown>;
          delete raw.value;
          delete raw.bot_value;
          game.apply(JSON.stringify(raw));
        }
      }
      ensureBenchWorkerPool(Math.max(1, cores));
      await preparePoolForDecide(
        benchWorkers,
        Math.max(1, cores),
        body,
        stripBestofKeysHeld(policy),
        botSeed,
        false,
      );
      const api = makeBestofPool(benchWorkers, Math.max(1, cores), false);
      const t0 = performance.now();
      const action = await decideBestof({
        menuPolicy: policy,
        searchFallbackPolicy: stripBestofKeysHeld(policy),
        phase: game.phase(),
        side: game.acting(),
        seed: botSeed,
        game,
        pool: api,
      });
      const ms = performance.now() - t0;
      const allocId = () => benchNextRequestId++;
      await Promise.all(
        Array.from({ length: Math.max(1, cores) }, (_, i) =>
          releaseWorker(benchWorkers, i, allocId()),
        ),
      );
      return { actionJson: JSON.stringify(action), ms };
    } finally {
      game.free();
    }
  }
  if (cores <= 1 && !opts?.forcePool) {
    const id = benchNextRequestId++;
    const decided = await runSingleWorkerDecide(body, policy, botSeed, id, false, 0, benchWorkers);
    return { actionJson: JSON.stringify(decided.action), ms: decided.ms };
  }
  const decided = await runPoolDecide(body, policy, botSeed, 0, Math.max(1, cores), {
    workerPool: benchWorkers,
  });
  return { actionJson: JSON.stringify(decided.action), ms: decided.ms };
}

export type BenchTurnDecision = {
  action: import("./types.ts").NeutralAction;
  ms: number;
  via: string;
  kept: number | null;
  counters: ReturnType<typeof lastBestofCounters>;
  planValues: Array<{ plan: number; value: number; complete: boolean }>;
  searchMs: number;
  serialMs: number;
  worldsMs: number;
  lookMs: number;
  roundsMs: number;
  endMs: number;
  ahead?: number;
  aheadUsed?: number;
};

/** Play every bot decision of the current turn through `decideBestof` (host kept). */
export async function benchPlayBotTurn(
  body: BenchDecideBody,
  policy: string,
  botSeed: string,
  cores: number,
  botSide: string,
): Promise<{ ms: number; decisions: BenchTurnDecision[] }> {
  if (specPlans(policy) > 0 && specBestof(policy) <= 1) {
    resetPlansDriver();
    const game = createWasmGame(
      body.seed,
      body.deckA,
      body.deckB,
      body.first,
      body.boundaryDeaths,
    );
    const W = Math.max(1, cores);
    const actions: BenchDecideBody["actions"] = [...body.actions];
    let seed = BigInt(botSeed);
    const decisions: BenchTurnDecision[] = [];
    const tAll = performance.now();
    try {
      for (const step of actions) {
        if ("reseed" in step && (step as { reseed?: unknown }).reseed != null) {
          game.reseed((step as { reseed: string | number }).reseed);
        } else {
          const raw = JSON.parse(JSON.stringify(step)) as Record<string, unknown>;
          delete raw.value;
          delete raw.bot_value;
          game.apply(JSON.stringify(raw));
        }
      }
      ensureBenchWorkerPool(W);
      for (let guard = 0; guard < 40; guard++) {
        if (!game.botTurnStillActive(botSide)) break;
        const turnBody: BenchDecideBody = { ...body, actions, hash: game.hash() };
        await preparePoolForDecide(benchWorkers, W, turnBody, policy, seed.toString(), false);
        const api = makeBestofPool(benchWorkers, W, false);
        const t0 = performance.now();
        const action = await decidePlans({
          policy,
          seed: seed.toString(),
          game,
          side: game.acting(),
          pool: api,
        });
        const trace = lastPlansTrace();
        const searchMs = (trace?.serialMs ?? 0) + (trace?.worldsMs ?? 0);
        decisions.push({
          action,
          ms: performance.now() - t0,
          via: trace?.via ?? "",
          kept: null,
          counters: null,
          planValues: [],
          searchMs,
          serialMs: trace?.serialMs ?? 0,
          worldsMs: trace?.worldsMs ?? 0,
          lookMs: trace?.lookMs ?? 0,
          roundsMs: trace?.roundsMs ?? 0,
          endMs: trace?.endMs ?? 0,
          ahead: trace?.ahead ?? 0,
          aheadUsed: trace?.aheadUsed ?? 0,
        });
        game.apply(JSON.stringify(action));
        actions.push(action);
        seed += 1n;
      }
      const allocId = () => benchNextRequestId++;
      await Promise.all(
        Array.from({ length: W }, (_, i) => releaseWorker(benchWorkers, i, allocId())),
      );
      return { ms: performance.now() - tAll, decisions };
    } finally {
      game.free();
    }
  }
  resetBestofDriver();
  const game = createWasmGame(
    body.seed,
    body.deckA,
    body.deckB,
    body.first,
    body.boundaryDeaths,
  );
  const W = Math.max(1, cores);
  const actions: BenchDecideBody["actions"] = [...body.actions];
  let seed = BigInt(botSeed);
  const decisions: BenchTurnDecision[] = [];
  const tAll = performance.now();
  try {
    for (const step of actions) {
      if ("reseed" in step && (step as { reseed?: unknown }).reseed != null) {
        game.reseed((step as { reseed: string | number }).reseed);
      } else {
        const raw = JSON.parse(JSON.stringify(step)) as Record<string, unknown>;
        delete raw.value;
        delete raw.bot_value;
        game.apply(JSON.stringify(raw));
      }
    }
    ensureBenchWorkerPool(W);
    for (let guard = 0; guard < 40; guard++) {
      if (!game.botTurnStillActive(botSide)) break;
      const turnBody: BenchDecideBody = { ...body, actions, hash: game.hash() };
      await preparePoolForDecide(
        benchWorkers,
        W,
        turnBody,
        stripBestofKeysHeld(policy),
        seed.toString(),
        false,
      );
      const api = makeBestofPool(benchWorkers, W, false);
      const t0 = performance.now();
      const action = await decideBestof({
        menuPolicy: policy,
        searchFallbackPolicy: stripBestofKeysHeld(policy),
        phase: game.phase(),
        side: game.acting(),
        seed: seed.toString(),
        game,
        pool: api,
      });
      const trace = lastBestofTrace();
      const ms = performance.now() - t0;
      decisions.push({
        action,
        ms,
        via: trace?.via ?? "",
        kept: trace?.kept ?? null,
        counters: lastBestofCounters(),
        planValues: (trace?.plans ?? []).map((p) => ({
          plan: p.plan,
          value: p.value,
          complete: p.complete,
        })),
        // Max has no look/rounds; the whole decision is search.
        searchMs: ms,
        serialMs: ms,
        worldsMs: 0,
        lookMs: 0,
        roundsMs: 0,
        endMs: 0,
        ahead: 0,
        aheadUsed: 0,
      });
      game.apply(JSON.stringify(action));
      actions.push(action);
      seed += 1n;
    }
    const allocId = () => benchNextRequestId++;
    await Promise.all(
      Array.from({ length: W }, (_, i) => releaseWorker(benchWorkers, i, allocId())),
    );
    return { ms: performance.now() - tAll, decisions };
  } finally {
    game.free();
  }
}

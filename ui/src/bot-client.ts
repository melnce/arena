import { Game } from "../pkg/arena_wasm.js";
import type {
  DecideReply,
  DecideRequest,
  JobTarget,
  PoolJobReply,
  PrepareReply,
  PrepareRequest,
  WorkerOutbound,
} from "./bot-worker.ts";
import {
  bestofThinkingProgress,
  decideBestof,
  lastBestofTrace,
  resetBestofDriver,
  specBestof,
  stripBestofKeys,
  type BestofJobResult,
  type BestofPool,
} from "./bestof-driver.ts";

export { bestofThinkingProgress, lastBestofTrace, resetBestofDriver };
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
import type { EngineEvent, PlayerId } from "./types.ts";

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
};

let lastMeta: BotWorkerStepMeta = {};
let workers: Worker[] = [];
let benchWorkers: Worker[] = [];
let benchNextRequestId = 1;
let workerGeneration = 0;
let pendingId: number | null = null;
let nextRequestId = 1;
let permanentError: string | null = null;
let consecutiveWorkerDecisionFailures = 0;
let failOnceArmed = false;
let thinking = false;
let poolBusy = 0;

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
    return await fn();
  } finally {
    release();
  }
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
  return Math.max(1, Math.min(8, hw - 1));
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

function spawnWorkerAt(index: number): Worker {
  const w = new Worker(new URL("./bot-worker.ts", import.meta.url), { type: "module" });
  workers[index] = w;
  return w;
}

function spawnBenchWorkerAt(index: number): Worker {
  const w = new Worker(new URL("./bot-worker.ts", import.meta.url), { type: "module" });
  benchWorkers[index] = w;
  return w;
}

function ensureBenchWorkerPool(coreCount: number): void {
  const want = coreCount;
  while (benchWorkers.length < want) {
    spawnBenchWorkerAt(benchWorkers.length);
  }
  for (let i = 0; i < want; i++) {
    if (!benchWorkers[i]) spawnBenchWorkerAt(i);
  }
}

function ensureWorkerPool(coreCount?: number): void {
  const want = coreCount ?? configuredBotCores();
  const hadWorkers = workers.some((w) => w != null);
  while (workers.length < want) {
    spawnWorkerAt(workers.length);
  }
  for (let i = 0; i < want; i++) {
    if (!workers[i]) spawnWorkerAt(i);
  }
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
  for (const w of benchWorkers) {
    w?.terminate();
  }
  resetPoolSlotReadies(benchWorkers);
  benchWorkers = [];
  workers = [];
  workerGeneration += 1;
  pendingId = null;
  thinking = false;
  poolBusy = 0;
  notifyThinkingChange();
}

export function policyUsesWorker(policy: string): boolean {
  return policy === "h0" || policy.startsWith("h0:");
}

export function shouldUseBotWorker(s: Session): boolean {
  if (!botWorkerEnabled()) return false;
  if (s.game.phase() === "mulligan") return false;
  const policy = botPolicyFor(s, s.game.acting() as PlayerId);
  return policyUsesWorker(policy);
}

function postAndWait<T extends WorkerOutbound>(
  worker: Worker,
  msg: object,
  expectId: number,
  match: (data: WorkerOutbound) => T | null,
): Promise<T> {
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
    skip: target?.skip,
    policy: target?.policy,
    botSeed: target?.botSeed,
  };
}

async function drivePreparedH0Job(
  pool: Worker[],
  W: number,
  allocId: () => number,
  target?: JobTarget,
): Promise<BestofJobResult> {
  const t0 = performance.now();
  const fields = targetFields(target);
  const startMsgId = allocId();
  let pendingKillRoll: Promise<PoolJobReply> | null = null;
  let start = await poolJob(
    pool,
    0,
    startMsgId,
    { type: "h0JobStart", id: startMsgId, ...fields },
    (data) => {
      if (data.type === "step" || data.type === "decided" || data.type === "error") return data;
      return null;
    },
  );

  while (start.type === "step") {
    const step = JSON.parse(start.stepJson) as {
      step: string;
      roll?: boolean;
      budgets?: number[];
    };
    if (step.step === "kill") {
      const detMsgId = allocId();
      const detP = poolJob(pool, 0, detMsgId, { type: "h0KillDet", id: detMsgId, ...fields }, (data) => {
        if (data.type === "outcome" || data.type === "error") return data;
        return null;
      });
      let rollOutcome: string | null = null;
      let rollP: Promise<PoolJobReply> | null = null;
      if (step.roll && W > 1) {
        const rollMsgId = allocId();
        rollP = poolJob(pool, 1, rollMsgId, { type: "h0KillRoll", id: rollMsgId, ...fields }, (data) => {
          if (data.type === "outcome" || data.type === "error") return data;
          return null;
        });
        pendingKillRoll = rollP;
        rollP.then((roll) => {
          if (roll.type === "outcome") rollOutcome = roll.outcomeJson;
        });
      }
      const det = await detP;
      if (det.type !== "outcome") throw new Error("kill det failed");
      const feedDetId = allocId();
      start = await poolJob(
        pool,
        0,
        feedDetId,
        { type: "h0JobKillDet", id: feedDetId, outcome: det.outcomeJson, ...fields },
        (data) => {
          if (data.type === "step" || data.type === "decided" || data.type === "error") return data;
          return null;
        },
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
              0,
              rollMsgId,
              { type: "h0KillRoll", id: rollMsgId, ...fields },
              (data) => {
                if (data.type === "outcome" || data.type === "error") return data;
                return null;
              },
            );
            if (roll.type !== "outcome") throw new Error("kill roll failed");
            rollOutcome = roll.outcomeJson;
          }
        }
        const feedRollId = allocId();
        start = await poolJob(
          pool,
          0,
          feedRollId,
          { type: "h0JobKillRoll", id: feedRollId, outcome: rollOutcome, ...fields },
          (data) => {
            if (data.type === "step" || data.type === "decided" || data.type === "error") return data;
            return null;
          },
        );
      }
      continue;
    }
    if (step.step === "await_roll") {
      const rollMsgId = allocId();
      const roll = await poolJob(
        pool,
        0,
        rollMsgId,
        { type: "h0KillRoll", id: rollMsgId, ...fields },
        (data) => {
          if (data.type === "outcome" || data.type === "error") return data;
          return null;
        },
      );
      if (roll.type !== "outcome") throw new Error("await_roll failed");
      const feedRollId = allocId();
      start = await poolJob(
        pool,
        0,
        feedRollId,
        { type: "h0JobKillRoll", id: feedRollId, outcome: roll.outcomeJson, ...fields },
        (data) => {
          if (data.type === "step" || data.type === "decided" || data.type === "error") return data;
          return null;
        },
      );
      continue;
    }
    if (step.step === "worlds" && step.budgets) {
      const budgets = step.budgets;
      const k = budgets.length;
      const outcomes: unknown[] = new Array(k);
      let nextR = 0;
      await Promise.all(
        Array.from({ length: W }, async (_, wi) => {
          while (true) {
            const r = nextR++;
            if (r >= k) break;
            const msgId = allocId();
            const out = await poolJob(
              pool,
              wi,
              msgId,
              { type: "h0JobWorld", id: msgId, r, budget: budgets[r]!, ...fields },
              (data) => {
                if (data.type === "outcome" || data.type === "error") return data;
                return null;
              },
            );
            if (out.type !== "outcome") throw new Error("world failed");
            outcomes[r] = JSON.parse(out.outcomeJson);
          }
        }),
      );
      for (let r = 0; r < k; r++) {
        if (outcomes[r] == null) throw new Error(`missing world ${r}`);
      }
      const finishId = allocId();
      start = await poolJob(
        pool,
        0,
        finishId,
        { type: "h0JobFinish", id: finishId, outcomes: JSON.stringify(outcomes), ...fields },
        (data) => {
          if (data.type === "decided" || data.type === "error") return data;
          return null;
        },
      );
      continue;
    }
    throw new Error(`unexpected job step ${start.stepJson}`);
  }

  if (start.type !== "decided") throw new Error("pool decide failed");
  // Kill-roll on worker 1 may still be in flight after a det take. The
  // per-worker slot holds until it finishes; do not await it here or a
  // lethal would pay tkroll latency.
  void pendingKillRoll;
  return {
    action: start.action,
    engineAction: start.engineAction,
    ms: performance.now() - t0,
  };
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
    data.type === "planViewKey" ||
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
    async enterPlan(spec, planSeed) {
      await Promise.all(
        Array.from({ length: W }, (_, i) => {
          const id = allocId();
          return poolJob(pool, i, id, { type: "enterPlan", id, spec, planSeed }, planReplyOk);
        }),
      );
    },
    async applyPlanAction(actionJson) {
      await Promise.all(
        Array.from({ length: W }, (_, i) => {
          const id = allocId();
          return poolJob(pool, i, id, { type: "applyPlanAction", id, actionJson }, planReplyOk);
        }),
      );
    },
    async planContinues(actions) {
      const id = allocId();
      const reply = await poolJob(
        pool,
        0,
        id,
        { type: "planContinues", id, actions },
        planReplyOk,
      );
      if (reply.type !== "planContinues") throw new Error("planContinues failed");
      return reply.continues;
    },
    async planJudge(spec, planSeed) {
      const id = allocId();
      const reply = await poolJob(
        pool,
        0,
        id,
        { type: "planJudge", id, spec, planSeed },
        planReplyOk,
      );
      if (reply.type !== "planJudge") throw new Error("planJudge failed");
      return reply.value;
    },
    async planViewKey() {
      const id = allocId();
      const reply = await poolJob(pool, 0, id, { type: "planViewKey", id }, planReplyOk);
      if (reply.type !== "planViewKey") throw new Error("planViewKey failed");
      return reply.viewKey;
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
  if (W <= 1 && specBestof(policy) <= 1) {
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
          specBestof(policy) > 1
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
  const searchFallback = __SERVED_STRONG__;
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
  return stripBestofKeys(spec);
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

  ensureWorkerPool();
  pendingId = nextRequestId++;
  thinking = true;
  notifyThinkingChange();

  const sentHash = s.game.hash();
  const sentActions = s.actions.length;
  const sentBotSeq = s.botSeq;

  const dropStale = (): boolean => {
    if (opts?.isCurrent && !opts.isCurrent()) {
      lastMeta = { stale: true };
      return true;
    }
    try {
      if (
        s.game.hash() !== sentHash ||
        s.actions.length !== sentActions ||
        s.botSeq !== sentBotSeq
      ) {
        lastMeta = { stale: true };
        return true;
      }
    } catch {
      lastMeta = { stale: true };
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
      pendingId = null;
      thinking = false;
      notifyThinkingChange();
      if (pollTimer != null) window.clearInterval(pollTimer);
      resolve(events);
    };

    const onStale = () => {
      if (!poolSkipStaleTerminate()) terminateBotWorker();
      finish([]);
    };

    pollTimer = window.setInterval(() => {
      if (dropStale()) onStale();
    }, 200);

    void (async () => {
      try {
        const decided =
          specBestof(menu) > 1
            ? await decideBestofWithRetry(s, body, menu, seed.toString())
            : await decideInWorker(body, policy, seed.toString(), spinMs);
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
  if (specBestof(policy) > 1) {
    resetBestofDriver();
    const game = new Game(body.seed, body.deckA, body.deckB, body.first);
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

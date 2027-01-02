/// <reference lib="webworker" />
import init, { Game, mixSeed, planJudgeReduce, version } from "../pkg/arena_wasm.js";
import type { LogStep, NeutralAction } from "./types.ts";
import { isReseedStep } from "./types.ts";
import { stripPlanFollowKeys } from "./policy-labels.ts";
import { createWasmGame } from "./wasm-game.ts";

/** The first message: the engine of the page. */
export type EngineMessage = { type: "engine"; engine: WebAssembly.Module };

export type DecideRequest = {
  type: "decide";
  id: number;
  seed: string;
  deckA: string;
  deckB: string;
  first: string;
  actions: LogStep[];
  policy: string;
  botSeed: string;
  hash: string;
  fail?: boolean;
  /** Test-only: busy-spin in the worker before `botAction` (`?botworkerspin=`). */
  spinMs?: number;
  /** E47 recording switch. */
  boundaryDeaths?: string;
};

export type DecideReply =
  | {
      type: "decided";
      id: number;
      action: NeutralAction;
      engineAction?: unknown;
      ms: number;
    }
  | { type: "error"; id: number; message: string };

export type PrepareRequest = {
  type: "prepare";
  id: number;
  seed: string;
  deckA: string;
  deckB: string;
  first: string;
  actions: LogStep[];
  hash: string;
  policy: string;
  botSeed: string;
  /** Test sabotage: wrong seed on world workers. */
  worldSeedBump?: number;
  /** E47 recording switch. */
  boundaryDeaths?: string;
};

export type JobWhich = "live" | "plan";

export type JobTarget = {
  which?: JobWhich;
  /** Concurrent `bestof` plan index (0 = today's single slot). */
  planSlot?: number;
  skip?: number;
  policy?: string;
  botSeed?: string;
  carriedPlan?: string;
};

export type PoolJobRequest =
  | ({ type: "h0JobStart"; id: number } & JobTarget)
  | ({ type: "h0KillDet"; id: number } & JobTarget)
  | ({ type: "h0KillRoll"; id: number } & JobTarget)
  | ({ type: "h0JobKillDet"; id: number; outcome: string } & JobTarget)
  | ({ type: "h0JobKillRoll"; id: number; outcome: string } & JobTarget)
  | ({
      type: "h0JobWorld";
      id: number;
      r: number;
      budget: number;
    } & JobTarget)
  | ({ type: "h0JobFinish"; id: number; outcomes: string } & JobTarget)
  | ({ type: "h0JobProvideTasks"; id: number; values: string; abort?: boolean } & JobTarget)
  | ({
      type: "plansLookWorld";
      id: number;
      planJson: string;
      planSeed: string;
      world: number;
    } & JobTarget)
  | ({
      type: "roundsLookWorld";
      id: number;
      planJson: string;
      planSeed: string;
      world: number;
    } & JobTarget)
  | { type: "enterPlan"; id: number; spec: string; planSeed: string; planSlot?: number }
  | { type: "copyPlanFromLive"; id: number; planSlot?: number }
  | { type: "planHash"; id: number; planSlot?: number }
  | { type: "applyPlanAction"; id: number; actionJson: string; planSlot?: number }
  | { type: "clearPlan"; id: number; planSlot?: number }
  | { type: "planContinues"; id: number; actions: number; planSlot?: number }
  | { type: "planJudge"; id: number; spec: string; planSeed: string; planSlot?: number }
  | { type: "planJudgeTerminal"; id: number; spec: string; planSlot?: number }
  | {
      type: "planJudgeWorld";
      id: number;
      spec: string;
      planSeed: string;
      world: number;
      planSlot?: number;
    }
  | { type: "planJudgeReduce"; id: number; values: number[] }
  | { type: "planViewKey"; id: number; planSlot?: number }
  | { type: "release"; id: number };

/** A match that bots play from its first card on. */
export type DealtMatch = {
  seed: string;
  deckA: string;
  deckB: string;
  first: string;
  /** What one of the two sends back of its opening hand. Nothing said, the bot decides that as well. */
  swap?: { player: string; swap: boolean[] };
};

/**
 * A bot plays the turn of whoever is to move, in a match of its own beside the position that is held. One turn a message:
 * a whole match takes seconds, and something else may have to come first.
 */
export type PlayTurnRequest = {
  type: "playTurn";
  id: number;
  /** A new match begins with this. Without it the last one goes on. */
  match?: DealtMatch;
  /** For both sides. */
  policy: string;
  /** Of the whole match. */
  botSeed: string;
};

export type PlayTurnReply =
  | { type: "turnPlayed"; id: number; over: boolean; winner: string | null }
  | { type: "error"; id: number; message: string };

export type PrepareReply =
  | { type: "prepared"; id: number }
  | { type: "error"; id: number; message: string };

export type PoolJobReply =
  | { type: "step"; id: number; stepJson: string }
  | { type: "outcome"; id: number; outcomeJson: string }
  | {
      type: "decided";
      id: number;
      action: NeutralAction;
      engineAction?: unknown;
      rest?: unknown[];
      value?: number | null;
      ms: number;
    }
  | { type: "planOk"; id: number }
  | { type: "planContinues"; id: number; continues: boolean }
  | { type: "planJudge"; id: number; value: number }
  | { type: "planJudgeTerminal"; id: number; value: number | null }
  | { type: "planJudgeWorld"; id: number; value: number }
  | { type: "planViewKey"; id: number; viewKey: string }
  | { type: "planHash"; id: number; hash: string }
  | { type: "released"; id: number }
  | { type: "error"; id: number; message: string };

export type BenchPosition = {
  i: number;
  deckAId: string;
  deckBId: string;
  deckA: string;
  deckB: string;
  seed: number;
  targetTurn: number;
};

export type BenchRequest = {
  type: "bench";
  id: number;
  spec: string;
  drivePolicy: string;
  positions: BenchPosition[];
};

export type BenchLine = {
  i: number;
  deckA: string;
  deckB: string;
  turn: number | "ended";
  ms: number | null;
  actionJson: string | "ended";
};

export type BenchReply =
  | { type: "bench-progress"; id: number; current: number; total: number }
  | { type: "bench-done"; id: number; lines: BenchLine[]; version: string }
  | { type: "bench-error"; id: number; message: string };

export type WorkerInbound =
  | EngineMessage
  | DecideRequest
  | PrepareRequest
  | PoolJobRequest
  | PlayTurnRequest
  | BenchRequest;

export type WorkerOutbound =
  | DecideReply
  | PrepareReply
  | PoolJobReply
  | PlayTurnReply
  | BenchReply;

function cleanStep(step: LogStep): LogStep {
  if (isReseedStep(step)) return step;
  const raw = JSON.parse(JSON.stringify(step)) as Record<string, unknown>;
  delete raw.value;
  delete raw.bot_value;
  return raw as LogStep;
}

function replayActions(game: Game, actions: LogStep[]): void {
  for (const step of actions) {
    if (isReseedStep(step)) {
      game.reseed(step.reseed);
    } else {
      game.apply(JSON.stringify(cleanStep(step)));
    }
  }
}

let heldGame: Game | null = null;
let heldPolicy = "";
let heldBotSeed = "";
let heldWorldSeedBump = 0;

function releaseHeld(): void {
  if (heldGame) {
    heldGame.free();
    heldGame = null;
  }
  heldPolicy = "";
  heldBotSeed = "";
  heldWorldSeedBump = 0;
}

function worldSeed(): string {
  const base = BigInt(heldBotSeed);
  return (base + BigInt(heldWorldSeedBump)).toString();
}

function reachPosition(
  seed: number,
  deckA: string,
  deckB: string,
  targetTurn: number,
  drivePolicy: string,
): { game: Game; n: number; ended: boolean } {
  const game = new Game(String(seed), deckA, deckB, "a");
  let n = 0;
  for (let step = 0; step < 400; step++) {
    if (game.phase() === "terminal") {
      return { game, n, ended: true };
    }
    const turn = game.turn();
    if (turn >= targetTurn && game.phase() === "main") {
      const legal = JSON.parse(game.legal()) as unknown[];
      if (legal.length >= 3) {
        return { game, n, ended: false };
      }
    }
    const raw = game.botAction(drivePolicy, String(seed + n));
    game.apply(raw);
    n += 1;
  }
  return { game, n, ended: true };
}

function stripBestofKeys(spec: string): string {
  return stripPlanFollowKeys(spec);
}

function busySpin(ms: number): void {
  if (ms <= 0) return;
  const end = performance.now() + ms;
  let x = 1;
  while (performance.now() < end) {
    x = (x * 1.000001 + 0.1) % 1e9;
  }
}

function handleDecide(req: DecideRequest): DecideReply {
  if (req.fail) {
    return { type: "error", id: req.id, message: "forced worker failure (test)" };
  }
  const game = createWasmGame(req.seed, req.deckA, req.deckB, req.first, req.boundaryDeaths);
  try {
    replayActions(game, req.actions);
    const h = game.hash();
    if (h !== req.hash) {
      return { type: "error", id: req.id, message: `hash mismatch (expected ${req.hash}, got ${h})` };
    }
    busySpin(req.spinMs ?? 0);
    const t0 = performance.now();
    const raw = game.botAction(stripBestofKeys(req.policy), req.botSeed);
    const ms = performance.now() - t0;
    const action = JSON.parse(raw) as NeutralAction;
    return { type: "decided", id: req.id, action, ms };
  } catch (err) {
    const message = err instanceof Error ? err.message : String(err);
    return { type: "error", id: req.id, message };
  } finally {
    game.free();
  }
}

function handlePrepare(req: PrepareRequest): PrepareReply {
  releaseHeld();
  try {
    const game = createWasmGame(req.seed, req.deckA, req.deckB, req.first, req.boundaryDeaths);
    if (
      req.boundaryDeaths &&
      req.boundaryDeaths !== "rulebook" &&
      game.boundaryDeaths() !== req.boundaryDeaths
    ) {
      game.free();
      return {
        type: "error",
        id: req.id,
        message: `E47 worker Game.boundaryDeaths=${game.boundaryDeaths()} req=${req.boundaryDeaths}`,
      };
    }
    replayActions(game, req.actions);
    const h = game.hash();
    if (h !== req.hash) {
      game.free();
      return { type: "error", id: req.id, message: `hash mismatch (expected ${req.hash}, got ${h})` };
    }
    heldGame = game;
    heldPolicy = req.policy;
    heldBotSeed = req.botSeed;
    heldWorldSeedBump = req.worldSeedBump ?? 0;
    return { type: "prepared", id: req.id };
  } catch (err) {
    const message = err instanceof Error ? err.message : String(err);
    return { type: "error", id: req.id, message };
  }
}

function requireHeld(): Game {
  if (!heldGame) throw new Error("no prepared game");
  return heldGame;
}

function jobPolicy(req: JobTarget): string {
  return req.policy ?? heldPolicy;
}

function jobStartSeed(req: JobTarget): string {
  return req.botSeed ?? heldBotSeed;
}

function isPlanTarget(req: JobTarget): boolean {
  return req.which === "plan" || (typeof req.which === "string" && req.which.startsWith("plan:"));
}

function jobWorldSeed(req: JobTarget): string {
  if (req.botSeed) return req.botSeed;
  if (isPlanTarget(req)) return heldBotSeed;
  return worldSeed();
}

function jobWhich(req: JobTarget): string | undefined {
  if (!req.which || req.which === "live") return undefined;
  const slot = req.planSlot ?? 0;
  if (req.which === "plan") return slot > 0 ? `plan:${slot}` : "plan";
  return req.which;
}

function jobSkip(req: JobTarget): number | undefined {
  return req.skip && req.skip > 0 ? req.skip : undefined;
}

function decidedFromStep(
  id: number,
  stepJson: string,
  ms: number,
  where: string,
): PoolJobReply {
  const step = JSON.parse(stepJson) as {
    step: string;
    action?: NeutralAction;
    engine_action?: unknown;
    rest?: unknown[];
    value?: number | null;
  };
  if (step.step === "done") {
    if (!step.action) {
      return { type: "error", id, message: `${where} done without action: ${stepJson}` };
    }
    return {
      type: "decided",
      id,
      action: step.action,
      engineAction: step.engine_action,
      rest: step.rest,
      value: step.value,
      ms,
    };
  }
  return { type: "step", id, stepJson };
}

function handlePoolJob(req: PoolJobRequest): PoolJobReply {
  try {
    if (req.type === "release") {
      releaseHeld();
      return { type: "released", id: req.id };
    }
    const game = requireHeld();
    if (req.type === "enterPlan") {
      game.enterPlan(req.spec, req.planSeed, req.planSlot);
      return { type: "planOk", id: req.id };
    }
    if (req.type === "copyPlanFromLive") {
      game.copyPlanFromLive(req.planSlot);
      return { type: "planOk", id: req.id };
    }
    if (req.type === "planHash") {
      return { type: "planHash", id: req.id, hash: game.planHash(req.planSlot) };
    }
    if (req.type === "applyPlanAction") {
      game.applyPlanEngineAction(req.actionJson, req.planSlot);
      return { type: "planOk", id: req.id };
    }
    if (req.type === "clearPlan") {
      game.clearPlan(req.planSlot);
      return { type: "planOk", id: req.id };
    }
    if (req.type === "planContinues") {
      return {
        type: "planContinues",
        id: req.id,
        continues: game.planRolloutContinues(req.actions, req.planSlot),
      };
    }
    if (req.type === "planJudge") {
      return {
        type: "planJudge",
        id: req.id,
        value: game.planJudge(req.spec, req.planSeed, req.planSlot),
      };
    }
    if (req.type === "planJudgeTerminal") {
      const raw = game.planJudgeTerminal(req.spec, req.planSlot);
      const value = raw == null ? null : Number(raw);
      return { type: "planJudgeTerminal", id: req.id, value };
    }
    if (req.type === "planJudgeWorld") {
      return {
        type: "planJudgeWorld",
        id: req.id,
        value: game.planJudgeWorld(req.spec, req.planSeed, req.world, req.planSlot),
      };
    }
    if (req.type === "planJudgeReduce") {
      return {
        type: "planJudge",
        id: req.id,
        value: planJudgeReduce(Float32Array.from(req.values)),
      };
    }
    if (req.type === "planViewKey") {
      const which = req.planSlot && req.planSlot > 0 ? `plan:${req.planSlot}` : "plan";
      return { type: "planViewKey", id: req.id, viewKey: game.viewKey(which) };
    }
    if (req.type === "h0JobStart") {
      const t0 = performance.now();
      const stepJson = game.h0JobStart(
        jobPolicy(req),
        jobStartSeed(req),
        jobWhich(req),
        jobSkip(req),
        req.carriedPlan,
      );
      return decidedFromStep(req.id, stepJson, performance.now() - t0, "h0JobStart");
    }
    if (req.type === "h0KillDet") {
      const outcomeJson = game.h0KillDet(jobPolicy(req), jobStartSeed(req), jobWhich(req), jobSkip(req));
      return { type: "outcome", id: req.id, outcomeJson };
    }
    if (req.type === "h0KillRoll") {
      const outcomeJson = game.h0KillRoll(jobPolicy(req), jobStartSeed(req), jobWhich(req), jobSkip(req));
      return { type: "outcome", id: req.id, outcomeJson };
    }
    if (req.type === "h0JobKillDet") {
      const t0 = performance.now();
      const stepJson = game.h0JobKillDet(req.outcome, jobWhich(req));
      return decidedFromStep(req.id, stepJson, performance.now() - t0, "h0JobKillDet");
    }
    if (req.type === "h0JobKillRoll") {
      const t0 = performance.now();
      const stepJson = game.h0JobKillRoll(req.outcome, jobWhich(req));
      return decidedFromStep(req.id, stepJson, performance.now() - t0, "h0JobKillRoll");
    }
    if (req.type === "h0JobWorld") {
      const outcomeJson = game.h0JobWorld(
        jobPolicy(req),
        jobWorldSeed(req),
        req.r,
        req.budget,
        jobWhich(req),
        jobSkip(req),
      );
      return { type: "outcome", id: req.id, outcomeJson };
    }
    if (req.type === "h0JobFinish") {
      const t0 = performance.now();
      const stepJson = game.h0JobFinish(req.outcomes, jobWhich(req));
      return decidedFromStep(req.id, stepJson, performance.now() - t0, "h0JobFinish");
    }
    if (req.type === "h0JobProvideTasks") {
      const t0 = performance.now();
      const stepJson = game.h0JobProvideTasks(req.values, req.abort ?? false, jobWhich(req));
      return decidedFromStep(req.id, stepJson, performance.now() - t0, "h0JobProvideTasks");
    }
    if (req.type === "plansLookWorld" || req.type === "roundsLookWorld") {
      const value =
        req.type === "roundsLookWorld"
          ? game.roundsLookWorld(
              jobPolicy(req),
              req.planJson,
              req.planSeed,
              req.world,
              jobWhich(req),
            )
          : game.plansLookWorld(
              jobPolicy(req),
              req.planJson,
              req.planSeed,
              req.world,
              jobWhich(req),
            );
      return { type: "planJudgeWorld", id: req.id, value };
    }
    return { type: "error", id: (req as { id: number }).id, message: "unknown pool job" };
  } catch (err) {
    const message = err instanceof Error ? err.message : String(err);
    return { type: "error", id: req.id, message };
  }
}

/** The match that bots play here, and how many moves they have made. */
let between: { game: Game; swap: DealtMatch["swap"]; botSeed: string; moves: number } | null = null;

/** Nobody has ever needed so many. */
const MOST_MOVES = 900;

function handlePlayTurn({ id, match, policy, botSeed }: PlayTurnRequest): PlayTurnReply {
  try {
    if (match) {
      between?.game.free();
      between = null;
      between = { game: createWasmGame(match.seed, match.deckA, match.deckB, match.first), swap: match.swap, botSeed, moves: 0 };
    }
    if (between?.botSeed !== botSeed) throw new Error("no such match to play on");
    const { game, swap } = between;
    const mover = game.acting();
    const going = () => game.phase() !== "terminal" && between!.moves < MOST_MOVES;
    while (going() && game.acting() === mover) {
      const known = game.phase() === "mulligan" && swap?.player === mover;
      game.apply(known ? JSON.stringify({ mulligan: swap }) : game.botAction(policy, mixSeed(botSeed, String(between.moves))));
      between.moves += 1;
    }
    const over = !going();
    const winner = game.winner() ?? null;
    if (over) {
      game.free();
      between = null;
    }
    return { type: "turnPlayed", id, over, winner };
  } catch (err) {
    return { type: "error", id, message: err instanceof Error ? err.message : String(err) };
  }
}

function handleBench(req: BenchRequest): BenchReply {
  const lines: BenchLine[] = [];
  const total = req.positions.length;
  for (let idx = 0; idx < total; idx++) {
    const pos = req.positions[idx];
    self.postMessage({ type: "bench-progress", id: req.id, current: idx + 1, total });
    const { game, n, ended } = reachPosition(
      pos.seed,
      pos.deckA,
      pos.deckB,
      pos.targetTurn,
      req.drivePolicy,
    );
    try {
      if (ended || game.phase() === "terminal") {
        lines.push({
          i: pos.i,
          deckA: pos.deckAId,
          deckB: pos.deckBId,
          turn: "ended",
          ms: null,
          actionJson: "ended",
        });
      } else {
        const t0 = performance.now();
        const raw = game.botAction(stripBestofKeys(req.spec), String(pos.seed + n));
        const ms = performance.now() - t0;
        lines.push({
          i: pos.i,
          deckA: pos.deckAId,
          deckB: pos.deckBId,
          turn: game.turn(),
          ms,
          actionJson: raw,
        });
      }
    } catch (err) {
      const message = err instanceof Error ? err.message : String(err);
      return { type: "bench-error", id: req.id, message };
    } finally {
      game.free();
    }
  }
  return { type: "bench-done", id: req.id, lines, version: version() };
}

let inboundChain: Promise<void> = Promise.resolve();

self.onmessage = (ev: MessageEvent<WorkerInbound>) => {
  const msg = ev.data;
  inboundChain = inboundChain
    .then(async () => {
      if (msg.type === "engine") {
        await init({ module_or_path: msg.engine });
      } else if (msg.type === "decide") {
        self.postMessage(handleDecide(msg));
      } else if (msg.type === "prepare") {
        self.postMessage(handlePrepare(msg));
      } else if (
        msg.type === "h0JobStart" ||
        msg.type === "h0KillDet" ||
        msg.type === "h0KillRoll" ||
        msg.type === "h0JobKillDet" ||
        msg.type === "h0JobKillRoll" ||
        msg.type === "h0JobWorld" ||
        msg.type === "h0JobFinish" ||
        msg.type === "h0JobProvideTasks" ||
        msg.type === "plansLookWorld" ||
        msg.type === "roundsLookWorld" ||
        msg.type === "enterPlan" ||
        msg.type === "copyPlanFromLive" ||
        msg.type === "planHash" ||
        msg.type === "applyPlanAction" ||
        msg.type === "clearPlan" ||
        msg.type === "planContinues" ||
        msg.type === "planJudge" ||
        msg.type === "planJudgeTerminal" ||
        msg.type === "planJudgeWorld" ||
        msg.type === "planJudgeReduce" ||
        msg.type === "planViewKey" ||
        msg.type === "release"
      ) {
        self.postMessage(handlePoolJob(msg));
      } else if (msg.type === "playTurn") {
        self.postMessage(handlePlayTurn(msg));
      } else if (msg.type === "bench") {
        self.postMessage(handleBench(msg));
      }
    })
    .catch((err) => {
      const id = "id" in msg ? msg.id : 0;
      const message = err instanceof Error ? err.message : String(err);
      self.postMessage({ type: "error", id, message } satisfies WorkerOutbound);
    });
};

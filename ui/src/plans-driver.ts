/** Browser whole-turn `plans` driver. Follow state lives in wasm `PlansHost`. */

import { PlansHost, type Game } from "../pkg/arena_wasm.js";
import type { NeutralAction } from "./types.ts";
import type { BestofJobResult, BestofPool } from "./bestof-driver.ts";

/** Even stages ≥ 2 are continuation rounds (2, 4, 6, …). Look is 0, 3, 5, … */
export function isRoundsLookStage(stage: number | undefined): boolean {
  return stage != null && stage >= 2 && stage % 2 === 0;
}

/** End-of-game stage after the last race (`END_STAGE = 100`). */
export function isEndLookStage(stage: number | undefined): boolean {
  return stage === 100;
}

export function specPlans(spec: string): number {
  if (spec !== "h0" && !spec.startsWith("h0:")) return 0;
  const m = /(?:^|,)plans=(\d+)/.exec(spec.startsWith("h0:") ? spec.slice(3) : "");
  return m ? Number(m[1]) : 0;
}

type HostOutcome =
  | { kind: "off" }
  | { kind: "follow"; index: number; action: NeutralAction; engine_action?: unknown }
  | { kind: "search"; carried?: unknown[] };

const hosts = new Map<string, PlansHost>();

export type PlansDecisionTrace = {
  via: "follow" | "search" | "off";
  action: NeutralAction;
  serialMs?: number;
  worldsMs?: number;
  lookMs?: number;
  roundsMs?: number;
  endMs?: number;
  ahead?: number;
  aheadUsed?: number;
};

let lastTrace: PlansDecisionTrace | null = null;

export function lastPlansTrace(): PlansDecisionTrace | null {
  return lastTrace;
}

export function resetPlansDriver(): void {
  for (const h of hosts.values()) {
    try {
      h.free();
    } catch {
      /* ignore */
    }
  }
  hosts.clear();
  lastTrace = null;
}

function hostFor(side: string, spec: string): PlansHost {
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
    h = PlansHost.fromSpec(spec);
    hosts.set(key, h);
  }
  return h;
}

/**
 * What follows a plan from one decision to the next, for whoever does not want to share it with the bots of a match.
 * To follow one it takes nothing but the plan: with its whole spec the bot's networks would be loaded, on this thread.
 */
export const planFollower = (spec: string): PlansHost =>
  PlansHost.fromSpec(specPlans(spec) > 0 ? "h0:alloc=world,plans=1" : "h0");

/** Whose plan it is: that of a side in the match, or of a `host` of the caller's own. */
type Planner = { side: string } | { host: PlansHost };

export type DecidePlansOpts = {
  policy: string;
  seed: string;
  game: Game;
  pool: Pick<BestofPool, "job">;
  /** Search the worker plan slot (review clone) instead of live heldGame. */
  planSlot?: number;
} & Planner;

function installRest(host: PlansHost, result: BestofJobResult): void {
  const restJson = JSON.stringify(result.rest ?? []);
  const judged =
    typeof result.value === "number" && Number.isFinite(result.value) ? result.value : undefined;
  host.install(restJson, judged);
}

/** One decision on the live wasm `Game` (main thread, no worker pool). */
export function drivePlansJobOnGame(
  game: Game,
  spec: string,
  seed: string,
  carriedPlan?: string,
  abort = false,
): BestofJobResult {
  let stepJson = game.h0JobStart(spec, seed, undefined, undefined, carriedPlan);
  for (let guard = 0; guard < 4096; guard++) {
    const step = JSON.parse(stepJson) as {
      step: string;
      roll?: boolean;
      budgets?: number[];
      action?: NeutralAction;
      engine_action?: unknown;
      rest?: unknown[];
      value?: number | null;
      plans?: unknown[][];
      plan_seed?: number | string;
      stage?: number;
      tasks?: Array<{ stage: number; plan: number; world: number }>;
    };
    if (step.step === "done") {
      if (!step.action) throw new Error("plans job done without action");
      return {
        action: step.action,
        engineAction: step.engine_action,
        rest: step.rest,
        value: step.value,
        ms: 0,
      };
    }
    if (step.step === "kill") {
      const det = game.h0KillDet(spec, seed);
      stepJson = game.h0JobKillDet(det);
      const after = JSON.parse(stepJson) as { step: string };
      if (after.step === "await_roll" && step.roll) {
        const roll = game.h0KillRoll(spec, seed);
        stepJson = game.h0JobKillRoll(roll);
      }
      continue;
    }
    if (step.step === "await_roll") {
      const roll = game.h0KillRoll(spec, seed);
      stepJson = game.h0JobKillRoll(roll);
      continue;
    }
    if (step.step === "worlds" && step.budgets) {
      const worlds = step.budgets.map((budget, r) =>
        JSON.parse(game.h0JobWorld(spec, seed, r, budget)) as unknown,
      );
      stepJson = game.h0JobFinish(JSON.stringify(worlds));
      continue;
    }
    if (step.step === "tasks" && step.tasks && step.plans) {
      const values = step.tasks.map((t) => {
        const planJson = JSON.stringify(step.plans![t.plan] ?? []);
        const seed = String(step.plan_seed ?? "0");
        if (isRoundsLookStage(t.stage ?? step.stage)) {
          return game.roundsLookWorld(spec, planJson, seed, t.world);
        }
        return game.plansLookWorld(spec, planJson, seed, t.world);
      });
      stepJson = game.h0JobProvideTasks(JSON.stringify(values), abort);
      continue;
    }
    throw new Error(`unexpected plans job step ${stepJson}`);
  }
  throw new Error("plans job did not finish");
}

export async function decidePlans(opts: DecidePlansOpts): Promise<NeutralAction> {
  const host = "host" in opts ? opts.host : hostFor(opts.side, opts.policy);
  const outcome = JSON.parse(host.beginDecision(opts.game)) as HostOutcome;
  if (outcome.kind === "follow") {
    lastTrace = { via: "follow", action: outcome.action };
    return outcome.action;
  }
  const planTarget =
    opts.planSlot != null
      ? { which: "plan" as const, planSlot: opts.planSlot }
      : {};
  if (outcome.kind === "off") {
    const r = await opts.pool.job({ policy: opts.policy, botSeed: opts.seed, ...planTarget });
    lastTrace = {
      via: "off",
      action: r.action,
      serialMs: r.serialMs,
      worldsMs: r.worldsMs,
      lookMs: r.lookMs,
      roundsMs: r.roundsMs,
      endMs: r.endMs,
      ahead: r.ahead,
      aheadUsed: r.aheadUsed,
    };
    return r.action;
  }
  const carried =
    outcome.carried && outcome.carried.length > 0 ? JSON.stringify(outcome.carried) : undefined;
  const r = await opts.pool.job({
    policy: opts.policy,
    botSeed: opts.seed,
    carriedPlan: carried,
    ...planTarget,
  });
  installRest(host, r);
  lastTrace = {
    via: "search",
    action: r.action,
    serialMs: r.serialMs,
    worldsMs: r.worldsMs,
    lookMs: r.lookMs,
    roundsMs: r.roundsMs,
    endMs: r.endMs,
    ahead: r.ahead,
    aheadUsed: r.aheadUsed,
  };
  return r.action;
}

export function decidePlansOnGame(game: Game, spec: string, seed: string, side: string): NeutralAction {
  const host = hostFor(side, spec);
  const outcome = JSON.parse(host.beginDecision(game)) as HostOutcome;
  if (outcome.kind === "follow") {
    lastTrace = { via: "follow", action: outcome.action };
    return outcome.action;
  }
  const carried =
    outcome.kind === "search" && outcome.carried && outcome.carried.length > 0
      ? JSON.stringify(outcome.carried)
      : undefined;
  const r = drivePlansJobOnGame(game, spec, seed, carried);
  installRest(host, r);
  lastTrace = { via: outcome.kind === "off" ? "off" : "search", action: r.action };
  return r.action;
}

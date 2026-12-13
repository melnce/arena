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
  skip?: number;
  policy?: string;
  botSeed?: string;
};

export type BestofJobResult = {
  action: NeutralAction;
  engineAction?: unknown;
  ms: number;
};

export type BestofPool = {
  cores: number;
  job(target: BestofJobTarget): Promise<BestofJobResult>;
  enterPlan(spec: string, planSeed: string): Promise<void>;
  applyPlanAction(actionJson: string): Promise<void>;
  planContinues(actions: number): Promise<boolean>;
  planJudge(spec: string, planSeed: string): Promise<number>;
  planViewKey(): Promise<string>;
};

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

async function buildCandidates(
  pool: BestofPool,
  spec: string,
  planSeed: string,
  n: number,
  stopAfterInFlight: () => boolean,
): Promise<BestofPlanTrace[]> {
  const rspec = rolloutSpec(spec);
  const cands: BestofPlanTrace[] = [];
  for (let i = 0; i < n; i++) {
    if (stopAfterInFlight() && cands.length > 0) break;
    if (stopAfterInFlight() && i > 0) break;
    thinking = { plan: i + 1, n };
    await pool.enterPlan(spec, planSeed);
    const steps: Array<{ view_key: string; action: unknown }> = [];
    let actions = 0;
    let complete = true;
    while (await pool.planContinues(actions)) {
      if (stopAfterInFlight() && actions > 0) {
        complete = false;
        break;
      }
      const viewKey = await pool.planViewKey();
      const botSeed = rolloutDecisionSeed(planSeed, i, actions);
      const decided = await pool.job({
        which: "plan",
        policy: rspec,
        botSeed,
        skip: 0,
      });
      if (!decided.engineAction) {
        throw new Error("plan job returned no engineAction");
      }
      steps.push({ view_key: viewKey, action: decided.engineAction });
      await pool.applyPlanAction(JSON.stringify(decided.engineAction));
      actions += 1;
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
    const value = await pool.planJudge(spec, planSeed);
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
  try {
    let outcome = parseOutcome(host.beginDecision(opts.game, opts.seed));
    for (let guard = 0; guard < 8; guard++) {
      if (outcome.kind === "follow") {
        lastTrace = { via: "follow", action: outcome.action, plans: [], kept: outcome.index ?? null };
        return outcome.action;
      }
      if (outcome.kind === "need_plan") {
        if (!canPlan) {
          host.closePlanning();
          const action = await searchLive(opts.pool, opts.searchFallbackPolicy, opts.seed, 0);
          lastTrace = { via: "closed_search", action, plans: [], kept: null };
          return action;
        }
        const n = host.bestof();
        const cands = await buildCandidates(opts.pool, spec, outcome.plan_seed, n, () =>
          !allowNewPlan(opts.menuPolicy, opts.phase),
        );
        const complete = cands.filter((c) => c.complete && Number.isFinite(c.value));
        if (complete.length === 0) {
          host.closePlanning();
          const action = await searchLive(opts.pool, opts.searchFallbackPolicy, opts.seed, 0);
          lastTrace = { via: "empty_plan_search", action, plans: cands, kept: null };
          return action;
        }
        host.install(
          JSON.stringify(complete.map((c) => ({ steps: c.steps, value: c.value }))),
        );
        outcome = parseOutcome(host.resume(opts.game));
        if (outcome.kind === "follow") {
          const kept = keptPlanIndex(cands, outcome.action);
          lastTrace = { via: "need_plan", action: outcome.action, plans: cands, kept };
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
        const action = await searchLive(opts.pool, searchSpec, opts.seed, skip);
        if (!lastTrace) lastTrace = { via: "search", action, plans: [], kept: null };
        else lastTrace = { ...lastTrace, via: "search", action };
        return action;
      }
    }
    throw new Error("bestof driver loop exceeded");
  } finally {
    thinking = null;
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

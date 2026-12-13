#!/usr/bin/env node
/** Run ui/src/bestof-driver.ts logic against a wasm-pack nodejs build.
 *
 * Usage:
 *   node tools/research/owner_games_bestof/wasm_driver.mjs <mismatch-gN.json>
 *   node tools/research/owner_games_bestof/wasm_driver.mjs --capture <file> --ply N
 *
 * Expects wasm-pack nodejs output at wasm/pkg-node (or WASM_PKG).
 */
import { createRequire } from "node:module";
import { readFileSync } from "node:fs";
import { dirname, resolve } from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";

const here = dirname(fileURLToPath(import.meta.url));
const repo = resolve(here, "../../..");
const pkgDir = process.env.WASM_PKG || resolve(repo, "wasm/pkg-node");

const wasm = await import(pathToFileURL(resolve(pkgDir, "arena_wasm.js")).href);
const {
  Game,
  BestofHost,
  rolloutDecisionSeed,
  rolloutSpec,
  stripBestofKeys,
} = wasm;

function specBestof(spec) {
  if (spec !== "h0" && !spec.startsWith("h0:")) return 1;
  const m = /(?:^|,)bestof=(\d+)/.exec(spec.startsWith("h0:") ? spec.slice(3) : "");
  return m ? Number(m[1]) : 1;
}

function parseOutcome(raw) {
  const o = JSON.parse(raw);
  if (o.kind !== "follow" && o.kind !== "need_plan" && o.kind !== "search") {
    throw new Error(`unknown bestof outcome ${raw}`);
  }
  return o;
}

function stripAction(step) {
  if (step.reseed != null) return step;
  const out = { ...step };
  delete out.value;
  delete out.bot_value;
  return out;
}

function driveJob(game, policy, seed, which, skip) {
  const t0 = performance.now();
  const start = game.h0JobStart(policy, seed, which, skip || 0);
  let stepJson = start;
  let parsed = JSON.parse(stepJson);
  const feed = (next) => {
    stepJson = next;
    parsed = JSON.parse(stepJson);
  };
  while (parsed.step && parsed.step !== "done") {
    if (parsed.step === "kill") {
      const det = game.h0KillDet(policy, seed, which, skip || 0);
      const afterDet = game.h0JobKillDet(det, which);
      feed(afterDet);
      if (JSON.parse(stepJson).step === "await_roll") {
        const roll = game.h0KillRoll(policy, seed, which, skip || 0);
        feed(game.h0JobKillRoll(roll, which));
      }
      continue;
    }
    if (parsed.step === "await_roll") {
      const roll = game.h0KillRoll(policy, seed, which, skip || 0);
      feed(game.h0JobKillRoll(roll, which));
      continue;
    }
    if (parsed.step === "worlds") {
      const budgets = parsed.budgets || [];
      const outs = [];
      for (let r = 0; r < budgets.length; r++) {
        outs.push(JSON.parse(game.h0JobWorld(policy, seed, r, budgets[r], which, skip || 0)));
      }
      feed(game.h0JobFinish(JSON.stringify(outs), which));
      continue;
    }
    throw new Error(`unhandled job step ${stepJson}`);
  }
  if (parsed.step === "done" || parsed.action) {
    return {
      action: parsed.action,
      engineAction: parsed.engine_action,
      ms: performance.now() - t0,
    };
  }
  throw new Error(`job did not finish: ${stepJson}`);
}

function makePool(live) {
  return {
    cores: 1,
    async job(target) {
      const which = target.which || "live";
      const policy = target.policy;
      const seed = target.botSeed;
      const skip = target.skip || 0;
      return driveJob(live, policy, seed, which, skip);
    },
    async enterPlan(spec, planSeed) {
      live.enterPlan(spec, planSeed);
    },
    async applyPlanAction(actionJson) {
      live.applyPlanEngineAction(actionJson);
    },
    async planContinues(actions) {
      return live.planRolloutContinues(actions);
    },
    async planJudge(spec, planSeed) {
      return live.planJudge(spec, planSeed);
    },
    async planViewKey() {
      return live.viewKey("plan");
    },
  };
}

async function buildCandidates(pool, spec, planSeed, n) {
  const rspec = rolloutSpec(spec);
  const cands = [];
  for (let i = 0; i < n; i++) {
    console.error(`  plan ${i + 1}/${n} seed=${planSeed}`);
    await pool.enterPlan(spec, planSeed);
    const steps = [];
    let actions = 0;
    while (await pool.planContinues(actions)) {
      const viewKey = await pool.planViewKey();
      const botSeed = rolloutDecisionSeed(planSeed, i, actions);
      const decided = await pool.job({
        which: "plan",
        policy: rspec,
        botSeed,
        skip: 0,
      });
      if (!decided.engineAction) throw new Error("plan job returned no engineAction");
      steps.push({ view_key: viewKey, action: decided.engineAction });
      await pool.applyPlanAction(JSON.stringify(decided.engineAction));
      actions += 1;
      console.error(`    step ${actions} ${decided.ms.toFixed(0)}ms`);
    }
    const value = await pool.planJudge(spec, planSeed);
    console.error(`    judge ${value}`);
    cands.push({ steps, value });
  }
  return cands;
}

async function decideBestof({ menuPolicy, searchFallbackPolicy, phase, seed, game, pool }) {
  const spec = menuPolicy;
  const host = BestofHost.fromSpec(spec);
  const canPlan = phase !== "mulligan";
  try {
    let outcome = parseOutcome(host.beginDecision(game, seed));
    for (let guard = 0; guard < 8; guard++) {
      if (outcome.kind === "follow") return { via: "follow", action: outcome.action, counters: JSON.parse(host.counters()) };
      if (outcome.kind === "need_plan") {
        if (!canPlan) {
          host.closePlanning();
          const a = await searchLive(pool, searchFallbackPolicy, seed, 0);
          return { via: "mulligan_or_closed_search", action: a.action, counters: JSON.parse(host.counters()) };
        }
        const n = host.bestof();
        const cands = await buildCandidates(pool, spec, outcome.plan_seed, n);
        if (cands.length === 0) {
          host.closePlanning();
          const a = await searchLive(pool, searchFallbackPolicy, seed, 0);
          return { via: "empty_plan_search", action: a.action, counters: JSON.parse(host.counters()) };
        }
        host.install(JSON.stringify(cands));
        outcome = parseOutcome(host.resume(game));
        continue;
      }
      if (outcome.kind === "search") {
        const searchSpec = canPlan ? rolloutSpec(spec) : searchFallbackPolicy;
        const skip = canPlan ? outcome.rng_skips : 0;
        const a = await searchLive(pool, searchSpec, seed, skip);
        return { via: "search", action: a.action, skip, counters: JSON.parse(host.counters()) };
      }
    }
    throw new Error("bestof driver loop exceeded");
  } finally {
    host.free();
  }
}

async function searchLive(pool, policy, seed, skip) {
  return pool.job({ which: "live", policy, botSeed: seed, skip });
}

function replayTo(cap, ply) {
  const g = new Game(
    cap.seed.toString(),
    JSON.stringify(cap.deckA),
    JSON.stringify(cap.deckB),
    cap.first || "coin",
  );
  const actions = cap.actions || [];
  const n = ply == null ? actions.length : ply;
  for (let i = 0; i < n; i++) {
    const step = actions[i];
    if (step.reseed != null) {
      g.reseed(step.reseed);
      continue;
    }
    g.apply(JSON.stringify(stripAction(step)));
  }
  return g;
}

function parseArgs(argv) {
  const out = { file: null, ply: null, capture: null };
  for (let i = 0; i < argv.length; i++) {
    if (argv[i] === "--ply") out.ply = Number(argv[++i]);
    else if (argv[i] === "--capture") out.capture = argv[++i];
    else if (!argv[i].startsWith("-") && !out.file) out.file = argv[i];
  }
  return out;
}

const args = parseArgs(process.argv.slice(2));
if (!args.file && !args.capture) {
  console.error("usage: wasm_driver.mjs <mismatch.json> | --capture FILE --ply N");
  process.exit(2);
}

const cap = JSON.parse(readFileSync(args.file || args.capture, "utf8"));
const ply = args.ply ?? cap.ply;
const policy = cap.policy;
const seed = cap.botSeed || (BigInt(cap.seed) + BigInt(cap.bot_n || 0)).toString();
const fallback = stripBestofKeys(policy);

const game = replayTo(cap, ply);
const pool = makePool(game);
console.error(`wasm decide ply=${ply} phase=${game.phase()} seed=${seed} hash=${game.hash()}`);
const t0 = performance.now();
const result = await decideBestof({
  menuPolicy: policy,
  searchFallbackPolicy: fallback,
  phase: game.phase(),
  seed,
  game,
  pool,
});
result.ms = performance.now() - t0;
result.phase = game.phase();
result.hash = game.hash();
result.ply = ply;
result.seed = seed;
console.log(JSON.stringify(result, null, 2));
game.free();

#!/usr/bin/env node
// Wasm BestofHost + plan-game jobs vs a second independent run (pool 1 and 4).
import { createRequire } from "node:module";
import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";
import assert from "node:assert/strict";

const here = path.dirname(fileURLToPath(import.meta.url));
const repo = path.resolve(here, "../..");
const pkgDir = path.resolve(
  process.env.ARENA_WASM_PKG || path.join(here, "../pkg-node"),
);

const require = createRequire(import.meta.url);
const {
  Game,
  BestofHost,
  rolloutSpec,
  rolloutDecisionSeed,
  stripBestofKeys,
} = require(path.join(pkgDir, "arena_wasm.js"));

function f32Bits(x) {
  const a = new Float32Array(1);
  a[0] = x;
  return new Uint32Array(a.buffer)[0];
}

const DEFAULT_STRONG =
  "h0:nodes=64000,horizon=3,k=16,tkill=10000,tkroll=8,hbcheck=2000,fuseguard=1,okill=15,hbk=16,alloc=world,threads=8,lostrank=4000,order=h0-order-v59,oorder=h0-order-v59,oopen=1,ocut=1,onext=0,osteps=12,deal=block,net=h0-value-v106,mull=leaf,mulls=256,mullcards=h0-mullcards-v1,endpts=h0-endpts-v1,xrules=thestae1+pp4+keep1+combo3";
const DEFAULT_MAX =
  "h0:nodes=64000,horizon=3,k=16,tkill=10000,tkroll=8,hbcheck=2000,fuseguard=1,okill=15,hbk=16,alloc=world,threads=8,lostrank=4000,order=h0-order-v59,oorder=h0-order-v59,oopen=3,ocut=1,onext=0,osteps=12,deal=block,net=h0-value-v106,mull=leaf,mulls=256,mullcards=h0-mullcards-v1,endpts=h0-endpts-v1,hres=1600,bestof=2,xrules=thestae1+pp4+keep1+combo3";

function patchSpec(spec, patches) {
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

const CHEAP = patchSpec(DEFAULT_STRONG, {
  nodes: "4000",
  k: "4",
  threads: "1",
  bestof: "2",
});
const CHEAP_MAX = patchSpec(DEFAULT_MAX, {
  nodes: "4000",
  k: "4",
  threads: "1",
});

function capturePaths() {
  const root = path.join(repo, "captures");
  const out = [];
  if (!fs.existsSync(root)) return out;
  for (const month of fs.readdirSync(root)) {
    const dir = path.join(root, month);
    if (!fs.statSync(dir).isDirectory()) continue;
    for (const f of fs.readdirSync(dir)) {
      if (f.endsWith(".json")) out.push(path.join(dir, f));
    }
  }
  out.sort();
  return out;
}

function actionPlayer(step) {
  if (step.reseed != null) return null;
  for (const key of [
    "mulligan",
    "play",
    "attack",
    "evolve",
    "engage",
    "fuse",
    "bonus_pp",
    "choose",
    "confirm",
    "end_turn",
  ]) {
    const inner = step[key];
    if (inner && typeof inner === "object" && inner.player) {
      return inner.player;
    }
  }
  return null;
}

function replayActions(game, actions, n) {
  const take = n == null ? actions.length : n;
  for (let i = 0; i < take; i++) {
    const step = actions[i];
    if (step.reseed != null) {
      game.reseed(step.reseed);
      continue;
    }
    const body = { ...step };
    delete body.value;
    delete body.bot_value;
    game.apply(JSON.stringify(body));
  }
}

function extractBotTurns(cap) {
  const human = cap.humanSide;
  if (human !== "a" && human !== "b") return [];
  const bot = human === "a" ? "b" : "a";
  const actions = cap.actions || [];
  const slices = [];
  let current = [];
  let turnNo = 0;
  let botSeq = 0;
  let botSeqAtStart = 0;
  const g = new Game(
    String(cap.seed),
    JSON.stringify(cap.deckA),
    JSON.stringify(cap.deckB),
    cap.first || "coin",
  );
  try {
    for (let ply = 0; ply < actions.length; ply++) {
      if (g.phase() === "main" && g.acting() === bot) {
        if (current.length === 0) {
          turnNo += 1;
          botSeqAtStart = botSeq;
        }
        current.push(ply);
      }
      const step = actions[ply];
      if (step.end_turn && step.end_turn.player === bot) {
        if (current.length) {
          slices.push({
            game_id: cap.game_id || "?",
            turn: turnNo,
            start_ply: current[0],
            cap,
            botSeqAtStart,
            bot,
          });
        }
        current = [];
      }
      if (actionPlayer(step) === bot) botSeq += 1;
      if (step.reseed != null) g.reseed(step.reseed);
      else {
        const body = { ...step };
        delete body.value;
        delete body.bot_value;
        try {
          g.apply(JSON.stringify(body));
        } catch {
          return [];
        }
      }
    }
  } finally {
    g.free();
  }
  return slices;
}

function pickTurns(all, target) {
  const bucket = (t) => (t.turn <= 3 ? 0 : t.turn <= 7 ? 1 : 2);
  const pools = [[], [], []];
  for (const t of all) pools[bucket(t)].push(t);
  const per = Math.ceil(target / 3);
  const chosen = [];
  const seen = new Set();
  for (const pool of pools) {
    pool.sort((a, b) => a.turn - b.turn || a.game_id.localeCompare(b.game_id));
    let n = 0;
    for (const t of pool) {
      if (seen.has(t.game_id)) continue;
      chosen.push(t);
      seen.add(t.game_id);
      n += 1;
      if (n >= per || chosen.length >= target) break;
    }
  }
  return chosen.slice(0, target);
}

function parseStep(json) {
  return JSON.parse(json);
}

function driveJobOn(workers, policy, seed, skip, which) {
  const coord = workers[0];
  const wflag = which === "plan" ? "plan" : undefined;
  let step = parseStep(coord.h0JobStart(policy, seed, wflag, skip || 0));
  while (step.step !== "done") {
    if (step.step === "kill") {
      const det = JSON.parse(coord.h0KillDet(policy, seed, wflag, skip || 0));
      step = parseStep(coord.h0JobKillDet(JSON.stringify(det), wflag));
      if (step.step === "await_roll") {
        const rollG = workers[Math.min(1, workers.length - 1)];
        const roll = JSON.parse(rollG.h0KillRoll(policy, seed, wflag, skip || 0));
        step = parseStep(coord.h0JobKillRoll(JSON.stringify(roll), wflag));
      }
    } else if (step.step === "await_roll") {
      const roll = JSON.parse(coord.h0KillRoll(policy, seed, wflag, skip || 0));
      step = parseStep(coord.h0JobKillRoll(JSON.stringify(roll), wflag));
    } else if (step.step === "worlds") {
      const worlds = new Array(step.budgets.length);
      let nextR = 0;
      while (nextR < step.budgets.length) {
        for (let w = 0; w < workers.length && nextR < step.budgets.length; w++) {
          const r = nextR++;
          worlds[r] = JSON.parse(
            workers[w].h0JobWorld(policy, seed, r, step.budgets[r], wflag, skip || 0),
          );
        }
      }
      step = parseStep(coord.h0JobFinish(JSON.stringify(worlds), wflag));
    } else {
      throw new Error(`unexpected step ${JSON.stringify(step)}`);
    }
  }
  return { action: step.action, engineAction: step.engine_action };
}

function openPlanWorkers(live, spec, planSeed, poolSize) {
  live.enterPlan(spec, planSeed);
  const extras = [];
  for (let i = 1; i < poolSize; i++) {
    const w = live.clone();
    w.enterPlan(spec, planSeed);
    extras.push(w);
  }
  return { workers: [live, ...extras], extras };
}

function buildCandidates(game, spec, planSeed, n, poolSize) {
  const rspec = rolloutSpec(spec);
  const cands = [];
  for (let i = 0; i < n; i++) {
    const { workers, extras } = openPlanWorkers(game, spec, planSeed, poolSize);
    try {
      const steps = [];
      let actions = 0;
      while (game.planRolloutContinues(actions)) {
        const viewKey = game.viewKey("plan");
        const seed = rolloutDecisionSeed(planSeed, i, actions);
        const decided = driveJobOn(workers, rspec, seed, 0, "plan");
        if (!decided.engineAction) throw new Error("plan job missing engine_action");
        const raw = JSON.stringify(decided.engineAction);
        steps.push({ view_key: viewKey, action: decided.engineAction });
        for (const w of workers) w.applyPlanEngineAction(raw);
        actions += 1;
      }
      const value = game.planJudge(spec, planSeed);
      cands.push({ steps, value });
    } finally {
      for (const e of extras) e.free();
    }
  }
  return cands;
}

/** Same exits as native `bot_turn_still_active` + `turn_done`. */
function botTurnStillActive(game, bot) {
  const phase = game.phase();
  if (phase === "terminal") return false;
  if (game.acting() !== bot) return false;
  return phase === "main" || phase === "choice";
}

function turnDone(game, bot) {
  return game.winner() != null || game.phase() === "terminal" || !botTurnStillActive(game, bot);
}

function runTurn(turn, spec, poolSize) {
  const cap = turn.cap;
  const game = new Game(
    String(cap.seed),
    JSON.stringify(cap.deckA),
    JSON.stringify(cap.deckB),
    cap.first || "coin",
  );
  const host = BestofHost.fromSpec(spec);
  const actions = [];
  try {
    replayActions(game, cap.actions, turn.start_ply);
    let botSeq = turn.botSeqAtStart;
    const bot = turn.bot;
    const rspec = rolloutSpec(spec);
    for (let guard = 0; guard < 80; guard++) {
      while (!turnDone(game, bot) && game.acting() !== bot) {
        const legal = JSON.parse(game.legal());
        if (!legal.length) break;
        game.apply(JSON.stringify(legal[0]));
      }
      if (turnDone(game, bot)) break;
      if (!game.ownTurnBotDecision()) break;
      if (game.acting() !== bot) break;
      const seed = String(BigInt(cap.seed) + BigInt(botSeq));
      let outcome = JSON.parse(host.beginDecision(game, seed));
      for (let inner = 0; inner < 8; inner++) {
        if (outcome.kind === "follow") {
          actions.push(outcome.action);
          game.apply(JSON.stringify(outcome.action));
          break;
        }
        if (outcome.kind === "need_plan") {
          const cands = buildCandidates(game, spec, outcome.plan_seed, host.bestof(), poolSize);
          host.install(JSON.stringify(cands));
          outcome = JSON.parse(host.resume(game));
          continue;
        }
        if (outcome.kind === "search") {
          const extras = [];
          for (let i = 1; i < poolSize; i++) extras.push(game.clone());
          try {
            const decided = driveJobOn(
              [game, ...extras],
              rspec,
              seed,
              outcome.rng_skips || 0,
              "live",
            );
            actions.push(decided.action);
            game.apply(JSON.stringify(decided.action));
          } finally {
            for (const e of extras) e.free();
          }
          break;
        }
        throw new Error(`bad outcome ${JSON.stringify(outcome)}`);
      }
      botSeq += 1;
    }
    const counters = JSON.parse(host.counters());
    return { actions, counters };
  } finally {
    host.free();
    game.free();
  }
}

const paths = capturePaths();
if (!paths.length) {
  console.error("skip bestof-protocol: no captures/");
  process.exit(0);
}

const want = Number(process.env.BESTOF_E2E_TURNS || 6);
const allTurns = [];
for (const p of paths) {
  const cap = JSON.parse(fs.readFileSync(p, "utf8"));
  if (cap.source !== "browser") continue;
  allTurns.push(...extractBotTurns(cap));
}
console.error(`loaded ${allTurns.length} bot turns from captures`);

const picked = pickTurns(allTurns, Math.max(want, 30)).slice(0, want);
assert.ok(
  picked.length >= Math.min(want, 6) || picked.length >= want,
  `need ≥${want} turns, got ${picked.length} from ${allTurns.length}`,
);

assert.equal(stripBestofKeys(CHEAP).includes("bestof="), false);
assert.ok(CHEAP.includes("endpts=h0-endpts-v1"));
assert.ok(CHEAP_MAX.includes("endpts=h0-endpts-v1"));
assert.ok(CHEAP_MAX.includes("bestof=2"));
assert.ok(CHEAP_MAX.includes("oopen=3"));

let totFollow = 0;
for (const t of picked) {
  const a = runTurn(t, CHEAP, 1);
  const b = runTurn(t, CHEAP, 4);
  assert.deepEqual(a.actions, b.actions, `${t.game_id} t${t.turn} pool1 vs pool4 actions`);
  assert.deepEqual(a.counters, b.counters, `${t.game_id} t${t.turn} counters`);
  totFollow += a.counters.steps_followed;
  console.error(
    `${t.game_id} t${t.turn} decs=${a.actions.length} follow=${a.counters.steps_followed} plans=${a.counters.plans}`,
  );
}

assert.ok(totFollow > 0, `followed steps must be > 0, got ${totFollow}`);

const tMax = picked[0];
const aMax = runTurn(tMax, CHEAP_MAX, 1);
const bMax = runTurn(tMax, CHEAP_MAX, 4);
assert.deepEqual(
  aMax.actions,
  bMax.actions,
  `${tMax.game_id} t${tMax.turn} max pool1 vs pool4 actions`,
);
assert.deepEqual(aMax.counters, bMax.counters, `${tMax.game_id} t${tMax.turn} max counters`);
assert.ok(
  aMax.actions.length > 0,
  `served max spec produced no decision on ${tMax.game_id} t${tMax.turn}`,
);
console.error(
  `max ${tMax.game_id} t${tMax.turn} decs=${aMax.actions.length} follow=${aMax.counters.steps_followed} plans=${aMax.counters.plans}`,
);

const FAIL_ID = "1258327411354386705-5ce21003";
const failPath = paths.find((p) => p.includes(FAIL_ID));
assert.ok(failPath, `need capture ${FAIL_ID}`);
const failCap = JSON.parse(fs.readFileSync(failPath, "utf8"));
const failTurns = extractBotTurns(failCap);
const failTurn = failTurns.find((t) => t.turn === 8);
assert.ok(failTurn, `${FAIL_ID} turn 8`);
{
  const cap = failTurn.cap;
  const game = new Game(
    String(cap.seed),
    JSON.stringify(cap.deckA),
    JSON.stringify(cap.deckB),
    cap.first || "coin",
  );
  const host = BestofHost.fromSpec(CHEAP);
  try {
    replayActions(game, cap.actions, failTurn.start_ply);
    const seed = String(BigInt(cap.seed) + BigInt(failTurn.botSeqAtStart));
    const nativeGame = game.clone();
    let native;
    try {
      native = nativeGame.nativeBestofPlanValues(CHEAP, seed);
    } finally {
      nativeGame.free();
    }
    const outcome = JSON.parse(host.beginDecision(game, seed));
    assert.equal(
      outcome.kind,
      "need_plan",
      `${FAIL_ID} t8 first outcome ${JSON.stringify(outcome)}`,
    );
    const cands = buildCandidates(game, CHEAP, outcome.plan_seed, host.bestof(), 1);
    assert.equal(cands.length, native.length, `${FAIL_ID} t8 plan count`);
    assert.equal(cands.length, 2, `${FAIL_ID} t8 bestof=2`);
    for (let i = 0; i < cands.length; i++) {
      assert.equal(
        f32Bits(cands[i].value),
        f32Bits(native[i]),
        `${FAIL_ID} t8 plan ${i}: proto=${cands[i].value} native=${native[i]}`,
      );
    }
    console.error(
      `${FAIL_ID} t8 judged=native bits ${cands.map((c) => c.value).join(",")} ok`,
    );
  } finally {
    host.free();
    game.free();
  }
}

console.error(`bestof-protocol wasm: turns=${picked.length} followed=${totFollow} ok`);

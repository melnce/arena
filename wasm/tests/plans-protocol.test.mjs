#!/usr/bin/env node
// PlansHost + job Tasks vs botAction (first ply) and worker-order identity.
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
const { Game, PlansHost, specPlans } = require(path.join(pkgDir, "arena_wasm.js"));

const LOOK =
  "h0:nodes=400,k=2,alloc=world,threads=1,horizon=1,deal=block,tt=0,plans=8,planw=4,planin=12";
const PLAY = "h0:nodes=80";

function loadDeck(stem) {
  return fs.readFileSync(path.join(repo, "oracle/decks", `${stem}.json`), "utf8");
}

function replayToTurn(game, targetTurn, seed) {
  let g = game;
  let turn = g.turn();
  let n = 0;
  while (turn < targetTurn && g.winner() === null && n < 500) {
    const legal = JSON.parse(g.legal());
    if (!legal.length) break;
    const act = JSON.parse(g.botAction(PLAY, seed + n));
    g = g.clone();
    g.apply(JSON.stringify(act));
    turn = g.turn();
    n += 1;
  }
  return g;
}

function collectPositions() {
  const decks = ["basic-forest", "basic-rune", "basic-portal"];
  const out = [];
  for (let i = 0; i < decks.length; i++) {
    const deck = loadDeck(decks[i]);
    for (const targetTurn of [4, 5, 6, 7]) {
      const seed = 20261220 + i * 97 + targetTurn * 13;
      const g0 = new Game(seed, deck, deck, "a");
      const g = replayToTurn(g0, targetTurn, seed);
      if (g.winner() !== null) continue;
      const legal = JSON.parse(g.legal());
      if (legal.length < 2) continue;
      out.push({ label: `${decks[i]}@t${targetTurn}`, game: g, seed: seed + 999 });
      if (out.length >= 10) return out;
    }
  }
  return out;
}

function evalTasks(game, spec, step, reverse) {
  const tasks = [...step.tasks];
  const idx = tasks.map((_, i) => i);
  if (reverse) idx.reverse();
  const values = new Array(tasks.length);
  for (const i of idx) {
    const t = tasks[i];
    const planJson = JSON.stringify(step.plans[t.plan] ?? []);
    values[i] = game.plansLookWorld(spec, planJson, String(step.plan_seed ?? "0"), t.world);
  }
  return values;
}

function runJob(base, spec, seed, carried, reverseTasks) {
  const coordinator = base.clone();
  let step = JSON.parse(
    coordinator.h0JobStart(spec, seed, undefined, undefined, carried),
  );
  while (step.step !== "done") {
    if (step.step === "kill") {
      const det = JSON.parse(base.clone().h0KillDet(spec, seed));
      step = JSON.parse(coordinator.h0JobKillDet(JSON.stringify(det)));
      if (step.step === "await_roll" && step.roll) {
        const roll = JSON.parse(base.clone().h0KillRoll(spec, seed));
        step = JSON.parse(coordinator.h0JobKillRoll(JSON.stringify(roll)));
      }
    } else if (step.step === "await_roll") {
      const roll = JSON.parse(base.clone().h0KillRoll(spec, seed));
      step = JSON.parse(coordinator.h0JobKillRoll(JSON.stringify(roll)));
    } else if (step.step === "worlds") {
      const worlds = [];
      for (let r = 0; r < step.budgets.length; r++) {
        worlds.push(JSON.parse(base.clone().h0JobWorld(spec, seed, r, step.budgets[r])));
      }
      step = JSON.parse(coordinator.h0JobFinish(JSON.stringify(worlds)));
    } else if (step.step === "tasks") {
      const values = evalTasks(base.clone(), spec, step, reverseTasks);
      step = JSON.parse(coordinator.h0JobProvideTasks(JSON.stringify(values), false));
    } else {
      throw new Error(`unexpected step ${JSON.stringify(step)}`);
    }
  }
  return step;
}

function decideWithHost(host, game, spec, seed, reverseTasks) {
  const outcome = JSON.parse(host.beginDecision(game));
  if (outcome.kind === "follow") return { via: "follow", step: { action: outcome.action } };
  const carried = outcome.carried && outcome.carried.length ? JSON.stringify(outcome.carried) : undefined;
  const step = runJob(game, spec, seed, carried, reverseTasks);
  host.install(JSON.stringify(step.rest ?? []), step.value ?? undefined);
  return { via: "search", step };
}

function playTurn(game, spec, seed, reverseTasks) {
  const host = PlansHost.fromSpec(spec);
  const g = game.clone();
  const side = g.acting();
  const turn = g.turn();
  const acts = [];
  const vias = [];
  let n = 0;
  while (g.winner() === null && g.acting() === side && g.turn() === turn && n < 24) {
    const legal = JSON.parse(g.legal());
    if (!legal.length) break;
    const { via, step } = decideWithHost(host, g, spec, seed + n, reverseTasks);
    acts.push(step.action);
    vias.push(via);
    g.apply(JSON.stringify(step.action));
    n += 1;
  }
  host.free();
  return { acts, vias };
}

assert.equal(specPlans(LOOK), 8);
assert.equal(specPlans("h0:nodes=80"), 0);

const wasmPath = path.join(pkgDir, "arena_wasm_bg.wasm");
const wasmBytes = fs.statSync(wasmPath).size;
console.log(`wasm size: ${wasmBytes} bytes (${(wasmBytes / 1024).toFixed(1)} KiB)`);

const cases = collectPositions();
assert.ok(cases.length >= 10, `need 10 positions, got ${cases.length}`);

for (const { label, game, seed } of cases) {
  const direct = JSON.parse(game.botAction(LOOK, seed));
  const job = runJob(game, LOOK, seed, undefined, false);
  assert.deepEqual(direct, job.action, `${label} botAction vs job first ply`);
}

let followed = 0;
for (const { label, game, seed } of cases) {
  const a = playTurn(game, LOOK, seed, false);
  const b = playTurn(game, LOOK, seed, true);
  assert.deepEqual(a.acts, b.acts, `${label} worker-order 1 vs reverse`);
  if (a.vias.includes("follow")) followed += 1;
}
assert.ok(followed >= 1, `need a followed step, got ${followed}`);

{
  const off = "h0:nodes=80,k=1,alloc=world,threads=1";
  const on = `${off},plans=4,planw=4`;
  const mem = (spec) => {
    const g = cases[0].game.clone();
    const host = PlansHost.fromSpec(spec);
    const before = process.memoryUsage().heapUsed;
    for (let i = 0; i < 50; i++) {
      const seed = String(9000 + i);
      const out = JSON.parse(host.beginDecision(g));
      const carried =
        out.kind === "search" && out.carried && out.carried.length
          ? JSON.stringify(out.carried)
          : undefined;
      if (out.kind === "follow") continue;
      const step = runJob(g, spec, seed, carried, false);
      host.install(JSON.stringify(step.rest ?? []), step.value ?? undefined);
    }
    host.free();
    g.free();
    return process.memoryUsage().heapUsed - before;
  };
  const offDelta = Math.max(1, mem(off));
  const onDelta = Math.max(0, mem(on));
  console.log(`heap delta 50 decisions: off=${offDelta} on=${onDelta}`);
  assert.ok(
    onDelta <= offDelta * 1.2 + 8 * 1024 * 1024,
    `plans heap ${onDelta} vs off ${offDelta}`,
  );
}

console.log(`plans protocol wasm: ${cases.length} positions, follow turns=${followed} ok`);

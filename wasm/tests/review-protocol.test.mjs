#!/usr/bin/env node
// Review driver: bot line == native Game.botAction (arena.Bot), look/rounds values match.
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
const { Game, PlansHost, mixSeed } = require(path.join(pkgDir, "arena_wasm.js"));

const SPEC =
  "h0:nodes=400,k=2,alloc=world,threads=1,horizon=1,deal=block,tt=0,plans=4,planw=4,planin=12,rounds=2,roundw=8,roundp=8,roundin=12,roundbot=h0-quick-v1,roundshare=0.65/0.85/0.45/0.75/0.7,roundn0=8";
const PLAY = "h0:nodes=80";
const END_TURN = '[{"t":"EndTurn"}]';
const VALUE_SALT = 0x52455649;
const PLANW = 4;
const ROUNDW = 8;
const ROUNDN0 = 8;
const SHARE = [0.65, 0.85, 0.45, 0.75, 0.7];
const WV = 80;

function loadDeck(stem) {
  return fs.readFileSync(path.join(repo, "oracle/decks", `${stem}.json`), "utf8");
}

function replayToTurn(game, targetTurn, seed) {
  let g = game;
  let n = 0;
  while (g.turn() < targetTurn && g.winner() === null && n < 500) {
    const legal = JSON.parse(g.legal());
    if (!legal.length) break;
    const act = JSON.parse(g.botAction(PLAY, seed + n));
    const next = g.clone();
    next.apply(JSON.stringify(act));
    g = next;
    n += 1;
  }
  return g;
}

function stillActive(g, side) {
  return g.botTurnStillActive(side);
}

function playTurnNative(game, spec, seed) {
  const g = game.clone();
  const side = g.acting();
  const acts = [];
  let n = 0;
  while (stillActive(g, side) && n < 40) {
    const act = JSON.parse(g.botAction(spec, String(seed + n)));
    acts.push(act);
    if (Object.prototype.hasOwnProperty.call(act, "end_turn")) break;
    g.apply(JSON.stringify(act));
    n += 1;
    if (g.winner() != null) break;
  }
  return { acts, game: g };
}

function evalTasks(game, spec, step) {
  const tasks = [...step.tasks];
  const values = new Array(tasks.length);
  for (let i = 0; i < tasks.length; i++) {
    const t = tasks[i];
    const planJson = JSON.stringify(step.plans[t.plan] ?? []);
    const seed = String(step.plan_seed ?? "0");
    values[i] =
      (t.stage ?? step.stage) === 2
        ? game.roundsLookWorld(spec, planJson, seed, t.world)
        : game.plansLookWorld(spec, planJson, seed, t.world);
  }
  return values;
}

function runJob(base, spec, seed, carried) {
  const coordinator = base.clone();
  let step = JSON.parse(coordinator.h0JobStart(spec, seed, undefined, undefined, carried));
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
      const values = evalTasks(base.clone(), spec, step);
      step = JSON.parse(coordinator.h0JobProvideTasks(JSON.stringify(values), false));
    } else {
      throw new Error(`unexpected step ${JSON.stringify(step)}`);
    }
  }
  return step;
}

function playTurnHost(game, spec, seed) {
  const host = PlansHost.fromSpec(spec);
  const g = game.clone();
  const side = g.acting();
  const acts = [];
  let n = 0;
  try {
    while (stillActive(g, side) && n < 40) {
      const outcome = JSON.parse(host.beginDecision(g));
      let action;
      if (outcome.kind === "follow") {
        action = outcome.action;
      } else {
        const carried =
          outcome.carried && outcome.carried.length ? JSON.stringify(outcome.carried) : undefined;
        const step = runJob(g, spec, seed + n, carried);
        host.install(JSON.stringify(step.rest ?? []), step.value ?? undefined);
        action = step.action;
      }
      acts.push(action);
      if (Object.prototype.hasOwnProperty.call(action, "end_turn")) break;
      g.apply(JSON.stringify(action));
      n += 1;
      if (g.winner() != null) break;
    }
  } finally {
    host.free();
  }
  return { acts, game: g };
}

function mean(xs) {
  if (!xs.length) return 0;
  return xs.reduce((a, b) => a + b, 0) / xs.length;
}

function sampleSd(xs) {
  if (xs.length < 2) return 0;
  const m = mean(xs);
  let v = 0;
  for (const x of xs) v += (x - m) ** 2;
  return Math.sqrt(v / (xs.length - 1));
}

function se(xs) {
  return xs.length ? sampleSd(xs) / Math.sqrt(xs.length) : 0;
}

function blendC(share, n, n0) {
  return n <= 0 ? 0 : (share * n) / (n + n0);
}

function terminalScore(g, me) {
  if (g.winner() == null && g.phase() !== "terminal") return null;
  const w = g.winner();
  if (w === me) return WV;
  if (w != null) return -WV;
  return 0;
}

function valueEnd(g, spec, seed, me, phase) {
  const term = terminalScore(g, me);
  if (term != null) return { score: term, nLook: 0, nRound: 0, look: [], rounds: [] };
  const look = [];
  for (let w = 0; w < PLANW; w++) {
    look.push(g.plansLookWorld(spec, END_TURN, seed, w));
  }
  const L = mean(look);
  const share = SHARE[phase] ?? SHARE[0];
  const rounds = [];
  let n = 0;
  while (n < ROUNDW) {
    const batch = n === 0 ? 8 : 8;
    const take = Math.min(batch, ROUNDW - n);
    for (let w = n; w < n + take; w++) {
      rounds.push(g.roundsLookWorld(spec, END_TURN, seed, w));
    }
    n += take;
    const c = blendC(share, n, ROUNDN0);
    // single-end SE is not the stop rule; tests pair below
    if (n >= 8) break;
  }
  const c = blendC(share, rounds.length, ROUNDN0);
  return { score: (1 - c) * L + c * mean(rounds), nLook: look.length, nRound: rounds.length, look, rounds };
}

function valuePair(bot, his, spec, seed, me, phase) {
  if (bot.hash() === his.hash()) {
    const t = terminalScore(bot, me) ?? 0;
    return { same: true, scoreBot: t, scoreHis: t, cost: 0 };
  }
  const botV = valueEnd(bot, spec, seed, me, phase);
  const hisV = valueEnd(his, spec, seed, me, phase);
  const n = Math.min(botV.rounds.length, hisV.rounds.length);
  const share = SHARE[phase] ?? SHARE[0];
  const Lbot = botV.look.length ? mean(botV.look) : botV.score;
  const Lhis = hisV.look.length ? mean(hisV.look) : hisV.score;
  let used = n;
  if (n >= 8) {
    for (let k = 8; k <= n; k += 8) {
      const c = blendC(share, k, ROUNDN0);
      const diffs = [];
      for (let w = 0; w < k; w++) {
        const rb = botV.rounds[w] ?? botV.score;
        const rh = hisV.rounds[w] ?? hisV.score;
        diffs.push((1 - c) * Lbot + c * rb - ((1 - c) * Lhis + c * rh));
      }
      if (se(diffs) < 1.5) {
        used = k;
        break;
      }
      used = k;
    }
  }
  const c = blendC(share, used, ROUNDN0);
  const rBot = mean(botV.rounds.slice(0, used));
  const rHis = mean(hisV.rounds.slice(0, used));
  const scoreBot = botV.look.length ? (1 - c) * Lbot + c * rBot : botV.score;
  const scoreHis = hisV.look.length ? (1 - c) * Lhis + c * rHis : hisV.score;
  const p = (s) => Math.min(1, Math.max(0, 0.5 + s / 120));
  return { same: false, scoreBot, scoreHis, cost: p(scoreBot) - p(scoreHis), used };
}

const deck = loadDeck("basic-forest");
const deckB = loadDeck("basic-rune");
let origin = null;
for (const target of [4, 5, 6, 7]) {
  const g0 = new Game(20261221, deck, deckB, "a");
  const g = replayToTurn(g0, target, 20261221);
  if (g.winner() != null) continue;
  if (!g.botTurnStillActive(g.acting())) continue;
  const legal = JSON.parse(g.legal());
  if (legal.length < 2) continue;
  origin = g;
  break;
}
assert.ok(origin, "need a mid-game position");

const side = origin.acting();
const seed = 424242;
const native = playTurnNative(origin, SPEC, seed);
const host = playTurnHost(origin, SPEC, seed);
assert.deepEqual(host.acts, native.acts, "PlansHost line equals native botAction / arena.Bot");
assert.equal(host.game.hash(), native.game.hash());

const valueSeed = mixSeed(String(20261221), VALUE_SALT + origin.turn());
const phase = origin.endptsPhase(side);

const samePair = valuePair(native.game, native.game, SPEC, valueSeed, side, phase);
assert.equal(samePair.same, true);
assert.equal(samePair.cost, 0);

const his = origin.clone();
const legal = JSON.parse(his.legal());
const end = legal.find((a) => Object.prototype.hasOwnProperty.call(a, "end_turn"));
if (end && JSON.stringify(native.acts[0]) !== JSON.stringify(end)) {
  his.apply(JSON.stringify(end));
}
const pair = valuePair(native.game, his.hash() === native.game.hash() ? origin.clone() : his, SPEC, valueSeed, side, phase);
if (!pair.same) {
  assert.ok(Number.isFinite(pair.scoreBot));
  assert.ok(Number.isFinite(pair.scoreHis));
  const botLook0 = native.game.winner() == null
    ? native.game.plansLookWorld(SPEC, END_TURN, valueSeed, 0)
    : null;
  if (botLook0 != null) {
    assert.equal(native.game.plansLookWorld(SPEC, END_TURN, valueSeed, 0), botLook0);
    assert.equal(
      native.game.roundsLookWorld(SPEC, END_TURN, valueSeed, 0),
      native.game.roundsLookWorld(SPEC, END_TURN, valueSeed, 0),
    );
  }
}

console.log(
  `review-protocol: ${native.acts.length} acts, same=${samePair.same}, pair.same=${pair.same} cost=${pair.cost}`,
);

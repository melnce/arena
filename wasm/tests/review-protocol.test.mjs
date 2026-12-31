#!/usr/bin/env node
// Review driver: bot line == native Game.botAction (arena.Bot), and a line can be played on to the end in dealt worlds.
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
const VALUE_SALT = 0x52455649;
const TO_THE_END = 1 << 20;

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

/** The line as a plan: the engine's own actions, then the end of the turn. */
function planOf(game, acts) {
  const g = game.clone();
  const plan = [];
  for (const act of acts) {
    if (Object.prototype.hasOwnProperty.call(act, "end_turn")) break;
    const index = JSON.parse(g.legal()).findIndex((a) => JSON.stringify(a) === JSON.stringify(act));
    assert.ok(index >= 0, `legal: ${JSON.stringify(act)}`);
    plan.push(JSON.parse(g.engineActionAt(undefined, index)));
    g.apply(JSON.stringify(act));
  }
  return JSON.stringify([...plan, { t: "EndTurn" }]);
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
const lines = [planOf(origin, native.acts), planOf(origin, [])];
const played = lines.map((plan) =>
  Array.from({ length: 24 }, (_, n) => origin.roundsLookWorld(SPEC, plan, valueSeed, TO_THE_END + n)),
);
for (const [i, values] of played.entries()) {
  for (const [n, value] of values.entries()) {
    // The word after three half-turns, and 400 times who won (or 62 above the last word, if nobody has).
    const won = Math.round(value / 400);
    assert.ok(Math.abs(value - 400 * won) <= 80, `word in ${value}`);
    assert.ok([-1, 0, 1].includes(won) || (won >= 2 && won <= 122), `result in ${value}`);
    assert.equal(origin.roundsLookWorld(SPEC, lines[i], valueSeed, TO_THE_END + n), value, "the same deal twice");
  }
}
const wins = played.map((values) => values.filter((v) => Math.round(v / 400) === 1).length);
assert.ok(played.flat().some((v) => Math.round(v / 400) === -1), "some of these games are lost");
assert.ok(wins[0] > wins[1], "the bot's line wins more of them than ending the turn at once");


// `finbot`: a thinking bot finishes the turn after the first draw or random result of a line. The bot's line of
// this recorded turn summons two random followers with its first card.
const sorted = (x) =>
  Array.isArray(x)
    ? x.map(sorted)
    : x && typeof x === "object"
      ? Object.fromEntries(Object.keys(x).sort().map((key) => [key, sorted(x[key])]))
      : x;
const recorded = JSON.parse(
  fs.readFileSync(path.join(repo, "engine/tests/fixtures/review-adahime.json"), "utf8"),
);
const table = () => {
  const g = new Game(recorded.seed, JSON.stringify(recorded.deck_a), JSON.stringify(recorded.deck_b), recorded.first);
  for (const act of recorded.actions) g.apply(JSON.stringify(act));
  return g;
};
const lucky = (() => {
  const g = table();
  return JSON.stringify(
    recorded.bot.map((act) => {
      const want = JSON.stringify(sorted(act));
      const index = JSON.parse(g.legal()).findIndex((a) => JSON.stringify(sorted(a)) === want);
      assert.ok(index >= 0, `legal: ${want}`);
      const action = JSON.parse(g.engineActionAt(undefined, index));
      g.apply(JSON.stringify(act));
      return action;
    }),
  );
})();
const THINKING = `${SPEC},finbot=h0-finish-v1`;
const deals = [0, 1, 2, 3];
const quick = deals.map((n) => table().roundsLookWorld(SPEC, lucky, "5", TO_THE_END + n));
const asked = table();
const thought = deals.map((n) => asked.roundsLookWorld(THINKING, lucky, "5", TO_THE_END + n));
for (const value of thought) {
  const won = Math.round(value / 400);
  assert.ok(Math.abs(value - 400 * won) <= 80, `word in ${value}`);
}
assert.notDeepEqual(thought, quick, "the thinking bot finishes the turn");
assert.equal(table().roundsLookWorld(THINKING, lucky, "5", TO_THE_END + 3), thought[3], "whatever was asked before");

console.log(`review-protocol: ${native.acts.length} acts, won ${wins[0]} of 24 with them, ${wins[1]} without`);

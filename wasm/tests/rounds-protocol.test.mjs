#!/usr/bin/env node
// PlansHost + job Tasks (look stage 0 and rounds stage 2) vs botAction / worker-order.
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
const { Game, PlansHost, specPlans, h0PrintedSpec } = require(path.join(pkgDir, "arena_wasm.js"));

const LIGHT =
  "h0:nodes=400,k=2,alloc=world,threads=1,horizon=1,deal=block,tt=0,plans=8,planw=4,planin=12,rounds=2,roundw=8,roundp=8,roundin=12,roundbot=h0-quick-v1";
const SPEC4 =
  "h0:nodes=80,horizon=3,k=2,tkill=0,tkroll=0,hbcheck=0,fuseguard=1,okill=0,hbk=0,alloc=world,threads=1,lostrank=0,order=h0-order-v59,oorder=h0-order-v59,oopen=1,onext=0,osteps=12,deal=block,net=h0-value-v106,mull=leaf,mulls=256,mullcards=h0-mullcards-v1,endpts=h0-endpts-v2,xrules=thestae1+pp4+keep1+combo3,hand=h0-hand-v1,plans=16,planw=24,planin=12,planoopen=3,planhres=1600,rounds=2,roundw=64,roundbot=h0-quick-v1";
const PLAY = "h0:nodes=80";
const TODAY = "h0:nodes=80,k=1,alloc=world,threads=1,plans=4,planw=4";
const ROUNDS_MEM = `${TODAY},rounds=2,roundw=8,roundbot=h0-quick-v1`;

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

function withPlanadapt2(spec) {
  if (!spec.includes("planfirst=1")) {
    throw new Error(`withPlanadapt2 needs planfirst=1: ${spec}`);
  }
  if (spec.includes("planadapt=")) {
    throw new Error(`withPlanadapt2 on a spec that already has planadapt: ${spec}`);
  }
  return spec.replace("planfirst=1", "planadapt=2,planfirst=1");
}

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

function capturePath(review, name) {
  const nested = path.join(repo, "py/tests/fixtures", review, "games", name);
  if (fs.existsSync(nested)) return nested;
  return path.join(repo, "py/tests/fixtures", review, name);
}

function replayCaptureToPly(cap, ply) {
  const first = cap.first === "b" || cap.first === "B" ? "b" : cap.first === "a" || cap.first === "A" ? "a" : "coin";
  const g = new Game(
    String(cap.seed),
    JSON.stringify(cap.deckA),
    JSON.stringify(cap.deckB),
    first,
    "as_recorded",
  );
  const actions = cap.actions ?? [];
  for (let i = 0; i < ply && i < actions.length; i++) {
    const step = actions[i];
    if (step && step.reseed != null) {
      g.reseed(String(step.reseed));
      continue;
    }
    const body = { ...step };
    delete body.value;
    delete body.bot_value;
    g.apply(JSON.stringify(body));
  }
  return g;
}

function collectRecordedPositions() {
  const moments = [
    ["review13", "4984932781931433298-b4973563.json", 27],
    ["review13", "4984932781931433298-b4973563.json", 45],
    ["review14", "14600367900189587136-d90f8eb2.json", 69],
    ["review14", "14600367900189587136-d90f8eb2.json", 40],
    ["review14", "6598261483642061665-d90f8eb2.json", 27],
    ["review14", "6598261483642061665-d90f8eb2.json", 52],
    ["review14", "6598261483642061665-d90f8eb2.json", 91],
    ["review14", "12644260486301391828-d90f8eb2.json", 15],
    ["review11", "3505567890135518157-104cf827.json", 20],
    ["review12", "4280399497766595080-104cf827.json", 20],
    ["review5", "10436817046835498199-5ce21003.json", 20],
  ];
  const out = [];
  for (const [review, name, ply] of moments) {
    const fp = capturePath(review, name);
    if (!fs.existsSync(fp)) continue;
    const raw = fs.readFileSync(fp, "utf8");
    const cap = JSON.parse(raw);
    const seedM = raw.match(/"seed"\s*:\s*"?(\d+)"?/);
    if (seedM) cap.seed = seedM[1];
    try {
      const game = replayCaptureToPly(cap, ply);
      if (game.winner() !== null) continue;
      if (game.phase() === "mulligan" || game.phase() === "terminal") continue;
      const legal = JSON.parse(game.legal());
      if (legal.length < 2) continue;
      out.push({ label: `${review}/${name}@${ply}`, game, seed: String(cap.seed) });
    } catch {
      continue;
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
    const seed = String(step.plan_seed ?? "0");
    const stage = t.stage ?? step.stage;
    values[i] =
      stage != null && stage >= 2 && stage % 2 === 0
        ? game.roundsLookWorld(spec, planJson, seed, t.world)
        : game.plansLookWorld(spec, planJson, seed, t.world);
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

assert.equal(specPlans(LIGHT), 8);
assert.equal(specPlans("h0:nodes=80"), 0);

let cheapServedFull = null;
let cheapServedMax = null;
{
  const serve = fs.readFileSync(path.join(repo, "py/serve.py"), "utf8");
  const strongM = serve.match(/^DEFAULT_STRONG = "(.*)"$/m);
  assert.ok(strongM, "DEFAULT_STRONG missing from py/serve.py");
  const servedStrong = strongM[1];
  assert.equal(specPlans(servedStrong), 24, "served Full must parse plans=24");
  assert.match(servedStrong, /rounds=3/);
  assert.match(servedStrong, /roundavg=4-4/);
  assert.match(servedStrong, /roundw=32/);
  assert.match(servedStrong, /nodes=8000/);
  assert.match(servedStrong, /planw=4/);
  assert.match(servedStrong, /endw=4096/);
  assert.match(servedStrong, /endp=12/);
  assert.match(servedStrong, /endcost=0.0002/);
  assert.equal(servedStrong.includes("planadapt="), false);
  assert.match(servedStrong, /endpk=8/);
  assert.match(servedStrong, /endcap=5/);
  assert.match(servedStrong, /endsd=27/);
  assert.match(servedStrong, /endabs=/);
  assert.match(servedStrong, /endscreen=/);
  assert.match(servedStrong, /endearly=/);
  assert.match(servedStrong, /roundp=24/);
  assert.match(servedStrong, /roundown=0.4/);
  assert.match(servedStrong, /endpts=h0-endpts-v7/);
  assert.match(servedStrong, /hand=h0-hand-v2/);
  assert.match(servedStrong, /roundbot=h0-quick-v9/);
  assert.match(servedStrong, /planvarp=24/);
  assert.match(servedStrong, /planvarin=60/);
  assert.match(servedStrong, /k=4/);
  assert.match(servedStrong, /roundline=1/);
  assert.match(servedStrong, /planfirst=1/);
  assert.match(servedStrong, /planvar=3/);
  assert.match(servedStrong, /planvarof=2/);
  assert.match(servedStrong, /okcheck=32/);
  assert.match(servedStrong, /lostrace=1/);
  assert.match(servedStrong, /trim=1/);
  assert.match(servedStrong, /rsync=1/);
  assert.match(servedStrong, /vardraw=1/);
  assert.match(servedStrong, /drawfirst=1/);
  assert.equal(servedStrong.includes("planadapt="), false);
  assert.equal(servedStrong.includes(".json"), false);
  assert.equal(servedStrong.includes(".txt"), false);
  const servedStrongHost = PlansHost.fromSpec(servedStrong);
  assert.equal(servedStrongHost.plans(), 24);
  servedStrongHost.free();
  const strongPrinted = h0PrintedSpec(servedStrong);
  assert.match(strongPrinted, /hand=h0-hand-v2/);
  assert.match(strongPrinted, /roundbot=h0-quick-v9/);
  assert.match(strongPrinted, /planvarin=60/);
  assert.match(strongPrinted, /roundown=0.4/);
  assert.match(strongPrinted, /roundline=1/);
  assert.match(strongPrinted, /vardraw=1/);
  assert.match(strongPrinted, /drawfirst=1/);
  assert.equal(h0PrintedSpec(strongPrinted), strongPrinted);
  const strippedStrong =
    "h0:nodes=8000,horizon=3,k=4,tkill=10000,tkroll=8,hbcheck=2000,fuseguard=1,okill=15,hbk=16,alloc=world,threads=8,lostrank=4000,order=h0-order-v60,oorder=h0-order-v60,oopen=1,ocut=1,onext=0,deal=block,net=h0-value-v112,mull=leaf,mulls=256,mullcards=h0-mullcards-v4,osteps=12,xrules=thestae1+pp4+keep1+combo3,endpts=h0-endpts-v7,hand=h0-hand-v2,beam=12,depth=10,trim=1";
  assert.equal(strippedStrong.includes("vardraw"), false);
  assert.equal(strippedStrong.includes("drawfirst"), false);
  const strippedPrinted = h0PrintedSpec(strippedStrong);
  assert.equal(h0PrintedSpec(strippedPrinted), strippedPrinted);
  assert.equal(strippedPrinted.includes("drawfirst"), false);
  const strongLine = `${servedStrong},roundline=1`;
  const strongLinePrinted = h0PrintedSpec(strongLine);
  assert.match(strongLinePrinted, /roundline=1/);
  assert.equal(h0PrintedSpec(strongLinePrinted), strongLinePrinted);

  const maxM = serve.match(/^DEFAULT_MAX = "(.*)"$/m);
  assert.ok(maxM, "DEFAULT_MAX missing from py/serve.py");
  const servedMax = maxM[1];
  assert.equal(specPlans(servedMax), 24, "served Max must parse plans=24");
  assert.match(servedMax, /rounds=3/);
  assert.match(servedMax, /roundavg=4-4/);
  assert.match(servedMax, /roundw=96/);
  assert.match(servedMax, /nodes=8000/);
  assert.match(servedMax, /k=4/);
  assert.match(servedMax, /planw=4/);
  assert.match(servedMax, /endw=4096/);
  assert.match(servedMax, /endp=20/);
  assert.match(servedMax, /endcost=0.00005/);
  assert.match(servedMax, /endpk=8/);
  assert.match(servedMax, /endcap=5/);
  assert.match(servedMax, /endsd=27/);
  assert.match(servedMax, /endscreen=32/);
  assert.match(servedMax, /endabs=/);
  assert.match(servedMax, /endscreen=/);
  assert.match(servedMax, /endearly=/);
  assert.match(servedMax, /roundline=1/);
  assert.match(servedMax, /endpts=h0-endpts-v7/);
  assert.match(servedMax, /hand=h0-hand-v2/);
  assert.match(servedMax, /roundbot=h0-quick-v9/);
  assert.match(servedMax, /planvarp=24/);
  assert.match(servedMax, /planvarin=60/);
  assert.match(servedMax, /planvar=3/);
  assert.match(servedMax, /planvarof=2/);
  assert.match(servedMax, /okcheck=32/);
  assert.match(servedMax, /lostrace=1/);
  assert.match(servedMax, /trim=1/);
  assert.match(servedMax, /rsync=1/);
  assert.match(servedMax, /vardraw=1/);
  assert.match(servedMax, /drawfirst=1/);
  assert.equal(servedMax.includes("roundk="), false);
  assert.equal(servedMax.includes("planadapt="), false);
  assert.equal(servedMax.includes(".json"), false);
  assert.equal(servedMax.includes(".txt"), false);
  const servedHost = PlansHost.fromSpec(servedMax);
  assert.equal(servedHost.plans(), 24);
  servedHost.free();
  const maxPrinted = h0PrintedSpec(servedMax);
  assert.match(maxPrinted, /roundbot=h0-quick-v9/);
  assert.equal(h0PrintedSpec(maxPrinted), maxPrinted);

  cheapServedFull = patchSpec(servedStrong, {
    nodes: "2000",
    threads: "1",
    roundw: "16",
    plans: "8",
    planw: "4",
    planpol: "2",
    endw: "16",
    endp: "2",
    endscreen: "4",
    tkill: "0",
    tkroll: "0",
    hbcheck: "0",
    hbk: "0",
    okill: "0",
    lostrank: "0",
  });
  cheapServedMax = patchSpec(servedMax, {
    nodes: "2000",
    threads: "1",
    roundw: "16",
    plans: "8",
    planw: "4",
    planpol: "2",
    endw: "16",
    endscreen: "4",
    tkill: "0",
    tkroll: "0",
    hbcheck: "0",
    hbk: "0",
    okill: "0",
    lostrank: "0",
  });
  assert.match(cheapServedFull, /okcheck=32/);
  assert.match(cheapServedMax, /okcheck=32/);

  const cheatM = serve.match(/^DEFAULT_CHEAT = "(.*)"$/m);
  assert.ok(cheatM, "DEFAULT_CHEAT missing from py/serve.py");
  const servedCheat = cheatM[1];
  assert.match(servedCheat, /net=h0-value-v112/);
  assert.equal(servedCheat.includes("roundown"), false);
  assert.equal(specPlans(servedCheat), 0, "served cheat must parse");

  const quickV8 =
    "h0:nodes=1,horizon=3,k=1,beam=2,tkill=300,okill=0,fuseguard=1,alloc=world,threads=1,order=h0-order-v60,oorder=h0-order-v60,oopen=1,onext=0,deal=block,net=h0-value-v112,osteps=12,xrules=thestae1+pp4+keep1+combo3,endpts=h0-endpts-quick-v6,hand=h0-hand-v2,pnet=h0-policy-v3,pk=8,tknear=4";
  assert.equal(specPlans(quickV8), 0, "h0-quick-v8 must parse");
  assert.equal(specPlans("h0:alloc=world,plans=16,rounds=2,roundbot=h0-quick-v8"), 16);
  assert.equal(h0PrintedSpec(h0PrintedSpec(quickV8)), h0PrintedSpec(quickV8));
  assert.equal(specPlans("h0:net=h0-value-v112"), 0);
  assert.equal(specPlans("h0:net=h0-own-v6"), 0);
  assert.equal(specPlans("h0:net=h0-value-v112,endpts=h0-endpts-v7"), 0);
  assert.equal(specPlans("h0:mull=leaf,mullcards=h0-mullcards-v4"), 0);
  assert.equal(specPlans("h0:order=h0-order-v60"), 0);
  assert.equal(specPlans("h0:k=1,pnet=h0-policy-v3,endpts=h0-endpts-quick-v6"), 0);

  let threw = false;
  try {
    h0PrintedSpec("h0:roundline=1");
  } catch (e) {
    threw = String(e).includes("roundbot") || String(e).includes("roundline");
  }
  assert.ok(threw, "roundline=1 without roundbot must fail");
  const lightPrinted = h0PrintedSpec(LIGHT);
  assert.equal(lightPrinted.includes("roundline"), false);
  const lightLine = h0PrintedSpec(`${LIGHT},roundline=1`);
  assert.match(lightLine, /roundline=1/);
  assert.equal(h0PrintedSpec(lightLine), lightLine);
}

const wasmPath = path.join(pkgDir, "arena_wasm_bg.wasm");
const wasmBytes = fs.statSync(wasmPath).size;
console.log(`wasm size: ${wasmBytes} bytes (${(wasmBytes / 1024).toFixed(1)} KiB)`);

const cases = collectPositions();
assert.ok(cases.length >= 10, `need 10 positions, got ${cases.length}`);

let followed = 0;
let fullN = 0;
for (let i = 0; i < cases.length; i++) {
  const { label, game, seed } = cases[i];
  const spec = fullN < 4 ? SPEC4 : LIGHT;
  if (fullN < 4) fullN += 1;
  const direct = JSON.parse(game.botAction(spec, seed));
  const job = runJob(game, spec, seed, undefined, false);
  assert.deepEqual(direct, job.action, `${label} botAction vs job first ply`);
  const a = playTurn(game, spec, seed, false);
  const b = playTurn(game, spec, seed, true);
  assert.deepEqual(a.acts, b.acts, `${label} worker-order 1 vs reverse`);
  if (a.vias.includes("follow")) followed += 1;
}
assert.ok(fullN >= 4, `need 4 complete-spec positions, got ${fullN}`);
assert.ok(followed >= 1, `need a followed step, got ${followed}`);

assert.ok(cheapServedFull && cheapServedMax, "cheap served specs");
assert.equal(cheapServedFull.includes("planadapt="), false);
assert.equal(cheapServedMax.includes("planadapt="), false);
const recorded = collectRecordedPositions();
assert.ok(recorded.length >= 8, `need recorded review positions, got ${recorded.length}`);
const identityCases = recorded.slice();
{
  const missilePath = path.join(repo, "engine/tests/data/planadapt_chance_capture.json");
  assert.ok(fs.existsSync(missilePath), "planadapt chance capture");
  const raw = fs.readFileSync(missilePath, "utf8");
  const cap = JSON.parse(raw);
  const seedM = raw.match(/"seed"\s*:\s*"?(\d+)"?/);
  if (seedM) cap.seed = seedM[1];
  const first =
    cap.first === "b" || cap.first === "B" ? "b" : cap.first === "a" || cap.first === "A" ? "a" : "coin";
  const g = new Game(
    String(cap.seed),
    JSON.stringify(cap.deckA),
    JSON.stringify(cap.deckB),
    first,
  );
  const actions = cap.actions ?? [];
  for (let i = 0; i < 73 && i < actions.length; i++) {
    const step = actions[i];
    if (step && step.reseed != null) {
      g.reseed(String(step.reseed));
      continue;
    }
    const body = { ...step };
    delete body.value;
    delete body.bot_value;
    g.apply(JSON.stringify(body));
  }
  assert.equal(g.winner(), null, "missile ply73 not terminal");
  identityCases.unshift({ label: "missile-ply73", game: g, seed: "6" });
}
for (const c of cases) {
  if (identityCases.length >= 10) break;
  identityCases.push(c);
}
assert.ok(identityCases.length >= 10, `need 10 identity positions, got ${identityCases.length}`);
function assertNativeEqualsJob(label, valued, job) {
  assert.deepEqual(valued.action, job.action, `${label} action`);
  if (valued.value !== null && valued.value !== undefined) {
    assert.equal(job.value, valued.value, `${label} value`);
  }
  const vcands = valued.candidates ?? valued.explain?.plans?.candidates;
  const jcands = job.candidates ?? job.explain?.plans?.candidates;
  if (Array.isArray(vcands) && Array.isArray(jcands)) {
    assert.equal(vcands.length, jcands.length, `${label} n cands`);
    for (let i = 0; i < vcands.length; i++) {
      assert.equal(vcands[i].src, jcands[i].src, `${label} cand[${i}] src`);
      assert.equal(vcands[i].round_mean, jcands[i].round_mean, `${label} cand[${i}] round_mean`);
      assert.equal(vcands[i].round_count, jcands[i].round_count, `${label} cand[${i}] round_count`);
      if (vcands[i].end_mean != null || jcands[i].end_mean != null) {
        assert.equal(vcands[i].end_mean, jcands[i].end_mean, `${label} cand[${i}] end_mean`);
        assert.equal(vcands[i].end_count, jcands[i].end_count, `${label} cand[${i}] end_count`);
      }
    }
  }
  const vkills = valued.kills ?? valued.explain?.plans?.rounds?.kills;
  const jkills = job.kills ?? job.explain?.plans?.rounds?.kills;
  if (vkills != null || jkills != null) {
    assert.deepEqual(vkills, jkills, `${label} kills`);
  }
}

for (let i = 0; i < 10; i++) {
  const { label, game, seed } = identityCases[i];
  const valued = JSON.parse(game.botActionValue(cheapServedFull, seed));
  const job = runJob(game, cheapServedFull, seed, undefined, false);
  assertNativeEqualsJob(`${label} cheap Full`, valued, job);
}
{
  const missile = identityCases.find((c) => c.label === "missile-ply73");
  assert.ok(missile, "missile ply73 in identity cases");
  const spec = withPlanadapt2(cheapServedFull);
  assert.match(spec, /planadapt=2/);
  const valued = JSON.parse(missile.game.botActionValue(spec, missile.seed));
  const job = runJob(missile.game, spec, missile.seed, undefined, false);
  assertNativeEqualsJob("missile-ply73 cheap Full+planadapt=2", valued, job);
  const cands = valued.candidates ?? valued.explain?.plans?.candidates ?? [];
  assert.ok(
    cands.some((c) => (c.adapted ?? 0) > 0),
    "missile ply73 cheap Full+planadapt=2: a line adapts after an own draw/chance",
  );
}
for (let i = 0; i < 3; i++) {
  const { label, game, seed } = identityCases[i];
  const valued = JSON.parse(game.botActionValue(cheapServedMax, seed));
  const job = runJob(game, cheapServedMax, seed, undefined, false);
  assertNativeEqualsJob(`${label} cheap Max`, valued, job);
}

function handBoosted(game) {
  const who = game.acting();
  const hand = JSON.parse(game.handInfo(who));
  return hand.some(
    (c) =>
      (c.spellboost_count ?? 0) > 0 ||
      (c.gates ?? []).some((g) => g.kind === "spellboost" && (g.have ?? 0) > 0),
  );
}

function boardCountdownOrStep(game) {
  const full = JSON.parse(game.full());
  for (const side of ["a", "b"]) {
    const p = full.players[side];
    for (const c of p.crests ?? []) {
      if (c && (c.countdown != null || (c.sequence_index ?? 0) > 0)) return true;
    }
    for (const c of p.field ?? []) {
      if (c && (c.countdown != null || (c.sequence_index ?? 0) > 0)) return true;
    }
  }
  return false;
}

function handFusedOrCostChanged(game) {
  const full = JSON.parse(game.full());
  for (const side of ["a", "b"]) {
    for (const c of full.players[side].hand ?? []) {
      if (!c) continue;
      if (c.flags?.was_fused) return true;
      if (c.cost != null && c.base_cost != null && c.cost !== c.base_cost) return true;
    }
  }
  return false;
}

function collectS11Positions() {
  // Fusion / cost-changed hands show up later; cap per game so we see several pairings.
  const pairs = [
    ["s11-rune-spell", "s11-dragon-fennie"],
    ["s11-portal-fusion", "s11-portal-puppet"],
    ["s11-haven-elana", "s11-abyss-vania"],
    ["s11-sword-enhance", "s11-portal-puppet"],
    ["s11-forest-tempo", "s11-sword-clue"],
  ];
  const out = [];
  for (let pi = 0; pi < pairs.length; pi++) {
    const [sa, sb] = pairs[pi];
    const a = loadDeck(sa);
    const b = loadDeck(sb);
    const seed = 20261226 + pi * 97;
    let g = new Game(seed, a, b, "a");
    let nCdGame = 0;
    let nFusedGame = 0;
    let nGeneric = 0;
    const play = "h0:nodes=40,threads=1,alloc=world";
    for (let step = 0; step < 140 && g.winner() === null; step++) {
      const legal = JSON.parse(g.legal());
      if (!legal.length) break;
      if (g.phase() !== "mulligan" && legal.length >= 2) {
        const clone = g.clone();
        const countdown = boardCountdownOrStep(clone);
        const fusedOrCost = handFusedOrCostChanged(clone);
        const keep =
          (countdown && nCdGame < 8) ||
          (fusedOrCost && nFusedGame < 8) ||
          (step >= 24 && nGeneric < 3);
        if (keep) {
          out.push({
            label: `${sa}-vs-${sb}@${step}`,
            game: clone,
            seed: seed + step * 17,
            boosted: handBoosted(clone),
            countdown,
            fusedOrCost,
          });
          if (countdown) nCdGame += 1;
          else if (fusedOrCost) nFusedGame += 1;
          else nGeneric += 1;
        }
      }
      const act = JSON.parse(g.botAction(play, seed + step));
      g = g.clone();
      g.apply(JSON.stringify(act));
    }
  }
  out.sort(
    (x, y) =>
      Number(y.countdown) - Number(x.countdown) ||
      Number(y.fusedOrCost) - Number(x.fusedOrCost) ||
      Number(y.boosted) - Number(x.boosted),
  );
  return out;
}

{
  const s11 = collectS11Positions();
  assert.ok(s11.length >= 10, `need 10 s11 positions, got ${s11.length}`);
  const nCount = s11.filter((c) => c.countdown).length;
  const nFused = s11.filter((c) => c.fusedOrCost).length;
  assert.ok(nCount >= 4, `need 4 countdown/step board positions, got ${nCount}`);
  assert.ok(nFused >= 2, `need 2 fused/changed-cost hand positions, got ${nFused}`);
  for (const { label, game, seed } of s11.slice(0, 10)) {
    const valued = JSON.parse(game.botActionValue(cheapServedFull, seed));
    const job = runJob(game, cheapServedFull, seed, undefined, false);
    assertNativeEqualsJob(`${label} cheap Full s11`, valued, job);
  }
}

function collectEarlyS11Positions() {
  const pairs = [
    ["s11-rune-spell", "s11-dragon-fennie"],
    ["s11-haven-elana", "s11-abyss-vania"],
    ["s11-portal-fusion", "s11-portal-puppet"],
  ];
  const out = [];
  const play = "h0:nodes=40,threads=1,alloc=world";
  for (let pi = 0; pi < pairs.length; pi++) {
    const [sa, sb] = pairs[pi];
    const a = loadDeck(sa);
    const b = loadDeck(sb);
    const seed = 20261228 + pi * 41;
    let g = new Game(seed, a, b, "a");
    for (let step = 0; step < 80 && g.winner() === null && out.length < 6; step++) {
      const legal = JSON.parse(g.legal());
      if (!legal.length) break;
      const turn = g.turn();
      if (g.phase() !== "mulligan" && legal.length >= 2 && turn >= 1 && turn <= 3) {
        out.push({
          label: `${sa}-vs-${sb}@t${turn}-${step}`,
          game: g.clone(),
          seed: seed + step * 17,
        });
      }
      const act = JSON.parse(g.botAction(play, seed + step));
      g = g.clone();
      g.apply(JSON.stringify(act));
    }
  }
  return out;
}

{
  const early = collectEarlyS11Positions();
  assert.ok(early.length >= 1, `need a turn-1–3 s11 position, got ${early.length}`);
  const { label, game, seed } = early[0];
  assert.ok(game.turn() >= 1 && game.turn() <= 3, `${label} turn ${game.turn()}`);
  const valued = JSON.parse(game.botActionValue(cheapServedFull, seed));
  const job = runJob(game, cheapServedFull, seed, undefined, false);
  assertNativeEqualsJob(`${label} cheap Full early`, valued, job);
}

{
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
  const todayDelta = Math.max(1, mem(TODAY));
  const roundsDelta = Math.max(0, mem(ROUNDS_MEM));
  console.log(`heap delta 50 decisions: today=${todayDelta} rounds=${roundsDelta}`);
  assert.ok(
    roundsDelta <= todayDelta * 1.2 + 16 * 1024 * 1024,
    `rounds heap ${roundsDelta} vs today ${todayDelta}`,
  );
}

console.log(`rounds protocol wasm: ${cases.length} positions, follow turns=${followed} ok`);

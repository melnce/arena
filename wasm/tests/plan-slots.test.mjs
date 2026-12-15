#!/usr/bin/env node
// Concurrent plan slots: slot 0 and slot 1 are independent; judge reduce matches sequential.
import { createRequire } from "node:module";
import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";
import assert from "node:assert/strict";

const here = path.dirname(fileURLToPath(import.meta.url));
const pkgDir = path.resolve(process.env.ARENA_WASM_PKG || path.join(here, "../pkg-node"));
const require = createRequire(import.meta.url);
const { Game, planJudgeReduce } = require(path.join(pkgDir, "arena_wasm.js"));

const repo = path.resolve(here, "../..");
const forest = JSON.parse(
  fs.readFileSync(path.join(repo, "oracle/decks/meta-forest-combo.json"), "utf8"),
);
const rune = JSON.parse(
  fs.readFileSync(path.join(repo, "oracle/decks/basic-rune.json"), "utf8"),
);

const spec =
  "h0:nodes=80,k=2,bestof=2,bestofk=4,tt=0,threads=1,deal=block,net=h0-value-v106";

const game = new Game("11", JSON.stringify(forest), JSON.stringify(rune), "a");
try {
  game.enterPlan(spec, "99", 0);
  game.enterPlan(spec, "99", 1);
  const k0 = game.viewKey("plan");
  const k1 = game.viewKey("plan:1");
  assert.equal(k0, k1, "same seed → same opening view");

  const legal = JSON.parse(game.engineActionAt("plan", 0));
  game.applyPlanEngineAction(JSON.stringify(legal), 0);
  const after0 = game.viewKey("plan");
  const still1 = game.viewKey("plan:1");
  assert.notEqual(after0, k0, "slot 0 moved");
  assert.equal(still1, k1, "slot 1 untouched");

  const seq0 = game.planJudge(spec, "99", 0);
  const term = game.planJudgeTerminal(spec, 0);
  if (term == null) {
    const worlds = [];
    for (let w = 0; w < 4; w++) worlds.push(game.planJudgeWorld(spec, "99", w, 0));
    const reduced = planJudgeReduce(worlds);
    assert.equal(reduced, seq0, `reduce ${reduced} vs sequential ${seq0}`);
  }

  game.clearPlan(0);
  assert.equal(game.viewKey("plan:1"), k1);
} finally {
  game.free();
}
console.error("plan-slots wasm ok");

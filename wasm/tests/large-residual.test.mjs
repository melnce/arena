#!/usr/bin/env node
// 256 hidden / 28 zones / 18 embedding residual must load and evaluate in WASM.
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
const { Game, randomResidualJson } = require(path.join(pkgDir, "arena_wasm.js"));

function loadDeck(stem) {
  return fs.readFileSync(path.join(repo, "oracle/decks", `${stem}.json`), "utf8");
}

function skipMull(g) {
  let n = 0;
  while (g.phase() === "mulligan" && g.winner() === null && n < 8) {
    const legal = JSON.parse(g.legal());
    if (!legal.length) break;
    g.apply(JSON.stringify(legal[0]));
    n += 1;
  }
  return g;
}

const model = randomResidualJson(7, 256, 28, 18);
assert.ok(typeof model === "string" && model.length > 100, "model json");
const parsed = JSON.parse(model);
assert.equal(parsed.arch, "residual");
assert.equal(parsed.encoding, 3);
assert.equal(parsed.zones.length, 28);
assert.equal(parsed.mlp.w1.length, 256);
assert.equal(parsed.mlp.emb[0][0].length, 18);

const g = skipMull(
  new Game(1, loadDeck("s11-sword-enhance"), loadDeck("s11-portal-puppet"), "a"),
);
const v = g.valueFromJson(model);
assert.ok(Number.isFinite(v), `finite value got ${v}`);
console.log("large residual wasm ok", v);

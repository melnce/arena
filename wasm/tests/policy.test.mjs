#!/usr/bin/env node
// Native pin: tiny policy model seed 1, forest vs rune, seed 1, first a, pk=4, choose seed 7.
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
const { Game, randomPolicyJson } = require(path.join(pkgDir, "arena_wasm.js"));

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

const model = randomPolicyJson(1);
const g = skipMull(
  new Game(1, loadDeck("basic-forest"), loadDeck("basic-rune"), "a"),
);
const logits = g.policyLogitsFromJson(model, 0);
assert.ok(
  logits &&
    typeof logits.length === "number" &&
    (Array.isArray(logits) || ArrayBuffer.isView(logits)),
  `logits array got ${Object.prototype.toString.call(logits)}`,
);
assert.ok(
  Array.prototype.every.call(logits, (x) => Number.isFinite(x)),
  `finite logits ${logits}`,
);

const a = g.pnetChoose(model, 4, 7);
const b = g.pnetChoose(model, 4, 7);
assert.equal(a, b, "same seed same choice");
const want = '{"end_turn":{"player":"a"}}';
assert.equal(a, want, "native=wasm pin");

const partC =
  "h0:k=2,alloc=world,threads=1,tt=0,deal=block,endpts=h0-endpts-quick-v3,tkill=0,plans=4,planw=2,rounds=1,roundw=4,roundp=2,roundbot=h0-quick-v1";
const c1 = JSON.parse(g.pnetInjectChoose(model, partC, 7, 8, 0, 0, 0));
const c2 = JSON.parse(g.pnetInjectChoose(model, partC, 7, 8, 0, 0, 0));
assert.deepEqual(c1.action, c2.action, "part C inject same seed same choice");
assert.equal(typeof c1.value === "number" || c1.value === null, true, "part C value");

const pol =
  "h0:k=2,alloc=world,threads=1,tt=0,deal=block,endpts=h0-endpts-quick-v3,tkill=0,plans=4,planw=2,rounds=1,roundw=4,roundp=2,roundbot=h0-quick-v1";
const p1 = JSON.parse(g.pnetInjectChoose(model, pol, 7, 8, 2, 4, 8));
const p2 = JSON.parse(g.pnetInjectChoose(model, pol, 7, 8, 2, 4, 8));
assert.deepEqual(p1.action, p2.action, "planpol inject same seed same choice");

console.log("policy wasm pin ok", a, "n_legal", logits.length, "partC", c1.action, "planpol", p1.action);

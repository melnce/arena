#!/usr/bin/env node
import { createRequire } from "node:module";
import path from "node:path";
import { fileURLToPath } from "node:url";
import assert from "node:assert/strict";

const here = path.dirname(fileURLToPath(import.meta.url));
const pkgDir = path.resolve(
  process.env.ARENA_WASM_PKG || path.join(here, "../pkg-node"),
);
const require = createRequire(import.meta.url);
const { accumulateSimdMatchesScalar } = require(
  path.join(pkgDir, "arena_wasm.js"),
);

assert.equal(accumulateSimdMatchesScalar(), true);
console.log("accumulate simd128 matches scalar");

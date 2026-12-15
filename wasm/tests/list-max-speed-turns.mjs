#!/usr/bin/env node
// Part A.1: list Forest Combo + other complete bot turns from captures/.
import { createRequire } from "node:module";
import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

const here = path.dirname(fileURLToPath(import.meta.url));
const repo = path.resolve(here, "../..");
const pkgDir = path.resolve(process.env.ARENA_WASM_PKG || path.join(here, "../pkg-node"));
const require = createRequire(import.meta.url);
const { Game } = require(path.join(pkgDir, "arena_wasm.js"));

const forest = JSON.parse(
  fs.readFileSync(path.join(repo, "oracle/decks/meta-forest-combo.json"), "utf8"),
);

function decksEq(a, b) {
  const ka = Object.keys(a).sort();
  const kb = Object.keys(b).sort();
  if (ka.length !== kb.length) return false;
  return ka.every((k) => kb.includes(k) && Number(a[k]) === Number(b[k]));
}

function actionPlayer(step) {
  if (!step || typeof step !== "object") return null;
  if (step.reseed != null) return null;
  for (const v of Object.values(step)) {
    if (v && typeof v === "object" && typeof v.player === "string") return v.player;
  }
  return null;
}

function extractBotTurns(cap) {
  const human = cap.humanSide;
  if (human !== "a" && human !== "b") return [];
  const bot = human === "a" ? "b" : "a";
  const actions = cap.actions || [];
  const slices = [];
  let current = [];
  let turnNo = 0;
  const g = new Game(
    String(cap.seed),
    JSON.stringify(cap.deckA),
    JSON.stringify(cap.deckB),
    cap.first || "coin",
  );
  try {
    for (let ply = 0; ply < actions.length; ply++) {
      if (g.phase() === "main" && g.acting() === bot) {
        if (current.length === 0) turnNo += 1;
        current.push(ply);
      }
      const step = actions[ply];
      if (step.end_turn && step.end_turn.player === bot) {
        if (current.length) {
          slices.push({
            path: cap._path,
            game_id: cap.game_id || "?",
            session: cap.session_id,
            seed: String(cap.seed),
            humanSide: human,
            bot,
            turn: turnNo,
            start_ply: current[0],
            n_steps: current.length,
            policy: cap.policy || "",
            forest: cap._forest,
            device_cores: cap.device?.hardwareConcurrency ?? null,
          });
        }
        current = [];
      }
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

const capturesDir = path.join(repo, "captures");
const files = [];
if (fs.existsSync(capturesDir)) {
  for (const month of fs.readdirSync(capturesDir)) {
    const d = path.join(capturesDir, month);
    if (!fs.statSync(d).isDirectory()) continue;
    for (const f of fs.readdirSync(d)) {
      if (f.endsWith(".json")) files.push(path.join(d, f));
    }
  }
}
files.sort();

const forestTurns = [];
const otherTurns = [];
for (const fp of files) {
  let cap;
  try {
    cap = JSON.parse(fs.readFileSync(fp, "utf8"));
  } catch {
    continue;
  }
  const hs = cap.humanSide === "b" ? "b" : "a";
  const botDeck = hs === "a" ? cap.deckB : cap.deckA;
  cap._forest = decksEq(botDeck, forest) && Object.prototype.hasOwnProperty.call(botDeck, "10714110");
  cap._path = path.relative(repo, fp);
  const turns = extractBotTurns(cap);
  for (const t of turns) {
    if (t.forest) forestTurns.push(t);
    else otherTurns.push(t);
  }
}

const NAMED = "8771427823905886324-2858a002-wza78xy7rh";
const forestMid = forestTurns.filter((t) => t.turn >= 4 && t.turn <= 9);
forestMid.sort((a, b) => {
  const an = a.path.includes(NAMED) ? 0 : a.path.includes("2026-12") ? 1 : 2;
  const bn = b.path.includes(NAMED) ? 0 : b.path.includes("2026-12") ? 1 : 2;
  if (an !== bn) return an - bn;
  return a.path.localeCompare(b.path) || a.turn - b.turn;
});
const pickForest = [];
const seen = new Set();
for (const t of forestMid) {
  const key = `${t.game_id}:${t.turn}`;
  if (seen.has(key)) continue;
  seen.add(key);
  pickForest.push(t);
  if (pickForest.length >= 30) break;
}
if (pickForest.length < 20) {
  for (const t of forestTurns) {
    const key = `${t.game_id}:${t.turn}`;
    if (seen.has(key)) continue;
    seen.add(key);
    pickForest.push(t);
    if (pickForest.length >= 20) break;
  }
}
const pickOther = [];
const seenO = new Set();
const otherPref = otherTurns
  .filter((t) => t.turn === 4)
  .sort((a, b) => {
    const an = a.path.includes("2026-12") ? 0 : 1;
    const bn = b.path.includes("2026-12") ? 0 : 1;
    if (an !== bn) return an - bn;
    return a.path.localeCompare(b.path);
  });
for (const t of otherPref) {
  if (seenO.has(t.game_id)) continue;
  seenO.add(t.game_id);
  pickOther.push(t);
  if (pickOther.length >= 10) break;
}

console.log(`forest complete turns=${forestTurns.length} mid4-9=${forestMid.length} picked=${pickForest.length}`);
console.log(`other complete turns=${otherTurns.length} picked=${pickOther.length}`);
console.log("\n# Forest Combo bot turns");
for (const t of pickForest) {
  console.log(
    `${t.path}  t${t.turn} ply=${t.start_ply} steps=${t.n_steps} human=${t.humanSide} cores=${t.device_cores}`,
  );
}
console.log("\n# Other-deck bot turns");
for (const t of pickOther) {
  console.log(
    `${t.path}  t${t.turn} ply=${t.start_ply} steps=${t.n_steps} human=${t.humanSide} cores=${t.device_cores}`,
  );
}

const out = { forest: pickForest, other: pickOther };
fs.writeFileSync(
  path.join(repo, "ui/tests/fixtures/max-speed-turns.json"),
  JSON.stringify(out, null, 2) + "\n",
);
console.error("wrote ui/tests/fixtures/max-speed-turns.json");

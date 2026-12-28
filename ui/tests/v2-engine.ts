/** The engine without a browser, for tests that only need its positions and events. */
import { readFileSync } from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { Game, initSync } from "../pkg/arena_wasm.js";
import type { EngineEvent, FullState, LogStep, NeutralAction } from "../src/types.ts";

const UI = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
let ready = false;

/** Must come before the first use of the engine. */
export function loadEngine(): void {
  if (!ready) initSync({ module: readFileSync(path.join(UI, "pkg/arena_wasm_bg.wasm")) });
  ready = true;
}

/** The deck's cards as JSON. */
export const deck = (id: string) => readFileSync(path.join(UI, "public/decks", `${id}.json`), "utf8");

export type Step = { action: NeutralAction; events: EngineEvent[]; before: FullState; after: FullState };

/** The quick bot against itself. `reroll` may name new luck before a move; it goes into the log like the move. */
export function* playMatch(
  deckA: string,
  deckB: string,
  seed: number,
  reroll: (full: FullState, log: readonly LogStep[]) => string | null = () => null,
  first = "a",
): Generator<Step & { log: readonly LogStep[] }> {
  loadEngine();
  const game = new Game(String(seed), deck(deckA), deck(deckB), first);
  const full = () => JSON.parse(game.full()) as FullState;
  const log: LogStep[] = [];
  let before = full();
  for (let n = 0; n < 500 && game.phase() !== "terminal"; n++) {
    const luck = reroll(before, log);
    if (luck) {
      game.reseed(luck);
      log.push({ reseed: luck });
    }
    const action = JSON.parse(game.botAction("h0", String(n))) as NeutralAction;
    const events = JSON.parse(game.apply(JSON.stringify(action))) as EngineEvent[];
    log.push(action);
    const after = full();
    yield { action, events, before, after, log };
    before = after;
  }
  game.free();
}

/** The first match, by seed, in which this comes up, and after how many moves. */
export function comesUp(deckA: string, deckB: string, what: (step: Step) => string | null, from = 1) {
  for (let seed = from; seed <= 40; seed++) {
    let n = 0;
    for (const step of playMatch(deckA, deckB, seed)) {
      n += 1;
      const card = what(step);
      if (card) return { deckA, deckB, seed: String(seed), n, card };
    }
  }
  throw new Error("it never came up");
}

export type Burn = { player: "a" | "b"; card: string };

/** Cards that found their hand full. */
export const burned = (events: EngineEvent[]) => events.flatMap((e) => (e.burn as Burn | undefined) ?? []);

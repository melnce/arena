import { Game } from "../pkg/arena_wasm.js";

/** Optional 5th `Game` argument: E47 recording switch. */
export function createWasmGame(
  seed: string | number,
  deckA: string,
  deckB: string,
  first: string,
  boundaryDeaths?: string | null,
): Game {
  const flag =
    boundaryDeaths && boundaryDeaths !== "rulebook" ? boundaryDeaths : undefined;
  return new Game(String(seed), deckA, deckB, first, flag);
}

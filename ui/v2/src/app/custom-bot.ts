/** Checks a hand-written bot spec by letting the engine try it. */
import { Game } from "../../../pkg/arena_wasm.js";
import { deckById } from "./decks.ts";

export function checkBotSpec(spec: string): string | null {
  if (spec !== "h0" && !spec.startsWith("h0:")) return "A spec starts with h0, for example h0:nodes=4000.";
  const forest = deckById("basic-forest");
  const rune = deckById("basic-rune");
  if (!forest || !rune) return "The decks are still loading.";
  const game = new Game("1", JSON.stringify(forest.cards), JSON.stringify(rune.cards), "a");
  try {
    game.botAction(spec, "1");
    return null;
  } catch (err) {
    return err instanceof Error ? err.message : String(err);
  } finally {
    game.free();
  }
}

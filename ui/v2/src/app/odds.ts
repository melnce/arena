/** How often the bot wins the deal of a lost match with your cards: bots play it out, in the workers of the reviews. */
import { playMatches } from "../../../src/bot-client.ts";
import { playedSteps, recordedOdds, storeOdds, type GameCapture, type Odds } from "../../../src/captures.ts";
import { dealSeed } from "../../../src/review-driver.ts";
import { DEAL_SPEC } from "../../../src/review-spec.ts";
import { createStore } from "../lib/store.ts";
import { keyOf } from "../model/history.ts";
import { TRIES } from "../model/odds.ts";

export class DealOdds {
  readonly state = createStore<{
    /** The match whose deal is being played out or was the last one, by its session in the game record. */
    of: string | null;
    /** So many tries are over. */
    played: number;
    /** Null until all of them are. */
    odds: Odds | null;
  }>({ of: null, played: 0, odds: null });

  /** Who plays how many tries. The tests take less. */
  effort: { policy: string; tries: number; cores?: number } = { policy: DEAL_SPEC, tries: TRIES };

  /**
   * Something else may have to come first. Then a deal goes on later from where it was: by deal, who has won the tries
   * that are over (true: the one with your cards), each by its seed.
   */
  private readonly begun = new Map<string, Map<string, boolean>>();

  /** Null: it was stopped. A deal that has been lost before is known. */
  async find(match: GameCapture, stop: () => boolean): Promise<Odds | null> {
    let odds: Odds | null = null;
    this.state.set({ of: match.session_id, played: this.begun.get(match.game_id)?.size ?? 0, odds });
    try {
      odds = await recordedOdds(match.game_id);
      if (!odds) {
        odds = await this.playOut(match, stop);
        if (odds) await storeOdds(keyOf(match), odds);
      }
      return odds;
    } finally {
      this.state.set(odds ? { odds } : { of: null });
    }
  }

  private async playOut(match: GameCapture, stop: () => boolean): Promise<Odds | null> {
    const { game_id: deal, seed, deckA, deckB, first, humanSide: you } = match;
    const { policy, tries, cores } = this.effort;
    const won = this.begun.get(deal) ?? new Map<string, boolean>();
    this.begun.set(deal, won);
    // With your cards the bot swaps what it would. The other side does what it did: it does the same in every such match.
    const swaps = playedSteps(match).flatMap((step) => ("mulligan" in step ? [step.mulligan] : []));
    const swap = swaps.find(({ player }) => player !== you);
    const dealt = { seed, deckA: JSON.stringify(deckA), deckB: JSON.stringify(deckB), first, swap };
    const seeds = Array.from({ length: tries }, (_, i) => dealSeed(seed, i));
    const over = (seed: string, winner: string | null) => {
      won.set(seed, winner === you);
      this.state.set({ played: won.size });
    };
    await playMatches(dealt, policy, seeds.filter((seed) => !won.has(seed)), over, stop, cores);
    if (won.size < tries) return null;
    this.begun.delete(deal);
    return { won: [...won.values()].filter(Boolean).length, of: tries, policy };
  }
}

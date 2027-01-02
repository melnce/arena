/** The match history: every match in the record of this device, against the bot or ranked, and those it can get from the others. */
import { Game } from "../../../pkg/arena_wasm.js";
import { publicUrl } from "../../../src/base.ts";
import {
  amendReview,
  fetchOtherMatches,
  playedSteps,
  recordedMatches,
  type CaptureReview,
  type GameCapture,
  type Odds,
} from "../../../src/captures.ts";
import { breathe, missedLethals } from "../../../src/review-driver.ts";
import { sessionLog } from "../../../src/review-session.ts";
import type { First, LogStep, SessionConfig } from "../../../src/types.ts";
import { createStore } from "../lib/store.ts";
import { AT_FIRST, keyOf, pastMatch, type Filter, type PastMatch } from "../model/history.ts";
import { judgedAgain, type Rejudged } from "../model/rejudged.ts";
import { deckAsPlayed, loadDeckNames } from "./decks.ts";
import type { Played } from "./match.ts";

/** Before that, matches were played under rules that have changed since (docs/captures.md). */
const RULES_CHANGED = "2026-12-24T10:30";

export class History {
  readonly state = createStore<{
    /** The latest first. Null until they have been read. */
    matches: PastMatch[] | null;
    filter: Filter;
    /** The matches, or the turns in them that cost most. */
    view: "matches" | "turns";
    /** Of the turns only those with a missed lethal. */
    lethals: boolean;
    /** The one that was looked at last, and the same for the turns. */
    opened: string | null;
    turn: string | null;
    /** So many matches from other devices are on their way. */
    coming: number;
  }>({ matches: null, filter: AT_FIRST, view: "matches", lethals: false, opened: null, turn: null, coming: 0 });

  private readonly record = new Map<string, GameCapture>();
  /** How often the bot wins the deals that were lost, as far as that is known. */
  private readonly odds = new Map<string, Odds>();
  /** Until they are there the reviews say what they have always said. */
  private rejudged: Rejudged | null = null;
  private fetching: Promise<void> | null = null;
  private amending = false;

  async load(): Promise<void> {
    const [recorded, rejudged] = await Promise.all([recordedMatches(), this.newCosts(), loadDeckNames().catch(() => {})]);
    const captures = recorded.map((capture) => judgedAgain(capture, rejudged));
    captures.sort((a, b) => b.created.localeCompare(a.created));
    this.record.clear();
    for (const capture of captures) {
      this.record.set(keyOf(capture), capture);
      if (capture.odds) this.odds.set(capture.game_id, capture.odds);
    }
    this.state.set({ matches: captures.map((capture) => this.line(capture)) });
    if (!this.amending) void this.amend();
  }

  private line(capture: GameCapture): PastMatch {
    return pastMatch(capture, deckAsPlayed, this.odds.get(capture.game_id));
  }

  /** One of its matches has told how often the bot wins this deal. It holds for all of them. */
  learn(deal: string, odds: Odds): void {
    this.odds.set(deal, odds);
    const { matches } = this.state.get();
    if (matches) this.state.set({ matches: matches.map((match) => (match.deal === deal ? this.line(this.record.get(match.key)!) : match)) });
  }

  private async newCosts(): Promise<Rejudged> {
    this.rejudged ??= await fetch(publicUrl("rejudged.json"))
      .then((r) => r.json() as Promise<Rejudged>)
      .catch(() => null);
    return this.rejudged ?? {};
  }

  /** Looks for missed lethals in the reviews that do not know them yet, one after the other. The record keeps what is found. */
  private async amend(): Promise<void> {
    this.amending = true;
    for (;;) {
      await breathe();
      const [key, capture] = [...this.record].find(([, { review }]) => review && !knowsLethals(review)) ?? [];
      if (!key || !capture) break;
      const review = asPlayed(capture).match.review!;
      const amended = { ...capture, review };
      this.record.set(key, amended);
      if (review.turns.some((turn) => turn.missed_lethal)) {
        const found = this.line(amended);
        this.state.set({ matches: this.state.get().matches!.map((match) => (match.key === key ? found : match)) });
      }
      await amendReview(key, review);
    }
    this.amending = false;
  }

  /** Without a network, or a key for the record, there is only what this device has. */
  fetchOthers(): Promise<void> {
    const some = (coming: number) => {
      this.state.set({ coming });
      return this.load();
    };
    this.fetching ??= fetchOtherMatches(some)
      .catch((err) => console.debug("no matches from other devices:", err))
      .finally(() => {
        this.fetching = null;
        this.state.set({ coming: 0 });
      });
    return this.fetching;
  }

  /** A match by its session in the record, which is how the table knows the one just played. */
  keyOfSession(id: string | null): string | undefined {
    return [...this.record.values()].filter(({ session_id }) => session_id === id).map(keyOf)[0];
  }

  has(key: string): boolean {
    return this.record.has(key);
  }

  open(key: string): ReturnType<typeof asPlayed> {
    this.state.set({ opened: key });
    return this.asPlayed(key);
  }

  asPlayed(key: string): ReturnType<typeof asPlayed> {
    return asPlayed(this.record.get(key)!);
  }
}

/** Under the rules it was played by, as far as the engine knows them. `asItWas`: it still comes to the end it had. */
export function asPlayed(capture: GameCapture): { match: Played; asItWas: boolean } {
  const { session_id: id, seed, deckA, deckB, humanSide, policy, review, created, conceded } = capture;
  const all = playedSteps(capture);
  const cfg: SessionConfig = {
    seed: BigInt(seed),
    deckA,
    deckB,
    deckAId: "",
    deckBId: "",
    first: capture.first as First,
    mode: "replay",
    humanSide,
    hideBotHand: true,
    policyA: policy,
    policyB: policy,
    ranked: capture.source === "ranked",
  };
  const rules: Array<SessionConfig["boundaryDeaths"]> = [undefined, "as_recorded"];
  if (created < RULES_CHANGED) rules.reverse();
  let best = { boundaryDeaths: rules[0], length: -1, asItWas: false };
  for (const boundaryDeaths of rules) {
    const found = { boundaryDeaths, ...follow(capture, all, boundaryDeaths) };
    if (found.asItWas || found.length > best.length) best = found;
    if (found.asItWas) break;
  }
  const { boundaryDeaths, length, asItWas } = best;
  const match = { id, cfg: { ...cfg, boundaryDeaths }, actions: all.slice(0, length), cutShort: length < all.length, conceded };
  return { match: { ...match, review: review && withLethals(match, review) }, asItWas };
}

const knowsLethals = ({ turns }: CaptureReview): boolean => turns.every((turn) => turn.missed_lethal !== undefined);

/** Until 30 December 2026 a review did not say where you missed lethal. Both lines are in it, and they can tell. */
function withLethals(match: Pick<Played, "cfg" | "actions">, review: CaptureReview): CaptureReview {
  if (knowsLethals(review)) return review;
  const missed = missedLethals(sessionLog(match), review.turns);
  return { ...review, turns: review.turns.map((turn, i) => ({ ...turn, missed_lethal: missed[i]! })) };
}

/** How much of a match the engine takes under these rules, and whether it comes out as it did. */
function follow(
  { seed, deckA, deckB, first, final, winner, conceded }: GameCapture,
  actions: LogStep[],
  rules: SessionConfig["boundaryDeaths"],
): { length: number; asItWas: boolean } {
  const game = new Game(seed, JSON.stringify(deckA), JSON.stringify(deckB), first, rules);
  let length = 0;
  try {
    for (const [i, step] of actions.entries()) {
      if ("reseed" in step) game.reseed(String(step.reseed));
      else {
        game.apply(JSON.stringify(step));
        length = i + 1;
      }
    }
    const same = game.phase() === "terminal" ? final && (game.winner() ?? null) === winner : !final || conceded != null;
    return { length: actions.length, asItWas: same };
  } catch {
    return { length, asItWas: false }; // it takes no such step any more
  } finally {
    game.free();
  }
}

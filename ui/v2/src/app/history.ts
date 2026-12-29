/** The match history: every match against the bot in the record of this device, and those it can get from the others. */
import { fetchOtherMatches, playedSteps, recordedMatches, type GameCapture } from "../../../src/captures.ts";
import { disposeSession, replaySession } from "../../../src/session.ts";
import type { First, LogStep, SessionConfig } from "../../../src/types.ts";
import { createStore } from "../lib/store.ts";
import { AT_FIRST, keyOf, pastMatch, type Filter, type PastMatch } from "../model/history.ts";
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
    /** The one that was looked at last, and the same for the turns. */
    opened: string | null;
    turn: string | null;
    /** So many matches from other devices are on their way. */
    coming: number;
    /** Matches without a review get one for as long as the list of turns is open. */
    reviewing: boolean;
  }>({ matches: null, filter: AT_FIRST, view: "matches", opened: null, turn: null, coming: 0, reviewing: false });

  private readonly record = new Map<string, GameCapture>();
  private fetching: Promise<void> | null = null;

  async load(): Promise<void> {
    const [captures] = await Promise.all([recordedMatches(), loadDeckNames().catch(() => {})]);
    captures.sort((a, b) => b.created.localeCompare(a.created));
    this.record.clear();
    for (const capture of captures) this.record.set(keyOf(capture), capture);
    this.state.set({ matches: captures.map((capture) => pastMatch(capture, deckAsPlayed)) });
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

  open(key: string): ReturnType<History["find"]> {
    this.state.set({ opened: key });
    return this.find(key);
  }

  /** Under the rules it was played by, as far as the engine knows them. `asItWas`: it still comes to the end it had. */
  find(key: string): { match: Played; asItWas: boolean } {
    const capture = this.record.get(key)!;
    const { session_id: id, seed, deckA, deckB, humanSide, policy, review } = capture;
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
    };
    const rules: Array<SessionConfig["boundaryDeaths"]> = [undefined, "as_recorded"];
    if (capture.created < RULES_CHANGED) rules.reverse();
    let best = { boundaryDeaths: rules[0], length: -1, asItWas: false };
    for (const boundaryDeaths of rules) {
      const found = { boundaryDeaths, ...follow(capture, { ...cfg, boundaryDeaths }, all) };
      if (found.asItWas || found.length > best.length) best = found;
      if (found.asItWas) break;
    }
    const { boundaryDeaths, length, asItWas } = best;
    const cutShort = length < all.length;
    return { match: { id, cfg: { ...cfg, boundaryDeaths }, actions: all.slice(0, length), cutShort, review }, asItWas };
  }
}

/** How much of a match the engine takes under these rules, and whether it comes out as it did. */
function follow({ final, winner }: GameCapture, cfg: SessionConfig, actions: LogStep[]): { length: number; asItWas: boolean } {
  const session = replaySession(cfg, actions);
  try {
    const last = session.future[0];
    const length = last ? actions.indexOf(last.action) + 1 : 0;
    const whole = !actions.slice(length).some((step) => !("reseed" in step));
    const same = last?.after.phase() === "terminal" ? final && (last.after.winner() ?? null) === winner : !final;
    return { length: whole ? actions.length : length, asItWas: whole && same };
  } finally {
    disposeSession(session);
  }
}

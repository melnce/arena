/** Matches for the game record, made without a page, and the record of a page. */
import { createHash } from "node:crypto";
import { expect, type Page, type Request } from "@playwright/test";
import { Game } from "../pkg/arena_wasm.js";
import { canonicalDeckJson, type GameCapture, type ReviewedTurn } from "../src/captures.ts";
import { LATEST } from "../src/patches.ts";
import { humanTurnsFromLog, makeGameFromLog } from "../src/review-driver.ts";
import type { LogStep, NeutralAction, PlayerId, SessionConfig } from "../src/types.ts";
import { lineOfPlay, moveText } from "../v2/src/model/log.ts";
import { turnsOf } from "../v2/src/model/turns.ts";
import { deck, loadEngine, playMatch } from "./v2-engine.ts";

const cards = (id: string) => JSON.parse(deck(id)) as Record<string, number>;

/** A match in the game record, you on side a, on the latest patch. */
export function record(match: Partial<GameCapture> & Pick<GameCapture, "seed" | "deckA" | "deckB" | "actions">, n = 1): GameCapture {
  const created = match.created ?? new Date(2026, 11, 20, 12, n).toISOString();
  const first = match.first ?? "a";
  const cards = `${canonicalDeckJson(match.deckA)}|${canonicalDeckJson(match.deckB)}|${first}`;
  return {
    v: 1,
    game_id: `${match.seed}-${createHash("sha1").update(cards).digest("hex").slice(0, 8)}`,
    patch: LATEST.day,
    first,
    policy: "h0",
    strong: "h0:strong",
    engine: "test",
    humanSide: "a",
    winner: null,
    final: false,
    created,
    updated: created,
    source: "browser",
    session_id: `session${String(n).padStart(3, "0")}`,
    bot_meta: [],
    device: { cores: 4, standalone: false, ua: "test" },
    ...match,
  };
}

/** The quick bot plays both sides. */
export function played(seed: number, deckA = "wgp-sword-pirate", deckB = "wgp-forest-combo", first?: PlayerId, luck?: Parameters<typeof playMatch>[3]) {
  let last;
  for (const step of playMatch(deckA, deckB, seed, luck, first)) last = step;
  const { log, after } = last!;
  return { seed: String(seed), deckA: cards(deckA), deckB: cards(deckB), actions: [...log], winner: after.winner as PlayerId, final: true };
}

/**
 * The same match as if it had been reviewed to its end. The bot's line in each turn is what the quick one makes of it with
 * other luck. `judged`: what the turn has cost you, and whatever else the record is to say of it.
 */
export function reviewed(match: GameCapture, judged: (turn: number) => Partial<ReviewedTurn>, rules?: SessionConfig["boundaryDeaths"]): GameCapture {
  loadEngine();
  const { seed, deckA, deckB, first, actions, humanSide: you } = match;
  const log = [seed, JSON.stringify(deckA), JSON.stringify(deckB), first, actions] as const;
  const from = <T>(at: number, look: (game: Game) => T): T => {
    const game = makeGameFromLog(...log, at, rules);
    try {
      return look(game);
    } finally {
      game.free();
    }
  };
  const turns = humanTurnsFromLog(...log, you, rules).map(({ turn, startAt, hisEndAt }): ReviewedTurn => {
    const words = (steps: LogStep[]) => from(startAt, (game) => lineOfPlay(game, steps).map(moveText));
    const human = actions.slice(startAt, hisEndAt);
    const bot = from(startAt, (game) => restOfTurn(game, you));
    const lines = { human, bot, human_luck: null, bot_luck: null, human_text: words(human), bot_text: words(bot) };
    return { turn, at: startAt, after: null, cost: 0, error: 0.005, deals: 64, missed_lethal: false, ...lines, ...judged(turn) };
  });
  const hand = [false, false, false, false];
  const mulligan = { at: you === first ? 0 : 1, cost: 0, human: hand, bot: hand };
  return { ...match, review: { policy: "h0:earlier", created: match.created, total: turns.length, better: [], mulligan, turns } };
}

/** Taken back after its end to the beginning of one of your turns. You end that one at once, and the quick bot plays both sides again. */
export function retried(match: GameCapture, turn: number, n: number): GameCapture {
  loadEngine();
  const { seed, deckA, deckB, first, humanSide: you, session_id: of } = match;
  const deal = [seed, JSON.stringify(deckA), JSON.stringify(deckB), first] as const;
  const { startAt: from } = humanTurnsFromLog(...deal, match.actions, you).find((span) => span.turn === turn)!;
  const actions: LogStep[] = [...match.actions.slice(0, from), { end_turn: { player: you } }];
  const game = makeGameFromLog(...deal, actions, actions.length);
  while (game.phase() !== "terminal") {
    const action = game.botAction("h0", String(actions.length));
    game.apply(action);
    actions.push(JSON.parse(action) as NeutralAction);
  }
  const winner = (game.winner() ?? null) as PlayerId | null;
  game.free();
  return record({ seed, deckA, deckB, first, actions, winner, final: true, retry: { of, from } }, n);
}

/** Without the end of the turn, as in a review. */
function restOfTurn(game: Game, seat: PlayerId): NeutralAction[] {
  const line: NeutralAction[] = [];
  while (game.phase() !== "terminal" && game.acting() === seat) {
    const action = JSON.parse(game.botAction("h0", String(999_000 + line.length))) as NeutralAction;
    if ("end_turn" in action) break;
    game.apply(JSON.stringify(action));
    line.push(action);
  }
  return line;
}

/** Puts matches into this browser's game record, as if they had gone up already. */
export async function putAway(page: Page, matches: GameCapture[]): Promise<void> {
  await page.evaluate(async (matches) => {
    const done = <T>(r: IDBRequest<T>) => new Promise<T>((go, no) => ((r.onsuccess = () => go(r.result)), (r.onerror = () => no(r.error))));
    const db = await done(indexedDB.open("arena-captures", 2));
    const store = db.transaction("captures", "readwrite").objectStore("captures");
    for (const capture of matches) {
      const { game_id, session_id, updated, actions, final } = capture;
      const sent = { uploaded: true, uploadedFlag: 1, uploadedAt: updated, storedAt: updated };
      await done(store.put({ key: `${game_id}-${session_id}`, capture, ...sent, lastUploadedActionsLen: actions.length, lastUploadedFinal: final }));
    }
    db.close();
  }, matches);
}

/** You look at something else for a moment. What there is of the match goes into the record then. */
export const lookAway = (page: Page) =>
  page.evaluate(() => {
    for (const state of ["hidden", "visible"]) {
      Object.defineProperty(document, "visibilityState", { configurable: true, get: () => state });
      document.dispatchEvent(new Event("visibilitychange"));
    }
  });

export const inRecord = (page: Page) =>
  page.evaluate(async () => {
    const done = <T>(r: IDBRequest<T>) => new Promise<T>((go) => (r.onsuccess = () => go(r.result)));
    const db = await done(indexedDB.open("arena-captures", 2));
    const all = (await done(db.transaction("captures").objectStore("captures").getAll())) as { uploaded: boolean; capture: GameCapture }[];
    db.close();
    return all;
  });

/** This device has the upload key, and the server holds these matches. Returns what is asked of it. */
export async function server(page: Page, matches: GameCapture[]): Promise<Request[]> {
  const requests: Request[] = [];
  await page.addInitScript(() => localStorage.setItem("svwb.captureKey", "test-key"));
  const stored = new Map(matches.map((m) => [`${m.created.slice(0, 7)}/${m.game_id}-${m.session_id}`, m]));
  await page.route("**/api/capture*", (route) => {
    const request = route.request();
    requests.push(request);
    const names = new URL(request.url()).searchParams.getAll("name");
    const answer = request.method() === "POST" ? {} : names.length ? { matches: names.map((n) => stored.get(n)) } : { names: [...stored.keys()] };
    return route.fulfill({ json: answer });
  });
  return requests;
}

/** Every position of a match, by the engine alone. */
export function positions({ seed, deckA, deckB, first = "a", actions }: Pick<GameCapture, "seed" | "deckA" | "deckB" | "actions"> & { first?: string }, rules?: string) {
  loadEngine();
  const game = new Game(seed, JSON.stringify(deckA), JSON.stringify(deckB), first, rules);
  const hashes = [game.hash()];
  const steps = actions.map((step) => {
    const events = "reseed" in step ? (game.reseed(String(step.reseed)), []) : JSON.parse(game.apply(JSON.stringify(step)));
    hashes.push(game.hash());
    return { events };
  });
  game.free();
  return { hashes, turns: turnsOf(steps) };
}

export async function openHistory(page: Page, count?: number): Promise<void> {
  await page.getByRole("button", { name: "Match history", exact: true }).click();
  if (count == null) await expect(page.locator(".past").first()).toBeVisible();
  else await expect(page.locator(".past")).toHaveCount(count);
}

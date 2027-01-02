/**
 * "Review my turns": the player's decisions against the bot's, each with what it cost.
 *
 * A turn is one decision until luck speaks in it: a card is drawn, a random follower is hit. Whatever follows is
 * decided knowing how that went, so it is a decision of its own. And each one is judged as it was made, without
 * knowing what luck would do: his line and the bot's are played on from where they part, in the same new deals, up
 * to the end of the game. How luck fell in the match itself counts for nobody.
 */

import { mixSeed, type Game as WasmGame, type PlansHost } from "../pkg/arena_wasm.js";
import type { BestofPool } from "./bestof-driver.ts";
import type { ReviewedTurn } from "./captures.ts";
import { decidePlans, drivePlansJobOnGame, planFollower } from "./plans-driver.ts";
import { judgeSpec, REVIEW_VALUE_SALT, thinkingJudgeSpec, type Deals, type ReviewEffort } from "./review-spec.ts";
import { careful, isEven, lead, unpackPlayedOn, type PlayedOn } from "./review-values.ts";
import type { LogStep, NeutralAction, PlayerId, SessionConfig } from "./types.ts";
import { isReseedStep } from "./types.ts";
import { createWasmGame } from "./wasm-game.ts";

const BOT_TURN_CAP = 40;
/** World numbers from here on are games to the end (`END_WORLD` in `engine/src/policy/roundend.rs`). */
const TO_THE_END = 1 << 20;
/** So far apart are the deals of the two judges: no decision of a match has such a number. */
const THINKING_SEED = 1 << 20;
/** A coin would have to fall on the same side twelve times in a row for its luck to be missed. */
const LUCK_TRIES = 12;
/** A line that wins as often as this, each time with new luck, wins for certain. */
const SURE_WINS = 32;

export type ReviewPool = Pick<BestofPool, "job" | "applyPlanAction" | "copyPlanFromLive" | "lookWorlds">;

export type HumanTurnSpan = {
  turn: number;
  startAt: number;
  hisEndAt: number;
  actions: NeutralAction[];
};

export type ReviewLog = {
  seed: string;
  deckA: string;
  deckB: string;
  first: string;
  actions: LogStep[];
  human: PlayerId;
  /** The rules it was played under, if they are not today's; see `PositionLog.boundaryDeaths`. */
  boundaryDeaths?: Rules;
};

type Rules = SessionConfig["boundaryDeaths"];

export type Decision = {
  turn: number;
  /** Where in the log it begins. */
  startAt: number;
  /** The step of the same turn whose luck it follows, by its place in the log. Null: the first of its turn. */
  after: number | null;
  /** Both lines, without the end of the turn. His with every reroll of the luck in it, as logged. */
  hisSteps: LogStep[];
  botActions: NeutralAction[];
  /** The step of each line whose luck ends this decision; what follows it is not judged here. Null: to its end. */
  hisLuck: number | null;
  botLuck: number | null;
  /** Both lines come to the same position. */
  same: boolean;
  /**
   * Win chance lost against the bot's line, 0 if there is nothing in it (`isEven`). `error` is its standard error,
   * `deals` how often both lines were played on.
   */
  cost: number;
  error: number;
  deals: number;
  /** The bot's line wins in this very turn, whatever luck does, and he did not. It may have cost nothing: he won later. */
  missedLethal: boolean;
  ms: number;
};

function cleanAction(step: LogStep): LogStep {
  if (isReseedStep(step)) return { reseed: String(step.reseed) };
  const raw = JSON.parse(JSON.stringify(step)) as Record<string, unknown>;
  delete raw.value;
  delete raw.bot_value;
  return raw as NeutralAction;
}

export function replayLogOnto(
  game: WasmGame,
  actions: LogStep[],
  until?: number,
): void {
  const n = until ?? actions.length;
  for (let i = 0; i < n; i++) {
    const step = cleanAction(actions[i]!);
    if (isReseedStep(step)) {
      game.reseed(String(step.reseed));
    } else {
      game.apply(JSON.stringify(step));
    }
  }
}

export function makeGameFromLog(
  seed: string,
  deckA: string,
  deckB: string,
  first: string,
  actions: LogStep[],
  until?: number,
  boundaryDeaths?: Rules,
): WasmGame {
  const game = createWasmGame(seed, deckA, deckB, first, boundaryDeaths);
  try {
    replayLogOnto(game, actions, until);
    return game;
  } catch (err) {
    game.free();
    throw err;
  }
}

function isMulligan(act: NeutralAction): boolean {
  return "mulligan" in act;
}

function isEndTurn(act: LogStep): boolean {
  return "end_turn" in act;
}

function actingIs(game: WasmGame, side: string): boolean {
  return game.acting() === side;
}

/** Human turns after the mulligan, in log order. */
export function humanTurnsFromLog(
  seed: string,
  deckA: string,
  deckB: string,
  first: string,
  actions: LogStep[],
  human: PlayerId,
  boundaryDeaths?: Rules,
): HumanTurnSpan[] {
  const game = createWasmGame(seed, deckA, deckB, first, boundaryDeaths);
  const out: HumanTurnSpan[] = [];
  try {
    let i = 0;
    while (i < actions.length) {
      const step = cleanAction(actions[i]!);
      if (isReseedStep(step)) {
        game.reseed(String(step.reseed));
        i += 1;
        continue;
      }
      const act = step as NeutralAction;
      if (isMulligan(act) || !actingIs(game, human) || game.phase() === "mulligan") {
        game.apply(JSON.stringify(act));
        i += 1;
        continue;
      }
      const startAt = i;
      const turn = game.turn();
      const collected: NeutralAction[] = [];
      let hisEndAt = i;
      while (i < actions.length) {
        const st = cleanAction(actions[i]!);
        if (isReseedStep(st)) {
          game.reseed(String(st.reseed));
          i += 1;
          continue;
        }
        if (!actingIs(game, human) || game.phase() === "terminal") break;
        const a = st as NeutralAction;
        const end = isEndTurn(a);
        game.apply(JSON.stringify(a));
        collected.push(a);
        i += 1;
        if (!end) hisEndAt = i;
        if (end || game.winner() != null || game.phase() === "terminal") break;
      }
      out.push({ turn, startAt, hisEndAt, actions: collected });
    }
  } finally {
    game.free();
  }
  return out;
}

export function reviewValueSeed(gameSeed: string, decision: number): string {
  return mixSeed(gameSeed, REVIEW_VALUE_SALT + decision);
}

export function reviewBotSeed(gameSeed: string, decision: number): string {
  return mixSeed(gameSeed, 0xb07 + decision);
}

/** Of one of the matches in which bots play a deal out. */
export function dealSeed(gameSeed: string, match: number): string {
  return mixSeed(gameSeed, 0xdea1 + match);
}

function seedPlus(seed: string, n: number): string {
  return (BigInt(seed) + BigInt(n)).toString();
}

function canon(value: unknown): unknown {
  if (value === null || typeof value !== "object") return value;
  if (Array.isArray(value)) return value.map(canon);
  const obj = value as Record<string, unknown>;
  const out: Record<string, unknown> = {};
  for (const k of Object.keys(obj).sort()) out[k] = canon(obj[k]);
  return out;
}

function chooseOptionMatch(a: unknown, b: unknown): boolean {
  if (a === b) return true;
  const leader = (x: unknown) =>
    x === "leader" || (typeof x === "object" && x != null && "leader" in x);
  if (leader(a) || leader(b)) return leader(a) && leader(b);
  if (typeof a !== "object" || typeof b !== "object" || a == null || b == null) return false;
  const ao = a as Record<string, unknown>;
  const bo = b as Record<string, unknown>;
  if ("slot" in ao || "slot" in bo) {
    if (Number(ao.slot) !== Number(bo.slot)) return false;
    if (ao.player != null && bo.player != null) return ao.player === bo.player;
    return true;
  }
  if ("mode" in ao || "mode" in bo) return Number(ao.mode) === Number(bo.mode);
  if ("card" in ao || "card" in bo) return ao.card === bo.card && ao.hand_pos === bo.hand_pos;
  return JSON.stringify(canon(a)) === JSON.stringify(canon(b));
}

function actionsMatch(a: LogStep, b: LogStep): boolean {
  if ("choose" in a && "choose" in b) {
    return a.choose.player === b.choose.player && chooseOptionMatch(a.choose.option, b.choose.option);
  }
  return JSON.stringify(canon(a)) === JSON.stringify(canon(b));
}

/** The engine's own form of an action, as its plans are written. */
function engineAction(game: WasmGame, act: NeutralAction): string {
  const legal = JSON.parse(game.legal()) as NeutralAction[];
  const i = legal.findIndex((a) => actionsMatch(a, act));
  if (i < 0) throw new Error(`review: action not legal ${JSON.stringify(act)}`);
  return game.engineActionAt(undefined, i);
}

/** Plays the bot's turn on `game` until it would end it, in the workers or, without them, on this thread. */
async function playBotTurn(
  game: WasmGame,
  spec: string,
  seed: string,
  side: string,
  pool: ReviewPool | null,
  abort: () => boolean,
): Promise<NeutralAction[]> {
  const acts: NeutralAction[] = [];
  // Its own: a match that is played meanwhile forgets the plans of its bots whenever it jumps.
  const host = planFollower(spec);
  try {
    await pool?.copyPlanFromLive!(0);
    for (let n = 0; n < BOT_TURN_CAP && game.botTurnStillActive(side); n++) {
      throwIfAborted(abort);
      const act = pool
        ? await decidePlans({ policy: spec, seed: seedPlus(seed, n), game, host, pool, planSlot: 0 })
        : decideOnThisThread(host, game, spec, seedPlus(seed, n));
      if (isEndTurn(act)) break;
      acts.push(act);
      await pool?.applyPlanAction(engineAction(game, act), 0);
      game.apply(JSON.stringify(act));
    }
  } finally {
    host.free();
  }
  return acts;
}

function decideOnThisThread(host: PlansHost, game: WasmGame, spec: string, seed: string): NeutralAction {
  const outcome = JSON.parse(host.beginDecision(game)) as {
    kind: string;
    action?: NeutralAction;
    carried?: unknown[];
  };
  if (outcome.kind === "follow" && outcome.action) return outcome.action;
  const carried =
    outcome.carried && outcome.carried.length > 0 ? JSON.stringify(outcome.carried) : undefined;
  const r = drivePlansJobOnGame(game, spec, seed, carried);
  const judged = typeof r.value === "number" && Number.isFinite(r.value) ? r.value : undefined;
  host.install(JSON.stringify(r.rest ?? []), judged);
  return r.action;
}

/** Between two pieces of work on this thread. Somebody may be playing, and would see it stand still. */
export const breathe = () => new Promise<void>((go) => setTimeout(go));

function throwIfAborted(abort: () => boolean): void {
  if (abort()) throw new Error("review aborted");
}

type Luck = { at: number; before: string; after: string };

/** The steps of a line that would have gone otherwise with other luck, and where the line ends. */
function trace(start: WasmGame, steps: LogStep[]): { luck: Luck[]; end: string } {
  const game = start.clone();
  const luck: Luck[] = [];
  try {
    for (const [at, step] of steps.entries()) {
      const chance = !isReseedStep(step) && isChance(game, step);
      const before = chance ? game.hash() : "";
      replayLogOnto(game, [step]);
      if (chance) luck.push({ at, before, after: game.hash() });
    }
    return { luck, end: game.hash() };
  } finally {
    game.free();
  }
}

function isChance(game: WasmGame, step: LogStep): boolean {
  const ends = new Set<string>();
  for (let n = 1; n <= LUCK_TRIES && ends.size < 2; n++) {
    const other = game.clone();
    try {
      other.reseed(String(n));
      replayLogOnto(other, [step]);
      ends.add(other.hash());
    } finally {
      other.free();
    }
  }
  return ends.size > 1;
}

/** Where two lines part, and the step of each whose luck then ends the decision (null: it goes to the end). */
function parting(start: WasmGame, his: LogStep[], bot: LogStep[]) {
  const [h, b] = [trace(start, his), trace(start, bot)];
  const sameChoice = (n: number) => {
    const [x, y] = [h.luck[n], b.luck[n]];
    return x && y && x.before === y.before && actionsMatch(his[x.at]!, bot[y.at]!);
  };
  // Luck that both met with the same step in the same position, and that fell alike, is no difference.
  let n = 0;
  while (sameChoice(n) && h.luck[n]!.after === b.luck[n]!.after) n++;
  const after = ({ luck }: { luck: Luck[] }) => (n === 0 ? 0 : luck[n - 1]!.at + 1);
  const [hisLuck, botLuck] = [h.luck[n]?.at ?? null, b.luck[n]?.at ?? null];
  /** They come to the same position. */
  const same = hisLuck == null && botLuck == null && h.end === b.end;
  /** Nothing to choose between: the same, or the same up to luck that then fell differently. */
  const alike = same || sameChoice(n);
  return { from: { his: after(h), bot: after(b) }, hisLuck, botLuck, same, alike };
}

/** Before the other side is to move. The end of the turn belongs to the line: some cards deal their damage there. */
function winsAtOnce(start: WasmGame, line: LogStep[], side: PlayerId, luck?: number): boolean {
  const game = start.clone();
  try {
    if (luck != null) game.reseed(String(luck));
    replayLogOnto(game, line);
    if (game.phase() !== "terminal") game.apply(JSON.stringify({ end_turn: { player: side } }));
    return game.winner() === side;
  } catch {
    return false; // with this luck it cannot be played to its end
  } finally {
    game.free();
  }
}

/** `Decision.missedLethal`, of the rest of a turn as `side` played it and as the bot would have. */
export function missesLethal(start: WasmGame, his: LogStep[], bot: LogStep[], side: PlayerId): boolean {
  if (!winsAtOnce(start, bot, side) || winsAtOnce(start, his, side)) return false;
  for (let luck = 1; luck <= SURE_WINS; luck++) if (!winsAtOnce(start, bot, side, luck)) return false;
  return true;
}

/** The same for what has been reviewed before, in the order it was played. */
export function missedLethals(
  { seed, deckA, deckB, first, actions, human, boundaryDeaths }: ReviewLog,
  turns: Array<Pick<ReviewedTurn, "at" | "human" | "bot">>,
): boolean[] {
  const game = createWasmGame(seed, deckA, deckB, first, boundaryDeaths);
  let played = 0;
  try {
    return turns.map(({ at, human: his, bot }) => {
      replayLogOnto(game, actions.slice(played, at));
      played = at;
      return missesLethal(game, his, bot, human);
    });
  } finally {
    game.free();
  }
}

/** A line as the bot writes its own: the engine's actions, and the end of the turn. */
export function planOf(start: WasmGame, steps: LogStep[]): string {
  const game = start.clone();
  const plan: unknown[] = [];
  try {
    for (const step of steps) {
      if (!isReseedStep(step)) plan.push(JSON.parse(engineAction(game, step)));
      replayLogOnto(game, [step]);
    }
    return JSON.stringify([...plan, { t: "EndTurn" }]);
  } finally {
    game.free();
  }
}

/** Plays each plan on in each of these dealt worlds: `[world][plan]`. */
export type Look = (plans: string[], worlds: number[]) => Promise<number[][]>;

/** By the workers of `pool`, which must hold the same position as `game`, or here, between two frames. */
export function lookWith(pool: ReviewPool | null, game: WasmGame, spec: string, seed: string): Look {
  if (pool?.lookWorlds) return (plans, worlds) => pool.lookWorlds!(spec, plans, seed, worlds);
  return async (plans, worlds) => {
    const values: number[][] = [];
    for (const world of worlds) {
      await new Promise((painted) => setTimeout(painted));
      values.push(plans.map((plan) => game.roundsLookWorld(spec, plan, seed, world)));
    }
    return values;
  };
}

/** The deals in which two lines are played on to the end of the match, from the `from`th on. */
export const dealsToTheEnd = (from: number, to: number): number[] => Array.from({ length: to - from }, (_, i) => TO_THE_END + from + i);

type Judged = Pick<Decision, "cost" | "error" | "deals">;

/** What `his` loses against `bot`, played on in as many deals as it takes to know it well enough. */
export async function costOf(
  his: string,
  bot: string,
  look: Look,
  { first, most, games, ms = Infinity }: Deals,
): Promise<Judged> {
  const played: Record<"his" | "bot", PlayedOn[]> = { his: [], bot: [] };
  const end = performance.now() + ms;
  for (let deals = first; ; deals = Math.min(2 * deals, most)) {
    for (const [hisDeal, botDeal] of await look([his, bot], dealsToTheEnd(played.his.length, deals))) {
      played.his.push(unpackPlayedOn(hisDeal!));
      played.bot.push(unpackPlayedOn(botDeal!));
    }
    const { by, error } = lead(played.bot, played.his, games);
    // It looks like something, but not surely: that is worth more deals than what looks like nothing.
    const unsure = isEven(by, error) && !isEven(by, 0);
    const known = !unsure && error <= Math.max(0.02, Math.abs(by) / 5);
    if (known || deals >= most || performance.now() > end) return { cost: careful(by, error), error, deals };
  }
}

/**
 * The same by both judges. The quick one is enough unless the line that looks worse has `luck` in it: perhaps it only
 * looks worse because nobody thought again after that. Then the thinking one has the last word, in deals of its own.
 */
export async function judge(
  [his, bot]: readonly [string, string],
  luck: { his: boolean; bot: boolean },
  { spec, deals, thinking }: ReviewEffort,
  look: (judge: string, nth: number) => Look,
): Promise<Judged> {
  const quick = await costOf(his, bot, look(judgeSpec(spec), 0), deals);
  if (!thinking || quick.cost === 0 || !(quick.cost > 0 ? luck.his : luck.bot)) return quick;
  return costOf(his, bot, look(thinkingJudgeSpec(spec), 1), thinking);
}

/** The decisions of one turn, one after the other, from the first that is not yet `known`. */
export async function* reviewTurn(
  { seed, deckA, deckB, first, actions, human, boundaryDeaths }: ReviewLog,
  { turn, startAt: turnStart, hisEndAt }: Omit<HumanTurnSpan, "actions">,
  {
    poolAt,
    abort,
    bots,
    ...effort
  }: ReviewEffort & {
    /** Workers that hold the position after so many steps of the log, or null to do without. */
    poolAt: (at: number) => Promise<ReviewPool | null>;
    abort: () => boolean;
    /** The bot's line from the beginning of the turn, if it is known. Otherwise the bot thinks. */
    bots?: NeutralAction[];
  },
  known: Array<Pick<Decision, "startAt" | "hisLuck">> = [],
): AsyncGenerator<Decision> {
  const last = known.at(-1);
  if (last?.hisLuck === null) return;
  let after = last ? last.startAt + last.hisLuck! : null;
  let startAt = after == null ? turnStart : after + 1;
  for (let nth = known.length; ; nth++) {
    const t0 = performance.now();
    const number = turn + 1000 * nth;
    const start = makeGameFromLog(seed, deckA, deckB, first, actions, startAt, boundaryDeaths);
    const game = start.clone();
    try {
      if (!start.botTurnStillActive(human)) return;
      const hisSteps = actions.slice(startAt, hisEndAt).map(cleanAction);
      const pool = await poolAt(startAt);
      const botActions =
        (nth === 0 ? bots : undefined) ?? (await playBotTurn(game, effort.spec, reviewBotSeed(seed, number), human, pool, abort));
      await breathe();
      const { from, hisLuck, botLuck, same, alike } = parting(start, hisSteps, botActions);
      await breathe();
      const missedLethal = missesLethal(start, hisSteps, botActions, human);
      await breathe();
      let judged = { cost: 0, error: 0, deals: 0 };
      if (!alike) {
        const parted = makeGameFromLog(seed, deckA, deckB, first, actions, startAt + from.his, boundaryDeaths);
        try {
          const plans = [planOf(parted, hisSteps.slice(from.his)), planOf(parted, botActions.slice(from.bot))] as const;
          const here = from.his === 0 ? pool : await poolAt(startAt + from.his);
          const luck = { his: hisLuck != null, bot: botLuck != null };
          // Seconds a deal: too long for the page's own thread.
          const how = here ? effort : { ...effort, thinking: undefined };
          judged = await judge(plans, luck, how, (judge, nth) =>
            lookWith(here, parted, judge, reviewValueSeed(seed, number + THINKING_SEED * nth)),
          );
        } finally {
          parted.free();
        }
      }
      throwIfAborted(abort);
      const ms = performance.now() - t0;
      yield { turn, startAt, after, hisSteps, botActions, hisLuck, botLuck, same, ...judged, missedLethal, ms };
      if (hisLuck == null) return;
      after = startAt + hisLuck;
      startAt = after + 1;
    } finally {
      start.free();
      game.free();
    }
  }
}

export function deckJson(deck: Record<string, number>): string {
  return JSON.stringify(deck);
}

/** Post-game turn review: bot line vs the player's, then look/rounds values. */

import {
  Game,
  PlansHost,
  mixSeed,
  type Game as WasmGame,
} from "../pkg/arena_wasm.js";
import type { BestofPool } from "./bestof-driver.ts";
import { decidePlans, drivePlansJobOnGame } from "./plans-driver.ts";
import {
  END_TURN_PLAN_JSON,
  parseReviewLook,
  REVIEW_SPEC,
  REVIEW_VALUE_SALT,
} from "./review-spec.ts";
import {
  blendC,
  blendScore,
  mean,
  nextRoundsBatch,
  PAIRED_SE_STOP,
  standardError,
  turnCost,
} from "./review-values.ts";
import type { LogStep, NeutralAction, PlayerId } from "./types.ts";
import { isReseedStep } from "./types.ts";

export { REVIEW_SPEC, parseReviewLook, END_TURN_PLAN_JSON, REVIEW_VALUE_SALT };

const BOT_TURN_CAP = 40;

function throwIfAborted(abort?: () => boolean): void {
  if (abort?.()) throw new Error("review aborted");
}

export type ReviewLookWorld = (
  kind: "plans" | "rounds",
  origin: WasmGame,
  spec: string,
  seed: string,
  world: number,
  which?: string,
) => number | Promise<number>;

export type ReviewPool = Pick<BestofPool, "job" | "applyPlanAction"> & {
  copyPlanFromLive?(planSlot?: number): Promise<void>;
  planHash?(planSlot?: number): Promise<string>;
  lookWorld?(
    kind: "plans" | "rounds",
    spec: string,
    planJson: string,
    planSeed: string,
    world: number,
    planSlot?: number,
  ): Promise<number>;
};

export type HumanTurnSpan = {
  turn: number;
  startAt: number;
  stopAt: number;
  hisEndAt: number;
  endedInTurn: boolean;
  actions: NeutralAction[];
};

export type ReviewTurnResult = {
  turn: number;
  startAt: number;
  same: boolean;
  cost: number;
  scoreBot: number;
  scoreHis: number;
  botActions: NeutralAction[];
  hisActions: NeutralAction[];
  /** His turn as logged: with every reroll of the luck in it, without its end. */
  hisSteps: LogStep[];
  endedInTurn: boolean;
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
): WasmGame {
  const game = new Game(seed, deckA, deckB, first);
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

function isEndTurn(act: NeutralAction): boolean {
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
): HumanTurnSpan[] {
  const game = new Game(seed, deckA, deckB, first);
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
      let endedInTurn = false;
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
        if (end) break;
        if (game.winner() != null || game.phase() === "terminal") {
          endedInTurn = true;
          hisEndAt = i;
          break;
        }
      }
      out.push({
        turn,
        startAt,
        stopAt: i,
        hisEndAt,
        endedInTurn,
        actions: collected,
      });
    }
  } finally {
    game.free();
  }
  return out;
}

export function reviewValueSeed(gameSeed: string, turn: number): string {
  return mixSeed(gameSeed, REVIEW_VALUE_SALT + turn);
}

export function reviewBotSeed(gameSeed: string, turn: number): string {
  return mixSeed(gameSeed, 0xb07 + turn);
}

function seedPlus(seed: string, n: number): string {
  return (BigInt(seed) + BigInt(n)).toString();
}

function withoutTrailingEndTurn(actions: NeutralAction[]): NeutralAction[] {
  if (actions.length === 0) return actions;
  const last = actions[actions.length - 1]!;
  if (isEndTurn(last)) return actions.slice(0, -1);
  return actions;
}

function decideOnGameWithHost(
  host: PlansHost,
  game: WasmGame,
  spec: string,
  seed: string,
): NeutralAction {
  const outcome = JSON.parse(host.beginDecision(game)) as {
    kind: string;
    action?: NeutralAction;
    carried?: unknown[];
  };
  if (outcome.kind === "follow" && outcome.action) return outcome.action;
  const carried =
    outcome.carried && outcome.carried.length > 0 ? JSON.stringify(outcome.carried) : undefined;
  const r = drivePlansJobOnGame(game, spec, seed, carried);
  const restJson = JSON.stringify(r.rest ?? []);
  const judged =
    typeof r.value === "number" && Number.isFinite(r.value) ? r.value : undefined;
  host.install(restJson, judged);
  return r.action;
}

/** Play the review spec on `game` (already at S) until it would end the turn. */
export function playBotTurnOnGame(
  game: WasmGame,
  spec: string,
  seed: string,
  side: string,
): NeutralAction[] {
  const host = PlansHost.fromSpec(spec);
  const acts: NeutralAction[] = [];
  try {
    for (let n = 0; n < BOT_TURN_CAP; n++) {
      if (!game.botTurnStillActive(side)) break;
      const act = decideOnGameWithHost(host, game, spec, seedPlus(seed, n));
      acts.push(act);
      if (isEndTurn(act)) break;
      game.apply(JSON.stringify(act));
      if (game.winner() != null || game.phase() === "terminal") break;
    }
  } finally {
    host.free();
  }
  return acts;
}

function lookOnGame(
  game: WasmGame,
  spec: string,
  seed: string,
  world: number,
  kind: "plans" | "rounds",
): number {
  if (kind === "rounds") {
    return game.roundsLookWorld(spec, END_TURN_PLAN_JSON, seed, world);
  }
  return game.plansLookWorld(spec, END_TURN_PLAN_JSON, seed, world);
}

function terminalScore(game: WasmGame, human: string, wv: number): number | null {
  if (game.winner() == null && game.phase() !== "terminal") return null;
  const w = game.winner();
  if (w === human) return wv;
  if (w != null) return -wv;
  return 0;
}

export type PairValue = {
  same: boolean;
  cost: number;
  scoreBot: number;
  scoreHis: number;
  nLook: number;
  nRound: number;
};

async function evalWorld(
  look: ReviewLookWorld | undefined,
  origin: WasmGame,
  spec: string,
  seed: string,
  world: number,
  kind: "plans" | "rounds",
  which?: string,
): Promise<number> {
  if (look) return look(kind, origin, spec, seed, world, which);
  return lookOnGame(origin, spec, seed, world, kind);
}

/** Value two end positions (human still acting, or terminal). */
export async function valueEndPair(
  botEnd: WasmGame,
  hisEnd: WasmGame,
  spec: string,
  seed: string,
  human: string,
  phase: number,
  look?: ReviewLookWorld,
  botWhich?: string,
  hisWhich?: string,
  abort?: () => boolean,
): Promise<PairValue> {
  throwIfAborted(abort);
  const keys = parseReviewLook(spec);
  const botTerm = terminalScore(botEnd, human, keys.wv);
  const hisTerm = terminalScore(hisEnd, human, keys.wv);
  if (botEnd.hash() === hisEnd.hash()) {
    const s = botTerm ?? 0;
    return { same: true, cost: 0, scoreBot: s, scoreHis: s, nLook: 0, nRound: 0 };
  }
  const share = keys.roundshare[phase] ?? keys.roundshare[0]!;

  if (botTerm != null && hisTerm != null) {
    return {
      same: false,
      cost: turnCost(botTerm, hisTerm),
      scoreBot: botTerm,
      scoreHis: hisTerm,
      nLook: 0,
      nRound: 0,
    };
  }

  const lookBot: number[] = [];
  const lookHis: number[] = [];
  if (botTerm == null || hisTerm == null) {
    throwIfAborted(abort);
    const worlds = Array.from({ length: keys.planw }, (_, w) => w);
    const [botVals, hisVals] = await Promise.all([
      botTerm == null
        ? Promise.all(worlds.map((w) => evalWorld(look, botEnd, spec, seed, w, "plans", botWhich)))
        : Promise.resolve([] as number[]),
      hisTerm == null
        ? Promise.all(worlds.map((w) => evalWorld(look, hisEnd, spec, seed, w, "plans", hisWhich)))
        : Promise.resolve([] as number[]),
    ]);
    lookBot.push(...botVals);
    lookHis.push(...hisVals);
  }
  const Lbot = botTerm ?? mean(lookBot);
  const Lhis = hisTerm ?? mean(lookHis);

  const rBot: number[] = [];
  const rHis: number[] = [];
  let n = 0;
  while (n < keys.roundw) {
    throwIfAborted(abort);
    const batch = nextRoundsBatch(n, keys.roundw);
    if (batch <= 0) break;
    const batchWorlds = Array.from({ length: batch }, (_, i) => n + i);
    const [botVals, hisVals] = await Promise.all([
      botTerm == null
        ? Promise.all(
            batchWorlds.map((w) => evalWorld(look, botEnd, spec, seed, w, "rounds", botWhich)),
          )
        : Promise.resolve(batchWorlds.map(() => botTerm)),
      hisTerm == null
        ? Promise.all(
            batchWorlds.map((w) => evalWorld(look, hisEnd, spec, seed, w, "rounds", hisWhich)),
          )
        : Promise.resolve(batchWorlds.map(() => hisTerm)),
    ]);
    rBot.push(...botVals);
    rHis.push(...hisVals);
    n += batch;
    const c = blendC(share, n, keys.roundn0);
    const diffs: number[] = [];
    for (let w = 0; w < n; w++) {
      diffs.push(blendScore(Lbot, rBot[w]!, c) - blendScore(Lhis, rHis[w]!, c));
    }
    if (n >= 8 && standardError(diffs) < PAIRED_SE_STOP) break;
  }
  const c = blendC(share, n, keys.roundn0);
  const scoreBot = blendScore(Lbot, mean(rBot), c);
  const scoreHis = blendScore(Lhis, mean(rHis), c);
  return {
    same: false,
    cost: turnCost(scoreBot, scoreHis),
    scoreBot,
    scoreHis,
    nLook: lookBot.length || lookHis.length,
    nRound: n,
  };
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

function actionsMatch(a: NeutralAction, b: NeutralAction): boolean {
  if ("choose" in a && "choose" in b) {
    return a.choose.player === b.choose.player && chooseOptionMatch(a.choose.option, b.choose.option);
  }
  return JSON.stringify(canon(a)) === JSON.stringify(canon(b));
}

function legalIndex(game: WasmGame, act: NeutralAction): number {
  const legal = JSON.parse(game.legal()) as NeutralAction[];
  const i = legal.findIndex((a) => actionsMatch(a, act));
  if (i >= 0) return i;
  throw new Error(`review: action not legal ${JSON.stringify(act)}`);
}

export async function playBotTurnWithPool(
  game: WasmGame,
  spec: string,
  seed: string,
  side: string,
  pool: ReviewPool,
  planSlot = 0,
  abort?: () => boolean,
): Promise<NeutralAction[]> {
  if (!pool.copyPlanFromLive) throw new Error("review pool missing copyPlanFromLive");
  await pool.copyPlanFromLive(planSlot);
  const acts: NeutralAction[] = [];
  const hostSide = `review:${side}`;
  for (let n = 0; n < BOT_TURN_CAP; n++) {
    if (abort?.()) break;
    if (!game.botTurnStillActive(side)) break;
    const decided = await decidePlans({
      policy: spec,
      seed: seedPlus(seed, n),
      game,
      side: hostSide,
      pool,
      planSlot,
    });
    acts.push(decided);
    if (isEndTurn(decided)) break;
    const idx = legalIndex(game, decided);
    const engine = game.engineActionAt(undefined, idx);
    await pool.applyPlanAction(engine, planSlot);
    game.apply(JSON.stringify(decided));
    if (game.winner() != null || game.phase() === "terminal") break;
  }
  return acts;
}

async function applyActionsToPlanSlot(
  atStart: WasmGame,
  actions: NeutralAction[],
  pool: ReviewPool,
  planSlot: number,
  abort?: () => boolean,
): Promise<void> {
  if (!pool.copyPlanFromLive) throw new Error("review pool missing copyPlanFromLive");
  await pool.copyPlanFromLive(planSlot);
  const g = atStart.clone();
  try {
    for (const act of withoutTrailingEndTurn(actions)) {
      if (abort?.()) break;
      const idx = legalIndex(g, act);
      const engine = g.engineActionAt(undefined, idx);
      await pool.applyPlanAction(engine, planSlot);
      g.apply(JSON.stringify(act));
    }
  } finally {
    g.free();
  }
}

export type ReviewLog = {
  seed: string;
  deckA: string;
  deckB: string;
  first: string;
  actions: LogStep[];
  human: PlayerId;
};

export async function reviewOneTurn(
  log: ReviewLog,
  span: HumanTurnSpan,
  spec: string,
  opts?: {
    pool?: ReviewPool;
    look?: ReviewLookWorld;
    botSeed?: string;
    abort?: () => boolean;
  },
): Promise<ReviewTurnResult> {
  const t0 = typeof performance !== "undefined" ? performance.now() : Date.now();
  const botSeed = opts?.botSeed ?? reviewBotSeed(log.seed, span.turn);
  const valueSeed = reviewValueSeed(log.seed, span.turn);
  const root = makeGameFromLog(log.seed, log.deckA, log.deckB, log.first, log.actions, span.startAt);
  const his = makeGameFromLog(log.seed, log.deckA, log.deckB, log.first, log.actions, span.hisEndAt);
  const hisSteps = log.actions.slice(span.startAt, span.hisEndAt).map(cleanAction);
  // The pool cannot follow a reroll within the turn, so his end is then looked at from here.
  const rerolled = hisSteps.some(isReseedStep);
  try {
    const phase = root.endptsPhase(log.human);
    let botActions: NeutralAction[];
    let look = opts?.look;
    if (opts?.pool) {
      botActions = await playBotTurnWithPool(
        root,
        spec,
        botSeed,
        log.human,
        opts.pool,
        0,
        opts.abort,
      );
      if (!opts.abort?.() && opts.pool.lookWorld) {
        const atS = makeGameFromLog(
          log.seed,
          log.deckA,
          log.deckB,
          log.first,
          log.actions,
          span.startAt,
        );
        try {
          if (!rerolled) await applyActionsToPlanSlot(atS, span.actions, opts.pool, 1, opts.abort);
        } finally {
          atS.free();
        }
        const poolLook = opts.pool.lookWorld.bind(opts.pool);
        look = (kind, origin, lookSpec, seed, world, which) =>
          rerolled && which === "his"
            ? lookOnGame(origin, lookSpec, seed, world, kind)
            : poolLook(kind, lookSpec, END_TURN_PLAN_JSON, seed, world, which === "his" ? 1 : 0);
      }
    } else {
      botActions = playBotTurnOnGame(root, spec, botSeed, log.human);
    }
    throwIfAborted(opts?.abort);
    const botLine = withoutTrailingEndTurn(botActions);
    // `root` is the bot's end (end_turn not applied).
    const pair = await valueEndPair(
      root,
      his,
      spec,
      valueSeed,
      log.human,
      phase,
      look,
      look && opts?.pool?.lookWorld ? "bot" : undefined,
      look && opts?.pool?.lookWorld ? "his" : undefined,
      opts?.abort,
    );
    throwIfAborted(opts?.abort);
    const ms =
      (typeof performance !== "undefined" ? performance.now() : Date.now()) - t0;
    return {
      turn: span.turn,
      startAt: span.startAt,
      same: pair.same,
      cost: pair.same ? 0 : pair.cost,
      scoreBot: pair.scoreBot,
      scoreHis: pair.scoreHis,
      botActions: botLine,
      hisActions: withoutTrailingEndTurn(span.actions),
      hisSteps,
      endedInTurn: span.endedInTurn,
      ms,
    };
  } finally {
    root.free();
    his.free();
  }
}

export function deckJson(deck: Record<string, number>): string {
  return JSON.stringify(deck);
}

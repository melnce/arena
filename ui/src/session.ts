import { Game } from "../pkg/arena_wasm.js";
import { createWasmGame } from "./wasm-game.ts";
import type {
  EngineEvent,
  FullState,
  LogStep,
  NeutralAction,
  PlayerId,
  PositionLog,
  ReseedStep,
  SessionConfig,
} from "./types.ts";
import { isReseedStep } from "./types.ts";
import { decisionPolicyForMenu } from "./max-turn-guard.ts";
import { stripBestofForFallback } from "./bestof-driver.ts";
import { rerollSeed } from "./reroll.ts";

/** Outcome of the last `botStepRemote` call (wasm fallback vs server). */
export type LocalBotStepMeta = {
  usedRemote: boolean;
  error?: string;
  stale?: boolean;
  ms?: number | null;
  value?: number | null;
};

let lastLocalBotMeta: LocalBotStepMeta = { usedRemote: false };

export function lastLocalBotStepMeta(): LocalBotStepMeta {
  return lastLocalBotMeta;
}

/** Ring limit — same as the old practice tool. */
export const HISTORY_LIMIT = 200;

type PlayedStep = {
  action: NeutralAction;
  events: EngineEvent[];
  human: boolean;
  botSeqBefore: number;
  /** New luck that came right before it. In a recorded match it goes back and forth with the step. */
  reseeds?: ReseedStep[];
};

export type HistStep = PlayedStep & { before: Game };

export type FutureStep = PlayedStep & { after: Game };

export type Session = {
  cfg: SessionConfig;
  game: Game;
  past: HistStep[];
  future: FutureStep[];
  actions: LogStep[];
  events: EngineEvent[];
  played: { a: string[]; b: string[] };
  ply: number;
  botSeq: number;
  rerolls: number;
  checkpoint: {
    game: Game;
    actions: LogStep[];
    events: EngineEvent[];
    played: { a: string[]; b: string[] };
    ply: number;
    botSeq: number;
    turn: number;
  } | null;
  mulliganSwap: [boolean, boolean, boolean, boolean];
  suppressFloater: boolean;
  frozen: {
    events: EngineEvent[];
    played: { a: string[]; b: string[] };
    ply: number;
  };
};

function deckJson(deck: Record<string, number>): string {
  return JSON.stringify(deck);
}

export function createSession(cfg: SessionConfig): Session {
  const game = createWasmGame(
    cfg.seed.toString(),
    deckJson(cfg.deckA),
    deckJson(cfg.deckB),
    cfg.first,
    cfg.boundaryDeaths,
  );
  return {
    cfg,
    game,
    past: [],
    future: [],
    actions: [],
    events: [],
    played: { a: [], b: [] },
    ply: 0,
    botSeq: 0,
    rerolls: 0,
    checkpoint: null,
    mulliganSwap: [false, false, false, false],
    suppressFloater: false,
    frozen: { events: [], played: { a: [], b: [] }, ply: 0 },
  };
}

export function disposeSession(s: Session | null): void {
  if (!s) return;
  s.game.free();
  s.past.forEach((p) => p.before.free());
  s.future.forEach((f) => f.after.free());
  if (s.checkpoint) s.checkpoint.game.free();
}

export function fullState(s: Session): FullState {
  return JSON.parse(s.game.full()) as FullState;
}

export function legalActions(s: Session): NeutralAction[] {
  return JSON.parse(s.game.legal()) as NeutralAction[];
}

export function canUndo(s: Session): boolean {
  return s.past.length > 0;
}

export function canRedo(s: Session): boolean {
  return s.future.length > 0;
}

function clearFuture(s: Session): void {
  for (const f of s.future) f.after.free();
  s.future = [];
}

function trimPast(s: Session): void {
  while (s.past.length > HISTORY_LIMIT) {
    const dropped = s.past.shift();
    if (!dropped) continue;
    ingestEvents(s.frozen, dropped.events);
    dropped.before.free();
  }
}

export function applyAction(
  s: Session,
  action: NeutralAction,
  opts?: { human?: boolean },
): EngineEvent[] {
  const human = opts?.human !== false;
  const botSeqBefore = s.botSeq;
  const before = s.game.clone();
  try {
    const raw = s.game.apply(JSON.stringify(action));
    const events = JSON.parse(raw) as EngineEvent[];
    s.past.push({ before, action, events, human, botSeqBefore });
    clearFuture(s);
    s.actions.push(action);
    trimPast(s);
    rebuildDerived(s);
    return events;
  } catch (err) {
    before.free();
    throw err;
  }
}

type Derived = {
  events: EngineEvent[];
  played: { a: string[]; b: string[] };
  ply: number;
};

function ingestEvents(into: Derived, events: EngineEvent[]): void {
  for (const ev of events) {
    into.events.push(ev);
    if ("play" in ev) {
      const p = ev.play as { player: PlayerId; card: string };
      into.played[p.player].push(p.card);
    }
    if ("turn_start" in ev) into.ply += 1;
  }
}

/** Rebuild played / ply / event log from the frozen prefix + remaining past. */
function rebuildDerived(s: Session): void {
  s.played = { a: s.frozen.played.a.slice(), b: s.frozen.played.b.slice() };
  s.events = s.frozen.events.slice();
  s.ply = s.frozen.ply;
  for (const step of s.past) ingestEvents(s, step.events);
}

function undoOne(s: Session): boolean {
  const step = s.past.pop();
  if (!step) return false;
  const { before, ...played } = step;
  s.future.push({ ...played, after: s.game });
  s.game = before;
  s.botSeq = step.botSeqBefore;
  s.actions.length -= 1 + (step.reseeds?.length ?? 0);
  s.suppressFloater = true;
  rebuildDerived(s);
  return true;
}

function redoOne(s: Session): boolean {
  const item = s.future.pop();
  if (!item) return false;
  const { after, ...played } = item;
  s.past.push({ ...played, before: s.game });
  s.game = after;
  s.botSeq = item.human ? item.botSeqBefore : item.botSeqBefore + 1;
  s.actions.push(...(item.reseeds ?? []), item.action);
  s.suppressFloater = true;
  rebuildDerived(s);
  return true;
}

/**
 * Undo. Hotseat / watch: one NeutralAction (one choose pick is one step).
 * Vs-bot: one jump to the human's previous decision (bot actions in between
 * ride along on the redo stack).
 */
export function undo(s: Session): boolean {
  if (!s.past.length) return false;
  if (s.cfg.mode === "watch") return undoOne(s);
  if (s.cfg.mode === "vs-bot") return undoToHumanDecision(s);
  return undoOne(s);
}

function undoToHumanDecision(s: Session): boolean {
  const lastHuman = s.past.map((p) => p.human).lastIndexOf(true);
  if (lastHuman < 0) {
    let moved = false;
    while (s.past.length) {
      undoOne(s);
      moved = true;
    }
    return moved;
  }
  const n = s.past.length - lastHuman;
  let moved = false;
  for (let i = 0; i < n; i++) {
    if (!undoOne(s)) break;
    moved = true;
  }
  return moved;
}

/**
 * Redo. Hotseat / watch: one NeutralAction (one choose pick is one step).
 * Vs-bot: the human action plus the bot replies that rode with the matching
 * undo, replayed from stored snapshots (no new `botAction` roll).
 */
export function redo(s: Session): boolean {
  if (!s.future.length) return false;
  if (s.cfg.mode === "watch") return redoOne(s);
  if (s.cfg.mode === "vs-bot") return redoToHumanDecision(s);
  return redoOne(s);
}

function redoToHumanDecision(s: Session): boolean {
  if (!redoOne(s)) return false;
  while (s.future.length && !s.future[s.future.length - 1]!.human) {
    if (!redoOne(s)) break;
  }
  return true;
}

export function setCheckpoint(s: Session): void {
  if (s.checkpoint) s.checkpoint.game.free();
  s.rerolls = 0;
  s.checkpoint = {
    game: s.game.clone(),
    actions: s.actions.slice(),
    events: s.events.slice(),
    played: { a: s.played.a.slice(), b: s.played.b.slice() },
    ply: s.ply,
    botSeq: s.botSeq,
    turn: s.game.turn(),
  };
}

export function restoreCheckpoint(s: Session): boolean {
  if (!s.checkpoint) return false;
  s.past.forEach((p) => p.before.free());
  s.future.forEach((f) => f.after.free());
  s.past = [];
  s.future = [];
  s.game.free();
  s.game = s.checkpoint.game.clone();
  s.actions = s.checkpoint.actions.slice();
  s.events = s.checkpoint.events.slice();
  s.played = { a: s.checkpoint.played.a.slice(), b: s.checkpoint.played.b.slice() };
  s.ply = s.checkpoint.ply;
  s.botSeq = s.checkpoint.botSeq;
  s.frozen = {
    events: s.checkpoint.events.slice(),
    played: { a: s.checkpoint.played.a.slice(), b: s.checkpoint.played.b.slice() },
    ply: s.checkpoint.ply,
  };
  s.rerolls = 0;
  s.suppressFloater = true;
  return true;
}

/** Restore the checkpoint on a new RNG branch. `n` is 1-based since last F6. */
export function rerollCheckpoint(s: Session): boolean {
  if (!s.checkpoint) return false;
  const next = s.rerolls + 1;
  if (!restoreCheckpoint(s)) return false;
  s.rerolls = next;
  const seed = rerollSeed(s.cfg.seed, next);
  s.game.reseed(seed.toString());
  s.actions.push({ reseed: seed.toString() });
  s.suppressFloater = true;
  return true;
}

export function checkpointStatusText(s: Session | null): string {
  if (!s?.checkpoint) return "Checkpoint: none";
  return `Checkpoint: T${s.checkpoint.turn} · rerolls ${s.rerolls}`;
}

export type ToPositionLogMeta = {
  name?: string;
  savedAt?: string;
  /** Export / Save Pos: append redo tail and set `at`. Off by default (bot payloads). */
  includeRedoTail?: boolean;
};

export function toPositionLog(s: Session, meta?: ToPositionLogMeta): PositionLog {
  const applied = s.actions.slice();
  let actions = applied;
  let at: number | undefined;
  if (meta?.includeRedoTail && s.future.length > 0) {
    // future is a stack: undo pushes, redo pops from the end — export oldest-first.
    const tail = s.future.slice().reverse().flatMap((f) => [...(f.reseeds ?? []), f.action]);
    actions = [...applied, ...tail];
    at = applied.length;
  }
  const log: PositionLog = {
    v: 1,
    kind: "replay-log",
    seed: s.cfg.seed.toString(),
    deckA: s.cfg.deckA,
    deckB: s.cfg.deckB,
    deckAId: s.cfg.deckAId,
    deckBId: s.cfg.deckBId,
    first: s.cfg.first,
    actions,
    name: meta?.name,
    turn: s.game.turn(),
    savedAt: meta?.savedAt ?? new Date().toISOString(),
  };
  if (at !== undefined) log.at = at;
  if (s.cfg.boundaryDeaths) log.boundaryDeaths = s.cfg.boundaryDeaths;
  return log;
}

export type ReplayPositionResult = { session: Session; warning?: string };

function resolveReplayAt(log: PositionLog): { targetAt: number; warning?: string } {
  if (log.at === undefined) {
    return { targetAt: log.actions.length };
  }
  const at = log.at;
  if (!Number.isInteger(at) || at < 0 || at > log.actions.length) {
    return {
      targetAt: log.actions.length,
      warning: `Invalid at=${String(at)}; opened at end (${log.actions.length} steps).`,
    };
  }
  for (let i = at; i < log.actions.length; i++) {
    if (isReseedStep(log.actions[i]!)) {
      return {
        targetAt: log.actions.length,
        warning: `Reseed in redo tail; opened at end (${log.actions.length} steps).`,
      };
    }
  }
  return { targetAt: at };
}

export function replayPosition(log: PositionLog): ReplayPositionResult {
  const { targetAt, warning: atWarning } = resolveReplayAt(log);
  const s = createSession({
    seed: BigInt(log.seed),
    deckA: log.deckA,
    deckB: log.deckB,
    deckAId: log.deckAId,
    deckBId: log.deckBId,
    first: log.first,
    mode: "hotseat",
    humanSide: "a",
    hideBotHand: false,
    policyA: "random",
    policyB: "random",
    boundaryDeaths: log.boundaryDeaths,
  });
  for (const step of log.actions) {
    if (isReseedStep(step)) {
      s.game.reseed(String(step.reseed));
      s.actions.push({ reseed: String(step.reseed) });
    } else {
      applyAction(s, step);
    }
  }
  let warning = atWarning;
  if (targetAt < log.actions.length) {
    const wantedAt = targetAt;
    while (s.actions.length > targetAt && s.past.length > 0) {
      undoOne(s);
    }
    if (s.actions.length > targetAt) {
      const msg = `Step ${wantedAt} is beyond the ${HISTORY_LIMIT}-step undo window; opened at step ${s.actions.length}.`;
      warning = warning ? `${warning} ${msg}` : msg;
    }
  }
  s.suppressFloater = true;
  return { session: s, warning };
}

/**
 * A match that is over, before its first step: all of it waits on redo, however long it is. It ends early where the
 * engine no longer takes a step, as in a match from before a change of rules.
 */
export function replaySession(cfg: SessionConfig, log: readonly LogStep[]): Session {
  const s = createSession({ ...cfg, mode: "replay" });
  let game = s.game;
  let botSeqBefore = 0;
  let reseeds: ReseedStep[] = [];
  for (const action of log) {
    if (isReseedStep(action)) {
      reseeds.push(action);
      continue;
    }
    const after = game.clone();
    for (const { reseed } of reseeds) after.reseed(String(reseed));
    const human = after.acting() === cfg.humanSide;
    try {
      const events = JSON.parse(after.apply(JSON.stringify(action))) as EngineEvent[];
      s.future.push({ after, action, events, human, botSeqBefore, reseeds });
    } catch {
      after.free();
      break;
    }
    if (!human) botSeqBefore += 1;
    reseeds = [];
    game = after;
  }
  s.future.reverse();
  return s;
}

/**
 * To the position after `at` steps of the log, as far as undo and redo reach. New luck is no position of its own: it
 * comes with the move after it.
 */
export function goTo(s: Session, at: number): boolean {
  const from = s.actions.length;
  const next = () => s.actions.length + (s.future.at(-1)?.reseeds?.length ?? 0) + 1;
  while (s.actions.length > at && undoOne(s));
  while (next() <= at && redoOne(s));
  return s.actions.length !== from;
}

/** The match as far as it stands, to be played on in another way while `s` stays as it is. Until then redo knows how it went on. */
export function branchOff(s: Session, change: Partial<SessionConfig>): Session {
  const branch = createSession({ ...s.cfg, ...change });
  branch.game.free();
  branch.game = s.game.clone();
  branch.past = s.past.map((step) => ({ ...step, before: step.before.clone() }));
  branch.future = s.future.map((step) => ({ ...step, after: step.after.clone() }));
  branch.actions = s.actions.slice();
  branch.botSeq = s.botSeq;
  rebuildDerived(branch);
  return branch;
}

export function isHumanActing(s: Session): boolean {
  const acting = s.game.acting() as PlayerId;
  if (s.cfg.mode === "hotseat") return true;
  if (s.cfg.mode === "watch" || s.cfg.mode === "replay") return false;
  return acting === s.cfg.humanSide;
}

export function botPolicyFor(s: Session, who: PlayerId): string {
  return who === "a" ? s.cfg.policyA : s.cfg.policyB;
}

/** Menu policy with Max turn-time guard applied for the current decision. */
export function runtimeBotPolicyFor(s: Session): string {
  const acting = s.game.acting() as PlayerId;
  const menu = botPolicyFor(s, acting);
  return decisionPolicyForMenu(menu, s.game.phase());
}

export function nextBotSeed(s: Session): bigint {
  const seed = s.cfg.seed + BigInt(s.botSeq);
  s.botSeq += 1;
  return seed;
}

export function botStepWithSeed(s: Session, seed: bigint): EngineEvent[] {
  const policy = stripBestofForFallback(runtimeBotPolicyFor(s), "main botAction");
  const action = JSON.parse(s.game.botAction(policy, seed.toString())) as NeutralAction;
  return applyAction(s, action, { human: false });
}

export function botStep(s: Session): EngineEvent[] {
  return botStepWithSeed(s, nextBotSeed(s));
}

export function localBotRequestBody(
  s: Session,
  policy: string,
  botSeed: string,
): {
  seed: string;
  deckA: string;
  deckB: string;
  first: string;
  actions: LogStep[];
  policy: string;
  botSeed: string;
  hash: string;
  boundaryDeaths?: "rulebook" | "as_recorded";
} {
  const log = toPositionLog(s);
  return {
    seed: log.seed,
    deckA: JSON.stringify(log.deckA),
    deckB: JSON.stringify(log.deckB),
    first: log.first,
    actions: log.actions,
    policy,
    botSeed,
    hash: s.game.hash(),
    ...(s.cfg.boundaryDeaths ? { boundaryDeaths: s.cfg.boundaryDeaths } : {}),
  };
}

export async function botStepRemote(
  s: Session,
  endpoint: string,
  opts?: { isCurrent?: () => boolean },
): Promise<EngineEvent[]> {
  const seed = nextBotSeed(s);
  const policy = runtimeBotPolicyFor(s);
  lastLocalBotMeta = { usedRemote: false };
  if (!policy.startsWith("h0")) {
    return botStepWithSeed(s, seed);
  }
  const sentHash = s.game.hash();
  const sentActions = s.actions.length;
  const sentBotSeq = s.botSeq;
  const dropStale = (): boolean => {
    if (opts?.isCurrent && !opts.isCurrent()) {
      lastLocalBotMeta = { usedRemote: false, stale: true };
      return true;
    }
    try {
      if (
        s.game.hash() !== sentHash ||
        s.actions.length !== sentActions ||
        s.botSeq !== sentBotSeq
      ) {
        lastLocalBotMeta = { usedRemote: false, stale: true };
        return true;
      }
    } catch {
      lastLocalBotMeta = { usedRemote: false, stale: true };
      return true;
    }
    return false;
  };
  try {
    const res = await fetch(endpoint, {
      method: "POST",
      headers: { "content-type": "application/json" },
      body: JSON.stringify({
        ...localBotRequestBody(s, policy, seed.toString()),
        hash: sentHash,
      }),
      signal: AbortSignal.timeout(90_000),
    });
    if (!res.ok) {
      const text = await res.text().catch(() => "");
      throw new Error(text || `${res.status} ${res.statusText}`);
    }
    const data = (await res.json()) as {
      action?: NeutralAction;
      ms?: number;
      value?: number;
    };
    if (!data.action || typeof data.action !== "object") {
      throw new Error("server returned no action");
    }
    if (dropStale()) return [];
    const events = applyAction(s, data.action, { human: false });
    const ms = typeof data.ms === "number" && Number.isFinite(data.ms) ? data.ms : null;
    const value = typeof data.value === "number" && Number.isFinite(data.value) ? data.value : null;
    lastLocalBotMeta = { usedRemote: true, ms, value };
    return events;
  } catch (err) {
    if (dropStale()) return [];
    const reason = err instanceof Error ? err.message : String(err);
    lastLocalBotMeta = { usedRemote: false, error: reason };
    console.warn(`local bot server failed, falling back to wasm: ${reason}`);
    return botStepWithSeed(s, seed);
  }
}

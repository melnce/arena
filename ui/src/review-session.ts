/** Post-game review: run turns in the background, abort on close/rematch. */

import {
  configuredBotCores,
  makeReviewBenchPool,
  terminateBenchWorkers,
} from "./bot-client.ts";
import { FULL_REVIEW, QUICK_REVIEW, type ReviewEffort } from "./review-spec.ts";
import {
  deckJson,
  humanTurnsFromLog,
  makeGameFromLog,
  reviewTurn,
  type Decision,
  type HumanTurnSpan,
  type ReviewLog,
} from "./review-driver.ts";
import { lineTextOnGame, sameLineText } from "./review-line.ts";
import { formatCostLabel, mostExpensive, summaryLine } from "./review-values.ts";
import type { NeutralAction, PlayerId, SessionConfig } from "./types.ts";
import type { Session } from "./session.ts";
import { isReseedStep, type LogStep } from "./types.ts";

let effort: ReviewEffort & { cores?: number } = FULL_REVIEW;
let generation = 0;
let running = false;

export type ReviewRowView = Decision & {
  /** Its turn, and what it follows if it is not the first in it. */
  name: string;
  costText: string;
  note?: string;
  you: string;
  better: string;
  expensive: boolean;
};

export type ReviewUiState = {
  key: string;
  /** Every decision looked at so far. Not each has a row of its own (`hasRow`). */
  rows: ReviewRowView[];
  /** Turns. */
  total: number;
  done: number;
  summary: string;
  running: boolean;
};

let cache: {
  key: string;
  log: ReviewLog;
  positionActions: LogStep[];
  cfg: Pick<SessionConfig, "seed" | "deckA" | "deckB" | "deckAId" | "deckBId" | "first" | "humanSide">;
  spans: HumanTurnSpan[];
  rows: ReviewRowView[];
  /** Turns looked at to their end. */
  done: Set<number>;
} | null = null;

function cacheKey(seed: string, nActions: number, human: PlayerId): string {
  return `${seed}:${nActions}:${human}`;
}

export function quickReviewsForTest(cores: number): void {
  effort = { ...QUICK_REVIEW, cores };
}

export function reviewSpec(): string {
  return effort.spec;
}

export function isReviewRunning(): boolean {
  return running;
}

export function abortReview(): void {
  generation += 1;
  running = false;
  terminateBenchWorkers();
}

export function clearReviewCache(): void {
  abortReview();
  cache = null;
}

function sessionLog(s: Session): ReviewLog {
  return {
    seed: s.cfg.seed.toString(),
    deckA: deckJson(s.cfg.deckA),
    deckB: deckJson(s.cfg.deckB),
    first: s.cfg.first,
    actions: s.actions.slice(),
    human: s.cfg.humanSide,
  };
}

function textForLine(log: ReviewLog, startAt: number, actions: LogStep[]): string {
  if (actions.length === 0) return "";
  const g = makeGameFromLog(log.seed, log.deckA, log.deckB, log.first, log.actions, startAt);
  try {
    return lineTextOnGame(g, actions);
  } finally {
    g.free();
  }
}

function rowOf(log: ReviewLog, d: Decision): ReviewRowView {
  const label = formatCostLabel(d.cost);
  const luck = d.after == null ? "" : textForLine(log, d.after, [log.actions[d.after]!]);
  return {
    ...d,
    name: d.after == null ? String(d.turn) : `${d.turn} after ${luck || "luck"}`,
    costText: label.cost,
    note: label.note,
    you: d.same ? sameLineText() : textForLine(log, d.startAt, d.hisSteps),
    better: d.same ? "" : textForLine(log, d.startAt, d.botActions),
    expensive: false,
  };
}

export function reviewUiSnapshot(): ReviewUiState | null {
  if (!cache) return null;
  const top = mostExpensive(cache.rows);
  return {
    key: cache.key,
    rows: cache.rows.map((r) => ({ ...r, expensive: top.includes(r) })),
    total: cache.spans.length,
    done: cache.done.size,
    summary: summaryLine(cache.rows),
    running,
  };
}

export function reviewPositionLog(): {
  seed: string;
  deckA: Record<string, number>;
  deckB: Record<string, number>;
  deckAId: string;
  deckBId: string;
  first: string;
  actions: LogStep[];
  humanSide: PlayerId;
} | null {
  if (!cache) return null;
  return {
    seed: cache.cfg.seed.toString(),
    deckA: cache.cfg.deckA,
    deckB: cache.cfg.deckB,
    deckAId: cache.cfg.deckAId,
    deckBId: cache.cfg.deckBId,
    first: cache.cfg.first,
    actions: cache.positionActions,
    humanSide: cache.cfg.humanSide,
  };
}

export async function startReview(
  s: Session,
  onUpdate: (state: ReviewUiState) => void,
): Promise<void> {
  const log = sessionLog(s);
  const key = cacheKey(log.seed, log.actions.length, log.human);
  if (!cache || cache.key !== key) {
    cache = {
      key,
      log,
      positionActions: s.actions.slice(),
      cfg: {
        seed: s.cfg.seed,
        deckA: { ...s.cfg.deckA },
        deckB: { ...s.cfg.deckB },
        deckAId: s.cfg.deckAId,
        deckBId: s.cfg.deckBId,
        first: s.cfg.first,
        humanSide: s.cfg.humanSide,
      },
      spans: humanTurnsFromLog(
        log.seed,
        log.deckA,
        log.deckB,
        log.first,
        log.actions,
        log.human,
      ),
      rows: [],
      done: new Set(),
    };
  }
  const { spans, rows, done } = cache;
  const gen = ++generation;
  running = true;
  const { spec, deals, cores = configuredBotCores() } = effort;
  const abort = () => generation !== gen;
  const snap = () => {
    const st = reviewUiSnapshot();
    if (st) onUpdate(st);
  };
  const poolAt = (at: number) =>
    poolAfter(log, at, spec, cores).catch((err) => {
      if (!abort()) console.debug("review pool prepare failed, using main thread", err);
      return null;
    });
  snap();
  try {
    for (const span of spans) {
      if (done.has(span.turn)) continue;
      const known = rows.filter((r) => r.turn === span.turn);
      for await (const decision of reviewTurn(log, span, { spec, deals, poolAt, abort }, known)) {
        rows.push(rowOf(log, decision));
        snap();
      }
      if (abort()) return;
      done.add(span.turn);
      snap();
    }
  } catch (err) {
    if (!abort()) throw err;
  } finally {
    if (!abort()) {
      running = false;
      terminateBenchWorkers();
      snap();
    }
  }
}

/** Workers that hold the match as it was after its first `at` steps. */
async function poolAfter({ human: _, ...log }: ReviewLog, at: number, spec: string, cores: number) {
  const actions = log.actions.slice(0, at);
  const game = makeGameFromLog(log.seed, log.deckA, log.deckB, log.first, actions);
  try {
    return await makeReviewBenchPool({ ...log, actions, hash: game.hash() }, spec, cores);
  } finally {
    game.free();
  }
}

export function describeLogActions(
  seed: string,
  deckA: string,
  deckB: string,
  first: string,
  actions: LogStep[],
): Array<{ kind: string; text: string }> {
  const g = makeGameFromLog(seed, deckA, deckB, first, []);
  const out: Array<{ kind: string; text: string }> = [];
  try {
    for (const step of actions) {
      if (isReseedStep(step)) {
        g.reseed(String(step.reseed));
        continue;
      }
      const act = step as NeutralAction;
      const kind = Object.keys(act)[0] ?? "?";
      const text = lineTextOnGame(g, [act]);
      out.push({ kind, text });
      g.apply(JSON.stringify(act));
    }
  } finally {
    g.free();
  }
  return out;
}

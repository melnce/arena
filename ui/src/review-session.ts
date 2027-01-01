/** Post-game review: one match at a time, turn by turn, until it is through or aborted. */

import { makeReviewPool, terminateReviewWorkers } from "./bot-client.ts";
import { FULL_REVIEW, QUICK_REVIEW, type ReviewEffort } from "./review-spec.ts";
import {
  breathe,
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

/** `cores`: null for as many as a review may take. */
export function quickReviewsForTest(cores: number | null): void {
  effort = { ...QUICK_REVIEW, cores: cores ?? undefined };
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
  terminateReviewWorkers();
}

export function clearReviewCache(): void {
  abortReview();
  cache = null;
}

/** A match that is over, as it was played. */
type Match = Pick<Session, "cfg" | "actions">;

export function sessionLog(s: Match): ReviewLog {
  return {
    seed: s.cfg.seed.toString(),
    deckA: deckJson(s.cfg.deckA),
    deckB: deckJson(s.cfg.deckB),
    first: s.cfg.first,
    actions: s.actions.slice(),
    human: s.cfg.humanSide,
    boundaryDeaths: s.cfg.boundaryDeaths,
  };
}

function gameAt(log: ReviewLog, at: number) {
  return makeGameFromLog(log.seed, log.deckA, log.deckB, log.first, log.actions, at, log.boundaryDeaths);
}

/** The table may have been left in the middle of a turn. Then there is no end of it to compare. */
function turnsToReview(log: ReviewLog): HumanTurnSpan[] {
  const { seed, deckA, deckB, first, actions, human, boundaryDeaths } = log;
  const spans = humanTurnsFromLog(seed, deckA, deckB, first, actions, human, boundaryDeaths);
  const end = gameAt(log, actions.length);
  const whole = end.phase() === "terminal" || "end_turn" in (spans.at(-1)?.actions.at(-1) ?? {});
  end.free();
  return whole ? spans : spans.slice(0, -1);
}

function textForLine(log: ReviewLog, startAt: number, actions: LogStep[]): string {
  if (actions.length === 0) return "";
  const g = gameAt(log, startAt);
  try {
    return lineTextOnGame(g, actions);
  } finally {
    g.free();
  }
}

function rowOf(log: ReviewLog, d: Decision, inWords: boolean): ReviewRowView {
  const label = formatCostLabel(d.cost, d.missedLethal);
  const text = (at: number, line: LogStep[]) => (inWords ? textForLine(log, at, line) : "");
  const luck = d.after == null ? "" : text(d.after, [log.actions[d.after]!]);
  return {
    ...d,
    name: d.after == null ? String(d.turn) : `${d.turn} after ${luck || "luck"}`,
    costText: label.cost,
    note: label.note,
    you: d.same ? sameLineText() : text(d.startAt, d.hisSteps),
    better: d.same ? "" : text(d.startAt, d.botActions),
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

type How = {
  /** Decisions of this match that have been looked at before. */
  known?: Decision[];
  /** If there are no workers, it may think on this very thread, which holds up the page. */
  mayHoldUp?: () => boolean;
  /** `name`, `you` and `better` of each row, which take this thread a while. */
  inWords?: boolean;
};

export async function startReview(
  s: Match,
  onUpdate: (state: ReviewUiState) => void,
  { known = [], mayHoldUp = () => true, inWords = true }: How = {},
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
      spans: turnsToReview(log),
      rows: known.map((decision) => rowOf(log, decision, inWords)),
      done: new Set(),
    };
  }
  const { spans, rows, done } = cache;
  const gen = ++generation;
  running = true;
  const { cores, ...how } = effort;
  const abort = () => generation !== gen;
  const snap = () => {
    const st = reviewUiSnapshot();
    if (st) onUpdate(st);
  };
  const poolAt = (at: number) =>
    poolAfter(log, at, how.spec, cores).catch((err) => {
      if (abort() || !mayHoldUp()) throw err;
      console.debug("review pool prepare failed, using main thread", err);
      return null;
    });
  snap();
  try {
    for (const span of spans) {
      if (done.has(span.turn)) continue;
      const known = rows.filter((r) => r.turn === span.turn);
      for await (const decision of reviewTurn(log, span, { ...how, poolAt, abort }, known)) {
        await breathe();
        const row = rowOf(log, decision, inWords);
        await breathe();
        if (abort()) return;
        rows.push(row);
        snap();
        await breathe();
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
      terminateReviewWorkers();
      snap();
    }
  }
}

/** Workers that hold the match as it was after its first `at` steps. */
export async function poolAfter(log: ReviewLog, at: number, spec: string, cores?: number) {
  const { human: _, ...match } = log;
  const game = gameAt(log, at);
  try {
    return await makeReviewPool({ ...match, actions: log.actions.slice(0, at), hash: game.hash() }, spec, cores);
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

/** Post-game review: run turns in the background, abort on close/rematch. */

import {
  configuredBotCores,
  makeReviewBenchPool,
  terminateBenchWorkers,
} from "./bot-client.ts";
import { REVIEW_SPEC } from "./review-spec.ts";
import {
  deckJson,
  humanTurnsFromLog,
  makeGameFromLog,
  reviewOneTurn,
  type HumanTurnSpan,
  type ReviewLog,
  type ReviewTurnResult,
} from "./review-driver.ts";
import { lineTextOnGame, sameLineText } from "./review-line.ts";
import {
  formatCostLabel,
  mostExpensiveTurns,
  summaryLine,
  type RankedTurn,
} from "./review-values.ts";
import type { NeutralAction, PlayerId, SessionConfig } from "./types.ts";
import type { Session } from "./session.ts";
import { isReseedStep, type LogStep } from "./types.ts";

export const TEST_REVIEW_SPEC =
  "h0:nodes=800,k=2,alloc=world,threads=1,horizon=1,deal=block,tt=0,plans=4,planw=4,planin=12,rounds=2,roundw=8,roundp=8,roundin=12,roundbot=h0-quick-v1,roundshare=0.65/0.85/0.45/0.75/0.7,roundn0=8";

let specOverride: string | null = null;
let coresOverride: number | null = null;
let generation = 0;
let running = false;

export type ReviewRowView = {
  turn: number;
  startAt: number;
  same: boolean;
  cost: number;
  costText: string;
  note?: string;
  you: string;
  better: string;
  /** Both lines move by move, from `startAt` on. */
  hisSteps: LogStep[];
  botActions: NeutralAction[];
  expensive: boolean;
  ms: number;
};

export type ReviewUiState = {
  key: string;
  rows: ReviewRowView[];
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
  byTurn: Map<number, ReviewRowView>;
} | null = null;

function cacheKey(seed: string, nActions: number, human: PlayerId): string {
  return `${seed}:${nActions}:${human}`;
}

export function setReviewSpecForTest(spec: string | null): void {
  specOverride = spec;
}

export function setReviewCoresForTest(n: number | null): void {
  coresOverride = n;
}

export function reviewSpec(): string {
  return specOverride ?? REVIEW_SPEC;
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

function rowFromResult(log: ReviewLog, r: ReviewTurnResult): ReviewRowView {
  const label = formatCostLabel(r.same ? 0 : r.cost);
  return {
    turn: r.turn,
    startAt: r.startAt,
    same: r.same,
    cost: r.same ? 0 : r.cost,
    costText: label.cost,
    note: label.note,
    you: r.same ? sameLineText() : textForLine(log, r.startAt, r.hisSteps),
    better: r.same ? "" : textForLine(log, r.startAt, r.botActions),
    hisSteps: r.hisSteps,
    botActions: r.botActions,
    expensive: false,
    ms: r.ms,
  };
}

function markExpensive(rows: ReviewRowView[]): ReviewRowView[] {
  const ranked: RankedTurn[] = rows.map((r) => ({ turn: r.turn, cost: r.cost }));
  const top = new Set(mostExpensiveTurns(ranked, 3).map((t) => t.turn));
  return rows.map((r) => ({ ...r, expensive: top.has(r.turn) }));
}

export function reviewUiSnapshot(): ReviewUiState | null {
  if (!cache) return null;
  const rows = markExpensive([...cache.byTurn.values()].sort((a, b) => a.turn - b.turn));
  return {
    key: cache.key,
    rows,
    total: cache.spans.length,
    done: rows.length,
    summary: summaryLine(rows),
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
      byTurn: new Map(),
    };
  }
  const gen = ++generation;
  running = true;
  const spec = reviewSpec();
  const cores = coresOverride ?? configuredBotCores();
  const snap = () => {
    const st = reviewUiSnapshot();
    if (st) onUpdate(st);
  };
  snap();
  try {
    for (const span of cache.spans) {
      if (generation !== gen) return;
      if (cache.byTurn.has(span.turn)) {
        snap();
        continue;
      }
      const atS = makeGameFromLog(
        log.seed,
        log.deckA,
        log.deckB,
        log.first,
        log.actions,
        span.startAt,
      );
      let hash: string;
      try {
        hash = atS.hash();
      } finally {
        atS.free();
      }
      let pool: Awaited<ReturnType<typeof makeReviewBenchPool>> | undefined;
      try {
        pool = await makeReviewBenchPool(
          {
            seed: log.seed,
            deckA: log.deckA,
            deckB: log.deckB,
            first: log.first,
            actions: log.actions.slice(0, span.startAt),
            hash,
          },
          spec,
          cores,
        );
      } catch (err) {
        if (generation !== gen) return;
        console.debug("review pool prepare failed, using main thread", err);
      }
      if (generation !== gen) return;
      let result: ReviewTurnResult;
      try {
        result = await reviewOneTurn(log, span, spec, {
          pool,
          abort: () => generation !== gen,
        });
      } catch (err) {
        if (generation !== gen) return;
        if (err instanceof Error && err.message === "review aborted") return;
        throw err;
      }
      if (generation !== gen) return;
      cache.byTurn.set(span.turn, rowFromResult(log, result));
      snap();
    }
  } finally {
    if (generation === gen) {
      running = false;
      terminateBenchWorkers();
      snap();
    }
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

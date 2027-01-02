/** One bot decision, wherever it is computed: PC server, worker pool, or this thread. */
import {
  botStepMainFallback,
  botStepWorker,
  lastBotWorkerStepMeta,
  policyUsesWorker,
  shouldUseBotWorker,
} from "../../../src/bot-client.ts";
import { recordBotStep, type BotBackend } from "../../../src/captures.ts";
import {
  botStep,
  botStepRemote,
  lastLocalBotStepMeta,
  nextBotSeed,
  runtimeBotPolicyFor,
  type Session,
} from "../../../src/session.ts";
import type { EngineEvent } from "../../../src/types.ts";
import { LOCAL_SERVER, type LocalServer } from "./local-server.ts";

export type BotStep = {
  events: EngineEvent[];
  /** The position moved on while the bot was thinking; nothing was played. */
  stale: boolean;
};

type Source = "server" | "worker" | "main";

export function botSource(s: Session, server: LocalServer): Source {
  if (server.servesTurnOf(s)) return "server";
  return shouldUseBotWorker(s) ? "worker" : "main";
}

export async function takeBotStep(
  s: Session,
  server: LocalServer,
  source: Source,
  isCurrent: () => boolean,
): Promise<BotStep> {
  const played = s.actions.length;
  const step = await decide(s, source, isCurrent);
  if (source === "server") server.gameError = lastLocalBotStepMeta().error ?? server.gameError;
  if (!step.stale && isCurrent() && s.actions.length > played) note(s, source, played);
  return step;
}

async function decide(s: Session, source: Source, isCurrent: () => boolean): Promise<BotStep> {
  if (source === "server") {
    const events = await botStepRemote(s, `${LOCAL_SERVER}/bot`, { isCurrent });
    return { events, stale: !!lastLocalBotStepMeta().stale };
  }
  if (source === "worker") {
    const events = await botStepWorker(s, { isCurrent });
    return { events, stale: !!lastBotWorkerStepMeta().stale };
  }
  if (s.game.phase() !== "mulligan" && policyUsesWorker(runtimeBotPolicyFor(s))) {
    const events = await botStepMainFallback(s, nextBotSeed(s), { isCurrent });
    return { events, stale: !!lastBotWorkerStepMeta().stale };
  }
  return { events: botStep(s), stale: false };
}

/** Which backend decided the step at `ply`, for the uploaded game record. */
function note(s: Session, source: Source, ply: number): void {
  const worker = lastBotWorkerStepMeta();
  const local = lastLocalBotStepMeta();
  let backend: BotBackend = "main";
  let ms: number | null = null;
  let value: number | null = null;
  let error: string | null = null;
  if (source === "server" && local.usedRemote) {
    backend = "server";
    ms = local.ms ?? null;
    value = local.value ?? null;
  } else if (source === "worker") {
    backend = worker.backend ?? "worker";
    ms = worker.ms ?? null;
    error = worker.error ?? null;
  } else if (source === "main" && worker.backend === "main") {
    error = worker.error ?? null;
  }
  recordBotStep(s, backend, ms, value, error, ply);
}

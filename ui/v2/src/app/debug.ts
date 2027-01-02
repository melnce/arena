/** `window.__arena2`: what the browser tests drive. Not used by the client itself. */
import { isBotWorkerThinking, lastBotWorkerStepMeta } from "../../../src/bot-client.ts";
import { quickReviewsForTest } from "../../../src/review-session.ts";
import { QUICK_OPENING_SPEC, QUICK_REVIEW } from "../../../src/review-spec.ts";
import { toPositionLog } from "../../../src/session.ts";
import type { NeutralAction, PlayerId, PositionLog, SessionConfig } from "../../../src/types.ts";
import type { App } from "../view/context.ts";

export type Hooks = ReturnType<typeof hooks>;

export function exposeDebug(app: App): void {
  window.__arena2 = hooks(app);
}

function hooks({ match, settings, screen, review, trainer, turnTrainer, backlog, odds, history, playback }: App) {
  const need = () => {
    if (!match.session) throw new Error("no match");
    return match.session;
  };
  return {
    match,
    playback,
    settings,
    screen,
    review,
    trainer,
    turnTrainer,
    backlog,
    odds,
    history,
    start: (cfg: Omit<SessionConfig, "seed"> & { seed: string }) => match.start({ ...cfg, seed: BigInt(cfg.seed) }),
    hash: () => match.session?.game.hash() ?? "",
    full: () => match.state.get().snap?.full ?? null,
    legal: () => match.state.get().snap?.legal ?? [],
    /** Everything played so far, by both sides. */
    actions: () => need().actions.slice(),
    act: (action: NeutralAction) => match.act(action),
    /** What a policy would do here, without doing it. */
    botAction: (policy: string, seed: string) => JSON.parse(need().game.botAction(policy, seed)) as NeutralAction,
    exportLog: () => toPositionLog(need(), { includeRedoTail: true }),
    load: (log: PositionLog) => match.load(log),
    /** Makes a loaded position a match against the bot from here on. */
    armBot: (humanSide: PlayerId, policy: string) => {
      Object.assign(need().cfg, { mode: "vs-bot", humanSide, policyA: policy, policyB: policy, hideBotHand: true });
      // Paint only. Undo/redo jumps off the result, and the way back can hide it while playback is busy.
      match.refresh();
      playback.finish();
      void match.runBots();
    },
    /** Reviews with a quick look at each decision instead of the bot's full strength. `cores`: null for as many as it may take. */
    quickReviews: (cores: number | null = 1) => {
      quickReviewsForTest(cores);
      review.effort = { cores: cores ?? undefined, deals: 32, spec: QUICK_OPENING_SPEC };
      turnTrainer.effort = { ...QUICK_REVIEW, cores: cores ?? undefined, ahead: 16 };
      odds.effort = { policy: "random", tries: 4, cores: cores ?? undefined };
    },
    lastBotWorkerStep: () => lastBotWorkerStepMeta(),
    botThinking: () => isBotWorkerThinking(),
  };
}

declare global {
  interface Window {
    __arena2?: Hooks;
  }
}

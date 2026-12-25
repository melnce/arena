import init, { Game, botPolicies, bundleInfo, version } from "../pkg/arena_wasm.js";
import { publicUrl } from "./base.ts";
import { catalogIds, decks, loadCatalog, lookupText, parseDeckJson } from "./catalog.ts";
import { clearFloaters, reflashDamage, spawnFloaters } from "./fct.ts";
import { bindPointer } from "./input.ts";
import { sessionBoardInfo, sessionHandInfo, sessionPlayerInfo } from "./info.ts";
import * as L from "./legal.ts";
import {
  bindTooltips,
  render,
  resetZoneCache,
  type Pending,
  type RenderHooks,
} from "./render.ts";
import { byId } from "./render/ids.ts";
import { benchResult, initBenchUi } from "./bench.ts";
import {
  captureBotMetaForTests,
  storeCaptureNowForTest,
  captureQueueStats,
  flushCaptures,
  initCaptures,
  initCapturesSettingsUi,
  onGameEnd,
  onSessionStart,
  recordBotStep,
  setCaptureSessionRef,
  type BotBackend,
} from "./captures.ts";
import {
  autoBotCores,
  botPoolState,
  botStepMainFallback,
  botStepWorker,
  policyUsesWorker,
  botWorkerEnabled,
  botWorkerState,
  isBotWorkerThinking,
  lastBotWorkerStepMeta,
  persistBotCoresChoice,
  prewarmBotWorker,
  resetBotWorkerGameState,
  resetBestofDriver,
  resetPlansDriver,
  bestofThinkingProgress,
  lastBestofTrace,
  lastPlansTrace,
  lastBestofTiming,
  lastBestofCounters,
  setSabotageSwapPlanSeeds,
  setForceSerialBestof,
  setTestGuardAfterPlanSteps,
  setLookAheadEnabled,
  setSabotageLookAhead,
  setSabotageSharedLookEpoch,
  lastLookAhead,
  runLookAheadFakePool,
  benchDecideAtPosition,
  benchPlayBotTurn,
  shouldUseBotWorker,
  terminateBotWorker,
} from "./bot-client.ts";
import {
  abortReview,
  clearReviewCache,
  describeLogActions,
  isReviewRunning,
  reviewPositionLog,
  reviewSpec,
  reviewUiSnapshot,
  setReviewCoresForTest,
  setReviewSpecForTest,
  startReview,
  TEST_REVIEW_SPEC,
} from "./review-session.ts";
import { deckJson } from "./review-driver.ts";
import {
  bindReviewOverlay,
  closeReviewPanel,
  isReviewPanelOpen,
  openReviewPanel,
  paintReviewState,
} from "./review-overlay.ts";
import { lineTextFromSnaps, type LineSnap } from "./review-line.ts";
import {
  applyAction,
  botPolicyFor,
  botStep,
  botStepRemote,
  canRedo,
  canUndo,
  createSession,
  disposeSession,
  isHumanActing,
  lastLocalBotStepMeta,
  legalActions,
  nextBotSeed,
  redo,
  runtimeBotPolicyFor,
  checkpointStatusText,
  replayPosition,
  rerollCheckpoint,
  restoreCheckpoint,
  setCheckpoint,
  toPositionLog,
  undo,
  type Session,
} from "./session.ts";
import { namedCounterValue, renderCard } from "./render/card.ts";
import { rerollSeed } from "./reroll.ts";
import {
  clearBotSpotlight,
  enqueueBotSpotlights,
  resetSpotlightSession,
  spotlightLog,
} from "./spotlight.ts";
import { installAudioUnlock, playTurnPing, turnPingOn, turnPings } from "./sound.ts";
import {
  CUSTOM_SPEC_MENU_VALUE,
  POLICY_CHEAT_H0,
  POLICY_STRONG_H0,
  FULL_STRENGTH_TIME_HINT,
  policyOptionLabel,
  resolveStoredBotPolicy,
  servedFullStrengthTitle,
  STORED_SERVED_CHEAT,
  STORED_SERVED_MAX,
  STORED_SERVED_STRONG,
} from "./policy-labels.ts";
import {
  decisionPolicyForMenu,
  endMaxBotTurn,
  resetMaxTurnGuard,
  setMaxTurnGuardClock,
} from "./max-turn-guard.ts";
import { readShareParams, writeShareParams } from "./share.ts";
import type {
  EngineEvent,
  First,
  LogStep,
  Mode,
  NeutralAction,
  PlayerId,
  PositionLog,
  SessionConfig,
} from "./types.ts";

let session: Session | null = null;
let pending: Pending = null;
let watchPlaying = false;

const LOCAL_BOT_HOST = "http://127.0.0.1:8765";

type LocalBotHealth = {
  strong: string;
  cheat?: string;
  cpus: number | null;
  version: string;
};

let localBot: LocalBotHealth | null = null;
let localBotGameError: string | null = null;
let localBotRemoteCount = 0;
let localBotThinking = false;
let botDecisionPendingSince: number | null = null;
let botThinkingTick: number | null = null;
/** The vs-bot loop that currently owns `session`, or null. */
let botLoopSession: Session | null = null;
/** Bumped on history/session resets; stale `maybeBots` loops skip spotlight enqueue. */
let spotlightEpoch = 0;
/** Session already POSTed to `/game`, or null. Reset in `startSession`. */
let reportedGameFor: Session | null = null;
let watchTimer = 0;
let paintQueued = 0;
const importedDecks = new Map<string, { label: string; cards: Record<string, number> }>();
const savedPositions = new Map<string, PositionLog>();
let positionSeq = 0;
let toastTimer = 0;

const hooks: RenderHooks = {
  onPlay: (player, handPos) => {
    if (!session) return;
    const act = L.playAt(legalActions(session), player, handPos);
    if (act) commit(act);
  },
  onFuse: (player, handPos) => {
    if (!session) return;
    const act = L.fuseAt(legalActions(session), player, handPos);
    if (act) commit(act);
  },
  onEngage: (player, slot) => {
    if (!session) return;
    const act = L.engageAt(legalActions(session), player, slot);
    if (act) commit(act);
  },
  onAttack: (player, slot, target) => {
    if (!session) return;
    const act = legalActions(session).find(
      (a) =>
        "attack" in a &&
        a.attack.player === player &&
        a.attack.attacker_slot === slot &&
        JSON.stringify(a.attack.target) === JSON.stringify(target),
    );
    if (act) commit(act);
  },
  onEvolve: (player, slot, superEvo) => {
    if (!session) return;
    const act = legalActions(session).find(
      (a) =>
        "evolve" in a &&
        a.evolve.player === player &&
        a.evolve.slot === slot &&
        a.evolve.super === superEvo,
    );
    if (act) commit(act);
    pending = null;
  },
  onChooseOpt: (action) => commit(action),
  onConfirm: () => {
    if (!session) return;
    const act = L.confirm(legalActions(session));
    if (act) commit(act);
  },
  onMulliganToggle: (index) => {
    if (!session) return;
    session.mulliganSwap[index] = !session.mulliganSwap[index];
    paint();
  },
  onMulliganConfirm: (player) => {
    if (!session) return;
    const act = L.mulligan(legalActions(session), player, session.mulliganSwap);
    if (act) {
      session.mulliganSwap = [false, false, false, false];
      commit(act);
    }
  },
  onEndTurn: (player) => {
    if (!session) return;
    const act = L.endTurn(legalActions(session), player);
    if (act) commit(act);
  },
  onBonusPp: (player) => {
    if (!session) return;
    const act = L.bonusPp(legalActions(session), player);
    if (act) commit(act);
  },
  onNewGame: () => openSettingsForNewGame(),
  onRematchSame: () => void rematch(true),
  onRematchNew: () => void rematch(false),
  onReviewTurns: undefined,
  onUndo: () => applyHistory(undo),
  pending: null,
  setPending: (p) => {
    pending = p;
    requestPaint();
  },
};

function exposeArena(): void {
  window.__arena = {
    hash: () => session?.game.hash() ?? "",
    canUndo: () => (session ? canUndo(session) : false),
    canRedo: () => (session ? canRedo(session) : false),
    botAction: (policy, seed) => {
      if (!session) throw new Error("no session");
      return session.game.botAction(policy, seed);
    },
    botActionValue: (policy, seed) => {
      if (!session) throw new Error("no session");
      return session.game.botActionValue(policy, seed);
    },
    apply: (actionJson) => {
      if (!session) throw new Error("no session");
      const action = (
        typeof actionJson === "string" ? JSON.parse(actionJson) : actionJson
      ) as NeutralAction;
      const events = applyAction(session, action);
      showCombat(events);
      return events;
    },
    handInfo: (player) => (session ? sessionHandInfo(session, player as PlayerId) : []),
    boardInfo: (player) => (session ? sessionBoardInfo(session, player as PlayerId) : []),
    playerInfo: (player) =>
      session
        ? sessionPlayerInfo(session, player as PlayerId)
        : {
            evolve_unlocked: false,
            super_evolve_unlocked: false,
            evolve_unlock_in: 0,
            super_evolve_unlock_in: 0,
            has_leader_barrier: false,
          },
    full: () => (session ? JSON.parse(session.game.full()) : null),
    legal: () => (session ? JSON.parse(session.game.legal()) : []),
    actions: () => (session ? session.actions : []),
    paintMs: window.__arena?.paintMs,
    watchDelayMs,
    humanSide: () => session?.cfg.humanSide ?? null,
    policies: () => (session ? [session.cfg.policyA, session.cfg.policyB] : null),
    reseed: (seed) => {
      if (!session) throw new Error("no session");
      session.game.reseed(seed);
    },
    exportLog: () => (session ? toPositionLog(session) : null),
    exportPositionLog: () => (session ? toPositionLog(session, { includeRedoTail: true }) : null),
    loadLog: (log) => {
      loadLogSafely(log as PositionLog);
    },
    setCheckpoint: () => {
      if (!session) return;
      setCheckpoint(session);
      refreshCheckpointStatus();
    },
    restoreCheckpoint: () => {
      if (!session) return false;
      const ok = restoreCheckpoint(session);
      if (ok) {
        clearBotSpotlight();
        resetZoneCache();
        paint();
        refreshCheckpointStatus();
      }
      return ok;
    },
    reroll: () => {
      if (!session) return false;
      const ok = rerollCheckpoint(session);
      if (ok) {
        clearBotSpotlight();
        resetZoneCache();
        paint();
        refreshCheckpointStatus();
      }
      return ok;
    },
    rerollSeed: (seed, n) => rerollSeed(typeof seed === "bigint" ? seed : BigInt(seed), n).toString(),
    namedCounterValue,
    rematchSame: () => void rematch(true),
    savedPosition: () => {
      const id = byId<HTMLSelectElement>("positionSelect")?.value;
      return id ? (savedPositions.get(id) ?? null) : null;
    },
    debugGrantCantAttackLeader: (player, slot) => {
      if (!session) throw new Error("no session");
      session.game.debugGrantCantAttackLeader(player, slot);
      requestPaint();
    },
    localBot: () => ({
      badge: botBackendBadgeText(),
      remote: localBotRemoteCount,
      backend: localBot && !localBotGameError ? "server" : "browser",
      error: localBotGameError,
    }),
    botWorker: () => botWorkerState(),
    botPool: () => botPoolState(),
    tryReplayLog: (log) => {
      try {
        replayPosition(log as PositionLog);
        return { ok: true as const };
      } catch (err) {
        return { ok: false as const, error: String(err) };
      }
    },
    armVsBot: (opts: { humanSide: PlayerId; botPolicy: string }) => {
      if (!session) throw new Error("no session");
      session.cfg.mode = "vs-bot";
      session.cfg.humanSide = opts.humanSide;
      if (opts.humanSide === "a") session.cfg.policyB = opts.botPolicy;
      else session.cfg.policyA = opts.botPolicy;
      botLoopSession = null;
      paint();
      void maybeBots();
    },
    setReviewSpec: (spec: string | null) => setReviewSpecForTest(spec),
    setReviewCores: (n: number | null) => setReviewCoresForTest(n),
    reviewSpec: () => reviewSpec(),
    testReviewSpec: () => TEST_REVIEW_SPEC,
    startReview: () => void openTurnsReview(),
    closeReview: () => stopReviewWork(),
    reviewOpen: () => isReviewPanelOpen(),
    reviewActive: () => isReviewRunning(),
    reviewState: () => reviewUiSnapshot(),
    lineText: (actions: NeutralAction[], snaps: LineSnap[]) => lineTextFromSnaps(actions, snaps),
    describeLogActions: (log: {
      seed: string;
      deckA: Record<string, number>;
      deckB: Record<string, number>;
      first: string;
      actions: LogStep[];
    }) =>
      describeLogActions(
        log.seed,
        deckJson(log.deckA),
        deckJson(log.deckB),
        log.first,
        log.actions,
      ),
    setSessionBotPolicy: (spec: string) => {
      if (!session || session.cfg.mode !== "vs-bot") return;
      const human = session.cfg.humanSide;
      if (human === "a") session.cfg.policyB = spec;
      else session.cfg.policyA = spec;
      const selId = human === "a" ? "policyBSelect" : "policyASelect";
      const sel = byId<HTMLSelectElement>(selId);
      if (sel) sel.value = spec;
    },
    benchResult: () => benchResult(),
    catalogIds,
    cardText: (id) => lookupText(id),
    spotlightLog: () => spotlightLog(),
    spotlightEnqueue: (events) => {
      if (!session) throw new Error("no session");
      enqueueBotSpotlights(events as EngineEvent[], session.cfg.humanSide);
    },
    turnPings: () => turnPings(),
    playTurnPing: () => playTurnPing(),
    captures: () => captureQueueStats(),
    flushCaptures: () => flushCaptures(),
    captureBotMeta: () => captureBotMetaForTests(),
    runtimeBotPolicy: () => (session ? runtimeBotPolicyFor(session) : ""),
    decisionPolicyForMenu,
    setMaxTurnGuardClock,
    resetMaxTurnGuard,
    servedMax: () => __SERVED_MAX__,
    servedStrong: () => __SERVED_STRONG__,
    lastBestofTrace: () => lastBestofTrace(),
    lastPlansTrace: () => lastPlansTrace(),
    lastBestofTiming: () => lastBestofTiming(),
    lastBestofCounters: () => lastBestofCounters(),
    setSabotageSwapPlanSeeds,
    setForceSerialBestof,
    setTestGuardAfterPlanSteps,
    setLookAheadEnabled,
    setSabotageLookAhead,
    setSabotageSharedLookEpoch,
    lastLookAhead,
    runLookAheadFakePool,
    autoBotCores,
    benchDecideAtPosition: (body, policy, botSeed, cores, opts) =>
      benchDecideAtPosition(
        body as Parameters<typeof benchDecideAtPosition>[0],
        policy,
        botSeed,
        cores,
        opts,
      ),
    benchPlayBotTurn: (body, policy, botSeed, cores, botSide) =>
      benchPlayBotTurn(
        body as Parameters<typeof benchPlayBotTurn>[0],
        policy,
        botSeed,
        cores,
        botSide,
      ),
    storeCaptureNow: () => storeCaptureNowForTest(),
    mountNamedCounter: (vars) => {
      const host = document.getElementById("blueBoard") ?? document.body;
      const inst = {
        id: 9_900_001,
        card: "10031210",
        name: "Named counter",
        kind: "amulet",
        class: "runecraft",
        cost: 1,
        base_cost: 1,
        attack: 0,
        defense: 0,
        max_defense: 0,
        evolved: false,
        super_evolved: false,
        traits: [] as string[],
        printed_tags: [] as string[],
        granted: null,
        flags: {
          was_fused: false,
          fused_kinds: [] as string[],
          ambush_active: false,
          summoning_sick: false,
          attacked_this_turn: false,
          attacks_left: 0,
          engaged_this_turn: false,
          fused_this_turn: false,
          enhanced: false,
        },
        vars,
        skybound: 0,
        countdown: null,
        spellboost_count: 0,
        tribes: [] as string[],
      };
      const el = renderCard({ inst, elementId: "named-counter-demo", onBoard: true });
      host.appendChild(el);
      return el.id;
    },
  };
}

function paint(): void {
  if (!session) return;
  hooks.pending = pending;
  hooks.onReviewTurns =
    session.cfg.mode === "vs-bot" && session.game.phase() === "terminal"
      ? () => void openTurnsReview()
      : undefined;
  const counter = byId("turnCounter");
  if (counter) counter.dataset.botSeq = String(session.botSeq);
  document.body.dataset.watch = watchPlaying ? "1" : "0";
  render(session, hooks);
  exposeArena();
}

function requestPaint(): void {
  if (paintQueued) return;
  paintQueued = requestAnimationFrame(() => {
    paintQueued = 0;
    paintSafe();
  });
}

/** Undo / redo path — replays stored snapshots; resumes vs-bot when redo stack is empty and the bot is to act. */
function applyHistory(fn: (s: Session) => boolean): void {
  if (!session) return;
  watchPlaying = false;
  window.clearTimeout(watchTimer);
  spotlightEpoch += 1;
  if (!fn(session)) return;
  resetBestofDriver();
  resetPlansDriver();
  clearBotSpotlight();
  clearFloaters();
  resetZoneCache();
  pending = null;
  paint();
  if (
    session.cfg.mode === "vs-bot" &&
    session.future.length === 0 &&
    session.game.phase() !== "terminal" &&
    !isHumanActing(session)
  ) {
    void maybeBots();
  }
}

function paintSafe(): void {
  try {
    paint();
  } catch (err) {
    console.error(err);
  }
}

function commit(action: NeutralAction): void {
  if (!session) return;
  if (session.cfg.mode === "vs-bot") {
    const player = L.actionPlayer(action);
    if (player != null && player !== session.cfg.humanSide) {
      console.debug("vs-bot: ignored action for bot side", action);
      return;
    }
  }
  try {
    const events = applyAction(session, action);
    showCombat(events);
    void maybeBots();
  } catch (err) {
    console.error(err);
    toast(String(err));
  }
}

function floatingTextOn(): boolean {
  const box = byId<HTMLInputElement>("floatingCombatTextToggle");
  return box ? box.checked : true;
}

function shouldReportFinishedGame(): boolean {
  return !localBotQueryOff() && localBotToggleOn() && !!localBot;
}

function reportFinishedGame(s: Session): void {
  if (reportedGameFor === s) return;
  if (s.cfg.mode !== "vs-bot") return;
  if (s.game.phase() !== "terminal") return;
  if (!shouldReportFinishedGame()) return;
  reportedGameFor = s;
  const winner = (s.game.winner() as "a" | "b" | null) ?? null;
  void fetch(`${LOCAL_BOT_HOST}/game`, {
    method: "POST",
    headers: { "content-type": "application/json" },
    body: JSON.stringify({
      ...toPositionLog(s),
      winner,
      humanSide: s.cfg.humanSide,
    }),
    signal: AbortSignal.timeout(2000),
  }).catch((err) => {
    console.debug("local bot /game", err);
  });
}

function showCombat(events: EngineEvent[]): void {
  if (!session) return;
  const show = !session.suppressFloater && floatingTextOn();
  session.suppressFloater = false;
  pending = null;
  if (show) spawnFloaters(events, true);
  paint();
  if (show) reflashDamage(events);
  if (session.cfg.mode === "vs-bot" && session.game.phase() === "terminal") {
    reportFinishedGame(session);
    void onGameEnd(session);
  }
}

function toast(msg: string): void {
  let pill = byId("actionToast");
  if (!pill) {
    pill = document.createElement("div");
    pill.id = "actionToast";
    pill.setAttribute("aria-live", "polite");
    document.body.appendChild(pill);
  }
  window.clearTimeout(toastTimer);
  if (!msg) {
    pill.classList.remove("visible");
    pill.textContent = "";
    return;
  }
  pill.textContent = msg;
  pill.classList.add("visible");
  toastTimer = window.setTimeout(() => pill.classList.remove("visible"), 1800);
}

function humanSideSelectValue(): "a" | "b" | "coin" {
  const v = byId<HTMLSelectElement>("humanSideSelect")?.value ?? "a";
  if (v === "b" || v === "coin") return v;
  return "a";
}

/** Roll coin only here — never from label or policy-sync listeners. */
function rollHumanSide(): PlayerId {
  const v = humanSideSelectValue();
  if (v === "b") return "b";
  if (v === "coin") return Math.random() < 0.5 ? "a" : "b";
  return "a";
}

/** Side used for vs-bot labels and bot-policy sync. Coin does not re-roll. */
function uiHumanSide(): { side: PlayerId; coinPending: boolean } {
  const v = humanSideSelectValue();
  if (v === "a") return { side: "a", coinPending: false };
  if (v === "b") return { side: "b", coinPending: false };
  if (session) return { side: session.cfg.humanSide, coinPending: false };
  return { side: "a", coinPending: true };
}

function formConfig(): SessionConfig {
  const seedRaw = byId<HTMLInputElement>("seedInput")?.value.trim() ?? "";
  const seed = seedRaw ? BigInt(seedRaw) : randomSeed();
  const deckAId = byId<HTMLSelectElement>("blueDeckSelect")!.value;
  const deckBId = byId<HTMLSelectElement>("redDeckSelect")!.value;
  const mode = (byId<HTMLSelectElement>("modeSelect")?.value ?? "hotseat") as Mode;
  const first = (byId<HTMLSelectElement>("firstSelect")?.value ?? "coin") as First;
  return {
    seed,
    deckA: deckCardsResolved(deckAId),
    deckB: deckCardsResolved(deckBId),
    deckAId,
    deckBId,
    first,
    mode,
    humanSide: rollHumanSide(),
    hideBotHand: byId<HTMLInputElement>("hideBotHandToggle")?.checked ?? true,
    policyA: byId<HTMLSelectElement>("policyASelect")?.value ?? "random",
    policyB: byId<HTMLSelectElement>("policyBSelect")?.value ?? "random",
  };
}

/**
 * Sweep2 (`results` / `sweep2/SUMMARY.md`): `h0:nodes=6000` scored
 * 0.562 [0.547, 0.577] over 4 096 games vs current `h0` (reverse seating
 * 0.553 [0.531, 0.574]; +6.2 pt, both seats). Sweep 1's `h0:nodes=4000`
 * was 0.544 [0.529, 0.560]; stacked `depth=4,beam=8,nodes=4000` (0.547)
 * adds nothing over the budget alone. A later setting is a one-line
 * edit here.
 */
const STRONG_H0 = POLICY_STRONG_H0;
const STRONG_H0_TITLE =
  "6 000 search nodes per decision — stronger, ~2× slower; default on desktop";
const CHEAT_H0 = POLICY_CHEAT_H0;
const CHEAT_H0_TITLE =
  "Full information: sees your hand and what is left in both decks — not what will be drawn (draws and random effects stay random). For sparring — not a fair opponent.";
const STANDARD_H0_TITLE = "Default h0 search (~2 000 nodes per decision)";
const RANDOM_POLICY_TITLE = "Uniform random among legal actions";
const FIRST_LEGAL_POLICY_TITLE = "First legal action in engine order";
const CUSTOM_SPEC_STORAGE_KEY = "svwb.customBotSpec";

let vsBotPolicySelectWired = false;
let vsBotPolicyBeforeCustom = "";

function isCheaterPolicy(policy: string): boolean {
  if (!policy.startsWith("h0:")) return false;
  return policy
    .slice(3)
    .split(",")
    .some((part) => part.trim() === "info=all");
}

function selectedVsBotPolicy(): string {
  return byId<HTMLSelectElement>("vsBotPolicy")?.value ?? "";
}

function runningVsBotPolicy(s: Session): string {
  const human = s.cfg.humanSide;
  return botPolicyFor(s, human === "a" ? "b" : "a");
}

/** Menu when idle; running game's bot policy during vs-bot. */
function effectiveVsBotPolicy(): string {
  if (session?.cfg.mode === "vs-bot") return runningVsBotPolicy(session);
  return selectedVsBotPolicy();
}

function browserBotBadgeBase(): string {
  if (!session || session.cfg.mode !== "vs-bot") return "bot: browser";
  return `bot: browser (${runningVsBotPolicy(session)})`;
}

function readCustomBotSpec(): string | null {
  try {
    return localStorage.getItem(CUSTOM_SPEC_STORAGE_KEY);
  } catch {
    return null;
  }
}

function persistCustomBotSpec(spec: string): void {
  try {
    localStorage.setItem(CUSTOM_SPEC_STORAGE_KEY, spec);
  } catch {
    /* quota / private mode */
  }
}

function upsertVsBotCustomOption(sel: HTMLSelectElement, spec: string): void {
  const label = `Custom: ${spec}`;
  let opt = [...sel.options].find((o) => o.value === spec);
  if (!opt) {
    opt = document.createElement("option");
    opt.value = spec;
    opt.textContent = label;
    const prompt = sel.querySelector(`option[value="${CUSTOM_SPEC_MENU_VALUE}"]`);
    if (prompt) sel.insertBefore(opt, prompt);
    else sel.appendChild(opt);
  } else {
    opt.textContent = label;
  }
}

function validateH0BotSpec(spec: string): string | null {
  const t = spec.trim();
  if (t !== "h0" && !t.startsWith("h0:")) {
    return "Policy must be h0 or h0:…";
  }
  const forest = deckCache.get("basic-forest");
  const rune = deckCache.get("basic-rune");
  if (!forest || !rune) return "Decks not loaded yet";
  try {
    const game = new Game("1", JSON.stringify(forest), JSON.stringify(rune), "a");
    game.botAction(t, "1");
    return null;
  } catch (e) {
    return e instanceof Error ? e.message : String(e);
  }
}

function hideCustomBotSpecPanel(restoreSelect = true): void {
  const panel = byId("customBotSpecPanel");
  const err = byId("customBotSpecError");
  if (panel) panel.hidden = true;
  if (err) err.textContent = "";
  if (restoreSelect) {
    const vs = byId<HTMLSelectElement>("vsBotPolicy");
    if (vs && vsBotPolicyBeforeCustom && vs.value === CUSTOM_SPEC_MENU_VALUE) {
      vs.value = vsBotPolicyBeforeCustom;
    }
  }
}

function showCustomBotSpecPanel(): void {
  const vs = byId<HTMLSelectElement>("vsBotPolicy");
  const panel = byId("customBotSpecPanel");
  const input = byId<HTMLInputElement>("customBotSpecInput");
  const err = byId("customBotSpecError");
  if (!vs || !panel || !input) return;
  if (vs.value !== CUSTOM_SPEC_MENU_VALUE) {
    vsBotPolicyBeforeCustom = vs.value;
    vs.value = CUSTOM_SPEC_MENU_VALUE;
  }
  input.value = readCustomBotSpec() ?? input.value.trim();
  if (err) err.textContent = "";
  panel.hidden = false;
  input.focus();
}

async function saveCustomBotSpecFromPanel(): Promise<void> {
  const vs = byId<HTMLSelectElement>("vsBotPolicy");
  const input = byId<HTMLInputElement>("customBotSpecInput");
  const errEl = byId("customBotSpecError");
  if (!vs || !input || !errEl) return;
  await ensureDecks();
  const spec = input.value.trim();
  const validationErr = validateH0BotSpec(spec);
  if (validationErr) {
    errEl.textContent = validationErr;
    return;
  }
  persistCustomBotSpec(spec);
  upsertVsBotCustomOption(vs, spec);
  vs.value = spec;
  persistBotPolicy(spec);
  applyVsBotPolicy();
  hideCustomBotSpecPanel(false);
  refreshVsBotPolicyHint();
  refreshBotBackendBadge();
}

function initCustomBotSpecUi(): void {
  byId("customBotSpecSave")?.addEventListener("click", () => void saveCustomBotSpecFromPanel());
  byId("customBotSpecCancel")?.addEventListener("click", () => hideCustomBotSpecPanel(true));
}

function isDesktopClassDevice(): boolean {
  return (
    window.matchMedia("(pointer: fine)").matches &&
    !window.matchMedia("(hover: none)").matches
  );
}

function defaultVsBotPolicy(): string {
  return isDesktopClassDevice() ? STRONG_H0 : "h0";
}

function readStoredBotPolicy(): string | null {
  try {
    return localStorage.getItem("svwb.botPolicy");
  } catch {
    return null;
  }
}

function persistBotPolicy(value: string): void {
  let stored = value;
  if (value === __SERVED_STRONG__) stored = STORED_SERVED_STRONG;
  else if (value === __SERVED_MAX__) stored = STORED_SERVED_MAX;
  else if (value === __SERVED_CHEAT__) stored = STORED_SERVED_CHEAT;
  try {
    localStorage.setItem("svwb.botPolicy", stored);
  } catch {
    /* quota / private mode */
  }
}

const deckCache = new Map<string, Record<string, number>>();

async function ensureDecks(): Promise<void> {
  for (const d of decks()) {
    if (deckCache.has(d.id)) continue;
    const raw = await fetch(publicUrl(`decks/${d.file}`)).then((r) => r.text());
    deckCache.set(d.id, parseDeckJson(raw));
  }
}

function deckCardsResolved(id: string): Record<string, number> {
  return importedDecks.get(id)?.cards ?? deckCache.get(id) ?? {};
}

async function startFromForm(): Promise<void> {
  await ensureDecks();
  const mode = (byId<HTMLSelectElement>("modeSelect")?.value ?? "hotseat") as Mode;
  if (mode === "vs-bot") applyVsBotPolicy();
  const cfg = formConfig();
  cfg.deckA = deckCardsResolved(cfg.deckAId);
  cfg.deckB = deckCardsResolved(cfg.deckBId);
  // Coin is rolled in formConfig(); applyVsBotPolicy only copied onto the
  // pre-roll assumed side. The human seat's policy is never consulted.
  if (mode === "vs-bot") {
    const vs = byId<HTMLSelectElement>("vsBotPolicy")?.value;
    if (vs) {
      cfg.policyA = vs;
      cfg.policyB = vs;
    }
  }
  startSession(cfg);
}

function startSession(cfg: SessionConfig): void {
  watchPlaying = false;
  spotlightEpoch += 1;
  botLoopSession = null;
  reportedGameFor = null;
  stopReviewWork({ clear: true });
  resetBotWorkerGameState();
  resetMaxTurnGuard();
  localBotGameError = null;
  localBotRemoteCount = 0;
  localBotThinking = false;
  clearBotDecisionPending();
  resetSpotlightSession();
  const previous = session;
  onSessionStart(cfg, previous);
  disposeSession(session);
  session = createSession(cfg);
  setCaptureSessionRef(session);
  if (cfg.mode === "vs-bot") {
    const pol = cfg.policyA;
    if ((pol === "h0" || pol.startsWith("h0:")) && botWorkerEnabled()) {
      prewarmBotWorker();
    }
  }
  resetZoneCache();
  closeSettings();
  writeShareParams({
    seed: cfg.seed.toString(),
    deckA: cfg.deckAId,
    deckB: cfg.deckBId,
    mode: cfg.mode,
  });
  persistDeckChoice();
  const seedPanel = byId("gameSeedPanel");
  const seedVal = byId("gameSeedValue");
  if (seedPanel && seedVal) {
    seedPanel.hidden = false;
    seedVal.textContent = cfg.seed.toString();
  }
  toast("");
  pending = null;
  refreshCheckpointStatus();
  paint();
  syncVsBotRoleLabels();
  refreshBotBackendBadge();
  void maybeBots();
  if (cfg.mode === "watch") startWatchIfAuto();
}

function startWatchIfAuto(): void {
  const auto = byId<HTMLInputElement>("watchAutoStart");
  if (auto?.checked) {
    watchPlaying = true;
    scheduleWatch();
  }
}

function randomSeed(): bigint {
  const buf = new Uint32Array(2);
  crypto.getRandomValues(buf);
  return (BigInt(buf[0]) << 32n) | BigInt(buf[1]);
}

function reviewOverlayHooks(): {
  onClose: () => void;
  onOpenTurn: (startAt: number) => void;
  onRematchSame: () => void;
  onNewGame: () => void;
} {
  return {
    onClose: () => stopReviewWork(),
    onOpenTurn: (startAt) => openReviewTurn(startAt),
    onRematchSame: () => void rematch(true),
    onNewGame: () => openSettingsForNewGame(),
  };
}

function stopReviewWork(opts?: { clear?: boolean }): void {
  closeReviewPanel();
  if (opts?.clear) clearReviewCache();
  else abortReview();
}

async function openTurnsReview(): Promise<void> {
  if (!session || session.cfg.mode !== "vs-bot") return;
  bindReviewOverlay(reviewOverlayHooks());
  openReviewPanel();
  const cached = reviewUiSnapshot();
  if (cached) paintReviewState(cached);
  try {
    await startReview(session, paintReviewState);
  } catch (err) {
    toast(String(err));
  }
}

function openReviewTurn(startAt: number): void {
  const stored = reviewPositionLog();
  stopReviewWork();
  if (!stored) return;
  loadLogSafely({
    v: 1,
    kind: "replay-log",
    seed: stored.seed,
    deckA: stored.deckA,
    deckB: stored.deckB,
    deckAId: stored.deckAId,
    deckBId: stored.deckBId,
    first: stored.first as First,
    actions: stored.actions,
    at: startAt,
  });
}

function openSettingsForNewGame(): void {
  stopReviewWork({ clear: true });
  closeHistory();
  const drawer = byId("settingsDrawer");
  const scrim = byId("settingsScrim");
  drawer?.classList.add("open");
  drawer?.setAttribute("aria-hidden", "false");
  scrim?.classList.add("show");
}

/** Terminal overlay "Rematch (same seed)" / "Rematch (new seed)". */
async function rematch(keepSeed: boolean): Promise<void> {
  if (!session) return;
  const cfg = { ...session.cfg };
  cfg.first = (byId<HTMLSelectElement>("firstSelect")?.value ?? cfg.first) as First;
  if (!keepSeed) {
    cfg.seed = randomSeed();
    const seedInput = byId<HTMLInputElement>("seedInput");
    if (seedInput) seedInput.value = cfg.seed.toString();
  }
  if (cfg.mode === "vs-bot") {
    const vs = byId<HTMLSelectElement>("vsBotPolicy")?.value;
    if (vs) {
      cfg.policyA = vs;
      cfg.policyB = vs;
    }
  } else if (cfg.mode === "watch") {
    const a = byId<HTMLSelectElement>("policyASelect")?.value;
    const b = byId<HTMLSelectElement>("policyBSelect")?.value;
    if (a) cfg.policyA = a;
    if (b) cfg.policyB = b;
  }
  startSession(cfg);
}

function localBotQueryOff(): boolean {
  try {
    return new URLSearchParams(location.search).get("localbot") === "0";
  } catch {
    return false;
  }
}

function localBotToggleOn(): boolean {
  const box = byId<HTMLInputElement>("localBotToggle");
  if (box) return box.checked;
  try {
    return localStorage.getItem("svwb.localBot") !== "0";
  } catch {
    return true;
  }
}

function botDecisionIsPending(): boolean {
  const cheater = isCheaterPolicy(effectiveVsBotPolicy());
  if (localBotThinking && localBot && !localBotGameError && (!cheater || localBot.cheat)) {
    return true;
  }
  return isBotWorkerThinking();
}

function ensureBotThinkingTick(): void {
  if (botThinkingTick != null) return;
  botThinkingTick = window.setInterval(() => {
    const el = byId("botThinking");
    if (!session || session.cfg.mode !== "vs-bot" || !botDecisionIsPending()) {
      botDecisionPendingSince = null;
      if (el) {
        el.hidden = true;
        el.textContent = "";
      }
      return;
    }
    if (botDecisionPendingSince == null) botDecisionPendingSince = performance.now();
    const elapsed = performance.now() - botDecisionPendingSince;
    if (elapsed < 600) {
      if (el) el.hidden = true;
      return;
    }
    const secs = Math.max(1, Math.floor(elapsed / 1000));
    if (el) {
      el.hidden = false;
      const prog = bestofThinkingProgress();
      const extra = prog ? ` · plan ${prog.plan} of ${prog.n}` : "";
      el.textContent = `Bot thinking… ${secs} s${extra}`;
    }
  }, 250);
}

function markBotDecisionPending(): void {
  if (botDecisionPendingSince == null) botDecisionPendingSince = performance.now();
  ensureBotThinkingTick();
}

function clearBotDecisionPending(): void {
  botDecisionPendingSince = null;
  const el = byId("botThinking");
  if (el) {
    el.hidden = true;
    el.textContent = "";
  }
}

function botBackendBadgeText(): string {
  const cheater = isCheaterPolicy(effectiveVsBotPolicy());
  const browser = browserBotBadgeBase();
  const workerErr = botWorkerState().error;
  if (localBotThinking && localBot && !localBotGameError && (!cheater || localBot.cheat)) {
    return "bot: local server — thinking…";
  }
  if (isBotWorkerThinking()) {
    return `${browser} — thinking…`;
  }
  if (workerErr) {
    return `${browser} (worker error: ${workerErr})`;
  }
  if (localBotGameError) {
    return `${browser} (server error: ${localBotGameError})`;
  }
  if (localBot && localBotToggleOn() && !localBotQueryOff()) {
    if (cheater && !localBot.cheat) {
      return `${browser} (cheater needs an updated local server)`;
    }
    const cpus = localBot.cpus == null ? "?" : String(localBot.cpus);
    const spec = cheater && localBot.cheat ? localBot.cheat : localBot.strong;
    return `bot: local server (${spec}, ${cpus} cpus)`;
  }
  return browser;
}

function refreshVsBotPolicyHint(): void {
  const el = byId("vsBotPolicyHint");
  const vs = byId<HTMLSelectElement>("vsBotPolicy");
  if (!el || !vs) return;
  const opt = vs.selectedOptions[0];
  if (!opt) {
    el.textContent = "";
    return;
  }
  const label = opt.textContent ?? "";
  const title = opt.title;
  const lines = [title ? `${label}: ${title}` : label];
  if (session?.cfg.mode === "vs-bot" && vs.value !== runningVsBotPolicy(session)) {
    lines.push("Applies from the next game (Start or Rematch).");
  }
  if (localBotWouldOverrideMenu()) {
    const spec = localBotMenuOverrideSpec(vs.value);
    lines.push(
      `Your local bot server is running and plays its own bot (${spec}) for every h0 choice. To play the bot selected here in the browser, turn off “Use local bot server when available”.`,
    );
  }
  el.style.whiteSpace = "pre-line";
  el.textContent = lines.join("\n");
}

function refreshBotBackendBadge(): void {
  const el = byId("botBackendBadge");
  if (el) el.textContent = botBackendBadgeText();
  refreshVsBotPolicyHint();
}

async function applyHealthResponse(res: Response): Promise<void> {
  if (!res.ok) throw new Error(`${res.status}`);
  const data = (await res.json()) as {
    ok?: boolean;
    strong?: string;
    cheat?: string;
    cpus?: number | null;
    version?: string;
  };
  if (!data.ok || !data.strong) throw new Error("health not ok");
  localBot = {
    strong: data.strong,
    cheat: data.cheat,
    cpus: data.cpus ?? null,
    version: data.version ?? "dev",
  };
  console.debug("local bot server", localBot);
}

async function probeLocalBotLong(): Promise<void> {
  try {
    const res = await fetch(`${LOCAL_BOT_HOST}/health`, {
      signal: AbortSignal.timeout(30_000),
    });
    await applyHealthResponse(res);
  } catch {
    localBot = null;
    console.debug("local bot server unreachable");
  }
  refreshBotBackendBadge();
}

async function probeLocalBot(): Promise<void> {
  if (localBotQueryOff() || !localBotToggleOn()) {
    localBot = null;
    refreshBotBackendBadge();
    return;
  }
  if (typeof document !== "undefined" && document.visibilityState === "hidden") {
    localBot = null;
    refreshBotBackendBadge();
    return;
  }
  try {
    const res = await fetch(`${LOCAL_BOT_HOST}/health`, {
      signal: AbortSignal.timeout(400),
    });
    await applyHealthResponse(res);
  } catch (err) {
    const name = err instanceof Error ? err.name : "";
    if (name === "TimeoutError" || name === "AbortError") {
      void probeLocalBotLong();
      return;
    }
    localBot = null;
    console.debug("local bot server unreachable");
  }
  refreshBotBackendBadge();
}

function botEndedTurnInEvents(events: EngineEvent[], humanSide: PlayerId): boolean {
  const botSide: PlayerId = humanSide === "a" ? "b" : "a";
  return events.some((ev) => {
    const te = ev.turn_end as { player?: string } | undefined;
    return te?.player === botSide;
  });
}

function shouldUseLocalBot(s: Session): boolean {
  if (localBotQueryOff() || !localBotToggleOn() || !localBot || localBotGameError) return false;
  const policy = botPolicyFor(s, s.game.acting() as PlayerId);
  if (!policy.startsWith("h0")) return false;
  if (isCheaterPolicy(policy) && !localBot.cheat) return false;
  return true;
}

async function maybeBots(): Promise<void> {
  if (!session) return;
  if (session.game.phase() === "terminal") {
    reportFinishedGame(session);
    return;
  }
  if (session.cfg.mode === "hotseat") return;
  if (session.cfg.mode === "watch") {
    if (watchPlaying) scheduleWatch();
    return;
  }
  if (botLoopSession === session) return;
  const s = session;
  botLoopSession = s;
  try {
    // vs-bot — one engine action per beat so the human can follow.
    let guard = 0;
    let staleRuns = 0;
    let botEndedTurn = false;
    while (session === s && !isHumanActing(s) && s.game.phase() !== "terminal" && guard < 80) {
      const useLocal = shouldUseLocalBot(s);
      const useWorker = !useLocal && shouldUseBotWorker(s);
      const actionsBefore = s.actions.length;
      if (useLocal || useWorker) {
        if (useLocal) localBotThinking = true;
        markBotDecisionPending();
        refreshBotBackendBadge();
      }
      const epoch = spotlightEpoch;
      let events: EngineEvent[];
      let usedMainFallback = false;
      let usedSlowMainFallback = false;
      if (useLocal) {
        events = await botStepRemote(s, `${LOCAL_BOT_HOST}/bot`, { isCurrent: () => session === s });
      } else if (useWorker) {
        events = await botStepWorker(s, { isCurrent: () => session === s });
      } else if (s.game.phase() === "mulligan") {
        events = botStep(s);
        usedMainFallback = true;
      } else {
        const policy = runtimeBotPolicyFor(s);
        if (policyUsesWorker(policy)) {
          const seed = nextBotSeed(s);
          events = await botStepMainFallback(s, seed, { isCurrent: () => session === s });
          usedMainFallback = true;
          usedSlowMainFallback = true;
        } else {
          events = botStep(s);
        }
      }
      if (session !== s) break;
      const handleStaleStep = (): boolean => {
        staleRuns += 1;
        localBotThinking = false;
        clearBotDecisionPending();
        refreshBotBackendBadge();
        guard += 1;
        if (staleRuns >= 3) {
          staleRuns = 0;
        }
        return true;
      };
      if (useLocal || useWorker) {
        const meta = useLocal ? lastLocalBotStepMeta() : lastBotWorkerStepMeta();
        if (meta.stale) {
          handleStaleStep();
          await new Promise<void>((r) => window.setTimeout(r, 280));
          continue;
        }
        staleRuns = 0;
        localBotThinking = false;
        clearBotDecisionPending();
        if (useLocal) {
          const localMeta = lastLocalBotStepMeta();
          if (localMeta.usedRemote) localBotRemoteCount += 1;
          if (localMeta.error) localBotGameError = localMeta.error;
        }
        refreshBotBackendBadge();
      } else if (usedSlowMainFallback) {
        const meta = lastBotWorkerStepMeta();
        if (meta.stale) {
          handleStaleStep();
          await new Promise<void>((r) => window.setTimeout(r, 280));
          continue;
        }
        staleRuns = 0;
      }
      guard += 1;
      if (s.actions.length > actionsBefore) {
        noteBotStepFromLoop(s, { useLocal, useWorker, usedMainFallback });
      }
      showCombat(events);
      if (botEndedTurnInEvents(events, s.cfg.humanSide)) {
        botEndedTurn = true;
        endMaxBotTurn();
      }
      if (session === s && spotlightEpoch === epoch) {
        enqueueBotSpotlights(events, s.cfg.humanSide);
      }
      await new Promise<void>((r) => window.setTimeout(r, 280));
    }
    if (session === s) paint();
    if (
      session === s &&
      botEndedTurn &&
      s.cfg.mode === "vs-bot" &&
      isHumanActing(s) &&
      s.game.phase() !== "terminal" &&
      turnPingOn()
    ) {
      playTurnPing();
    }
  } finally {
    if (botLoopSession === s) botLoopSession = null;
  }
}

/** Geometric watch delay: v1 = 3000 ms … v19 = 16 ms, v20 = 0 (unthrottled). */
const WATCH_DELAY_R = (16 / 3000) ** (1 / 18);

function watchDelayMsFromValue(v: number): number {
  const n = Math.round(Number(v));
  if (!Number.isFinite(n) || n >= 20) return 0;
  if (n <= 1) return 3000;
  return Math.round(3000 * WATCH_DELAY_R ** (n - 1));
}

function watchDelayMs(): number {
  const sl = byId<HTMLInputElement>("watchSpeed");
  return watchDelayMsFromValue(sl ? Number(sl.value) : 5);
}

function formatWatchSpeedLabel(delay: number): string {
  if (delay <= 0) return "max";
  const sec = delay / 1000;
  if (delay >= 1000) return `${sec.toFixed(1)} s / action`;
  return `${sec.toFixed(2)} s / action`;
}

function syncWatchSpeedReadout(): void {
  const out = byId("watchSpeedReadout");
  if (out) out.textContent = formatWatchSpeedLabel(watchDelayMs());
}

function scheduleWatch(): void {
  window.clearTimeout(watchTimer);
  if (!watchPlaying || !session) return;
  const delay = watchDelayMs();
  const step = () => {
    if (!watchPlaying || !session || session.game.phase() === "terminal") {
      watchPlaying = false;
      paint();
      return;
    }
    try {
      const events = botStep(session);
      resetZoneCache();
      showCombat(events);
    } catch (err) {
      watchPlaying = false;
      toast(String(err));
      console.error(err);
      paintSafe();
      return;
    }
    if (watchPlaying) {
      if (delay === 0) requestAnimationFrame(() => scheduleWatch());
      else scheduleWatch();
    }
  };
  if (delay === 0) requestAnimationFrame(step);
  else watchTimer = window.setTimeout(step, delay);
}

function appendPolicyOption(
  sel: HTMLSelectElement,
  value: string,
  label: string,
  title?: string,
): void {
  const o = document.createElement("option");
  o.value = value;
  o.textContent = label;
  if (title) o.title = title;
  sel.appendChild(o);
}

function localBotWouldOverrideMenu(): boolean {
  if (localBotQueryOff() || !localBotToggleOn() || !localBot || localBotGameError) return false;
  const policy = selectedVsBotPolicy();
  if (!policy || policy === CUSTOM_SPEC_MENU_VALUE) return false;
  if (!policy.startsWith("h0")) return false;
  if (isCheaterPolicy(policy) && !localBot.cheat) return false;
  return true;
}

function localBotMenuOverrideSpec(menuPolicy: string): string {
  if (!localBot) return "";
  if (isCheaterPolicy(menuPolicy) && localBot.cheat) return localBot.cheat;
  return localBot.strong;
}

function populatePolicies(): void {
  const names = JSON.parse(botPolicies()) as string[];
  const label = (value: string) =>
    policyOptionLabel(value, __SERVED_STRONG__, __SERVED_MAX__, __SERVED_CHEAT__);
  for (const id of ["policyASelect", "policyBSelect", "vsBotPolicy"]) {
    const sel = byId<HTMLSelectElement>(id);
    if (!sel) continue;
    const isVs = id === "vsBotPolicy";
    sel.innerHTML = "";
    for (const n of names) {
      if (n === "random") {
        appendPolicyOption(sel, n, label(n), RANDOM_POLICY_TITLE);
      } else if (n === "first-legal") {
        appendPolicyOption(sel, n, label(n), FIRST_LEGAL_POLICY_TITLE);
      } else if (n === "h0") {
        appendPolicyOption(sel, n, label(n), STANDARD_H0_TITLE);
      } else {
        appendPolicyOption(sel, n, label(n));
      }
      if (n === "h0") {
        appendPolicyOption(sel, STRONG_H0, label(STRONG_H0), STRONG_H0_TITLE);
        appendPolicyOption(sel, CHEAT_H0, label(CHEAT_H0), CHEAT_H0_TITLE);
        appendPolicyOption(
          sel,
          __SERVED_STRONG__,
          label(__SERVED_STRONG__),
          `${FULL_STRENGTH_TIME_HINT} ${servedFullStrengthTitle(__SERVED_STRONG__)}`,
        );
        appendPolicyOption(
          sel,
          __SERVED_MAX__,
          label(__SERVED_MAX__),
          `Slower than Full strength; may use up to about 110 seconds of wall time per turn. ${servedFullStrengthTitle(__SERVED_MAX__)}`,
        );
        appendPolicyOption(
          sel,
          __SERVED_CHEAT__,
          label(__SERVED_CHEAT__),
          `${CHEAT_H0_TITLE} ${servedFullStrengthTitle(__SERVED_CHEAT__)}`,
        );
      }
    }
    if (isVs) {
      const storedCustom = readCustomBotSpec();
      if (storedCustom) upsertVsBotCustomOption(sel, storedCustom);
      appendPolicyOption(sel, CUSTOM_SPEC_MENU_VALUE, "Custom spec…");
      const allowed = new Set([...sel.options].map((o) => o.value));
      const stored = readStoredBotPolicy();
      sel.value = resolveStoredBotPolicy(
        stored,
        allowed,
        __SERVED_STRONG__,
        __SERVED_MAX__,
        __SERVED_CHEAT__,
        defaultVsBotPolicy(),
      );
      if (!vsBotPolicySelectWired) {
        vsBotPolicySelectWired = true;
        sel.addEventListener("change", () => {
          if (sel.value === CUSTOM_SPEC_MENU_VALUE) {
            showCustomBotSpecPanel();
            return;
          }
          hideCustomBotSpecPanel(false);
          persistBotPolicy(sel.value);
          applyVsBotPolicy();
          refreshVsBotPolicyHint();
          refreshBotBackendBadge();
        });
      }
      refreshVsBotPolicyHint();
    }
  }
}

function applyVsBotPolicy(): void {
  const vs = byId<HTMLSelectElement>("vsBotPolicy");
  const a = byId<HTMLSelectElement>("policyASelect");
  const b = byId<HTMLSelectElement>("policyBSelect");
  if (!vs || !a || !b) return;
  // Human is one side; bot policy applies to the other. Coin does not re-roll.
  if (uiHumanSide().side === "a") b.value = vs.value;
  else a.value = vs.value;
}

const DECK_A_STORAGE = "svwb.deckA";
const DECK_B_STORAGE = "svwb.deckB";

function firstMenuDeck(sel: HTMLSelectElement): string {
  for (const o of sel.options) {
    if (o.value && !o.value.startsWith("import-")) return o.value;
  }
  return sel.options[0]?.value ?? "";
}

function pickOfferedDeck(
  sel: HTMLSelectElement,
  saved: string | undefined,
  fallback: string,
): string {
  if (saved) {
    return optionExists(sel, saved) ? saved : firstMenuDeck(sel);
  }
  if (optionExists(sel, fallback)) return fallback;
  return firstMenuDeck(sel);
}

function readStoredDeck(key: string): string | undefined {
  try {
    return localStorage.getItem(key) ?? undefined;
  } catch {
    return undefined;
  }
}

function persistDeckChoice(): void {
  const a = byId<HTMLSelectElement>("blueDeckSelect");
  const b = byId<HTMLSelectElement>("redDeckSelect");
  try {
    if (a?.value && !a.value.startsWith("import-")) {
      localStorage.setItem(DECK_A_STORAGE, a.value);
    }
    if (b?.value && !b.value.startsWith("import-")) {
      localStorage.setItem(DECK_B_STORAGE, b.value);
    }
  } catch {
    /* quota / private mode */
  }
}

function populateDecks(): void {
  const share = readShareParams();
  for (const id of ["blueDeckSelect", "redDeckSelect"]) {
    const sel = byId<HTMLSelectElement>(id);
    if (!sel) continue;
    sel.innerHTML = "";
    for (const d of decks()) {
      const o = document.createElement("option");
      o.value = d.id;
      o.textContent = d.label;
      sel.appendChild(o);
    }
    for (const [impId, rec] of importedDecks) {
      const o = document.createElement("option");
      o.value = impId;
      o.textContent = rec.label;
      sel.appendChild(o);
    }
  }
  const a = byId<HTMLSelectElement>("blueDeckSelect");
  const b = byId<HTMLSelectElement>("redDeckSelect");
  if (a) {
    a.value = pickOfferedDeck(
      a,
      share.deckA ?? readStoredDeck(DECK_A_STORAGE),
      "basic-forest",
    );
  }
  if (b) {
    b.value = pickOfferedDeck(
      b,
      share.deckB ?? readStoredDeck(DECK_B_STORAGE),
      "basic-rune",
    );
  }
  const seed = byId<HTMLInputElement>("seedInput");
  if (seed && share.seed) seed.value = share.seed;
  const mode = byId<HTMLSelectElement>("modeSelect");
  if (mode && share.mode) mode.value = share.mode;
}

function optionExists(sel: HTMLSelectElement, value: string): boolean {
  return [...sel.options].some((o) => o.value === value);
}

function syncModeChrome(): void {
  const mode = (byId<HTMLSelectElement>("modeSelect")?.value ?? "hotseat") as Mode;
  document.body.classList.toggle("mode-watch", mode === "watch");
  document.body.classList.toggle("mode-vs-bot", mode === "vs-bot");
  byId("vsBotFields")?.toggleAttribute("hidden", mode !== "vs-bot");
  byId("watchFields")?.toggleAttribute("hidden", mode !== "watch");
  syncVsBotRoleLabels();
  refreshBotBackendBadge();
  if (mode === "vs-bot") void probeLocalBot();
}

function syncVsBotRoleLabels(): void {
  const blue = byId("blueDeckLabel");
  const red = byId("redDeckLabel");
  const policy = byId("vsBotPolicyLabel");
  const mode = (byId<HTMLSelectElement>("modeSelect")?.value ?? "hotseat") as Mode;
  if (!blue || !red) return;
  if (mode !== "vs-bot") {
    blue.textContent = "Blue (A):";
    red.textContent = "Red (B):";
    if (policy) policy.textContent = "Bot policy";
    return;
  }
  const { side, coinPending } = uiHumanSide();
  if (coinPending) {
    blue.textContent = "Your deck (coin — decided at start)";
    red.textContent = "Bot deck (Red B)";
    if (policy) policy.textContent = "Bot policy (Red B)";
    return;
  }
  if (side === "a") {
    blue.textContent = "Your deck (Blue A)";
    red.textContent = "Bot deck (Red B)";
    if (policy) policy.textContent = "Bot policy (Red B)";
  } else {
    blue.textContent = "Bot deck (Blue A)";
    red.textContent = "Your deck (Red B)";
    if (policy) policy.textContent = "Bot policy (Blue A)";
  }
}

function closeSettings(): void {
  const drawer = byId("settingsDrawer");
  const scrim = byId("settingsScrim");
  drawer?.classList.remove("open");
  drawer?.setAttribute("aria-hidden", "true");
  scrim?.classList.remove("show");
}

function initSettings(): void {
  const toggle = byId("settingsToggle");
  const drawer = byId("settingsDrawer");
  const scrim = byId("settingsScrim");
  const open = () => {
    closeHistory();
    drawer?.classList.add("open");
    drawer?.setAttribute("aria-hidden", "false");
    scrim?.classList.add("show");
  };
  const close = () => closeSettings();
  toggle?.addEventListener("click", (e) => {
    e.stopPropagation();
    drawer?.classList.contains("open") ? close() : open();
  });
  scrim?.addEventListener("click", close);
  for (const id of ["blueDeckSelect", "redDeckSelect"]) {
    byId<HTMLSelectElement>(id)?.addEventListener("change", persistDeckChoice);
  }
  document.addEventListener("keydown", (e) => {
    if (e.key === "Escape") {
      const hist = byId("historyDrawer");
      if (hist?.classList.contains("open")) {
        closeHistory();
        return;
      }
      close();
    }
    if (e.key === "m" && e.ctrlKey && e.shiftKey) {
      e.preventDefault();
      drawer?.classList.contains("open") ? close() : open();
    }
  });
}

function initHistory(): void {
  const toggle = byId("historyToggle");
  const drawer = byId("historyDrawer");
  const scrim = byId("historyScrim");
  toggle?.addEventListener("click", (e) => {
    e.stopPropagation();
    if (drawer?.classList.contains("open")) closeHistory();
    else {
      byId("settingsDrawer")?.classList.remove("open");
      drawer?.classList.add("open");
      drawer?.setAttribute("aria-hidden", "false");
      scrim?.classList.add("show");
    }
  });
  scrim?.addEventListener("click", closeHistory);
}

function closeHistory(): void {
  byId("historyDrawer")?.classList.remove("open");
  byId("historyDrawer")?.setAttribute("aria-hidden", "true");
  byId("historyScrim")?.classList.remove("show");
}

function initHotkeys(): void {
  document.addEventListener("keydown", (e) => {
    const el = e.target as HTMLElement | null | undefined;
    if (el) {
      const tag = (el.tagName || "").toUpperCase();
      if (tag === "INPUT" || tag === "TEXTAREA" || tag === "SELECT" || el.isContentEditable) {
        return;
      }
    }
    const isMac =
      typeof navigator !== "undefined" &&
      navigator.platform &&
      navigator.platform.toUpperCase().includes("MAC");
    const ctrl = isMac ? e.metaKey : e.ctrlKey;
    if (ctrl && !e.shiftKey && (e.key === "z" || e.key === "Z")) {
      e.preventDefault();
      applyHistory(undo);
      return;
    }
    if (
      (ctrl && e.shiftKey && (e.key === "z" || e.key === "Z")) ||
      (e.ctrlKey && (e.key === "y" || e.key === "Y"))
    ) {
      e.preventDefault();
      applyHistory(redo);
      return;
    }
    if (e.key === "F6") {
      e.preventDefault();
      if (session) {
        setCheckpoint(session);
        refreshCheckpointStatus();
      }
    }
    if (e.key === "F7") {
      e.preventDefault();
      if (session && restoreCheckpoint(session)) {
        clearBotSpotlight();
        resetZoneCache();
        paint();
        refreshCheckpointStatus();
      }
    }
    if (e.key === "F8") {
      e.preventDefault();
      if (session && rerollCheckpoint(session)) {
        clearBotSpotlight();
        resetZoneCache();
        paint();
        refreshCheckpointStatus();
      }
    }
  });
}

function refreshCheckpointStatus(): void {
  setText("checkpointStatus", checkpointStatusText(session));
}

function setText(id: string, text: string): void {
  const el = byId(id);
  if (el) el.textContent = text;
}

function loadLogSafely(log: PositionLog): void {
  let next: Session | null = null;
  try {
    const replayed = replayPosition(log);
    next = replayed.session;
    if (replayed.warning) toast(replayed.warning);
  } catch (err) {
    toast(String(err));
    return;
  }
  disposeSession(session);
  session = next;
  spotlightEpoch += 1;
  pending = null;
  clearBotSpotlight();
  resetZoneCache();
  paint();
}

function initPositions(): void {
  byId("savePositionBtn")?.addEventListener("click", () => {
    if (!session) return;
    const name = window.prompt("Position name", `pos-${savedPositions.size + 1}`);
    if (!name) return;
    const id = `pos-${++positionSeq}`;
    savedPositions.set(
      id,
      toPositionLog(session, { name, savedAt: new Date().toISOString(), includeRedoTail: true }),
    );
    refreshPositionSelect(id);
  });
  byId("loadPositionBtn")?.addEventListener("click", () => {
    const id = byId<HTMLSelectElement>("positionSelect")?.value;
    if (!id) return;
    const log = savedPositions.get(id);
    if (!log) return;
    loadLogSafely(log);
  });
  byId("exportPositionBtn")?.addEventListener("click", () => {
    const id = byId<HTMLSelectElement>("positionSelect")?.value;
    const log =
      (id && savedPositions.get(id)) ||
      (session ? toPositionLog(session, { includeRedoTail: true }) : null);
    if (!log) return;
    const blob = new Blob([JSON.stringify(log, null, 2)], { type: "application/json" });
    const a = document.createElement("a");
    a.href = URL.createObjectURL(blob);
    a.download = `${log.name || id || "position"}.json`;
    a.click();
  });
  byId("importPositionBtn")?.addEventListener("click", () => {
    byId<HTMLInputElement>("importPositionInput")?.click();
  });
  byId<HTMLInputElement>("importPositionInput")?.addEventListener("change", async (e) => {
    const file = (e.target as HTMLInputElement).files?.[0];
    if (!file) return;
    try {
      const log = JSON.parse(await file.text()) as PositionLog;
      if (!log.name) log.name = file.name.replace(/\.json$/i, "");
      const id = `pos-${++positionSeq}`;
      savedPositions.set(id, log);
      refreshPositionSelect(id);
      loadLogSafely(log);
    } catch (err) {
      toast(String(err));
    }
  });
  byId("renamePositionBtn")?.addEventListener("click", () => {
    const sel = byId<HTMLSelectElement>("positionSelect");
    const id = sel?.value;
    if (!id) return;
    const log = savedPositions.get(id);
    if (!log) return;
    const name = window.prompt("Rename position", log.name || id);
    if (!name) return;
    log.name = name;
    refreshPositionSelect(id);
  });
  byId("deletePositionBtn")?.addEventListener("click", () => {
    const sel = byId<HTMLSelectElement>("positionSelect");
    const id = sel?.value;
    if (!id || !savedPositions.has(id)) return;
    savedPositions.delete(id);
    refreshPositionSelect();
  });
  byId("setCheckpointBtn")?.addEventListener("click", () => {
    if (!session) return;
    setCheckpoint(session);
    refreshCheckpointStatus();
  });
  byId("restoreCheckpointBtn")?.addEventListener("click", () => {
    if (!session) return;
    restoreCheckpoint(session);
    clearBotSpotlight();
    resetZoneCache();
    paint();
    refreshCheckpointStatus();
  });
  byId("rerollBtn")?.addEventListener("click", () => {
    if (!session) return;
    rerollCheckpoint(session);
    clearBotSpotlight();
    resetZoneCache();
    paint();
    refreshCheckpointStatus();
  });
}

function formatPositionOption(log: PositionLog): string {
  const name = log.name || "position";
  const turn = log.turn ?? "?";
  const time = log.savedAt ? new Date(log.savedAt).toLocaleTimeString() : "";
  return time ? `${name} · T${turn} · ${time}` : `${name} · T${turn}`;
}

function refreshPositionSelect(keep?: string): void {
  const sel = byId<HTMLSelectElement>("positionSelect");
  if (!sel) return;
  sel.innerHTML = "";
  if (!savedPositions.size) {
    const o = document.createElement("option");
    o.value = "";
    o.textContent = "(no saved positions)";
    sel.appendChild(o);
    sel.disabled = true;
    return;
  }
  sel.disabled = false;
  for (const [id, log] of savedPositions) {
    const o = document.createElement("option");
    o.value = id;
    o.textContent = formatPositionOption(log);
    sel.appendChild(o);
  }
  if (keep && savedPositions.has(keep)) sel.value = keep;
}

function blueDeckListText(): string {
  if (!session) return "";
  const lines: string[] = [];
  for (const [id, n] of Object.entries(session.cfg.deckA)) {
    const name = lookupText(id).name || id;
    lines.push(`${n}x ${name}`);
  }
  return lines.join("\n");
}

function initExportList(): void {
  byId("exportListBtn")?.addEventListener("click", async () => {
    const text = blueDeckListText();
    const panel = byId("exportListPanel");
    if (panel) {
      panel.hidden = !text;
      panel.textContent = text;
    }
    if (!text) return;
    try {
      await navigator.clipboard.writeText(text);
    } catch {
      /* panel still shows the list */
    }
  });
}

function initImportDeck(): void {
  byId("importDeckBtn")?.addEventListener("click", () => {
    byId<HTMLInputElement>("deckImportFileInput")?.click();
  });
  byId<HTMLInputElement>("deckImportFileInput")?.addEventListener("change", async (e) => {
    const file = (e.target as HTMLInputElement).files?.[0];
    if (!file) return;
    const cards = parseDeckJson(await file.text());
    const id = `import-${file.name.replace(/\.json$/i, "")}`;
    importedDecks.set(id, { label: `${file.name} (import)`, cards });
    populateDecks();
    const a = byId<HTMLSelectElement>("blueDeckSelect");
    if (a) a.value = id;
  });
}

function initWatch(): void {
  const sl = byId<HTMLInputElement>("watchSpeed");
  sl?.addEventListener("input", () => {
    localStorage.setItem("svwb.watchSpeed", sl.value);
    syncWatchSpeedReadout();
  });
  sl?.addEventListener("change", () => {
    localStorage.setItem("svwb.watchSpeed", sl.value);
    syncWatchSpeedReadout();
  });
  byId("watchStepBtn")?.addEventListener("click", () => {
    if (!session || session.cfg.mode !== "watch") return;
    watchPlaying = false;
    try {
      const events = botStep(session);
      resetZoneCache();
      showCombat(events);
    } catch (err) {
      toast(String(err));
      paint();
    }
  });
  byId("watchPlayBtn")?.addEventListener("click", () => {
    watchPlaying = true;
    scheduleWatch();
  });
  byId("watchPauseBtn")?.addEventListener("click", () => {
    watchPlaying = false;
  });
}

function restorePersistedToggles(): void {
  const bottom = localStorage.getItem("svwb.activeOnBottom") === "1";
  const fct = localStorage.getItem("svwb.floatingCombatText");
  const spotlight = localStorage.getItem("svwb.botPlaySpotlight");
  const turnPing = localStorage.getItem("svwb.turnPing");
  const localBotStored = localStorage.getItem("svwb.localBot");
  const bottomBox = byId<HTMLInputElement>("activeOnBottomToggle");
  const fctBox = byId<HTMLInputElement>("floatingCombatTextToggle");
  const spotlightBox = byId<HTMLInputElement>("botPlaySpotlightToggle");
  const turnPingBox = byId<HTMLInputElement>("turnPingToggle");
  const localBotBox = byId<HTMLInputElement>("localBotToggle");
  if (bottomBox) bottomBox.checked = bottom;
  document.body.classList.toggle("active-on-bottom", bottom);
  if (fctBox) fctBox.checked = fct == null ? true : fct !== "0";
  if (spotlightBox) spotlightBox.checked = spotlight == null ? true : spotlight !== "0";
  if (turnPingBox) turnPingBox.checked = turnPing == null ? true : turnPing !== "0";
  if (localBotBox) localBotBox.checked = localBotStored == null ? true : localBotStored !== "0";
  const botCoresSel = byId<HTMLSelectElement>("botCoresSelect");
  if (botCoresSel) {
    const stored = localStorage.getItem("svwb.botCores");
    const autoLabel = `Auto (${autoBotCores()})`;
    for (const opt of botCoresSel.options) {
      if (opt.value === "auto") opt.textContent = autoLabel;
    }
    if (stored && [...botCoresSel.options].some((o) => o.value === stored)) {
      botCoresSel.value = stored;
    } else {
      botCoresSel.value = "auto";
    }
  }
  const speedRaw = localStorage.getItem("svwb.watchSpeed");
  const sl = byId<HTMLInputElement>("watchSpeed");
  if (sl && speedRaw != null) {
    const n = Math.round(Number(speedRaw));
    if (Number.isFinite(n) && n >= 1 && n <= 20) sl.value = String(n);
  }
  syncWatchSpeedReadout();
}

function noteBotStepFromLoop(
  s: Session,
  opts: { useLocal: boolean; useWorker: boolean; usedMainFallback: boolean },
): void {
  let backend: BotBackend = "main";
  let ms: number | null = null;
  let value: number | null = null;
  let error: string | null = null;
  if (opts.usedMainFallback || (!opts.useLocal && !opts.useWorker)) {
    backend = "main";
    const workerMeta = lastBotWorkerStepMeta();
    if (workerMeta.backend === "main") error = workerMeta.error ?? null;
  } else if (opts.useLocal) {
    const meta = lastLocalBotStepMeta();
    if (meta.usedRemote) {
      backend = "server";
      ms = meta.ms ?? null;
      value = meta.value ?? null;
    } else {
      backend = "main";
    }
  } else if (opts.useWorker) {
    const meta = lastBotWorkerStepMeta();
    if (meta.stale) return;
    backend = meta.backend ?? "worker";
    ms = meta.ms ?? null;
    error = meta.error ?? null;
  }
  recordBotStep(s, backend, ms, value, error);
}

async function boot(): Promise<void> {
  initCaptures();
  installAudioUnlock();
  restorePersistedToggles();
  await init();
  await loadCatalog();
  populatePolicies();
  populateDecks();
  void ensureDecks();
  syncModeChrome();
  initSettings();
  initCustomBotSpecUi();
  initHistory();
  initHotkeys();
  initPositions();
  initExportList();
  initImportDeck();
  initWatch();
  initBenchUi();
  initCapturesSettingsUi();
  bindReviewOverlay(reviewOverlayHooks());
  bindTooltips();
  bindPointer({
    play: (p, i) => hooks.onPlay(p, i),
    attack: (p, s, t) => hooks.onAttack(p, s, t),
    evolve: (p, s, ev) => hooks.onEvolve(p, s, ev),
    engage: (p, s) => hooks.onEngage(p, s),
    fuse: (p, i) => hooks.onFuse(p, i),
    mulliganToggle: (i) => hooks.onMulliganToggle(i),
    choose: (a) => hooks.onChooseOpt(a),
    nameChoice: (i) =>
      session
        ? (JSON.parse(
            session.game.engineActionToNeutral(JSON.stringify({ t: "Choose", i })),
          ) as NeutralAction)
        : null,
    getLegal: () => (session ? legalActions(session) : []),
    getPhase: () => session?.game.phase() ?? "",
    getActing: () => (session ? (session.game.acting() as PlayerId) : null),
    getPending: () => pending,
    setPending: (p) => {
      pending = p;
      requestPaint();
    },
    cancelPending: () => {
      if (!pending) return;
      pending = null;
      requestPaint();
    },
  });
  byId("bonusPpBtn")?.addEventListener("click", (e) => {
    e.preventDefault();
    e.stopPropagation();
    if (!session) return;
    const full = JSON.parse(session.game.full()) as { players: { a: { is_second: boolean } } };
    const second: PlayerId = full.players.a.is_second ? "a" : "b";
    const act = L.bonusPp(legalActions(session), second);
    if (act) commit(act);
  });

  byId("startGameBtn")?.addEventListener("click", () => void startFromForm());
  byId("undoBtn")?.addEventListener("click", () => applyHistory(undo));
  byId("redoBtn")?.addEventListener("click", () => applyHistory(redo));
  exposeArena();
  window.addEventListener("arena-bot-backend", () => refreshBotBackendBadge());
  refreshBotBackendBadge();
  void probeLocalBot();
  byId("modeSelect")?.addEventListener("change", syncModeChrome);
  byId("humanSideSelect")?.addEventListener("change", () => {
    syncVsBotRoleLabels();
    applyVsBotPolicy();
  });
  byId("activeOnBottomToggle")?.addEventListener("change", (e) => {
    const on = (e.target as HTMLInputElement).checked;
    document.body.classList.toggle("active-on-bottom", on);
    localStorage.setItem("svwb.activeOnBottom", on ? "1" : "0");
  });
  byId("floatingCombatTextToggle")?.addEventListener("change", (e) => {
    const on = (e.target as HTMLInputElement).checked;
    localStorage.setItem("svwb.floatingCombatText", on ? "1" : "0");
  });
  byId("botPlaySpotlightToggle")?.addEventListener("change", (e) => {
    const on = (e.target as HTMLInputElement).checked;
    localStorage.setItem("svwb.botPlaySpotlight", on ? "1" : "0");
    if (!on) clearBotSpotlight();
  });
  byId("turnPingToggle")?.addEventListener("change", (e) => {
    const on = (e.target as HTMLInputElement).checked;
    try {
      localStorage.setItem("svwb.turnPing", on ? "1" : "0");
    } catch {
      /* quota / private mode */
    }
    if (on) playTurnPing();
  });
  byId("localBotToggle")?.addEventListener("change", (e) => {
    const on = (e.target as HTMLInputElement).checked;
    localStorage.setItem("svwb.localBot", on ? "1" : "0");
    if (!on) {
      localBot = null;
      refreshBotBackendBadge();
    } else {
      void probeLocalBot();
    }
  });
  byId("botCoresSelect")?.addEventListener("change", (e) => {
    const value = (e.target as HTMLSelectElement).value;
    persistBotCoresChoice(value);
    terminateBotWorker();
    if (session?.cfg.mode === "vs-bot" && botWorkerEnabled()) {
      const human = session.cfg.humanSide;
      const botPol = human === "a" ? session.cfg.policyB : session.cfg.policyA;
      if (botPol === "h0" || botPol.startsWith("h0:")) prewarmBotWorker();
    }
  });
  byId("copySeedBtn")?.addEventListener("click", async () => {
    const btn = byId<HTMLButtonElement>("copySeedBtn");
    const v = byId("gameSeedValue")?.textContent ?? "";
    try {
      await navigator.clipboard.writeText(v);
    } catch {
      toast(v);
    }
    if (btn) {
      const prev = btn.textContent;
      btn.textContent = "Copied";
      window.setTimeout(() => {
        btn.textContent = prev || "Copy";
      }, 1200);
    }
  });
  const info = JSON.parse(bundleInfo()) as {
    cards: number;
    crests: number;
    bytes: number;
  };
  const meta = byId("bundleMeta");
  if (meta) meta.textContent = `arena ${version()} · ${info.cards} cards`;

  const share = readShareParams();
  if (share.seed && share.deckA && share.deckB) {
    void startFromForm();
  }
}

void boot();

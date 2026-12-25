/**
 * The match: one session, everything that can change it, and the bots that play in it.
 * No DOM here. The view reads `state`; effects listen with `onEvents`.
 */
import {
  botWorkerEnabled,
  prewarmBotWorker,
  resetBestofDriver,
  resetBotWorkerGameState,
  resetPlansDriver,
} from "../../../src/bot-client.ts";
import {
  onGameEnd,
  onSessionStart,
  setCaptureSessionRef,
  storeCaptureFromSession,
} from "../../../src/captures.ts";
import * as legal from "../../../src/legal.ts";
import { endMaxBotTurn, resetMaxTurnGuard } from "../../../src/max-turn-guard.ts";
import {
  applyAction,
  botStep,
  canRedo,
  canUndo,
  createSession,
  disposeSession,
  isHumanActing,
  redo,
  replayPosition,
  rerollCheckpoint,
  restoreCheckpoint,
  setCheckpoint,
  toPositionLog,
  undo,
  type Session,
} from "../../../src/session.ts";
import { writeShareParams } from "../../../src/share.ts";
import { playTurnPing, turnPingOn } from "../../../src/sound.ts";
import type {
  EngineEvent,
  NeutralAction,
  PlayerId,
  PositionLog,
  SessionConfig,
} from "../../../src/types.ts";
import { createStore, type Store } from "../lib/store.ts";
import { indexActions, type Touch } from "../model/actions.ts";
import type { Ref } from "../model/refs.ts";
import { otherSeat } from "../model/refs.ts";
import { takeSnapshot, type Snapshot } from "../model/snapshot.ts";
import { botSource, takeBotStep } from "./bot-step.ts";
import { deckById, describeCards, type Deck } from "./decks.ts";
import { LOCAL_SERVER, LocalServer } from "./local-server.ts";
import type { SettingsStore } from "./settings.ts";

/** Pause between bot actions, so each one can be followed. */
const BEAT_MS = 280;
const MAX_BOT_ACTIONS = 80;

export type MatchState = {
  session: Session | null;
  snap: Snapshot | null;
  touch: Touch | null;
  /** Attacker or evolve orb waiting for its target. */
  aiming: Ref | null;
  decks: Record<PlayerId, Deck> | null;
  /** When the current bot decision started, or null. */
  thinkingSince: number | null;
  watchPlaying: boolean;
  canUndo: boolean;
  canRedo: boolean;
  checkpoint: { turn: number; rerolls: number } | null;
  /** A turn of a finished match is being played again; the match waits for `backToMatch`. */
  replaying: boolean;
  /** Bumped on every change, including ones inside the session object. */
  revision: number;
};

export type EventsListener = (events: EngineEvent[], from: { bot: boolean; session: Session }) => void;

const wait = (ms: number) => new Promise<void>((done) => setTimeout(done, ms));

export function randomSeed(): bigint {
  const [hi, lo] = crypto.getRandomValues(new Uint32Array(2));
  return (BigInt(hi!) << 32n) | BigInt(lo!);
}

/** Speed 1 = 3 s per action … 19 = 16 ms, 20 = as fast as the screen paints. */
export function watchDelay(speed: number): number {
  if (speed >= 20) return 0;
  return Math.round(3000 * (16 / 3000) ** ((Math.max(1, speed) - 1) / 18));
}

export class Match {
  readonly state: Store<MatchState>;
  readonly server: LocalServer;
  onError: (message: string) => void = () => {};

  /** The finished match behind a replayed turn. */
  private waiting: Session | null = null;
  private readonly settings: SettingsStore;
  private readonly listeners = new Set<EventsListener>();
  /** Changes when history or session moves; a bot step from before is no longer shown. */
  private epoch = 0;
  private botLoop: Session | null = null;
  private reported: Session | null = null;
  private watchTimer = 0;

  constructor(settings: SettingsStore) {
    this.settings = settings;
    this.server = new LocalServer(settings, () => this.refresh());
    this.state = createStore<MatchState>({
      session: null,
      snap: null,
      touch: null,
      aiming: null,
      decks: null,
      thinkingSince: null,
      watchPlaying: false,
      canUndo: false,
      canRedo: false,
      checkpoint: null,
      replaying: false,
      revision: 0,
    });
  }

  get session(): Session | null {
    return this.state.get().session;
  }

  /** Called with an action's events before the table is redrawn. */
  onEvents(fn: EventsListener): () => void {
    this.listeners.add(fn);
    return () => this.listeners.delete(fn);
  }

  // --- starting -----------------------------------------------------------

  /** Start with the current settings. `seed` null rolls a new one. */
  startFromSettings(seed: bigint | null): void {
    const s = this.settings.get();
    const deckA = deckById(s.deckA);
    const deckB = deckById(s.deckB);
    if (!deckA || !deckB) throw new Error("Pick a deck for each side first.");
    this.start({
      seed: seed ?? randomSeed(),
      deckA: deckA.cards,
      deckB: deckB.cards,
      deckAId: deckA.id,
      deckBId: deckB.id,
      first: s.first,
      mode: s.mode,
      humanSide: "a",
      hideBotHand: s.hideBotHand,
      ...this.policies(),
    });
  }

  private policies(): Pick<SessionConfig, "policyA" | "policyB"> {
    const s = this.settings.get();
    return s.mode === "watch"
      ? { policyA: s.watchA, policyB: s.watchB }
      : { policyA: s.bot, policyB: s.bot };
  }

  /** Same decks and seats. First player and bot follow the current settings. */
  rematch(sameSeed: boolean): void {
    const cfg = this.session?.cfg;
    if (!cfg) return;
    this.start({
      ...cfg,
      seed: sameSeed ? cfg.seed : randomSeed(),
      first: this.settings.get().first,
      hideBotHand: this.settings.get().hideBotHand,
      ...(cfg.mode === "hotseat" ? {} : this.policies()),
    });
  }

  start(cfg: SessionConfig): void {
    resetBotWorkerGameState();
    resetMaxTurnGuard();
    this.server.gameError = null;
    onSessionStart(cfg, this.session);
    this.adopt(createSession(cfg));
    if (cfg.mode === "vs-bot") {
      // The PC server may have been started since the last match.
      void this.server.probe();
      if (/^h0(:|$)/.test(cfg.policyA) && botWorkerEnabled()) prewarmBotWorker();
    }
    writeShareParams({
      seed: cfg.seed.toString(),
      deckA: cfg.deckAId,
      deckB: cfg.deckBId,
      mode: cfg.mode,
    });
    if (cfg.mode === "watch") this.playWatch();
    void this.runBots();
  }

  /** Opens a saved position; both sides are then yours to play. */
  load(log: PositionLog): string | null {
    const { session, warning } = replayPosition(log);
    this.keepUnfinished();
    this.adopt(session);
    return warning ?? null;
  }

  /** Puts one turn of the finished match on the table. */
  replayTurn(log: PositionLog): string | null {
    const { session, warning } = replayPosition(log);
    this.adopt(session, this.waiting ?? this.session);
    return warning ?? null;
  }

  /** From the replayed turn back to the finished match, as it was left. */
  backToMatch(): void {
    if (this.waiting) this.adopt(this.waiting);
  }

  /** Leave the table and go back to setup. */
  leave(): void {
    this.keepUnfinished();
    this.adopt(null);
  }

  /** An unfinished game against the bot still goes into the game record. */
  private keepUnfinished(): void {
    if (this.session) void storeCaptureFromSession(this.session);
  }

  /** Changes what is on the table. `waiting` stays open behind it; everything else is closed. */
  private adopt(session: Session | null, waiting: Session | null = null): void {
    const before = [this.session, this.waiting];
    this.waiting = waiting;
    this.epoch += 1;
    this.botLoop = null;
    this.reported = null;
    clearTimeout(this.watchTimer);
    setCaptureSessionRef(session);
    this.state.set({
      session,
      aiming: null,
      thinkingSince: null,
      watchPlaying: false,
      replaying: waiting != null,
      decks: session && {
        a: describeCards(session.cfg.deckAId, session.cfg.deckA),
        b: describeCards(session.cfg.deckBId, session.cfg.deckB),
      },
    });
    this.refresh();
    for (const s of before) if (s !== session && s !== waiting) disposeSession(s);
  }

  /** Re-read the engine after anything that may have changed what the screen shows. */
  refresh(): void {
    const { session, revision } = this.state.get();
    const snap = session && takeSnapshot(session);
    this.state.set({
      snap,
      touch: snap && indexActions(snap),
      canUndo: !!session && canGoBack(session),
      canRedo: !!session && canRedo(session),
      checkpoint: session?.checkpoint
        ? { turn: session.checkpoint.turn, rerolls: session.rerolls }
        : null,
      revision: revision + 1,
    });
  }

  // --- playing ------------------------------------------------------------

  get humanMayAct(): boolean {
    const s = this.session;
    return !!s && s.game.phase() !== "terminal" && isHumanActing(s);
  }

  /** Play an action for the person at this screen. */
  act(action: NeutralAction | null | undefined): void {
    const s = this.session;
    if (!s || !action || !this.humanMayAct) return;
    try {
      this.applied(applyAction(s, action), false);
      const botSwap = this.botSwapInReplay(s);
      if (botSwap) this.applied(applyAction(s, botSwap), false);
    } catch (err) {
      this.onError(err instanceof Error ? err.message : String(err));
      return;
    }
    void this.runBots();
  }

  aim(at: Ref | null): void {
    this.state.set({ aiming: at });
  }

  toggleSwap(position: number): void {
    const s = this.session;
    if (!s || !this.humanMayAct) return;
    s.mulliganSwap[position] = !s.mulliganSwap[position];
    this.refresh();
  }

  confirmMulligan(): void {
    const s = this.session;
    const snap = this.state.get().snap;
    if (!s || !snap) return;
    const action = legal.mulligan(snap.legal, snap.acting, s.mulliganSwap);
    if (!action) return;
    s.mulliganSwap = [false, false, false, false];
    this.act(action);
  }

  private applied(events: EngineEvent[], bot: boolean): void {
    const s = this.session!;
    for (const fn of this.listeners) fn(events, { bot, session: s });
    s.suppressFloater = false;
    this.state.set({ aiming: null });
    this.refresh();
    if (s.cfg.mode === "vs-bot" && s.game.phase() === "terminal") {
      this.reportToServer(s);
      onGameEnd(s);
    }
  }

  /** Finished games also go to the PC server, which keeps its own record. */
  private reportToServer(s: Session): void {
    if (this.reported === s || !this.server.health) return;
    this.reported = s;
    void fetch(`${LOCAL_SERVER}/game`, {
      method: "POST",
      headers: { "content-type": "application/json" },
      body: JSON.stringify({
        ...toPositionLog(s),
        winner: s.game.winner() ?? null,
        humanSide: s.cfg.humanSide,
      }),
      signal: AbortSignal.timeout(2000),
    }).catch(() => {
      /* the game is still in this browser's own record */
    });
  }

  // --- history ------------------------------------------------------------

  undo(): void {
    if (!this.state.get().canUndo) return;
    this.moveInHistory((s) => undo(s) && (!this.botSwapInReplay(s) || undo(s) || !redo(s)));
  }

  redo(): void {
    this.moveInHistory((s) => redo(s) && (!this.botSwapInReplay(s) || redo(s)));
  }

  /** Playing your opening hand again, you are not asked for the bot's: its swap stays as it was. */
  private botSwapInReplay(s: Session): NeutralAction | null {
    const match = this.waiting;
    if (!match || s.game.phase() !== "mulligan" || s.game.acting() === match.cfg.humanSide) return null;
    const theirs = match.actions.find((a) => "mulligan" in a && a.mulligan.player !== match.cfg.humanSide);
    return (theirs as NeutralAction | undefined) ?? null;
  }

  setCheckpoint(): void {
    if (!this.session) return;
    setCheckpoint(this.session);
    this.refresh();
  }

  restoreCheckpoint(): void {
    this.moveInHistory(restoreCheckpoint);
  }

  /** Back to the checkpoint with new luck from there on. */
  reroll(): void {
    this.moveInHistory(rerollCheckpoint);
  }

  private moveInHistory(move: (s: Session) => boolean): void {
    const s = this.session;
    if (!s || !move(s)) return;
    this.epoch += 1;
    this.pauseWatch();
    resetBestofDriver();
    resetPlansDriver();
    this.state.set({ aiming: null });
    this.refresh();
    if (s.future.length === 0) void this.runBots();
  }

  // --- bots ---------------------------------------------------------------

  private botToAct(s: Session): boolean {
    return s.cfg.mode === "vs-bot" && s.game.phase() !== "terminal" && !isHumanActing(s);
  }

  private async runBots(): Promise<void> {
    const s = this.session;
    if (!s || this.botLoop === s || !this.botToAct(s)) return;
    this.botLoop = s;
    const isCurrent = () => this.session === s;
    let botEndedTurn = false;
    try {
      for (let n = 0; n < MAX_BOT_ACTIONS && isCurrent() && this.botToAct(s); n++) {
        const source = botSource(s, this.server);
        const epoch = this.epoch;
        if (source !== "main") this.state.set({ thinkingSince: performance.now() });
        const step = await takeBotStep(s, this.server, source, isCurrent);
        if (!isCurrent()) return;
        this.state.set({ thinkingSince: null });
        if (!step.stale) {
          if (endsTurnOf(step.events, otherSeat(s.cfg.humanSide))) {
            botEndedTurn = true;
            endMaxBotTurn();
          }
          this.applied(step.events, epoch === this.epoch);
        }
        await wait(BEAT_MS);
      }
    } catch (err) {
      this.onError(`The bot stopped: ${err instanceof Error ? err.message : String(err)}`);
    } finally {
      if (this.botLoop === s) this.botLoop = null;
      if (isCurrent()) this.state.set({ thinkingSince: null });
    }
    if (isCurrent() && botEndedTurn && this.humanMayAct && turnPingOn()) playTurnPing();
  }

  // --- watching -----------------------------------------------------------

  playWatch(): void {
    if (this.session?.cfg.mode !== "watch") return;
    this.state.set({ watchPlaying: true });
    this.scheduleWatch();
  }

  pauseWatch(): void {
    clearTimeout(this.watchTimer);
    this.state.set({ watchPlaying: false });
  }

  stepWatch(): void {
    this.pauseWatch();
    this.watchOnce();
  }

  private scheduleWatch(): void {
    clearTimeout(this.watchTimer);
    const delay = watchDelay(this.settings.get().watchSpeed);
    const next = () => {
      if (!this.state.get().watchPlaying) return;
      if (this.watchOnce()) this.scheduleWatch();
      else this.pauseWatch();
    };
    if (delay === 0) requestAnimationFrame(next);
    else this.watchTimer = window.setTimeout(next, delay);
  }

  private watchOnce(): boolean {
    const s = this.session;
    if (!s || s.cfg.mode !== "watch" || s.game.phase() === "terminal") return false;
    try {
      this.applied(botStep(s), true);
      return true;
    } catch (err) {
      this.onError(err instanceof Error ? err.message : String(err));
      return false;
    }
  }
}

/** Undo leads to a decision of yours; before the first there is only the bot's opening hand. */
function canGoBack(s: Session): boolean {
  return s.cfg.mode === "vs-bot" ? s.past.some((step) => step.human) : canUndo(s);
}

function endsTurnOf(events: EngineEvent[], seat: PlayerId): boolean {
  return events.some((e) => (e.turn_end as { player?: string } | undefined)?.player === seat);
}

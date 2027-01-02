/**
 * The match: one session, everything that can change it, and the bots that play in it.
 * No DOM here. `state` is always where the match is; what the table shows of it is up to `Playback`.
 */
import {
  botWorkerEnabled,
  prewarmBotWorker,
  resetBestofDriver,
  resetBotWorkerGameState,
  resetPlansDriver,
  thinkSwapAhead,
} from "../../../src/bot-client.ts";
import {
  onGameEnd,
  onSessionStart,
  placeOnTable,
  setCaptureSessionRef,
  storeCaptureFromSession,
  type CaptureReview,
  type Retry,
} from "../../../src/captures.ts";
import * as legal from "../../../src/legal.ts";
import { endMaxBotTurn, resetMaxTurnGuard } from "../../../src/max-turn-guard.ts";
import {
  applyAction,
  branchOff,
  canRedo,
  canUndo,
  createSession,
  disposeSession,
  goTo,
  isHumanActing,
  redo,
  replayPosition,
  replaySession,
  rerollCheckpoint,
  restoreCheckpoint,
  setCheckpoint,
  toPositionLog,
  undo,
  type HistStep,
  type Session,
} from "../../../src/session.ts";
import { writeShareParams } from "../../../src/share.ts";
import { playTurnPing, turnPingOn } from "../../../src/sound.ts";
import type {
  EngineEvent,
  LogStep,
  NeutralAction,
  PlayerId,
  PositionLog,
  SessionConfig,
} from "../../../src/types.ts";
import { createStore, type Store } from "../lib/store.ts";
import { indexActions, type Touch } from "../model/actions.ts";
import { inOrder } from "../model/deal.ts";
import { readAhead } from "../model/log.ts";
import { askingCard, type Named } from "../model/moves.ts";
import type { Ref } from "../model/refs.ts";
import { otherSeat } from "../model/refs.ts";
import type { TurnRow, Whose } from "../model/review.ts";
import { takeSnapshot, type Snapshot } from "../model/snapshot.ts";
import { movesOf, turnsOf, type MoveSpan, type TurnSpan } from "../model/turns.ts";
import { botSource, takeBotStep } from "./bot-step.ts";
import { deckById, describeCards, type Deck } from "./decks.ts";
import { LOCAL_SERVER, LocalServer } from "./local-server.ts";
import type { SettingsStore } from "./settings.ts";

const MAX_BOT_ACTIONS = 80;
/** Between two moves of a match that is played back. */
const REPLAY_BEAT_MS = 350;
/** One turn alone begins with a look at the table. */
const LOOK_MS = 1200;

/**
 * The moves that led from the state before to this one, and how they came about: made here just now, made
 * by the bot, made in a match between two bots, or made earlier and shown again.
 */
export type Via = { steps: HistStep[]; pace: "own" | "bot" | "watch" | "again" };

/** Whoever looks on. The bot's moves come one at a time for them, and the chime waits until they have seen all. */
export type Audience = { beat(): Promise<void>; caughtUp(): Promise<void> };

/** A match as it was played, against the bot or ranked. */
export type Played = {
  /** Its session in the game record. Null: it is not in there. */
  id: string | null;
  cfg: SessionConfig;
  actions: LogStep[];
  /** It went on, but under rules that the engine does not know any more. */
  cutShort?: boolean;
  /** Who gave up after the last of them. */
  conceded?: PlayerId;
  /** What is known of it from an earlier review. */
  review?: CaptureReview;
};

/** One of your turns out of a review, as you played it or as the bot would have. */
export type Line = { row: TurnRow; whose: Whose };

/** Where the way back leads from another line of a match that is over: to it, to its review, to the list the turn is from, or to the turn trainer. */
export type Behind = "replay" | "review" | "turns" | "trainer";

export type MatchState = {
  session: Session | null;
  snap: Snapshot | null;
  touch: Touch | null;
  /** Everything played up to here, by both sides. */
  played: readonly LogStep[];
  /** Null when the match has jumped here: a new one, a step back, a loaded position. */
  via: Via | null;
  /** The card that asks for the open choice. */
  asking: Named | null;
  /** Attacker or evolve orb waiting for its target. */
  aiming: Ref | null;
  decks: Record<PlayerId, Deck> | null;
  /** When the current bot decision started, or null. */
  thinkingSince: number | null;
  /** The bot goes first and still chooses its opening hand. Yours is chosen and waits for it. */
  handChosen: boolean;
  watchPlaying: boolean;
  canUndo: boolean;
  canRedo: boolean;
  checkpoint: { turn: number; rerolls: number } | null;
  /** A match that is over and is looked through again: all of it, or one turn of it, with a move for each piece of `line`. */
  replay: { turns: TurnSpan[]; cutShort: boolean; conceded?: PlayerId; line: (Line & { moves: MoveSpan[] }) | null } | null;
  /** Another line of a match that is over is on the table, to be played or to be looked at. The match waits for `backToMatch`. */
  behind: Behind | null;
  /** Bumped on every change, including ones inside the session object. */
  revision: number;
};

const wait = (ms: number) => new Promise<void>((done) => setTimeout(done, ms));

/** Of a deal: "Same seed again" brings the same cards in the same order. */
export function randomSeed(): bigint {
  const [hi, lo] = crypto.getRandomValues(new Uint32Array(2));
  return inOrder((BigInt(hi!) << 32n) | BigInt(lo!));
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
  /** A turn that was played alone is over and has been seen to its end. `steps`: what was played in it, without its end. */
  onTurnPlayed: (steps: LogStep[]) => void = () => {};
  audience: Audience = { beat: () => wait(0), caughtUp: () => wait(0) };

  /** The match that is over, behind another line of it. */
  private waiting: Session | null = null;
  /** The match that is looked through. */
  private replayed: Played | null = null;
  /** Set while a replay goes on by itself. */
  private playing: object | null = null;
  private readonly settings: SettingsStore;
  private botLoop: Session | null = null;
  private reported: Session | null = null;
  private watchTimer = 0;
  /** The decision of a watched match that is on its way, or null. */
  private watchJob: object | null = null;

  constructor(settings: SettingsStore) {
    this.settings = settings;
    this.server = new LocalServer(settings, () => this.announce());
    this.state = createStore<MatchState>({
      session: null,
      snap: null,
      touch: null,
      played: [],
      via: null,
      asking: null,
      aiming: null,
      decks: null,
      thinkingSince: null,
      handChosen: false,
      watchPlaying: false,
      canUndo: false,
      canRedo: false,
      checkpoint: null,
      replay: null,
      behind: null,
      revision: 0,
    });
  }

  get session(): Session | null {
    return this.state.get().session;
  }

  /** The match itself, also while another line of it is on the table. */
  private get real(): Session | null {
    return this.waiting ?? this.session;
  }

  /** The match against the bot that is on the table, all of it. */
  get played(): Played | null {
    const { real } = this;
    if (real?.cfg.mode === "replay") return this.replayed;
    if (real?.cfg.mode !== "vs-bot") return null;
    return { id: placeOnTable(real).id, cfg: real.cfg, actions: real.actions.slice() };
  }

  /** The same by its session in the game record, and whether anything can still happen in it. */
  get onTable(): { id: string | null; retry?: Retry; over: boolean } | null {
    const { real } = this;
    if (real?.cfg.mode === "replay") return { id: this.replayed!.id, over: true };
    if (real?.cfg.mode !== "vs-bot") return null;
    return { ...placeOnTable(real), over: real.game.phase() === "terminal" };
  }

  /** A match is looked through, or it waits behind another line of it. */
  get lookingBack(): boolean {
    return this.real?.cfg.mode === "replay";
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
    this.callBot(cfg);
    onSessionStart(cfg, this.session);
    this.adopt(createSession(cfg));
    writeShareParams({
      seed: cfg.seed.toString(),
      deckA: cfg.deckAId,
      deckB: cfg.deckBId,
      mode: cfg.mode,
    });
    if (cfg.mode === "watch") this.playWatch();
    void this.runBots();
    if (!this.server.serves(cfg.humanSide === "a" ? cfg.policyB : cfg.policyA)) thinkSwapAhead(this.session!);
  }

  private callBot({ mode, policyA, policyB }: SessionConfig): void {
    resetBotWorkerGameState();
    resetMaxTurnGuard();
    this.server.gameError = null;
    if (mode !== "vs-bot" && mode !== "watch") return;
    // The PC server may have been started since the last match.
    void this.server.probe();
    const h0 = (p: string) => /^h0(:|$)/.test(p);
    if ((h0(policyA) || (mode === "watch" && h0(policyB))) && botWorkerEnabled()) prewarmBotWorker();
  }

  /** Opens a saved position; both sides are then yours to play. */
  load(log: PositionLog): string | null {
    const { session, warning } = replayPosition(log);
    this.keepUnfinished();
    this.adopt(session);
    return warning ?? null;
  }

  /** Puts a match that is over on the table to look through it, from the opening hands on. */
  replay(played: Played): void {
    const session = this.fromTheStart(played);
    this.keepUnfinished();
    this.replayed = played;
    this.adopt(session);
    this.readLog(session);
  }

  private fromTheStart({ cfg, actions }: Played): Session {
    const hideBotHand = !this.settings.get().replayBotHand;
    return replaySession({ ...cfg, hideBotHand }, actions);
  }

  /** To read the log of a whole match takes a while. It is done in small bits, so that the first leap does not wait for it. */
  private readLog(session: Session): void {
    if (this.session !== session) return;
    const end = performance.now() + 6;
    if (!readAhead(session, () => performance.now() < end)) setTimeout(() => this.readLog(session), 10);
  }

  /** While a match is looked through, or one turn of it: plays on from here in another way. */
  takeOver(): void {
    const { session } = this;
    if (session?.cfg.mode === "replay") this.playOn(session, this.state.get().behind ?? "replay");
  }

  /** The same out of its review, from the decision that begins after this many steps. */
  playAgain(at: number, behind: Behind = "review"): void {
    const { session, played } = this;
    if (!session || !played || at > played.actions.length) return;
    if (session.cfg.mode === "replay") {
      this.goTo(at);
      return this.playOn(session, behind);
    }
    const again = this.fromTheStart(played);
    goTo(again, at);
    this.playOn(again, behind);
    disposeSession(again);
  }

  /** Against the bot of the settings, and not recorded. The match that is over waits behind it. */
  private playOn(from: Session, behind: Behind): void {
    const { bot } = this.settings.get();
    const branch = branchOff(from, { mode: "vs-bot", policyA: bot, policyB: bot, unrecorded: true, ranked: false });
    this.callBot(branch.cfg);
    this.adopt(branch, this.real, behind);
    this.swapAsPlayed(branch);
    void this.runBots();
  }

  /** `before`: a match that is over, up to one of your turns. That one is played once more, and nothing after it. */
  playTurn(played: Played): void {
    const from = played.actions.length;
    const before = this.fromTheStart(played);
    goTo(before, from);
    const { bot, hideBotHand } = this.settings.get();
    const turn = branchOff(before, { mode: "vs-bot", policyA: bot, policyB: bot, hideBotHand, unrecorded: true, oneTurnFrom: from });
    disposeSession(before);
    this.adopt(turn, null, "trainer");
  }

  /** Puts one turn of the match that is over on the table. It goes by itself, and `takeOver` works at any point of it. */
  showLine(line: Line, behind: Behind): void {
    const { played } = this;
    const { startAt, steps } = line.row;
    // By today's rules not every match comes as far as it did.
    if (!played || startAt > played.actions.length) return;
    // As after `playAgain`, the replay behind it stands at that turn.
    if (this.lookingBack && !this.waiting) this.goTo(startAt);
    const session = this.fromTheStart({ ...played, actions: [...played.actions.slice(0, startAt), ...steps[line.whose]] });
    goTo(session, startAt);
    this.adopt(session, this.real, behind, line);
    this.playWatch(LOOK_MS);
  }

  /** While a match is looked through. */
  showBotHand(open: boolean): void {
    const { session } = this;
    if (session?.cfg.mode !== "replay") return;
    this.settings.change({ replayBotHand: open });
    session.cfg.hideBotHand = !open;
    this.refresh();
  }

  /** From another line of it back to the match that is over, as it was left. */
  backToMatch(): void {
    const { waiting } = this;
    if (!waiting) return;
    if (waiting.cfg.mode === "replay") waiting.cfg.hideBotHand = !this.settings.get().replayBotHand;
    this.adopt(waiting);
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
  private adopt(session: Session | null, waiting: Session | null = null, behind: Behind | null = null, line: Line | null = null): void {
    const before = [this.session, this.waiting];
    this.waiting = waiting;
    this.botLoop = null;
    this.reported = null;
    this.playing = null;
    this.watchJob = null;
    clearTimeout(this.watchTimer);
    setCaptureSessionRef(session);
    this.state.set({
      session,
      aiming: null,
      thinkingSince: null,
      handChosen: false,
      watchPlaying: false,
      replay: session?.cfg.mode === "replay" ? this.wayThrough(session, line) : null,
      behind,
      decks: session && {
        a: describeCards(session.cfg.deckAId, session.cfg.deckA),
        b: describeCards(session.cfg.deckBId, session.cfg.deckB),
      },
    });
    this.refresh();
    for (const s of before) if (s !== session && s !== waiting) disposeSession(s);
  }

  private wayThrough(session: Session, line: Line | null): MatchState["replay"] {
    const turns = turnsOf(everyStep(session));
    if (!line) return { turns, cutShort: !!this.replayed!.cutShort, conceded: this.replayed!.conceded, line };
    const { row, whose } = line;
    const turn = { seat: session.cfg.humanSide, turn: row.turn, from: row.startAt, to: turns.at(-1)!.to };
    const cutShort = session.future.length < row.steps[whose].filter((step) => !("reseed" in step)).length;
    return { turns: [turn], cutShort, line: { ...line, moves: movesOf(row[whose], row.steps[whose], turn) } };
  }

  /** Something beside the position has changed, such as who computes the bot's moves. */
  announce(): void {
    this.state.set({ revision: this.state.get().revision + 1 });
  }

  /** Re-read the engine after anything that may have changed what the screen shows. */
  refresh(via: Via | null = null): void {
    const { session, revision, replay } = this.state.get();
    const snap = session && takeSnapshot(session);
    // What came before one turn alone is not part of it.
    const begin = replay?.turns[0]!.from ?? session?.cfg.oneTurnFrom ?? 0;
    this.state.set({
      snap,
      touch: snap && indexActions(snap),
      played: session?.actions.slice() ?? [],
      via,
      asking: session && snap?.choice ? askingCard(session.past) : null,
      canUndo: !!session && canGoBack(session) && session.actions.length > begin,
      canRedo: !!session && canRedo(session),
      checkpoint: session?.checkpoint
        ? { turn: session.checkpoint.turn, rerolls: session.rerolls }
        : null,
      revision: revision + 1,
    });
  }

  /** The match as it stood before one of its last moves, for showing it. */
  before(step: HistStep): MatchState {
    const session = this.session!;
    const at = session.past.indexOf(step);
    const snap = takeSnapshot({ ...session, game: step.before });
    return {
      ...this.state.get(),
      snap,
      touch: indexActions(snap),
      played: session.actions.slice(0, session.actions.length - session.past.length + at),
      via: null,
      asking: snap.choice ? askingCard(session.past.slice(0, at)) : null,
    };
  }

  // --- playing ------------------------------------------------------------

  get humanMayAct(): boolean {
    const s = this.session;
    return !!s && s.game.phase() !== "terminal" && isHumanActing(s);
  }

  /** The bot goes first and still chooses its opening hand. You may choose yours meanwhile. */
  get mayChooseHand(): boolean {
    const s = this.session;
    return !!s && this.botToAct(s) && s.actions.length === 0 && !this.state.get().handChosen;
  }

  /** Play an action for the person at this screen. */
  act(action: NeutralAction | null | undefined): void {
    const s = this.session;
    if (!s || !action || !this.humanMayAct) return;
    try {
      applyAction(s, action);
      this.applied("own");
      this.swapAsPlayed(s);
    } catch (err) {
      this.onError(err instanceof Error ? err.message : String(err));
      return;
    }
    this.goOn(s);
  }

  /** After a move: the bot answers, unless only one turn is played. Until that has been seen to its end it can be taken back. */
  private goOn(s: Session): void {
    if (s.cfg.oneTurnFrom == null) void this.runBots();
    else void this.endTurnPlayed(s, s.cfg.oneTurnFrom);
  }

  private async endTurnPlayed(s: Session, from: number): Promise<void> {
    const over = () => this.session === s && !this.humanMayAct;
    if (!over()) return;
    await this.audience.caughtUp();
    await wait(REPLAY_BEAT_MS);
    if (over()) this.onTurnPlayed(s.actions.slice(from).filter((step) => !("end_turn" in step)));
  }

  aim(at: Ref | null): void {
    this.state.set({ aiming: at });
  }

  toggleSwap(position: number): void {
    const s = this.session;
    if (!s || !(this.humanMayAct || this.mayChooseHand)) return;
    s.mulliganSwap[position] = !s.mulliganSwap[position];
    this.refresh();
  }

  confirmMulligan(): void {
    const s = this.session;
    const snap = this.state.get().snap;
    if (!s || !snap) return;
    if (this.mayChooseHand) return this.state.set({ handChosen: true });
    const action = legal.mulligan(snap.legal, snap.acting, s.mulliganSwap);
    if (!action) return;
    s.mulliganSwap = [false, false, false, false];
    this.act(action);
  }

  /** After every action: the last step of the session's past is new. */
  private applied(pace: Via["pace"]): void {
    const s = this.session!;
    s.suppressFloater = false;
    this.state.set({ aiming: null });
    this.refresh({ steps: s.past.slice(-1), pace });
    if (s.cfg.mode === "vs-bot" && !s.cfg.unrecorded && s.game.phase() === "terminal") {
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
    this.moveInHistory((s) => undo(s) && (!this.botSwap(s) || undo(s) || !redo(s)));
  }

  /** The moves are shown again, so one step back and one on tells what just happened. */
  redo(): void {
    this.moveInHistory((s) => redo(s) && (!this.botSwap(s) || redo(s)), true);
  }

  /** In a replay, to the position after this many steps of the match. `shown`: move by move, as if they were just made. */
  goTo(at: number, shown = false): void {
    this.moveInHistory((s) => goTo(s, at), shown);
  }

  /** Your opening hand can be played again, but the bot's swap stays as it was. This is it, if it comes next. */
  private botSwap(s: Session): NeutralAction | null {
    const match = this.waiting;
    if (!match || s.game.phase() !== "mulligan" || s.game.acting() === match.cfg.humanSide) return null;
    const swaps = everyStep(match).map(({ action }) => action).filter((a) => "mulligan" in a);
    return swaps.find((a) => a.mulligan.player !== match.cfg.humanSide) ?? null;
  }

  private swapAsPlayed(s: Session): void {
    const swap = this.botSwap(s);
    if (!swap) return;
    applyAction(s, swap, { human: false });
    this.applied("own");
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

  private moveInHistory(move: (s: Session) => boolean, forward = false): void {
    const s = this.session;
    const known = s?.past.length ?? 0;
    if (!s || !move(s)) return;
    this.pauseWatch();
    resetBestofDriver();
    resetPlansDriver();
    this.state.set({ aiming: null });
    this.refresh(forward ? { steps: s.past.slice(known), pace: "again" } : null);
    if (s.future.length === 0) this.goOn(s);
  }

  // --- bots ---------------------------------------------------------------

  private botToAct(s: Session): boolean {
    return s.cfg.mode === "vs-bot" && s.game.phase() !== "terminal" && !isHumanActing(s);
  }

  async runBots(): Promise<void> {
    const s = this.session;
    if (!s || this.botLoop === s || !this.botToAct(s)) return;
    this.botLoop = s;
    const isCurrent = () => this.session === s;
    let botEndedTurn = false;
    try {
      for (let n = 0; n < MAX_BOT_ACTIONS && isCurrent() && this.botToAct(s); n++) {
        const source = botSource(s, this.server);
        if (source !== "main") this.state.set({ thinkingSince: performance.now() });
        const step = await takeBotStep(s, this.server, source, isCurrent);
        if (!isCurrent()) return;
        this.state.set({ thinkingSince: null });
        if (!step.stale) {
          if (endsTurnOf(step.events, otherSeat(s.cfg.humanSide))) {
            botEndedTurn = true;
            endMaxBotTurn();
          }
          this.applied("bot");
        }
        await this.audience.beat();
        if (isCurrent() && this.state.get().handChosen) {
          this.state.set({ handChosen: false });
          this.confirmMulligan();
        }
      }
    } catch (err) {
      this.onError(`The bot stopped: ${err instanceof Error ? err.message : String(err)}`);
    } finally {
      if (this.botLoop === s) this.botLoop = null;
      if (isCurrent()) this.state.set({ thinkingSince: null });
    }
    if (!botEndedTurn) return;
    await this.audience.caughtUp();
    if (isCurrent() && this.humanMayAct && turnPingOn()) playTurnPing();
  }

  // --- watching -----------------------------------------------------------

  playWatch(after = 0): void {
    const mode = this.session?.cfg.mode;
    if (mode !== "watch" && mode !== "replay") return;
    this.state.set({ watchPlaying: true });
    if (mode === "watch") void this.playWatchLoop();
    else void this.playBack(after);
  }

  playOrPause(): void {
    const { watchPlaying, replay, canRedo } = this.state.get();
    if (watchPlaying) return this.pauseWatch();
    const again = replay?.line && !canRedo;
    if (again) this.goTo(replay.turns[0]!.from);
    this.playWatch(again ? LOOK_MS : 0);
  }

  pauseWatch(): void {
    clearTimeout(this.watchTimer);
    this.playing = null;
    this.watchJob = null;
    this.state.set({ watchPlaying: false, thinkingSince: null });
  }

  /** A replay does not go by the clock: each move is seen to its end before the next. */
  private async playBack(after: number): Promise<void> {
    const s = this.session!;
    const playing = (this.playing = {});
    if (after) await wait(after);
    while (this.playing === playing && redo(s)) {
      this.refresh({ steps: s.past.slice(-1), pace: "again" });
      await this.audience.beat();
      await this.audience.caughtUp();
      await wait(REPLAY_BEAT_MS);
    }
    if (this.playing === playing) this.pauseWatch();
  }

  stepWatch(): void {
    const inFlight = this.watchJob !== null;
    this.playing = null;
    clearTimeout(this.watchTimer);
    this.state.set({ watchPlaying: false });
    if (inFlight) return;
    const s = this.session;
    if (s) void this.watchOne(s);
  }

  /** One loop per press of Play. A second press does not start another. */
  private async playWatchLoop(): Promise<void> {
    const s = this.session;
    if (!s || s.cfg.mode !== "watch") return;
    if (this.playing) return;
    const playing = (this.playing = {});
    try {
      while (this.playing === playing && this.watchJob) await wait(50);
      while (this.playing === playing && this.session === s && s.game.phase() !== "terminal") {
        if (!(await this.watchOne(s))) break;
        if (this.playing !== playing) return;
        await this.audience.beat();
        if (this.playing !== playing) return;
        const delay = watchDelay(this.settings.get().watchSpeed);
        if (delay > 0) {
          await wait(delay);
          if (this.playing !== playing) return;
        }
      }
    } finally {
      if (this.playing === playing) this.pauseWatch();
    }
  }

  /** One action of a watched match, at that side's strength. */
  private async watchOne(s: Session): Promise<boolean> {
    if (this.watchJob || s.cfg.mode !== "watch" || s.game.phase() === "terminal") return false;
    const job = (this.watchJob = {});
    const isCurrent = () => this.session === s && this.watchJob === job;
    try {
      const source = botSource(s, this.server);
      if (source !== "main") this.state.set({ thinkingSince: performance.now() });
      const step = await takeBotStep(s, this.server, source, isCurrent);
      if (!isCurrent()) return false;
      this.state.set({ thinkingSince: null });
      if (step.stale) return false;
      if (endsTurnOf(step.events, "a") || endsTurnOf(step.events, "b")) endMaxBotTurn();
      this.applied("watch");
      return true;
    } catch (err) {
      if (!isCurrent()) return false;
      this.onError(err instanceof Error ? err.message : String(err));
      this.pauseWatch();
      return false;
    } finally {
      if (this.watchJob === job) {
        this.watchJob = null;
        if (this.session === s) this.state.set({ thinkingSince: null });
      }
    }
  }
}

/** Made or taken back, from the first on. */
function everyStep({ past, future }: Session) {
  return [...past, ...future.slice().reverse()];
}

/** Undo leads to a decision of yours; before the first there is only the bot's opening hand. */
function canGoBack(s: Session): boolean {
  return s.cfg.mode === "vs-bot" ? s.past.some((step) => step.human) : canUndo(s);
}

function endsTurnOf(events: EngineEvent[], seat: PlayerId): boolean {
  return events.some((e) => (e.turn_end as { player?: string } | undefined)?.player === seat);
}

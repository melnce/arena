/**
 * What the table shows. The match runs on by itself: a bot may have ended its turn while its second move
 * is still being shown. This walks behind it, one move at a time, and jumps to where the match is when
 * there is nothing to show. The match waits for it only with the chime of your turn, and nothing here can
 * change a match.
 */
import { drawNow } from "../lib/draw-now.ts";
import { createStore, type Store } from "../lib/store.ts";
import { Take, TakeOver } from "../lib/take.ts";
import { readMove } from "../model/moves.ts";
import { readScene, withGiven, type Scene } from "../model/scene.ts";
import type { HistStep } from "../../../src/session.ts";
import type { ModeChoiceInfo } from "../../../src/types.ts";
import { watchDelay, type Audience, type Match, type MatchState, type Via } from "./match.ts";
import type { Animations, SettingsStore } from "./settings.ts";

export type Step = {
  from: MatchState;
  to: MatchState;
  scene: Scene;
  /** The table when an attack lands, if a Strike or a crest has changed numbers by then. */
  blow: MatchState | null;
  pace: Via["pace"];
};

export type Performer = {
  /** This move comes up soon. */
  expect(step: Step): void;
  /** Shows a move and draws the table whenever it changes, `to` last. Done when the next move may begin. */
  play(step: Step, take: Take, draw: (state: MatchState) => void): Promise<void>;
  /** Animations are off: the move happens at once, and may leave a note of it. */
  tell(step: Step, draw: () => void): void;
  /** The table is now at this state. `skipped`: the moves that led there and were not shown to their end, if any did. */
  jump(state: MatchState, skipped: Step[]): void;
};

/** Your own moves need less explaining than somebody else's. */
const OWN = 1.35;
/** Between two moves of the bot when nothing moves. */
const BEAT_MS = 280;
/** What a move takes at tempo 1, about. A watched match has to keep up with its clock. */
const MOVE_MS = 1350;

const wait = (ms: number) => new Promise<void>((done) => setTimeout(done, ms));

export class Playback implements Audience {
  /** Like the state of the match, but a move that is still being shown has not happened yet. */
  readonly shown: Store<MatchState>;
  /**
   * `busy`: a move is being shown, and `shown` is behind the match.
   * `at`: how many steps have been shown, the one that is being shown included.
   * `skipTo`: where the match waits for you, once the bot has nothing more to do.
   */
  readonly state = createStore<{ busy: boolean; at: number; skipTo: "your turn" | "the result" | null }>({ busy: false, at: 0, skipTo: null });
  /** For the tests, which have no time to watch. */
  rate = 1;

  private readonly match: Match;
  private readonly settings: SettingsStore;
  private readonly performer: Performer;
  private last: MatchState;
  private readonly queue: Step[] = [];
  private take: Take | null = null;
  private readonly waiting: Array<() => void> = [];
  private caughtUpAt = 0;

  constructor(match: Match, settings: SettingsStore, performer: Performer) {
    this.match = match;
    this.settings = settings;
    this.performer = performer;
    this.last = match.state.get();
    this.shown = createStore(this.last);
    match.audience = this;
    match.state.subscribe(() => this.follow());
    document.addEventListener("visibilitychange", () => {
      if (document.hidden) this.finish();
    });
  }

  /** You can move: it is your turn, and what you see is where the match is. */
  get mayAct(): boolean {
    return !this.state.get().busy && this.match.humanMayAct;
  }

  /** The bot's turn has only just been shown to its end: a press may still have been meant for Skip. */
  get justCaughtUp(): boolean {
    return performance.now() - this.caughtUpAt < 400;
  }

  /** Nobody has to watch their own last move to the end before the next one. */
  makeWay(): void {
    if (this.queue.length > 0 && this.queue.every((step) => step.pace === "own")) this.finish();
  }

  /** On to where the match is. */
  finish(): void {
    if (this.take) this.jump(this.queue.at(-1)!.to, this.queue.slice());
  }

  /** A bot that thinks on this very thread must leave it some time to draw. */
  beat(): Promise<void> {
    return wait(this.tempo("bot") ? 0 : BEAT_MS);
  }

  caughtUp(): Promise<void> {
    if (!this.take) return Promise.resolve();
    return new Promise((go) => this.waiting.push(go));
  }

  private follow(): void {
    const next = this.match.state.get();
    const last = this.last;
    this.last = next;
    if (next.snap === last.snap) {
      this.shown.set(this.take ? nowOf(next) : next);
    } else if (next.via) {
      this.tell(last, next, next.via);
    } else if (this.take && samePlace(last, next)) {
      this.queue.at(-1)!.to = next;
    } else {
      this.jump(next);
    }
    this.note();
  }

  private note(): void {
    const busy = this.take != null;
    const told = busy && this.queue.at(-1)?.pace === "bot";
    const over = this.last.snap?.phase === "terminal";
    const skipTo = !told ? null : over ? "the result" : this.match.humanMayAct ? "your turn" : null;
    if (!skipTo && this.state.get().skipTo) this.caughtUpAt = performance.now();
    this.state.set({ busy, at: (this.queue[0]?.to ?? this.last).played.length, skipTo });
  }

  private tell(last: MatchState, next: MatchState, { steps, pace }: Via): void {
    // Only the bot's moves line up. Anything else is newer than what is being shown.
    if (pace !== "bot") this.finish();
    let from = last;
    const told = steps.map((step, i): Step => {
      const following = steps[i + 1];
      const to = following ? this.match.before(following) : next;
      const scene = sceneOf(step, from, to);
      const made = { from, to, pace, scene, blow: blowOf(scene, from) };
      from = to;
      return made;
    });
    if (!this.tempo(pace)) {
      this.finish();
      for (const step of told) this.performer.tell(step, () => this.draw(step.to));
      return;
    }
    for (const step of told) this.performer.expect(step);
    this.queue.push(...told);
    if (!this.take) void this.run();
  }

  private async run(): Promise<void> {
    while (this.queue.length > 0) {
      const step = this.queue[0]!;
      const take = new Take((this.tempo(step.pace) || 1) * this.rate);
      this.take = take;
      this.note();
      try {
        await this.performer.play(step, take, (state) => this.draw(state));
      } catch (err) {
        // Nothing that goes wrong in an animation may keep the table from moving on.
        if (!(err instanceof TakeOver)) console.error(err);
      }
      if (this.take !== take) return; // the table has jumped meanwhile
      take.end();
      this.draw(step.to);
      this.queue.shift();
    }
    this.rest();
  }

  private jump(next: MatchState, skipped: Step[] = []): void {
    const { take } = this;
    this.take = null;
    this.queue.length = 0;
    take?.end();
    this.draw(next);
    this.performer.jump(next, skipped);
    this.rest();
  }

  private rest(): void {
    this.take = null;
    this.note();
    for (const go of this.waiting.splice(0)) go();
  }

  private draw(state: MatchState): void {
    drawNow(() => this.shown.set({ ...state, ...nowOf(this.match.state.get()) }));
  }

  /** 0: do not animate. */
  private tempo(pace: Via["pace"]): number {
    const { animations, watchSpeed } = this.settings.get();
    const tempo = document.hidden ? 0 : TEMPO[animations];
    if (pace === "own") return tempo * OWN;
    if (pace !== "watch" || !tempo) return tempo;
    const clock = watchDelay(watchSpeed);
    return clock < MOVE_MS / 6 ? 0 : Math.max(tempo, MOVE_MS / clock);
  }
}

const TEMPO: Record<Animations, number> = { off: 0, slow: 0.6, normal: 1, fast: 1.8 };

/** What is not about a move but about this moment: it shows at once. */
function nowOf({ aiming, thinkingSince, handChosen, watchPlaying, revision }: MatchState) {
  return { aiming, thinkingSince, handChosen, watchPlaying, revision };
}

function samePlace(a: MatchState, b: MatchState): boolean {
  return a.session === b.session && a.played.length === b.played.length && a.played.at(-1) === b.played.at(-1);
}

function sceneOf({ action, events, before }: HistStep, from: MatchState, to: MatchState): Scene {
  const modes = () => (JSON.parse(before.modeChoiceInfo()) as ModeChoiceInfo | null)?.options ?? [];
  const move = readMove(action, from.snap!.full, modes);
  // A choice is part of the move that asks for it.
  move.by ??= from.asking;
  return readScene(move, events, from.snap!.full, to.snap!.full);
}

function blowOf({ given }: Scene, from: MatchState): MatchState | null {
  const snap = from.snap!;
  return given.length ? { ...from, snap: { ...snap, full: withGiven(snap.full, given) } } : null;
}

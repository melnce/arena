/**
 * The turn trainer: one of your own turns that cost you much is put on the table, you play it again, and it is judged against
 * the bot's. What you have played may still be judged while you are at the next one.
 */
import { terminateReviewWorkers } from "../../../src/bot-client.ts";
import { FULL_REVIEW } from "../../../src/review-spec.ts";
import type { LogStep, NeutralAction } from "../../../src/types.ts";
import { readKey, writeKey } from "../lib/storage.ts";
import { createStore } from "../lib/store.ts";
import { matching, turnsByLoss, type CostlyTurn } from "../model/history.ts";
import { lastOf, nextTurn, type Decisions, type Practised } from "../model/practice.ts";
import { decisionsOf, type TurnReview, type TurnRow, type Whose } from "../model/review.ts";
import { NOTHING_READ, type App } from "../view/context.ts";
import type { History } from "./history.ts";
import type { Match, Played } from "./match.ts";
import { readHistory, showLine } from "./replay.ts";
import { linesOf } from "./review.ts";
import { TurnJudge, type JudgeEffort } from "./turn-judge.ts";

/** One turn played again. */
export type Try = {
  turn: CostlyTurn;
  /** What it was in the match, from here to its end. */
  then: Decisions;
  /** Right after the bot's line has been seen. That says nothing about you, so it does not count. */
  again: boolean;
  judge: TurnJudge;
  /** The match up to the turn and, once it has been played, what you did in it this time. */
  match: Played;
  /** Your line this time beside the bot's, before anything is known of it. Null: it is on the table. */
  lines: TurnReview | null;
  /** The match is over with it, and you have won. */
  won: boolean;
  /** As far as they are known: more than one if luck has spoken in the turn. */
  decisions: TurnReview[];
  judged: boolean;
  failed: boolean;
};

/** From the start screen. `atOnce`: some turns have been chosen in the list, and one of them is dealt. */
export function practiseTurns(app: App, atOnce = false): void {
  const { turnTrainer, screen } = app;
  screen.set({ panel: null, ...NOTHING_READ });
  turnTrainer.open();
  if (atOnce) dealTurn(app);
  else readHistory(app);
}

/** The next one, or the same once more. */
export function dealTurn({ turnTrainer, stage, toast }: App, again?: CostlyTurn): void {
  if (turnTrainer.deal(again)) stage.title("Play this turn again");
  else toast("There is no turn here that can be played.");
}

/** Has a line played on the table: what you did this time or in the match, or what the bot would do. */
export function watchTry(app: App, { match }: Try, row: TurnRow, whose: Whose): void {
  showLine(app, { row, whose }, "trainer", () => {
    // No address leads to it: it is no match of the history.
    app.history.state.set({ opened: null });
    app.match.replay(match);
  });
}

const KEY = "arena2.turns";
const CLOSED = { open: false, tries: [], at: null };

export class TurnTrainer {
  /** `tries`: those of this sitting. `at`: the one on the screen while none is on the table. Null: you choose which turns are dealt. */
  readonly state = createStore<{ open: boolean; tries: Try[]; at: number | null }>(CLOSED);

  /** How closely a turn is looked at. The tests take less. */
  effort: JudgeEffort = { ...FULL_REVIEW, ahead: 512 };

  private readonly match: Match;
  private readonly history: History;
  /** The turns of this sitting, those included that were not played to their end. */
  private dealt: string[] = [];
  /** Changes when the trainer is left. */
  private run = 0;
  /** What the workers are busy with. */
  private now: TurnJudge | null = null;

  constructor(match: Match, history: History) {
    this.match = match;
    this.history = history;
    match.onTurnPlayed = (steps) => this.played(steps);
    match.state.subscribe(() => {
      // The table was left in the middle of it.
      if (this.onTable && match.session?.cfg.oneTurnFrom == null) this.drop();
    });
  }

  /** The turns to choose from: those of the list, as it is searched there. */
  get turns(): CostlyTurn[] {
    const { matches, filter, lethals } = this.history.state.get();
    return turnsByLoss(matching(matches ?? [], filter)).filter(({ row }) => !lethals || row.missedLethal);
  }

  /** What is known of your turns from earlier, on this device. */
  get practised(): Practised {
    try {
      return JSON.parse(readKey(KEY) ?? "{}") as Practised;
    } catch {
      return {};
    }
  }

  open(): void {
    this.state.set({ ...CLOSED, open: true });
  }

  leave(): void {
    this.run += 1;
    this.now = null;
    this.dealt = [];
    terminateReviewWorkers();
    this.state.set(CLOSED);
  }

  show(at: number | null): void {
    this.state.set({ at });
    this.look();
  }

  /** False: there is no turn that could be played. */
  deal(again?: CostlyTurn): boolean {
    if (again) return this.lay(again, true);
    const { turns, practised } = this;
    for (let turn; (turn = nextTurn(turns, practised, this.dealt, Math.random)); turns.splice(turns.indexOf(turn), 1)) {
      if (this.lay(turn, false)) return true;
    }
    return false;
  }

  /** By today's rules not every match comes as far as it did. Then the turn cannot be played. */
  private lay(turn: CostlyTurn, again: boolean): boolean {
    const { startAt, steps, turn: number } = turn.row;
    const { match: whole } = this.history.asPlayed(turn.match.key);
    if (startAt > whole.actions.length) return false;
    const match: Played = { id: null, cfg: whole.cfg, actions: whole.actions.slice(0, startAt) };
    const judge = new TurnJudge(match, number, steps.better as NeutralAction[], this.effort);
    const then = decisionsOf(whole.review!).filter((one) => one.turn === number && one.startAt >= startAt);
    const one: Try = { turn, then, again, judge, match, lines: null, won: false, decisions: [], judged: false, failed: false };
    const tries = [...this.state.get().tries, one];
    this.dealt.push(turn.key);
    this.match.playTurn(match);
    this.state.set({ tries, at: tries.length - 1 });
    this.look();
    return true;
  }

  private get onTable(): Try | undefined {
    return this.state.get().tries.find(({ lines }) => !lines);
  }

  private played(steps: LogStep[]): void {
    const { turn, judge, match: before } = this.onTable!;
    const match = { ...before, actions: [...before.actions, ...steps] };
    const won = this.match.session!.game.winner() === before.cfg.humanSide;
    this.put(judge, { match, won, lines: unjudged(match, turn.row) });
    this.match.leave();
    this.look();
  }

  private drop(): void {
    this.state.set({ tries: this.state.get().tries.filter(({ lines }) => lines), at: null });
  }

  private put(judge: TurnJudge, some: Partial<Try>): void {
    this.state.set({ tries: this.state.get().tries.map((one) => (one.judge === judge ? { ...one, ...some } : one)) });
  }

  /** Everything that has been played is judged, and the turn on the table is prepared. */
  get atRest(): boolean {
    return this.todo() === null;
  }

  /** First the one on the screen, then what was left unfinished, and then what can be done ahead for the one on the table. */
  private todo(): Try | null {
    const { tries, at } = this.state.get();
    const open = (one?: Try) => (one?.lines && !one.judged && !one.failed ? one : null);
    const { onTable } = this;
    return open(tries[at ?? -1]) ?? tries.find(open) ?? (onTable && !onTable.judge.ready ? onTable : null);
  }

  /** Something has changed. Whatever the workers are busy with waits for a turn that somebody is looking at, and goes on afterwards. */
  private look(): void {
    const next = this.todo();
    if (!this.now) void this.work();
    else if (next?.lines && next.judge !== this.now) terminateReviewWorkers();
  }

  private async work(): Promise<void> {
    const { run } = this;
    for (let one = this.todo(); one; one = this.todo()) {
      const { judge } = one;
      const wanted = () => run === this.run && this.todo()?.judge === judge;
      this.now = judge;
      try {
        if (one.lines) await this.judge(one, wanted);
        else await judge.goAhead(() => wanted() && this.onTable?.judge === judge);
      } catch (err) {
        if (run !== this.run) return;
        if (!wanted()) continue;
        console.debug("a turn could not be judged:", err);
        terminateReviewWorkers();
        if (one.lines) this.put(judge, { failed: true });
        else judge.ready = true; // Perhaps there are workers again when it has been played.
      }
      if (run !== this.run) return;
    }
    this.now = null;
  }

  private async judge({ turn, again, judge, match, decisions }: Try, wanted: () => boolean): Promise<void> {
    for await (const decision of judge.judge(match.actions.slice(turn.row.startAt), decisions, wanted)) {
      decisions = [...decisions, { ...decision, ...linesOf(match, decision) }];
      this.put(judge, { decisions });
    }
    if (!wanted()) return;
    this.put(judge, { judged: true });
    if (!again) writeKey(KEY, JSON.stringify({ ...this.practised, [turn.key]: lastOf(decisions, Date.now()) }));
  }
}

function unjudged(match: Played, { turn, startAt, steps }: TurnRow): TurnReview {
  const both = { startAt, hisSteps: match.actions.slice(startAt), botActions: steps.better as NeutralAction[], hisLuck: null, botLuck: null };
  return { turn, after: null, ...both, same: false, cost: 0, error: 0, deals: 0, missedLethal: false, ...linesOf(match, both) };
}

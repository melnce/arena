/** A match that is over, on the table again: all of it turn by turn, or one turn of it, to be watched or to be played again. */
import type { CostlyTurn } from "../model/history.ts";
import type { TurnRow, Whose } from "../model/review.ts";
import { moveAt, nextTurn, turnAt, type Span } from "../model/turns.ts";
import { NOTHING_READ, type App } from "../view/context.ts";
import type { Behind, Line } from "./match.ts";

/** Whatever is on the table is over, and goes. */
export function openHistory(app: App): void {
  app.match.leave();
  app.screen.set({ panel: "history", ...NOTHING_READ });
  readHistory(app);
}

/** First what this device has, then what it can get from the others. */
export function readHistory({ history, toast }: App): void {
  void history
    .load()
    .then(() => history.fetchOthers())
    .catch((e) => toast(`The matches could not be read: ${String(e)}`));
}

export function openPastMatch({ match, history, screen, toast }: App, key: string): void {
  const { match: played, asItWas } = history.open(key);
  match.replay(played);
  screen.set({ panel: null, ...NOTHING_READ });
  const { turns, cutShort } = match.state.get().replay!;
  if (cutShort) toast(`The rules have changed since this match. It can be shown up to turn ${turns.at(-1)!.turn}.`);
  else if (!asItWas) toast("The rules have changed since this match. It does not come out as it did.");
}

/** The match that is just over. By now it is in the record, unless this browser keeps none. */
export async function watchReplay(app: App): Promise<void> {
  const { match, history } = app;
  const { played } = match;
  if (!played) return;
  await history.load().catch(() => {});
  const key = history.keyOfSession(played.id);
  if (key) return openPastMatch(app, key);
  history.state.set({ opened: null });
  match.replay(played);
}

export function reviewMatch({ match, review, toast }: App): void {
  match.pauseWatch();
  const { played } = match;
  if (played) void review.open(played).catch((e) => toast(String(e)));
}

/** It goes on out of sight if matches are reviewed by themselves. Otherwise the rest waits until it is opened again. */
export function closeReview({ review, backlog, settings }: App): void {
  review.state.set({ open: false });
  const { of, working } = review.state.get();
  if (working && of !== null && settings.get().autoReview) backlog.add(of);
  else if (!backlog.state.get().waiting.includes(of ?? "")) review.stop();
}

/** From the replay. The list opens at the turn that is on the table, if it is yours. */
export function reviewFromHere(app: App): void {
  const { session, replay, played } = app.match.state.get();
  const now = replay!.turns[turnAt(replay!.turns, played.length)]!;
  reviewMatch(app);
  if (now.seat === session!.cfg.humanSide) app.review.state.set({ opened: now.from });
}

/** One of the decisions in the review, to be played again in another way. */
export function openTurn(app: App, { startAt }: { startAt: number }): void {
  leaveReview(app, startAt);
  app.match.playAgain(startAt);
}

/** The same decision, to see what you did or what the bot would do. */
export function watchTurn(app: App, row: TurnRow, whose: Whose): void {
  leaveReview(app, row.startAt);
  showLine(app, { row, whose }, "review");
}

/** Coming back, the list opens at that turn. */
function leaveReview(app: App, opened: number): void {
  closeReview(app);
  app.review.state.set({ opened });
}

/** A turn out of the list, to be watched or to be played again. The match it is from waits behind it. */
export function openCostly(app: App, { key, match, row }: CostlyTurn, how: Whose | "play"): void {
  const lay = () => openPastMatch(app, match.key);
  app.history.state.set({ turn: key });
  if (how !== "play") return showLine(app, { row, whose: how }, "turns", lay);
  app.match.state.atOnce(() => {
    lay();
    app.match.playAgain(row.startAt, "turns");
  });
}

/** What you played instead, or the bot, from the same position. */
export function showOther(app: App, whose: Whose): void {
  const { replay, behind } = app.match.state.get();
  showLine(app, { row: replay!.line!.row, whose }, behind!);
}

/** `lay`: puts its match on the table, if that is not there yet. Nobody sees it, so it need not be drawn. */
export function showLine({ match, stage }: App, line: Line, behind: Behind, lay = () => {}): void {
  match.state.atOnce(() => {
    lay();
    match.showLine(line, behind);
  });
  if (match.state.get().replay?.line) stage.title(TITLES[line.whose][line.row[line.whose].length > 0 ? 0 : 1]!);
}

/** Said of a turn with moves in it, and of one without. */
const TITLES: Record<Whose, string[]> = {
  you: ["You played", "You ended the turn"],
  better: ["The bot would play", "The bot would end the turn"],
};

export function backToMatch(app: App): void {
  const { behind } = app.match.state.get();
  if (behind === "turns") return openHistory(app);
  if (behind === "trainer") return app.match.leave(); // It waits where the table was.
  app.match.backToMatch();
  if (behind === "review") reviewMatch(app);
}

/** The beginning of the turn before or after. */
export function turn({ match }: App, by: 1 | -1): void {
  const { replay, played } = match.state.get();
  if (replay) match.goTo(nextTurn(replay.turns, played.length, by));
}

/** One move back or on. In a turn that is watched, the targets that were picked for it go with it. */
export function move({ match }: App, by: 1 | -1): void {
  const { replay, played } = match.state.get();
  if (!replay?.line) return by > 0 ? match.redo() : match.undo();
  const { moves } = replay.line;
  const to = by > 0 ? moves.find((m) => m.to > played.length)?.to : moves[moveAt(moves, played.length)]?.from;
  if (to != null) match.goTo(to, by > 0);
}

/** One move of the turn that is watched, whether it has been shown or not. */
export function showMove({ match }: App, { from, to }: Span): void {
  match.goTo(from);
  match.goTo(to, true);
}

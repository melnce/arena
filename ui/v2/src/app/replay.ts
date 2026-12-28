/** A match that is over, on the table again: from the history or its result, turn by turn, and from its review. */
import { HISTORY_LIMIT, toPositionLog } from "../../../src/session.ts";
import { nextTurn } from "../model/turns.ts";
import { NOTHING_READ, type App } from "../view/context.ts";

/** Whatever is on the table is over, and goes. */
export function openHistory({ match, history, screen, toast }: App): void {
  match.leave();
  screen.set({ panel: "history", ...NOTHING_READ });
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

/** One of the turns in the review: a replay goes there, and of the match just over it comes to the table to be played again. */
export function openTurn({ match, review, toast }: App, { startAt }: { startAt: number }): void {
  review.leaveFor(startAt);
  if (match.state.get().replay) return match.goTo(startAt);
  const log = toPositionLog(match.session!);
  // Redo holds only so many steps, and the turn itself must stay within reach of them.
  const warning = match.replayTurn({ ...log, actions: log.actions.slice(0, startAt + HISTORY_LIMIT), at: startAt });
  if (warning) toast(warning);
}

export function backToMatch(app: App): void {
  const { behind } = app.match.state.get();
  app.match.backToMatch();
  if (behind === "review") reviewMatch(app);
}

/** The beginning of the turn before or after. */
export function turn({ match }: App, by: 1 | -1): void {
  const { replay, played } = match.state.get();
  if (replay) match.goTo(nextTurn(replay.turns, played.length, by));
}

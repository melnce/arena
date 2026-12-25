/** From the review to one of its turns on the table, and back again. */
import type { App } from "../view/context.ts";

export function replayTurn({ match, review, toast }: App, turn: { turn: number; startAt: number }): void {
  const log = review.leaveFor(turn);
  const warning = log && match.replayTurn(log);
  if (warning) toast(warning);
}

export function backToReview({ match, review, toast }: App): void {
  match.backToMatch();
  if (match.session) void review.open(match.session).catch((e) => toast(String(e)));
}

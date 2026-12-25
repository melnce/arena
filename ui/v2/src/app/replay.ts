/** From the review to one of its turns on the table, and back again. */
import type { ReviewRowView } from "../../../src/review-session.ts";
import type { App } from "../view/context.ts";

export function replayTurn({ match, review, toast }: App, row: ReviewRowView): void {
  const log = review.leaveFor(row);
  const warning = log && match.replayTurn(log);
  if (warning) toast(warning);
}

export function backToReview({ match, review, toast }: App): void {
  match.backToMatch();
  if (match.session) void review.open(match.session).catch((e) => toast(String(e)));
}

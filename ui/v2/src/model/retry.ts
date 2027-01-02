/** A match that had ended was taken back and played on in another way. What of a review belongs to the retry, and what to both. */
import type { CaptureReview, Retry } from "../../../src/captures.ts";

/** What was decided in the retry itself. The rest stands in the other match, and counts there. */
export function itsOwn(review: CaptureReview, { from }: Retry): CaptureReview {
  const { mulligan, turns } = review;
  return {
    ...review,
    mulligan: mulligan && mulligan.at >= from ? mulligan : null,
    // A decision is over with the step whose luck ends it, or with its turn.
    turns: turns.filter(({ at, human, human_luck }) => at + (human_luck ?? human.length) >= from),
  };
}

/** What a review of the other match says of this one too: the turns that were over before they parted. */
export function ofBoth(review: CaptureReview, { from }: Retry): CaptureReview {
  const { mulligan, turns } = review;
  return {
    ...review,
    mulligan: mulligan && mulligan.at < from ? mulligan : null,
    turns: turns.filter(({ at, human }) => at + human.length < from),
  };
}

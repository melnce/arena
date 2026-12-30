/** Which match is reviewed next, while others are played, looked at, or reviewed because somebody asked. */

/** `id`s are those of the matches' sessions in the game record. */
export type OnTable = { id: string | null; over: boolean };
export type AtWork = { of: string | null; open: boolean; working: boolean };

/** `waiting`: the latest match last. Null: none of them now. */
export function nextReview(waiting: string[], table: OnTable | null, review: AtWork): string | null {
  const over = table?.over ? table.id : null;
  // A match that goes on is another one with every move.
  const ready = waiting.filter((id) => id !== table?.id || id === over);
  // Whoever has a review open waits for that one.
  if (review.open) return null;
  if (over !== null && ready.includes(over)) return over;
  // What has been begun is finished first.
  if (review.working) return ready.find((id) => id === review.of) ?? null;
  // There is one review at a time, and that of the match on the table stays at hand.
  if (over !== null && over === review.of) return null;
  return ready.at(-1) ?? null;
}

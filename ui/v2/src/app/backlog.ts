/** Matches that nobody has reviewed yet get their review one after the other, out of sight. */
import type { App } from "../view/context.ts";

/**
 * `missing`: their keys at any moment, in the order they are wanted. It goes on until the returned function is called,
 * and tells `done` when it is through with them. What has been found by then is in the game record.
 */
export function reviewTheRest({ history, review, toast }: App, missing: () => string[], done: () => void): () => void {
  let on = true;
  const tried = new Set<string>();
  const next = () => (on ? missing().find((key) => !tried.has(key)) : undefined);
  const one = async (key: string) => {
    const { match } = history.find(key);
    // The record does not take the review of half a match.
    if (match.cutShort) return;
    await review.open(match, false);
    if (on) await history.load();
  };
  void (async () => {
    for (let key = next(); key; key = next()) {
      tried.add(key);
      await one(key).catch((err) => console.debug(`no review of ${key}:`, err));
    }
    if (!on) return;
    const left = missing().length;
    if (left > 0) toast(`${left} ${left === 1 ? "match" : "matches"} could not be reviewed.`);
    done();
  })();
  return () => {
    on = false;
    review.close();
  };
}

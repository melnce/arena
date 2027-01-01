/** An opening hand while it is chosen. */
import type { Swap } from "./review.ts";

export const KEEP_ALL: Swap = [false, false, false, false];

/** Two choices that keep the same cards are one, whichever of two copies goes back. */
export const keptBy = (cards: string[], swap: Swap): string =>
  cards
    .filter((_, i) => !swap[i])
    .sort()
    .join();

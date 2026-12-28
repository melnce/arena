/** The patches of the game since the arena keeps a record, the latest first. A check (tools/patches.mjs) sees to it that none is missing. */
import list from "../../cards/official/patches.json" with { type: "json" };

export type Patch = {
  /** When the game got it. By this day the record of a match names it. */
  day: string;
  /** The card set it brought. A patch without one changed cards that were there. */
  set?: number;
  name?: string;
  /** When the arena got it. Only for patches from before a match was recorded with its patch. */
  here?: string;
};

export const PATCHES: readonly Patch[] = list;

/** The one whose cards this build has. */
export const LATEST = PATCHES[0]!;

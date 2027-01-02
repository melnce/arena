/**
 * How often the bot would win a deal with your cards: whether a match that was lost is worth another try.
 *
 * Nobody has to wait for Full strength to play it ten times. A small bot plays it out on both sides, and how its share of
 * wins goes with that of Full strength has been measured (`docs/ui-v2.md`, "How often the bot wins a deal").
 */
import type { GameCapture, Odds } from "../../../src/captures.ts";
import { keepsOrder } from "./deal.ts";

/** So many times a deal is played out. Twice as many would say hardly more. */
export const TRIES = 24;

/**
 * Only a deal that brings the same cards again is worth it or not. Ranked matches had other luck than their seed, and a
 * retry is the deal of the match that it was taken back from.
 */
export function wantsOdds({ final, winner, humanSide, source, seed, retry }: GameCapture): boolean {
  return final && winner !== null && winner !== humanSide && source !== "ranked" && !retry && keepsOrder(BigInt(seed));
}

/** What Full strength wins of a deal that you have lost, from 0 to 1, when the small bot has won so many. */
export function chanceOf({ won, of }: Pick<Odds, "won" | "of">): number {
  return 0.08 + (0.8 * won) / of;
}

/** In steps of 10. More than that the small bot cannot tell. */
export const inPercent = (chance: number): number => 10 * Math.round(10 * chance);

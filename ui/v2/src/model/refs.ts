/** Names for everything on the table a finger or cursor can touch. Used in `data-ref`. */
import type { PlayerId } from "../../../src/types.ts";

export type Ref = string;

export const handRef = (p: PlayerId, pos: number): Ref => `hand:${p}:${pos}`;
export const fieldRef = (p: PlayerId, slot: number): Ref => `field:${p}:${slot}`;
export const leaderRef = (p: PlayerId): Ref => `leader:${p}`;
export const evolveRef = (p: PlayerId, superEvolve: boolean): Ref =>
  `${superEvolve ? "super" : "evolve"}:${p}`;
export const crestRef = (p: PlayerId, index: number): Ref => `crest:${p}:${index}`;

export type ParsedRef = {
  zone: "hand" | "field" | "leader" | "evolve" | "super" | "crest";
  player: PlayerId;
  index: number;
};

export function parseRef(ref: Ref): ParsedRef {
  const [zone, player, index] = ref.split(":");
  return {
    zone: zone as ParsedRef["zone"],
    player: player as PlayerId,
    index: index == null ? -1 : Number(index),
  };
}

export const otherSeat = (p: PlayerId): PlayerId => (p === "a" ? "b" : "a");

/** Neutral-action lines for post-game review, using names from each action's state. */

import { lookupText } from "./catalog.ts";
import type { Game as WasmGame } from "../pkg/arena_wasm.js";
import {
  isReseedStep,
  type FullState,
  type HandCardInfo,
  type LogStep,
  type ModeChoiceInfo,
  type NeutralAction,
  type PlayerId,
} from "./types.ts";

export type LineSnap = {
  nameOnBoard: (player: PlayerId, slot: number) => string;
  nameInHand: (player: PlayerId, pos: number) => string;
  playForm: (player: PlayerId, pos: number) => string | null;
  modeName: (index: number) => string | null;
  cardName: (id: string) => string;
};

type Bit =
  | { k: "play"; name: string; form: string | null }
  | { k: "evolve"; name: string; super: boolean }
  | { k: "attack"; name: string; target: string; leader: boolean }
  | { k: "engage"; name: string }
  | { k: "fuse"; host: string; partners: string[] }
  | { k: "bonus" }
  | { k: "choose"; fragment: string };

const FORM_LABEL: Record<string, string> = {
  enhance: "enhanced",
  accelerate: "accelerate",
  crystallize: "crystallize",
};

function other(p: PlayerId): PlayerId {
  return p === "a" ? "b" : "a";
}

function joinAnd(names: string[]): string {
  if (names.length === 0) return "";
  if (names.length === 1) return names[0]!;
  if (names.length === 2) return `${names[0]} and ${names[1]}`;
  return `${names.slice(0, -1).join(", ")}, and ${names[names.length - 1]}`;
}

export function snapFromGame(game: WasmGame): LineSnap {
  const full = JSON.parse(game.full()) as FullState;
  const hand: Record<PlayerId, HandCardInfo[]> = {
    a: JSON.parse(game.handInfo("a")) as HandCardInfo[],
    b: JSON.parse(game.handInfo("b")) as HandCardInfo[],
  };
  let mode: ModeChoiceInfo | null = null;
  try {
    mode = JSON.parse(game.modeChoiceInfo()) as ModeChoiceInfo | null;
  } catch {
    mode = null;
  }
  const cardName = (id: string) => {
    try {
      const n = lookupText(id).name;
      return n || id;
    } catch {
      return id;
    }
  };
  return {
    nameOnBoard: (player, slot) => {
      const inst = full.players[player].field[slot];
      if (inst?.name) return inst.name;
      if (inst?.card) return cardName(inst.card);
      return `slot ${slot}`;
    },
    nameInHand: (player, pos) => {
      const inst = full.players[player].hand[pos];
      if (inst?.name) return inst.name;
      if (inst?.card) return cardName(inst.card);
      return `card ${pos}`;
    },
    playForm: (player, pos) => {
      const info = hand[player]?.find((h) => h.pos === pos) ?? hand[player]?.[pos];
      const form = info?.form;
      if (!form || form === "normal") return null;
      return FORM_LABEL[form] ?? form;
    },
    modeName: (index) => mode?.options?.[index] ?? null,
    cardName,
  };
}

function chooseFragment(act: Extract<NeutralAction, { choose: unknown }>, snap: LineSnap): string {
  const o = act.choose.option;
  if (o === "leader") return "on the leader";
  if (typeof o === "object" && o && "mode" in o) {
    const printed = snap.modeName(o.mode);
    return printed ? `(${printed})` : `(mode ${o.mode + 1})`;
  }
  if (typeof o === "object" && o && "card" in o) {
    return `(${snap.cardName(o.card)})`;
  }
  if (typeof o === "object" && o && "slot" in o) {
    const owner = o.player ?? act.choose.player;
    return `on ${snap.nameOnBoard(owner, o.slot)}`;
  }
  return "";
}

function bitFor(act: NeutralAction, snap: LineSnap): Bit | null {
  if ("end_turn" in act || "confirm" in act || "mulligan" in act) return null;
  if ("play" in act) {
    return {
      k: "play",
      name: snap.nameInHand(act.play.player, act.play.hand_pos),
      form: snap.playForm(act.play.player, act.play.hand_pos),
    };
  }
  if ("evolve" in act) {
    return {
      k: "evolve",
      name: snap.nameOnBoard(act.evolve.player, act.evolve.slot),
      super: act.evolve.super,
    };
  }
  if ("attack" in act) {
    const enemy = other(act.attack.player);
    const tgt = act.attack.target;
    const leader = tgt === "leader";
    const target = tgt === "leader" ? "the leader" : snap.nameOnBoard(enemy, tgt.slot);
    return {
      k: "attack",
      name: snap.nameOnBoard(act.attack.player, act.attack.attacker_slot),
      target,
      leader,
    };
  }
  if ("engage" in act) {
    return { k: "engage", name: snap.nameOnBoard(act.engage.player, act.engage.slot) };
  }
  if ("fuse" in act) {
    const host = snap.nameInHand(act.fuse.player, act.fuse.host_pos);
    const partners = act.fuse.partner_pos.map((p) => snap.nameInHand(act.fuse.player, p));
    return { k: "fuse", host, partners };
  }
  if ("bonus_pp" in act) return { k: "bonus" };
  if ("choose" in act) {
    const fragment = chooseFragment(act, snap);
    if (!fragment) return null;
    return { k: "choose", fragment };
  }
  return null;
}

function attachChooses(bits: Bit[]): Bit[] {
  const out: Bit[] = [];
  for (const b of bits) {
    if (b.k === "choose" && out.length > 0) {
      const prev = out[out.length - 1]!;
      const frag = b.fragment;
      if (prev.k === "play") {
        if (frag.startsWith("(") && !prev.form) {
          prev.form = frag.slice(1, -1);
        } else if (frag.startsWith("on ")) {
          (prev as Bit & { name: string }).name = `${prev.name} ${frag}`;
        } else {
          (prev as Bit & { name: string }).name = `${prev.name} ${frag}`;
        }
        continue;
      }
      if ("name" in prev && typeof prev.name === "string") {
        prev.name = `${prev.name} ${frag}`;
        continue;
      }
    }
    out.push(b);
  }
  return out;
}

type AttackBit = Extract<Bit, { k: "attack" }>;

function mergeAttacks(bits: Bit[]): Bit[] {
  const out: Bit[] = [];
  for (const b of bits) {
    const prev = out[out.length - 1];
    if (b.k === "attack" && prev && prev.k === "attack") {
      const a = prev as AttackBit;
      if (a.name === b.name) {
        if (a.target !== b.target) a.target = `${a.target} and ${b.target}`;
        continue;
      }
      if (a.leader && b.leader) {
        a.name = `${a.name} and ${b.name}`;
        continue;
      }
    }
    out.push(b);
  }
  return out;
}

function renderBit(b: Bit, lastName: string | null): { text: string; lastName: string | null } {
  switch (b.k) {
    case "play": {
      const extra = b.form ? ` (${b.form})` : "";
      return { text: `${b.name}${extra}`, lastName: b.name };
    }
    case "evolve": {
      const verb = b.super ? "super-evolve" : "evolve";
      const who = lastName && b.name === lastName ? "it" : b.name;
      return { text: `${verb} ${who}`, lastName: b.name };
    }
    case "attack": {
      const who = lastName && b.name === lastName ? "it" : b.name;
      const verb = b.name.includes(" and ") ? "attack" : "attacks";
      const subject = who === "it" ? "it" : who;
      const v = subject === "it" ? "attacks" : verb;
      return { text: `${subject} ${v} ${b.target}`, lastName: b.name };
    }
    case "engage":
      return { text: `engage ${b.name}`, lastName: b.name };
    case "fuse":
      return {
        text: `fuse ${b.host} with ${joinAnd(b.partners)}`,
        lastName: b.host,
      };
    case "bonus":
      return { text: "use the bonus play point", lastName };
    case "choose":
      return { text: b.fragment, lastName };
  }
}

export function lineTextFromSnaps(actions: NeutralAction[], snaps: LineSnap[]): string {
  const raw: Bit[] = [];
  for (let i = 0; i < actions.length; i++) {
    const bit = bitFor(actions[i]!, snaps[i] ?? snaps[snaps.length - 1]!);
    if (bit) raw.push(bit);
  }
  const bits = mergeAttacks(attachChooses(raw));
  const parts: string[] = [];
  let lastName: string | null = null;
  for (const b of bits) {
    const r = renderBit(b, lastName);
    parts.push(r.text);
    lastName = r.lastName;
  }
  return parts.join(", ");
}

export function lineTextOnGame(game: WasmGame, steps: LogStep[]): string {
  const g = game.clone();
  try {
    const actions: NeutralAction[] = [];
    const snaps: LineSnap[] = [];
    for (const step of steps) {
      if (isReseedStep(step)) {
        g.reseed(String(step.reseed));
        continue;
      }
      actions.push(step);
      snaps.push(snapFromGame(g));
      g.apply(JSON.stringify(step));
    }
    return lineTextFromSnaps(actions, snaps);
  } finally {
    g.free();
  }
}

export function sameLineText(): string {
  return "the same line as the bot";
}

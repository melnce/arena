/** Everything the engine says about the current position, read once per action. */
import {
  sessionBoardInfo,
  sessionHandInfo,
  sessionModeChoiceInfo,
  sessionPlayerInfo,
} from "../../../src/info.ts";
import { fullState, legalActions, type Session } from "../../../src/session.ts";
import type {
  BoardCardInfo,
  ChoiceNode,
  FullState,
  HandCardInfo,
  NeutralAction,
  PlayerId,
  PlayerInfo,
  TargetOpt,
} from "../../../src/types.ts";
import { fieldRef, handRef, leaderRef, parseRef, type Ref } from "./refs.ts";

export type Phase = "mulligan" | "choice" | "terminal" | "play";

/** One option of the open choice, with the engine's own action for it. */
export type ChoiceOption = {
  action: NeutralAction;
  /** Where the option sits on the table, or what to show in a dialog. */
  at: { ref: Ref } | { card: string } | { text: string };
};

export type OpenChoice = {
  player: PlayerId;
  node: ChoiceNode;
  options: ChoiceOption[];
  /** Options already taken in a multi-part choice. */
  picked: Ref[];
};

export type Snapshot = {
  full: FullState;
  legal: NeutralAction[];
  acting: PlayerId;
  phase: Phase;
  hand: Record<PlayerId, HandCardInfo[]>;
  board: Record<PlayerId, BoardCardInfo[]>;
  info: Record<PlayerId, PlayerInfo>;
  choice: OpenChoice | null;
};

export function takeSnapshot(s: Session): Snapshot {
  const full = fullState(s);
  const legal = legalActions(s);
  return {
    full,
    legal,
    acting: s.game.acting() as PlayerId,
    phase: phaseOf(full),
    hand: { a: sessionHandInfo(s, "a"), b: sessionHandInfo(s, "b") },
    board: { a: sessionBoardInfo(s, "a"), b: sessionBoardInfo(s, "b") },
    info: { a: sessionPlayerInfo(s, "a"), b: sessionPlayerInfo(s, "b") },
    choice: openChoice(s, full, legal),
  };
}

/** Which card or crest sits at `ref` right now. Null for leaders, orbs and empty places. */
export function occupant(snap: Snapshot, ref: Ref): string | null {
  const { zone, player, index } = parseRef(ref);
  const p = snap.full.players[player];
  if (zone === "crest") return p.crests[index]?.id ?? null;
  const card = zone === "hand" ? p.hand[index] : zone === "field" ? p.field[index] : null;
  return card ? String(card.id) : null;
}

function phaseOf(full: FullState): Phase {
  if (typeof full.phase === "object") return "choice" in full.phase ? "choice" : "mulligan";
  return full.phase === "terminal" ? "terminal" : "play";
}

function openChoice(s: Session, full: FullState, legal: NeutralAction[]): OpenChoice | null {
  if (typeof full.phase !== "object" || !("choice" in full.phase)) return null;
  const { player, node } = full.phase.choice;
  const places = optionPlaces(s, full, player, node);
  const legalKeys = new Set(legal.map((a) => JSON.stringify(a)));
  const options: ChoiceOption[] = [];
  const picked: Ref[] = [];
  const seenInDialog = new Set<string>();
  places.forEach((place, index) => {
    if (place.picked) {
      if ("ref" in place.at) picked.push(place.at.ref);
      return;
    }
    // The engine names option `index` itself, so copies, both boards and modes need no special case.
    const action = JSON.parse(
      s.game.engineActionToNeutral(JSON.stringify({ t: "Choose", i: index })),
    ) as NeutralAction;
    const key = JSON.stringify(action);
    if (!legalKeys.has(key)) return;
    if (!("ref" in place.at)) {
      if (seenInDialog.has(key)) return;
      seenInDialog.add(key);
    }
    options.push({ action, at: place.at });
  });
  return { player, node, options, picked };
}

type Place = { at: ChoiceOption["at"]; picked: boolean };

function optionPlaces(s: Session, full: FullState, player: PlayerId, node: ChoiceNode): Place[] {
  if ("fuse_partners" in node) {
    const { options, picked } = node.fuse_partners;
    return options.map((pos) => ({ at: { ref: handRef(player, pos) }, picked: picked.includes(pos) }));
  }
  if ("cards" in node) {
    return node.cards.options.map((card) => ({ at: { card }, picked: false }));
  }
  if ("modes" in node) {
    const printed = sessionModeChoiceInfo(s)?.options ?? [];
    const { options, picked } = node.modes;
    return options.map((mode) => ({
      at: { text: printed[mode] || `Option ${mode + 1}` },
      picked: picked.includes(mode),
    }));
  }
  const many = "multi_pick" in node ? node.multi_pick : node.targets;
  const picked = "multi_pick" in node ? node.multi_pick.picked : [];
  return many.options.map((o, i) => ({ at: targetPlace(full, o), picked: picked.includes(i) }));
}

function targetPlace(full: FullState, o: TargetOpt): ChoiceOption["at"] {
  if ("slot" in o) return { ref: fieldRef(o.player, o.slot) };
  if ("leader" in o) return { ref: leaderRef(o.leader) };
  if ("hand" in o) return { ref: handRef(o.hand.player, o.hand.pos) };
  if ("deck" in o) {
    const hit = full.players[o.deck.player].deck.find((c) => c.id === o.deck.id);
    return { card: hit?.card ?? "" };
  }
  if ("card" in o) return { card: o.card };
  return { text: `Option ${o.mode + 1}` };
}

/** The last moves of the match in plain words, for the reading column. */
import { lookupText } from "../../../src/catalog.ts";
import * as legal from "../../../src/legal.ts";
import type { HistStep, Session } from "../../../src/session.ts";
import type {
  EngineEvent,
  FullState,
  ModeChoiceInfo,
  NeutralAction,
  PlayerId,
} from "../../../src/types.ts";
import { otherSeat } from "./refs.ts";

export type FeedLine =
  | { key: number; turn: number; seat: PlayerId }
  | { key: number; seat: PlayerId; card: string; name: string; verb: string; detail: string };

export const isTurnLine = (l: FeedLine): l is Extract<FeedLine, { turn: number }> => "turn" in l;

const FORMS: Record<string, string> = {
  enhance: "Enhanced",
  accelerate: "Accelerated",
  crystallize: "Crystallized",
};

/** One step's line; `target` marks a pick that belongs to the line before it. */
type StepNote = { line: FeedLine } | { target: string } | null;

const noted = new WeakMap<HistStep, StepNote>();

export function recentFeed(s: Session, limit: number): FeedLine[] {
  const lines: FeedLine[] = [];
  let targets: string[] = [];
  for (let i = s.past.length - 1; i >= 0 && lines.length < limit; i--) {
    const step = s.past[i]!;
    let note = noted.get(step);
    if (note === undefined) {
      note = describe(step, i, hiddenSeat(s));
      noted.set(step, note);
    }
    if (!note) continue;
    if ("target" in note) {
      targets.unshift(note.target);
      continue;
    }
    const line = note.line;
    if (!isTurnLine(line) && targets.length > 0) {
      lines.push({ ...line, detail: [line.detail, ...targets].filter(Boolean).join(", ") });
    } else {
      lines.push(line);
    }
    targets = [];
  }
  return lines.reverse();
}

/** The seat whose hand must stay secret: its fuses and hand picks are told without names. */
function hiddenSeat(s: Session): PlayerId | null {
  const { mode, hideBotHand, humanSide } = s.cfg;
  return mode === "vs-bot" && hideBotHand ? otherSeat(humanSide) : null;
}

function describe(step: HistStep, key: number, hidden: PlayerId | null): StepNote {
  const { action, events } = step;
  const seat = legal.actionPlayer(action);
  if (!seat || "mulligan" in action || "confirm" in action || "bonus_pp" in action) return null;
  const start = events.find((e) => "turn_start" in e)?.turn_start as
    | { player: PlayerId; turn: number }
    | undefined;
  if ("end_turn" in action) {
    return start ? { line: { key, turn: start.turn, seat: start.player } } : null;
  }
  const full = JSON.parse(step.before.full()) as FullState;
  if ("choose" in action) {
    if (seat === hidden && picksFromHand(full)) return null;
    return { target: choiceText(action, full, step) };
  }
  const line = (card: string, verb: string, detail = ""): StepNote => ({
    line: { key, seat, card, name: lookupText(card).name, verb, detail },
  });
  const onField = (p: PlayerId, slot: number) => full.players[p].field[slot];
  if ("play" in action) {
    const form = playedForm(events);
    return line(action.play.card, form ? FORMS[form] ?? "Played" : "Played");
  }
  if ("attack" in action) {
    const { attacker_slot, target } = action.attack;
    const enemy = otherSeat(seat);
    const at = target === "leader" ? "the leader" : (onField(enemy, target.slot)?.name ?? "a follower");
    return line(onField(seat, attacker_slot)?.card ?? "", "Attacked", at);
  }
  if ("evolve" in action) {
    const card = onField(seat, action.evolve.slot)?.card ?? "";
    return line(card, action.evolve.super ? "Super-evolved" : "Evolved");
  }
  if ("engage" in action) return line(onField(seat, action.engage.slot)?.card ?? "", "Engaged");
  if ("fuse" in action) {
    if (seat === hidden) return { line: { key, seat, card: "", name: "Fused", verb: "cards in hand", detail: "" } };
    return line(full.players[seat].hand[action.fuse.host_pos]?.card ?? "", "Fused");
  }
  return null;
}

function picksFromHand(full: FullState): boolean {
  if (typeof full.phase !== "object" || !("choice" in full.phase)) return false;
  const { node } = full.phase.choice;
  if ("fuse_partners" in node) return true;
  const options = "targets" in node ? node.targets.options : "multi_pick" in node ? node.multi_pick.options : [];
  return options.some((o) => "hand" in o || "deck" in o);
}

function playedForm(events: EngineEvent[]): string | null {
  const play = events.find((e) => "play" in e)?.play as { form?: unknown } | undefined;
  return play?.form && typeof play.form === "object" ? (Object.keys(play.form)[0] ?? null) : null;
}

function choiceText(
  action: Extract<NeutralAction, { choose: unknown }>,
  full: FullState,
  step: HistStep,
): string {
  const { option, player } = action.choose;
  if (option === "leader") return "leader";
  if ("mode" in option) {
    const info = JSON.parse(step.before.modeChoiceInfo()) as ModeChoiceInfo | null;
    return info?.options[option.mode] ?? `option ${option.mode + 1}`;
  }
  if ("card" in option) return lookupText(option.card).name;
  const owner = option.player ?? otherSeat(player);
  return (
    full.players[owner].field[option.slot]?.name ??
    full.players[otherSeat(owner)].field[option.slot]?.name ??
    "a card"
  );
}

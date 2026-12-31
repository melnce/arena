/** The match in words: one line for each move, for the log beside the table and for the review. */
import type { Game } from "../../../pkg/arena_wasm.js";
import { cardNamed, lookupText } from "../../../src/catalog.ts";
import { actionPlayer } from "../../../src/legal.ts";
import type { HistStep, Session } from "../../../src/session.ts";
import {
  isReseedStep,
  type EngineEvent,
  type FullState,
  type LogStep,
  type ModeChoiceInfo,
  type PlayerId,
} from "../../../src/types.ts";
import { readMove, type Act, type Move, type Thing } from "./moves.ts";
import { hiddenSeat } from "./table.ts";

/** `card` is there when the name can be read up. */
export type Name = { name: string; card?: string };

export type MoveLine = {
  /** Its place among everything played. */
  key: number;
  seat: PlayerId;
  act: Act;
  /** Enhance, Accelerate or Crystallize, or an opening hand that was kept. */
  form: string | null;
  who: Name;
  /** Targets and chosen effects, in the order they were picked. */
  at: Name[];
};
/** Turn 0 is the opening hand. */
export type TurnLine = { key: number; seat: PlayerId; turn: number };
/** A card that found its hand full. Of a hidden hand only their number is told. */
export type BurnLine = { key: number; seat: PlayerId; burned: number; who: Name };
export type LogLine = MoveLine | TurnLine | BurnLine;

export const isTurnLine = (line: LogLine): line is TurnLine => "turn" in line;
export const isBurnLine = (line: LogLine): line is BurnLine => "burned" in line;
const isMoveLine = (line: LogLine): line is MoveLine => "act" in line;

type Words = [done: string, planned: string];

const WORDS: Partial<Record<Act, Words>> = {
  play: ["Played", "Play"],
  attack: ["Attacked", "Attack"],
  evolve: ["Evolved", "Evolve"],
  super: ["Super-evolved", "Super-evolve"],
  engage: ["Engaged", "Engage"],
  fuse: ["Fused", "Fuse"],
  bonus: ["Extra play point", "Extra play point"],
  mulligan: ["Sent back", "Send back"],
};
const FORMS: Record<string, Words> = {
  enhance: ["Enhanced", "Enhance"],
  accelerate: ["Accelerated", "Accelerate"],
  crystallize: ["Crystallized", "Crystallize"],
  kept: ["Kept all four cards", "Keep all four cards"],
};

/** `planned`: it has not been made, the bot would make it. */
export function moveWords({ act, form }: Pick<MoveLine, "act" | "form">, planned = false): string | undefined {
  return ((form && FORMS[form]) || WORDS[act])?.[planned ? 1 : 0];
}

/** A move without pictures. */
export function moveText({ who, at, ...how }: MoveLine): string {
  const targets = at.map(({ name }) => name).join(" and ");
  const what = [moveWords(how, true), targets].filter(Boolean).join(" → ");
  return who.name ? `${who.name}: ${what}` : what;
}

/** The words of `moveText`, and what they say. */
const SAID = new Map(
  [
    ...Object.entries(WORDS).map(([act, [, planned]]) => ({ planned, act, form: null })),
    ...["enhance", "accelerate", "crystallize"].map((form) => ({ planned: FORMS[form]![1], act: "play", form })),
  ].map(({ planned, ...how }) => [planned, how as Pick<MoveLine, "act" | "form">]),
);
const MOVE = new RegExp(`^(?:(.*?): )?(${[...SAID.keys()].join("|")})(?: → (.*))?$`);

/** A line of play out of the game record: its steps, and what `moveText` said of each move. Nothing has to be played for it. */
export function lineInWords(steps: LogStep[], words: string[]): MoveLine[] {
  const begin = steps.flatMap((step, key) => (isReseedStep(step) || "choose" in step || "confirm" in step ? [] : [{ step, key }]));
  return words.flatMap((text, i) => {
    const [, name = "", what, at = ""] = text.match(MOVE) ?? [];
    const how = SAID.get(what!);
    if (!how || !begin[i]) return [];
    const { step, key } = begin[i];
    return [{ key, seat: actionPlayer(step)!, ...how, who: name ? named(name) : { name }, at: namesIn(at) }];
  });
}

const named = (name: string): Name => ({ name, card: cardNamed(name) });

/** What `moveText` has joined with "and". That may also belong to a name, or to an effect, which is no name at all. */
function namesIn(words: string): Name[] {
  const names: Name[] = [];
  let open = "";
  for (const piece of words.split(" and ")) {
    open += (open && " and ") + piece;
    if (!LEADERS.includes(open) && !cardNamed(open)) continue;
    names.push(named(open));
    open = "";
  }
  return open ? [...names, { name: open }] : names;
}

type Note = {
  move: Move;
  form: string | null;
  /** Cards of the opening hand that went back. */
  back: Thing[];
  burned: Burn[];
  next: { seat: PlayerId; turn: number } | null;
  /** Burned when that turn had begun. */
  burnedNext: Burn[];
};
type Burn = { player: PlayerId; card: string };

/** A move is read once, while the position before it is still at hand. */
const notes = new WeakMap<LogStep, Note>();

/** `played`: how much of the match to tell. */
export function matchLog(session: Session, played: readonly LogStep[]): LogLine[] {
  for (const step of session.past) if (!notes.has(step.action)) notes.set(step.action, noteOf(step));
  // What the hidden hand fuses and picks from is told without names. The opening hands are told once a match is over.
  const { cfg } = session;
  return linesOf(played.map((action) => notes.get(action)), hiddenSeat(cfg), cfg.mode === "replay");
}

/** Reads the moves that wait on redo before anyone asks for them, for as long as there is time. True once all are read. */
export function readAhead({ game, future }: Session, isTime: () => boolean): boolean {
  let before = game;
  for (const { action, events, after } of [...future].reverse()) {
    if (!notes.has(action)) {
      if (!isTime()) return false;
      notes.set(action, noteOf({ action, before, events }));
    }
    before = after;
  }
  return true;
}

/** Moves that need not have been made, such as the bot's in the review. */
export function lineOfPlay(from: Game, steps: LogStep[]): MoveLine[] {
  const game = from.clone();
  try {
    const read = steps.map((step) => {
      if (isReseedStep(step)) {
        game.reseed(String(step.reseed));
        return undefined;
      }
      const before = game.clone();
      try {
        return noteOf({ action: step, before, events: JSON.parse(game.apply(JSON.stringify(step))) as EngineEvent[] });
      } finally {
        before.free();
      }
    });
    return linesOf(read, null).filter(isMoveLine);
  } finally {
    game.free();
  }
}

function noteOf({ action, before, events }: Pick<HistStep, "action" | "before" | "events">): Note {
  const modes = () => (JSON.parse(before.modeChoiceInfo()) as ModeChoiceInfo | null)?.options ?? [];
  const event = (name: string) => events.find((e) => name in e)?.[name];
  const burned = (some: EngineEvent[]) => some.flatMap((e) => (e.burn as Burn | undefined) ?? []);
  const { form } = (event("play") ?? {}) as { form?: unknown };
  const next = event("turn_start") as { player: PlayerId; turn: number } | undefined;
  const passes = next ? events.findIndex((e) => "turn_start" in e) : events.length;
  const full = JSON.parse(before.full()) as FullState;
  const { player, swap } = "mulligan" in action ? action.mulligan : { player: "a" as const, swap: [] };
  return {
    move: readMove(action, full, modes),
    back: full.players[player].hand.filter((_, i) => swap[i]).map(({ id, card }) => ({ uid: id, card })),
    form: form && typeof form === "object" ? Object.keys(form)[0]! : null,
    burned: burned(events.slice(0, passes)),
    next: next ? { seat: next.player, turn: next.turn } : null,
    burnedNext: burned(events.slice(passes)),
  };
}

function linesOf(read: Array<Note | undefined>, hidden: PlayerId | null, hands = false): LogLine[] {
  const lines: LogLine[] = [];
  const burn = (key: number, cards: Burn[]) => {
    const seen = cards.filter(({ player }) => player !== hidden);
    for (const { player: seat, card } of seen) lines.push({ key, seat, burned: 1, who: nameOf({ card }, seat) });
    const burned = cards.length - seen.length;
    if (burned) lines.push({ key, seat: hidden!, burned, who: { name: burned === 1 ? "A card" : `${burned} cards` } });
  };
  read.forEach((note, key) => {
    if (!note) return;
    const { move, form, back, burned, next, burnedNext } = note;
    const { seat, act, by, at } = move;
    const unseen = move.secret && seat === hidden;
    if (act === "choose") {
      // Since the move that asks, cards may have been burned.
      const asker = lines.filter((line) => !isBurnLine(line)).at(-1);
      if (at && !unseen && asker && isMoveLine(asker)) asker.at.push(nameOf(at, seat));
    } else if (act === "bonus") {
      lines.push({ key, seat, act, form, who: { name: "" }, at: [] });
    } else if (act === "mulligan" && hands) {
      const some = back.length > 0;
      const cards = some && seat === hidden ? [{ name: `${back.length} of 4 cards` }] : back.map((card) => nameOf(card, seat));
      lines.push({ key, seat, turn: 0 }, { key, seat, act, form: some ? null : "kept", who: { name: "" }, at: cards });
    } else if (by) {
      const who = unseen ? { name: "Cards in hand" } : nameOf(by, seat);
      lines.push({ key, seat, act, form, who, at: at ? [nameOf(at, seat)] : [] });
    }
    burn(key, burned);
    if (next) lines.push({ key, ...next });
    burn(key, burnedNext);
  });
  return lines;
}

const LEADERS = ["own leader", "the leader"];

function nameOf(thing: Thing, mover: PlayerId): Name {
  if ("text" in thing) return { name: thing.text };
  if ("leader" in thing) return { name: LEADERS[thing.leader === mover ? 0 : 1]! };
  return { name: lookupText(thing.card).name, card: thing.card };
}

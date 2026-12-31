/** Pure view model: position + what the player is doing → everything the table shows. */
import { getCatalog, lookupText } from "../../../src/catalog.ts";
import { badgeCost, cardHasSpellboost, conditionGateMet, usablePp } from "../../../src/info.ts";
import type { Session } from "../../../src/session.ts";
import type { CardInstance, PlayerId, PlayerState, SessionConfig } from "../../../src/types.ts";
import type { Deck } from "../app/decks.ts";
import type { Touch } from "./actions.ts";
import { choiceDialog, choicePrompt, type ChoiceDialog, type Prompt } from "./prompts.ts";
import { crestRef, evolveRef, fieldRef, handRef, leaderRef, otherSeat, type Ref } from "./refs.ts";
import type { Phase, Snapshot } from "./snapshot.ts";

/** Green: go. Yellow: a condition is met, an Enhance or alternate form applies, or followers only. */
export type Glow = "none" | "ready" | "special";
export type Tone = "base" | "up" | "down";

export type HandCard = {
  ref: Ref;
  uid: number;
  card: string;
  name: string;
  faceDown: boolean;
  cost: number;
  costTone: Tone;
  stats: Stats | null;
  spellboost: number | null;
  glow: Glow;
  canFuse: boolean;
  marked: boolean;
  target: boolean;
  picked: boolean;
};

/** On the field the engine adds these two, but only to a card that has them. */
type Fielded = CardInstance & { attacks_per_turn?: number; damage_cap?: number };

export type Stats = { attack: number; defense: number; attackTone: Tone; defenseTone: Tone };

export type FieldState =
  | "ward" | "barrier" | "ambush" | "aura" | "intimidate" | "indestructible" | "locked";
/** The marks the game puts at the foot of a card. "timed": waits for a moment, such as the end of the turn. */
export type Ability = "bane" | "drain" | "lastWords" | "timed" | "engage" | "earthSigil" | "multiAttack";

export type FieldCard = {
  ref: Ref;
  uid: number;
  card: string;
  name: string;
  follower: boolean;
  form: "base" | "evolved" | "super";
  stats: Stats | null;
  /** Countdown, clues, sigils or a card's own counter, on amulets. */
  counter: number | null;
  /** The counter counts earth sigils. */
  sigils: boolean;
  glow: Glow;
  canEngage: boolean;
  aiming: boolean;
  target: boolean;
  picked: boolean;
  states: FieldState[];
  damageCap: number | null;
  abilities: Ability[];
  /** Attacks per turn, for the ×N on the crossed swords. */
  attacks: number;
};

export type EvolveOrb = {
  ref: Ref;
  superEvolve: boolean;
  points: number;
  /** Own turns until it unlocks; 0 once it is open. */
  unlocksIn: number;
  usable: boolean;
  aiming: boolean;
};

export type CrestView = { ref: Ref; id: string; countdown: number | null; faith: number | null };

export type BonusPp = {
  early: boolean;
  late: boolean;
  tier: "early" | "late";
  active: boolean;
  available: boolean;
};

/** The number that only this craft's cards ask about. */
export type CraftCount = { label: "Combo" | "Rally" | "Shadows"; value: number };

export type SeatView = {
  seat: PlayerId;
  name: string;
  craft: string;
  ace: string | null;
  active: boolean;
  health: number;
  healthMax: number;
  /** "Can't take more than N damage at a time." Followers have it too. */
  damageCap: number | null;
  target: boolean;
  hand: HandCard[];
  handHidden: boolean;
  field: FieldCard[];
  evolve: EvolveOrb;
  superEvolve: EvolveOrb;
  pp: number;
  ppMax: number;
  bonus: BonusPp | null;
  counts: { hand: number; deck: number; cemetery: number };
  craftCount: CraftCount | null;
  crests: CrestView[];
};

export type Outcome = { title: string; reason: string; won: boolean | null };

export type TableView = {
  phase: Phase;
  turn: number;
  top: SeatView;
  bottom: SeatView;
  /** The player at this screen may act now. */
  yourMove: boolean;
  prompt: Prompt | null;
  dialog: ChoiceDialog | null;
  mulligan: { seat: PlayerId; name: string; goesFirst: boolean; hand: HandCard[]; swaps: number } | null;
  outcome: Outcome | null;
};

export type TableInput = {
  session: Session;
  snap: Snapshot;
  touch: Touch;
  /** What is being aimed right now: an attacker or an evolve orb. */
  aiming: Ref | null;
  /** Your opening hand is chosen, and waits for the bot to choose its own. */
  handChosen: boolean;
  decks: Record<PlayerId, Deck>;
  flipToActive: boolean;
};

/** You against the bot, now or looked through again. */
const againstBot = ({ mode }: SessionConfig): boolean => mode === "vs-bot" || mode === "replay";

/** The seat whose hand is not to be seen. */
export function hiddenSeat(cfg: SessionConfig): PlayerId | null {
  return againstBot(cfg) && cfg.hideBotHand ? otherSeat(cfg.humanSide) : null;
}

/** Whose opening hand is chosen at this screen now. If the bot goes first, you need not wait until it has chosen its own. */
function handToChoose({ session: { cfg }, snap, handChosen }: TableInput): PlayerId | null {
  if (snap.phase !== "mulligan") return null;
  if (cfg.mode === "hotseat") return snap.acting;
  if (cfg.mode !== "vs-bot" || handChosen) return null;
  return snap.acting === cfg.humanSide || snap.full.first !== cfg.humanSide ? cfg.humanSide : null;
}

export function buildTable(input: TableInput): TableView {
  const { session, snap, touch, aiming } = input;
  const { mode, humanSide } = session.cfg;
  const bottomSeat: PlayerId =
    againstBot(session.cfg) ? humanSide : mode === "hotseat" && input.flipToActive ? snap.acting : "a";
  const yourMove = mode === "hotseat" || (mode === "vs-bot" && snap.acting === humanSide);
  const targets = new Set<Ref>(
    aiming ? (touch.aim.get(aiming)?.keys() ?? []) : yourMove ? touch.choose.keys() : [],
  );
  const bottom = seatView(input, bottomSeat, targets, yourMove);
  const top = seatView(input, otherSeat(bottomSeat), targets, yourMove);
  const chooser = handToChoose(input);
  const choosing = chooser && (bottom.seat === chooser ? bottom : top);
  return {
    phase: snap.phase,
    turn: snap.full.turn,
    top,
    bottom,
    yourMove: yourMove && snap.phase !== "terminal",
    prompt: aiming
      ? { text: aimingText(aiming, snap), place: "hand", confirm: null, undo: false, cancel: true }
      : snap.choice && yourMove
        ? choicePrompt(snap, touch.confirm != null)
        : null,
    dialog: snap.choice && yourMove ? choiceDialog(snap, touch.confirm != null) : null,
    mulligan: choosing && {
      seat: choosing.seat,
      name: choosing.name,
      goesFirst: snap.full.first === choosing.seat,
      hand: choosing.hand,
      swaps: session.mulliganSwap.filter(Boolean).length,
    },
    outcome: outcome(input),
  };
}

function aimingText(aiming: Ref, snap: Snapshot): string {
  if (aiming.startsWith("super")) return "Super-evolve which follower?";
  if (aiming.startsWith("evolve")) return "Evolve which follower?";
  const [, player, slot] = aiming.split(":");
  const attacker = snap.full.players[player as PlayerId].field[Number(slot)];
  return `${attacker?.name ?? "This follower"} attacks…`;
}

export function seatName({ cfg }: Session, seat: PlayerId): string {
  if (againstBot(cfg)) return seat === cfg.humanSide ? "You" : "Bot";
  if (cfg.mode === "watch") return seat === "a" ? "Bot A" : "Bot B";
  return seat === "a" ? "Blue" : "Red";
}

function outcome({ session, snap }: TableInput): Outcome | null {
  if (snap.phase !== "terminal") return null;
  const { winner, players } = snap.full;
  if (!winner) return { title: "Draw", reason: "Both leaders fell", won: null };
  const loser = players[otherSeat(winner)];
  const reason = loser.leader_defense > 0 && loser.deck.length === 0 ? "Deck-out" : "Lethal";
  if (againstBot(session.cfg)) {
    const won = winner === session.cfg.humanSide;
    return { title: won ? "You win" : "The bot wins", reason, won };
  }
  return { title: `${seatName(session, winner)} wins`, reason, won: null };
}

function seatView(
  input: TableInput,
  seat: PlayerId,
  targets: Set<Ref>,
  yourMove: boolean,
): SeatView {
  const { session, snap, touch, aiming, decks } = input;
  const p = snap.full.players[seat];
  const info = snap.info[seat];
  const handHidden = seat === hiddenSeat(session.cfg);
  const picked = new Set(snap.choice?.picked ?? []);
  const mayAct = yourMove && snap.acting === seat;
  const orb = (superEvolve: boolean): EvolveOrb => {
    const ref = evolveRef(seat, superEvolve);
    const open = superEvolve ? info.super_evolve_unlocked : info.evolve_unlocked;
    return {
      ref,
      superEvolve,
      points: superEvolve ? p.sep : p.ep,
      unlocksIn: open ? 0 : superEvolve ? info.super_evolve_unlock_in : info.evolve_unlock_in,
      usable: mayAct && (touch.aim.get(ref)?.size ?? 0) > 0,
      aiming: aiming === ref,
    };
  };
  return {
    seat,
    name: seatName(session, seat),
    craft: decks[seat].craft,
    ace: decks[seat].ace,
    active: snap.phase !== "terminal" && snap.acting === seat,
    health: p.leader_defense,
    healthMax: p.leader_max,
    damageCap: lowest(p.leader_mods.map((m) => m.damage_cap)),
    target: targets.has(leaderRef(seat)),
    handHidden,
    hand: p.hand.map((inst, pos) => {
      const ref = handRef(seat, pos);
      const about = snap.hand[seat].find((h) => h.pos === pos);
      const playable = touch.play.has(ref);
      const otherForm = !!about?.form && about.form !== "normal";
      const special = otherForm || conditionGateMet(about?.gates);
      const cost = badgeCost(about, inst.cost);
      return {
        ref,
        uid: inst.id,
        card: inst.card,
        name: inst.name,
        faceDown: handHidden,
        cost,
        // Another form has a price of its own, neither better nor worse.
        costTone: otherForm ? "base" : tone(inst.base_cost - cost),
        stats: statsOf(inst),
        spellboost:
          inst.spellboost_count >= 1 && cardHasSpellboost(inst, lookupText(inst.card).tags)
            ? inst.spellboost_count
            : null,
        glow: !playable ? "none" : special ? "special" : "ready",
        canFuse: touch.fuse.has(ref),
        marked: handToChoose(input) === seat && !!session.mulliganSwap[pos],
        target: targets.has(ref),
        picked: picked.has(ref),
      };
    }),
    field: p.field.flatMap((inst: Fielded | null, slot) => {
      if (!inst) return [];
      const ref = fieldRef(seat, slot);
      const about = snap.board[seat].find((b) => b.slot === slot);
      const attacks = (touch.aim.get(ref)?.size ?? 0) > 0;
      const followersOnly = !!(about?.rush_only || about?.followers_only_this_turn);
      const earth = p.earth_slot === slot ? p.earth : null;
      return [
        {
          ref,
          uid: inst.id,
          card: inst.card,
          name: inst.name,
          follower: inst.kind === "follower",
          form: inst.super_evolved ? "super" : inst.evolved ? "evolved" : "base",
          stats: statsOf(inst),
          counter: inst.kind === "follower" ? null : counterOf(inst, earth),
          sigils: earth != null,
          glow: !attacks ? "none" : followersOnly ? "special" : "ready",
          canEngage: touch.engage.has(ref),
          aiming: aiming === ref,
          target: targets.has(ref),
          picked: picked.has(ref),
          states: fieldStates(inst, about?.cannot_attack_reason === "Cannot attack."),
          damageCap: inst.damage_cap ?? null,
          abilities: abilitiesOf(inst),
          attacks: inst.attacks_per_turn ?? 1,
        } satisfies FieldCard,
      ];
    }),
    evolve: orb(false),
    superEvolve: orb(true),
    pp: usablePp(p.pp, p.bonus_pp.active),
    ppMax: p.pp_max,
    bonus: p.is_second
      ? {
          early: p.bonus_pp.early_charge,
          late: p.bonus_pp.late_charge,
          tier: p.turns_taken < 5 || snap.full.turn <= 5 ? "early" : "late",
          active: p.bonus_pp.active,
          available: mayAct && touch.bonusPp != null,
        }
      : null,
    counts: {
      hand: p.hand.length,
      deck: p.deck.length,
      cemetery: p.cemetery.length,
    },
    craftCount: craftCount(decks[seat].craft, p),
    crests: p.crests.map((c, i) => ({
      ref: crestRef(seat, i),
      id: c.id,
      countdown: c.countdown,
      faith: c.faith ? p.faith : null,
    })),
  };
}

function lowest(caps: Array<number | null | undefined>): number | null {
  const set = caps.filter((n) => n != null);
  return set.length ? Math.min(...set) : null;
}

function craftCount(craft: string, p: PlayerState): CraftCount | null {
  if (craft === "forestcraft") return { label: "Combo", value: p.combo };
  if (craft === "swordcraft") return { label: "Rally", value: p.rally };
  if (craft === "abysscraft") return { label: "Shadows", value: p.shadows };
  return null;
}

function tone(better: number): Tone {
  return better > 0 ? "up" : better < 0 ? "down" : "base";
}

/** Attack against the printed value; defense shows damage first, then buffs. */
function statsOf(inst: CardInstance): Stats | null {
  if (inst.kind !== "follower") return null;
  const printed = getCatalog(inst.card);
  const text = lookupText(inst.card);
  const attack = printed?.attack ?? text.attack ?? inst.attack;
  const defense = printed?.defense ?? text.defense ?? inst.defense;
  return {
    attack: inst.attack,
    defense: inst.defense,
    attackTone: tone(inst.attack - attack),
    defenseTone: inst.defense < inst.max_defense ? "down" : inst.defense > defense ? "up" : "base",
  };
}

function counterOf(inst: CardInstance, earth: number | null): number | null {
  if (inst.countdown != null) return inst.countdown;
  if ((inst.clue_count ?? 0) > 0) return inst.clue_count ?? null;
  if (earth != null) return earth;
  for (const key of ["X", "Y", "Z"]) {
    const value = inst.vars?.[key];
    if (typeof value === "number") return value;
  }
  return null;
}

function fieldStates(inst: CardInstance, cannotAttack: boolean): FieldState[] {
  const has = new Set(inst.traits);
  const states: FieldState[] = [];
  if (has.has("ward")) states.push("ward");
  if (has.has("barrier")) states.push("barrier");
  if (has.has("ambush") || inst.flags?.ambush_active) states.push("ambush");
  if (has.has("aura")) states.push("aura");
  if (has.has("intimidate")) states.push("intimidate");
  if (has.has("cantBeDestroyedByAbilities") || has.has("cantBeDestroyed")) states.push("indestructible");
  if (cannotAttack || has.has("cantAttack")) states.push("locked");
  return states;
}

/** Triggers that wait on the field for their moment. */
const WAITING = new Set(["when", "startOfTurn", "endOfTurn", "strike", "followerStrike", "clash"]);
/** These three can wait in the hand or the deck instead. In the printed text such a line starts with ELSEWHERE. */
const OPENING: Record<string, RegExp> = {
  when: /\bwhen(ever)?\b/i,
  startOfTurn: /\bat the start of\b/i,
  endOfTurn: /\bat the end of\b/i,
};
const ELSEWHERE = /^(Activates in |When you draw this card)/;

function waitsOnField(trigger: string, text: string): boolean {
  if (!WAITING.has(trigger)) return false;
  const lines = text.split("\n").filter((line) => OPENING[trigger]?.test(line));
  return !lines.length || lines.some((line) => !ELSEWHERE.test(line));
}

function abilitiesOf(inst: Fielded): Ability[] {
  const traits = new Set(inst.traits);
  const tags = new Set(inst.printed_tags);
  const given = new Set((inst.granted ?? []).map((a) => a.on ?? ""));
  const { text } = lookupText(inst.card);
  const abilities: Ability[] = [];
  if (traits.has("bane")) abilities.push("bane");
  if (traits.has("drain")) abilities.push("drain");
  if (tags.has("lastWords") || given.has("lastWords")) abilities.push("lastWords");
  if ([...tags].some((t) => waitsOnField(t, text)) || [...given].some((t) => WAITING.has(t))) abilities.push("timed");
  if (tags.has("engage")) abilities.push("engage");
  if (inst.tribes.includes("earth sigil")) abilities.push("earthSigil");
  if ((inst.attacks_per_turn ?? 1) > 1) abilities.push("multiAttack");
  return abilities;
}

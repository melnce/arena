/** What a move is about, by card: the one reading of an engine action for the log, the review and the table. */
import * as legal from "../../../src/legal.ts";
import type { HistStep } from "../../../src/session.ts";
import type {
  CardInstance,
  ChooseOption,
  FullState,
  NeutralAction,
  PlayerId,
  TargetOpt,
} from "../../../src/types.ts";
import { otherSeat } from "./refs.ts";

/** One particular card. */
export type Named = { uid: number; card: string };

/** A card in play or in a hand, a leader, a card that is only named, or a printed effect. */
export type Thing = Named | { leader: PlayerId } | { card: string } | { text: string };

export type Act =
  | "play" | "attack" | "evolve" | "super" | "engage" | "fuse" | "choose" | "confirm" | "bonus" | "mulligan" | "end";

export type Move = {
  seat: PlayerId;
  act: Act;
  /** The card that makes the move. */
  by: Named | null;
  at: Thing | null;
  /** Picked in a hand or a deck, where the other player does not look. */
  secret: boolean;
};

/** `modes` names the effects on offer, for a choice between effects. */
export function readMove(action: NeutralAction, full: FullState, modes: () => string[]): Move {
  const seat = legal.actionPlayer(action)!;
  const { hand, field } = full.players[seat];
  const enemy = otherSeat(seat);
  const move = (act: Act, by?: CardInstance | null, at: Thing | null = null, secret = false): Move => ({
    seat,
    act,
    by: by ? named(by) : null,
    at,
    secret,
  });
  if ("play" in action) return move("play", hand[action.play.hand_pos]);
  if ("attack" in action) {
    const { attacker_slot, target } = action.attack;
    const at = target === "leader" ? { leader: enemy } : onField(full, enemy, target.slot);
    return move("attack", field[attacker_slot], at);
  }
  if ("evolve" in action) return move(action.evolve.super ? "super" : "evolve", field[action.evolve.slot]);
  if ("engage" in action) return move("engage", field[action.engage.slot]);
  if ("fuse" in action) return move("fuse", hand[action.fuse.host_pos], null, true);
  if ("choose" in action) return move("choose", null, chosen(action.choose, full, modes), picksUnseen(full));
  if ("confirm" in action) return move("confirm");
  if ("bonus_pp" in action) return move("bonus");
  if ("mulligan" in action) return move("mulligan");
  return move("end");
}

const named = ({ id, card }: CardInstance): Named => ({ uid: id, card });

/** Whose effect an open choice belongs to: the last move that was not itself part of a choice. */
export function askingCard(past: readonly HistStep[]): Named | null {
  for (let i = past.length - 1; i >= 0; i--) {
    const { action, before } = past[i]!;
    if ("choose" in action || "confirm" in action) continue;
    return readMove(action, JSON.parse(before.full()) as FullState, () => []).by;
  }
  return null;
}

function onField(full: FullState, seat: PlayerId, slot: number): Thing | null {
  const card = full.players[seat].field[slot];
  return card ? named(card) : null;
}

/** What is on offer, as far as it lies on the table, in a hand or in a deck. */
function pool(full: FullState, chooser: PlayerId): TargetOpt[] {
  if (typeof full.phase !== "object" || !("choice" in full.phase)) return [];
  const { node } = full.phase.choice;
  if ("targets" in node) return node.targets.options;
  if ("multi_pick" in node) return node.multi_pick.options;
  if ("fuse_partners" in node) return node.fuse_partners.options.map((pos) => ({ hand: { player: chooser, pos } }));
  return [];
}

function picksUnseen(full: FullState): boolean {
  return pool(full, "a").some((o) => "hand" in o || "deck" in o);
}

/** The engine names a slot without its side when only one side is on offer, so the offer has to tell. */
function chosen(
  { player, option }: { player: PlayerId; option: ChooseOption },
  full: FullState,
  modes: () => string[],
): Thing | null {
  const offered = pool(full, player);
  if (option === "leader") {
    const hit = offered.find((o) => "leader" in o) as { leader: PlayerId } | undefined;
    return { leader: hit?.leader ?? otherSeat(player) };
  }
  if ("mode" in option) return { text: modes()[option.mode]?.replace(/^\d+\.\s*/, "") || `Option ${option.mode + 1}` };
  if ("slot" in option) {
    for (const o of offered) {
      if ("slot" in o && o.slot === option.slot && o.player === (option.player ?? o.player)) {
        return onField(full, o.player, o.slot);
      }
    }
    return null;
  }
  for (const o of offered) {
    if (!("hand" in o)) continue;
    const card = full.players[o.hand.player].hand[o.hand.pos];
    if (card?.card === option.card && o.hand.pos === (option.hand_pos ?? o.hand.pos)) return named(card);
  }
  return { card: option.card };
}

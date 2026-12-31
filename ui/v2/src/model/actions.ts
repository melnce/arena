/** The legal actions, indexed by the thing you touch to make them. */
import type { NeutralAction } from "../../../src/types.ts";
import { evolveRef, fieldRef, handRef, leaderRef, otherSeat, type Ref } from "./refs.ts";
import type { Snapshot } from "./snapshot.ts";

export type Touch = {
  play: Map<Ref, NeutralAction>;
  fuse: Map<Ref, NeutralAction>;
  engage: Map<Ref, NeutralAction>;
  /** Attacker, or evolve orb → what it can be aimed at → the action. */
  aim: Map<Ref, Map<Ref, NeutralAction>>;
  /** In-place options of the open choice. */
  choose: Map<Ref, NeutralAction>;
  confirm: NeutralAction | null;
  endTurn: NeutralAction | null;
  bonusPp: NeutralAction | null;
};

export function indexActions(snap: Snapshot): Touch {
  const touch: Touch = {
    play: new Map(),
    fuse: new Map(),
    engage: new Map(),
    aim: new Map(),
    choose: new Map(),
    confirm: null,
    endTurn: null,
    bonusPp: null,
  };
  const aim = (from: Ref, at: Ref, action: NeutralAction) => {
    const targets = touch.aim.get(from) ?? new Map<Ref, NeutralAction>();
    targets.set(at, action);
    touch.aim.set(from, targets);
  };
  for (const action of snap.legal) {
    if ("play" in action) {
      touch.play.set(handRef(action.play.player, action.play.hand_pos), action);
    } else if ("fuse" in action) {
      touch.fuse.set(handRef(action.fuse.player, action.fuse.host_pos), action);
    } else if ("engage" in action) {
      touch.engage.set(fieldRef(action.engage.player, action.engage.slot), action);
    } else if ("attack" in action) {
      const { player, attacker_slot, target } = action.attack;
      const enemy = otherSeat(player);
      aim(
        fieldRef(player, attacker_slot),
        target === "leader" ? leaderRef(enemy) : fieldRef(enemy, target.slot),
        action,
      );
    } else if ("evolve" in action) {
      const { player, slot } = action.evolve;
      aim(evolveRef(player, action.evolve.super), fieldRef(player, slot), action);
    } else if ("confirm" in action) {
      touch.confirm = action;
    } else if ("end_turn" in action) {
      touch.endTurn = action;
    } else if ("bonus_pp" in action) {
      touch.bonusPp = action;
    }
  }
  for (const option of snap.choice?.options ?? []) {
    if ("ref" in option.at) touch.choose.set(option.at.ref, option.action);
  }
  return touch;
}

/** What an open choice asks for, in words. */
import type { ChoiceNode, FullState, PlayerId } from "../../../src/types.ts";
import { parseRef } from "./refs.ts";
import type { ChoiceOption, OpenChoice, Snapshot } from "./snapshot.ts";

export type Prompt = {
  text: string;
  /** Over the acting player's hand, or between the fields when the hand itself is asked about. */
  place: "hand" | "seam";
  confirm: string | null;
  undo: boolean;
  cancel: boolean;
};

export type ChoiceDialog = {
  title: string;
  options: Array<{ key: string; action: ChoiceOption["action"] } & ({ card: string } | { text: string })>;
  confirm: string | null;
};

const isOnTable = (o: ChoiceOption): o is ChoiceOption & { at: { ref: string } } => "ref" in o.at;

export function choicePrompt(snap: Snapshot, canConfirm: boolean): Prompt | null {
  const { choice } = snap;
  if (!choice) return null;
  const onTable = choice.options.some(isOnTable) || choice.picked.length > 0;
  if (!onTable && choice.options.length > 0) return null;
  const inHand = [...choice.options.filter(isOnTable).map((o) => o.at.ref), ...choice.picked].some(
    (ref) => parseRef(ref).zone === "hand",
  );
  return {
    text: promptText(choice, snap.full),
    place: inHand ? "seam" : "hand",
    confirm: canConfirm ? confirmLabel(choice) : null,
    undo: true,
    cancel: false,
  };
}

/** Modes and cards that are not on the table are offered in a dialog. */
export function choiceDialog(snap: Snapshot, canConfirm: boolean): ChoiceDialog | null {
  const { choice } = snap;
  const options = choice?.options.filter((o) => !isOnTable(o)) ?? [];
  if (!choice || options.length === 0) return null;
  return {
    title: "modes" in choice.node ? "Choose an effect" : "Select a card",
    options: options.map((o) => {
      const at = o.at as { card: string } | { text: string };
      return { key: JSON.stringify(o.action), action: o.action, ...at };
    }),
    confirm: canConfirm ? confirmLabel(choice) : null,
  };
}

function pickedCount(node: ChoiceNode): number {
  if ("fuse_partners" in node) return node.fuse_partners.picked.length;
  if ("multi_pick" in node) return node.multi_pick.picked.length;
  if ("modes" in node) return node.modes.picked.length;
  return 0;
}

function confirmLabel(choice: OpenChoice): string {
  const n = pickedCount(choice.node);
  if ("fuse_partners" in choice.node) return `Fuse ${n} ${n === 1 ? "card" : "cards"}`;
  return n === 0 ? "Choose none" : `Confirm ${n}`;
}

function remaining(node: ChoiceNode): number {
  if ("fuse_partners" in node) return 1;
  if ("multi_pick" in node) return node.multi_pick.remaining;
  if ("targets" in node) return node.targets.remaining;
  return 1;
}

function promptText({ node, options, player }: OpenChoice, full: FullState): string {
  if ("fuse_partners" in node) {
    const host = full.players[player].hand[node.fuse_partners.host];
    return host ? `Fuse what into ${host.name}?` : "Choose a card to fuse";
  }
  const n = remaining(node);
  const refs = options.filter(isOnTable).map((o) => parseRef(o.at.ref));
  if (refs.length === 0) return "Confirm your selection";
  const kinds = new Set(refs.map((r) => r.zone));
  const sides = new Set(refs.map((r) => (r.player === player ? "yours" : "enemy")));
  if (kinds.has("hand")) return n > 1 ? `Select ${n} cards in your hand` : "Select a card in your hand";
  const things = new Set(
    refs
      .filter((r) => r.zone === "field")
      .map((r) => full.players[r.player as PlayerId].field[r.index]?.kind ?? "card"),
  );
  const noun = things.size === 0 ? "" : things.size > 1 ? "card" : [...things][0]!;
  const side = sides.size > 1 ? "" : sides.has("enemy") ? "enemy " : "allied ";
  const what = noun ? `${side}${noun}` : `${side}leader`;
  const orLeader = noun && kinds.has("leader") ? " or leader" : "";
  if (n > 1) return `Select ${n} ${what}s${orLeader ? " or leaders" : ""}`;
  return `Select ${/^[aeiou]/.test(what) ? "an" : "a"} ${what}${orLeader}`;
}

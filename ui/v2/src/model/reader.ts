/** Full text of whatever is in focus. Wording and counters come from the shared tooltip module. */
import { lookupText } from "../../../src/catalog.ts";
import { formatCardTooltip, formatCrestTooltip } from "../../../src/tooltip.ts";
import { parseRef, type Ref } from "./refs.ts";
import { occupant, type Snapshot } from "./snapshot.ts";

/** What is being read: a card or crest on the table, or a card named in a list. */
export type Focus = { ref: Ref; occupant: string } | { card: string } | null;

export type Reading = {
  /** Picture to show; null when the whole card is already in view, in a hand. */
  card: string | null;
  evolved: boolean;
  html: string;
  key: string;
};

export function read(focus: Focus, snap: Snapshot | null, hidden: (ref: string) => boolean): Reading | null {
  if (!focus) return null;
  if ("card" in focus) {
    return {
      card: focus.card,
      evolved: false,
      html: formatCardTooltip({ cardId: focus.card }),
      key: focus.card,
    };
  }
  // Cards move up when one leaves; the text belongs to the card, not to the place.
  if (!snap || hidden(focus.ref) || occupant(snap, focus.ref) !== focus.occupant) return null;
  const { zone, player, index } = parseRef(focus.ref);
  const p = snap.full.players[player];
  if (zone === "crest") {
    const crest = p.crests[index];
    if (!crest) return null;
    const granted = lookupText(crest.id).grantedBy;
    return {
      card: (Array.isArray(granted) ? granted[0] : granted) ?? crest.id.replace(/^\w+:/, ""),
      evolved: false,
      html: formatCrestTooltip(crest, p.faith),
      key: crest.id,
    };
  }
  const inst = zone === "hand" ? p.hand[index] : zone === "field" ? p.field[index] : null;
  if (!inst) return null;
  const inHand = zone === "hand" ? snap.hand[player].find((h) => h.pos === index) : undefined;
  const onField = zone === "field" ? snap.board[player].find((b) => b.slot === index) : undefined;
  return {
    card: zone === "hand" ? null : inst.card,
    evolved: inst.evolved || inst.super_evolved,
    key: `${inst.id}`,
    html: formatCardTooltip({
      inst,
      cardId: inst.card,
      gates: inHand?.gates ?? onField?.gates,
      displayCost: inHand?.cost ?? null,
      blockedReason:
        snap.phase === "play" && inHand && !inHand.playable && snap.full.active === player
          ? inHand.blocked_reason
          : null,
      cannotAttackReason:
        onField?.can_attack && !onField.can_attack_leader ? onField.cannot_attack_reason : null,
      earthSigils: zone === "field" && p.earth_slot === index ? p.earth : null,
      turn: snap.full.turn,
      rallyHave: p.rally,
    }),
  };
}

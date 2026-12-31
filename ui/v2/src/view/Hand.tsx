/** A hand: whole cards in a row, or backs when it is hidden. */
import type { HandCard, SeatView } from "../model/table.ts";
import { CardImage } from "./art.tsx";
import { Icon } from "./glyphs.tsx";
import { Stat } from "./Piece.tsx";

export function Hand({ seat, side }: { seat: SeatView; side: "top" | "bottom" }) {
  const n = seat.hand.length;
  return (
    <div
      class="hand"
      data-side={side}
      data-hidden={seat.handHidden || undefined}
      data-hand-of={seat.seat}
      style={{ "--gaps": Math.max(1, n - 1) }}
      aria-label={`${seat.name}: ${n} cards in hand`}
    >
      {seat.hand.map((card, i) =>
        card.faceDown ? (
          <span key={card.uid} class="card-back" style={{ "--i": i }} />
        ) : (
          <CardInHand key={card.uid} card={card} index={i} />
        ),
      )}
    </div>
  );
}

function CardInHand({ card: c, index }: { card: HandCard; index: number }) {
  return (
    <div
      class="card"
      style={{ "--i": index }}
      data-ref={c.ref}
      data-uid={c.uid}
      data-card={c.card}
      data-glow={c.glow}
      data-fuse={c.canFuse || undefined}
      data-target={c.target || undefined}
      data-picked={c.picked || undefined}
      role="img"
      aria-label={`${c.name}, cost ${c.cost}${c.glow !== "none" ? ", playable" : ""}${c.canFuse ? ", can fuse" : ""}`}
    >
      <CardFace card={c} />
      {c.canFuse && <span class="card-fuse">Fuse</span>}
    </div>
  );
}

/** Picture plus the current numbers on top of the printed ones. */
export function CardFace({ card: c }: { card: HandCard }) {
  return (
    <>
      <CardImage card={c.card} />
      <Stat kind="cost" value={c.cost} tone={c.costTone} />
      {c.stats && <Stat kind="attack" value={c.stats.attack} tone={c.stats.attackTone} />}
      {c.stats && <Stat kind="defense" value={c.stats.defense} tone={c.stats.defenseTone} />}
      {c.spellboost != null && <span class="card-spellboost">{c.spellboost}</span>}
      {c.picked && (
        <span class="card-check">
          <Icon name="check" />
        </span>
      )}
    </>
  );
}

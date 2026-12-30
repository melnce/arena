/** Crests and counts of one player. */
import { lookupText } from "../../../src/catalog.ts";
import { deckAsPlayed } from "../app/decks.ts";
import type { SeatView } from "../model/table.ts";
import { CrestArt } from "./art.tsx";
import { useApp } from "./context.ts";
import { lookAtDeck } from "./DeckViewer.tsx";
import { Icon, type IconName } from "./glyphs.tsx";

const CREST_SLOTS = 5;

export function Corner({ seat, side }: { seat: SeatView; side: "top" | "bottom" }) {
  const app = useApp();
  const { counts, craftCount } = seat;
  const look = () => {
    const { deckA, deckAId, deckB, deckBId } = app.shown.get().session!.cfg;
    lookAtDeck(app, seat.seat === "a" ? deckAsPlayed(deckA, deckAId) : deckAsPlayed(deckB, deckBId));
  };
  return (
    <div class="corner" data-side={side} data-seat={seat.seat}>
      <div class="crests">
        {Array.from({ length: CREST_SLOTS }, (_, i) => {
          const crest = seat.crests[i];
          if (!crest) return <span key={i} class="crest crest--empty" />;
          const name = lookupText(crest.id).name;
          return (
            <span
              key={crest.id}
              class="crest"
              data-ref={crest.ref}
              data-crest={crest.id}
              role="img"
              aria-label={`${name}${crest.countdown != null ? `, countdown ${crest.countdown}` : ""}${crest.faith != null ? `, faith ${crest.faith}` : ""}`}
            >
              <span class="crest-art">
                <CrestArt id={crest.id} />
              </span>
              {crest.countdown != null && <b class="crest-countdown">{Math.max(0, crest.countdown)}</b>}
              {crest.faith != null && <b class="crest-faith">{Math.max(0, crest.faith)}</b>}
            </span>
          );
        })}
      </div>
      <div class="counts">
        <Count icon="hand" label="Hand" value={counts.hand} />
        <button type="button" class="count-deck" title="See the cards of this deck" onClick={look}>
          <Count icon="deck" label="Deck" value={counts.deck} low={counts.deck <= 5} />
        </button>
        <Count icon="cemetery" label="Cemetery" value={counts.cemetery} />
        {craftCount && (
          <Count
            icon={craftCount.label === "Shadows" ? "shadows" : undefined}
            label={craftCount.label}
            value={craftCount.value}
          />
        )}
      </div>
    </div>
  );
}

function Count(props: { icon?: IconName; label: string; value: number; low?: boolean }) {
  return (
    <span class="count" title={props.label} data-low={props.low || undefined} data-count={props.label}>
      {props.icon ? <Icon name={props.icon} /> : <small>{props.label}</small>}
      <b aria-label={`${props.label} ${props.value}`}>{props.value}</b>
    </span>
  );
}

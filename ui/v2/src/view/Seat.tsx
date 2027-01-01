/** A leader with health, and the two evolve orbs beside it. */
import type { EvolveOrb, SeatView } from "../model/table.ts";
import { Portrait } from "./art.tsx";
import { CraftGlyph, EvolveShape } from "./glyphs.tsx";
import { capLabel, DamageCap } from "./states.tsx";

/** Against the bot, and when a ranked match is looked through, it is always you below and the other side above. */
const CLEAR = ["You", "Bot", "Opponent"];

export function Seat({ seat, side }: { seat: SeatView; side: "top" | "bottom" }) {
  const share = Math.max(0, Math.min(1, seat.health / Math.max(1, seat.healthMax)));
  return (
    <div class="seat" data-side={side} data-craft={seat.craft} data-active={seat.active || undefined}>
      <span class="seat-name">{!CLEAR.includes(seat.name) && seat.name}</span>
      <Orb orb={seat.evolve} />
      <div
        class="leader"
        data-ref={`leader:${seat.seat}`}
        data-target={seat.target || undefined}
        data-capped={seat.damageCap != null || undefined}
        role="img"
        aria-label={`${seat.name}, ${seat.health} of ${seat.healthMax} defense${seat.damageCap != null ? `, ${capLabel(seat.damageCap)}` : ""}`}
      >
        <svg class="leader-ring" viewBox="0 0 100 100" aria-hidden="true">
          <circle class="leader-ring-track" cx="50" cy="50" r="46" pathLength="100" />
          <circle
            class="leader-ring-health"
            cx="50"
            cy="50"
            r="46"
            pathLength="100"
            style={{ strokeDasharray: `${share * 100} 100` }}
          />
        </svg>
        <span class="leader-portrait">
          <CraftGlyph craft={seat.craft} />
          {seat.ace && <Portrait card={seat.ace} />}
        </span>
        {seat.damageCap != null && <DamageCap most={seat.damageCap} />}
        <span class="leader-health">
          <b key={seat.health}>{seat.health}</b>
        </span>
      </div>
      <Orb orb={seat.superEvolve} />
    </div>
  );
}

function Orb({ orb }: { orb: EvolveOrb }) {
  const name = orb.superEvolve ? "Super-evolve" : "Evolve";
  const locked = orb.unlocksIn > 0;
  return (
    <button
      type="button"
      class="orb"
      data-ref={orb.ref}
      data-kind={orb.superEvolve ? "super" : "evolve"}
      data-locked={locked || undefined}
      data-usable={orb.usable || undefined}
      data-aiming={orb.aiming || undefined}
      aria-label={
        locked
          ? `${name}: opens in ${orb.unlocksIn} ${orb.unlocksIn === 1 ? "turn" : "turns"}, ${orb.points} points`
          : `${name}: ${orb.points} points`
      }
    >
      <EvolveShape superEvolve={orb.superEvolve} class="orb-shape" />
      <span class="orb-face">
        {locked ? (
          <>
            <b>{orb.unlocksIn}</b>
            <small>{orb.unlocksIn === 1 ? "turn" : "turns"}</small>
          </>
        ) : (
          <>
            <b key={orb.points}>{orb.points}</b>
            <small>{orb.superEvolve ? "Super" : "Evolve"}</small>
          </>
        )}
      </span>
    </button>
  );
}

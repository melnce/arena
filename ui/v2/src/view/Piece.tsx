/** A follower or amulet on the field. */
import type { FieldCard, Tone } from "../model/table.ts";
import { PieceArt } from "./art.tsx";
import { AbilityGlyph, EvolveShape, StateGlyph } from "./glyphs.tsx";

export function Stat({ kind, value, tone }: { kind: "attack" | "defense" | "cost"; value: number; tone: Tone }) {
  // The key restarts the pop animation whenever the number changes.
  return (
    <span class={`stat stat--${kind}`} data-tone={tone}>
      <b key={value}>{value}</b>
    </span>
  );
}

function describe(p: FieldCard): string {
  const parts = [p.name];
  if (p.stats) parts.push(`${p.stats.attack} attack, ${p.stats.defense} defense`);
  if (p.counter != null) parts.push(`counter ${p.counter}`);
  if (p.form !== "base") parts.push(p.form === "super" ? "super-evolved" : "evolved");
  parts.push(...p.states);
  if (p.glow === "ready") parts.push("can attack");
  if (p.glow === "special") parts.push("can attack followers");
  if (p.canEngage) parts.push("can engage");
  return parts.join(", ");
}

export function Piece({ piece: p }: { piece: FieldCard }) {
  const has = (s: FieldCard["states"][number]) => p.states.includes(s);
  return (
    <div
      class="piece"
      data-ref={p.ref}
      data-uid={p.uid}
      data-card={p.card}
      data-kind={p.follower ? "follower" : "amulet"}
      data-form={p.form}
      data-glow={p.canEngage && p.glow === "none" ? "special" : p.glow}
      data-engage={p.canEngage || undefined}
      data-aiming={p.aiming || undefined}
      data-target={p.target || undefined}
      data-picked={p.picked || undefined}
      data-ward={has("ward") || undefined}
      data-ambush={has("ambush") || undefined}
      data-locked={has("locked") || undefined}
      role="img"
      aria-label={describe(p)}
    >
      {has("ward") && (
        <svg class="piece-ward" viewBox="0 0 120 132" aria-hidden="true">
          <path d="M60 3C78 12 98 15 117 15v55c0 29-24 49-57 59C27 119 3 99 3 70V15C22 15 42 12 60 3z" />
        </svg>
      )}
      <Outline class="piece-glow" follower={p.follower} />
      <div class="piece-pane">
        <PieceArt card={p.card} evolved={p.form !== "base"} />
      </div>
      <Outline class="piece-frame" follower={p.follower} />
      {p.form !== "base" && <EvolveShape superEvolve={p.form === "super"} class="piece-evolved" />}
      {has("barrier") && <span class="piece-barrier" />}
      <div class="piece-states">
        {p.states.map((s) => (
          <StateGlyph key={s} state={s} />
        ))}
      </div>
      <div class="piece-abilities">
        {p.abilities.map((a) => (
          <AbilityGlyph key={a} ability={a} />
        ))}
      </div>
      {p.stats && <Stat kind="attack" value={p.stats.attack} tone={p.stats.attackTone} />}
      {p.stats && <Stat kind="defense" value={p.stats.defense} tone={p.stats.defenseTone} />}
      {p.counter != null && (
        <span class="piece-counter">
          <b key={p.counter}>{p.counter}</b>
        </span>
      )}
    </div>
  );
}

/** Followers stand in a pointed window, amulets on a cut tablet. Same paths as the clips in Defs. */
function Outline({ class: cls, follower }: { class: string; follower: boolean }) {
  return (
    <svg class={cls} viewBox="0 0 100 122" preserveAspectRatio="none" aria-hidden="true">
      <path d={follower ? FOLLOWER_PATH : AMULET_PATH} />
    </svg>
  );
}

const FOLLOWER_PATH = "M2 120V50C2 27 24 10 50 2c26 8 48 25 48 48v70z";
const AMULET_PATH = "M14 2h72l12 12v94l-12 12H14L2 108V14z";

/** Clip shapes for the pictures, in fractions of the box. */
export function Defs() {
  return (
    <svg width="0" height="0" style="position:absolute" aria-hidden="true">
      <clipPath id="clip-follower" clipPathUnits="objectBoundingBox">
        <path transform="scale(0.01 0.00819672)" d={FOLLOWER_PATH} />
      </clipPath>
      <clipPath id="clip-amulet" clipPathUnits="objectBoundingBox">
        <path transform="scale(0.01 0.00819672)" d={AMULET_PATH} />
      </clipPath>
    </svg>
  );
}

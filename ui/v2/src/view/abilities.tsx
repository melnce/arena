/** The marks at the foot of a card. Several take turns in the same place, one per second. */
import { publicUrl } from "../../../src/base.ts";
import type { Ability } from "../model/table.ts";

const MARKS: Record<Ability, { picture: string; label: string }> = {
  bane: { picture: "icon_bane.png", label: "Bane" },
  drain: { picture: "icon_drain.png", label: "Drain" },
  lastWords: { picture: "icon_last-words.png", label: "Last Words" },
  timed: { picture: "icon_ongoing.png", label: "activates at specific times" },
  engage: { picture: "icon_engage.svg", label: "Engage" },
  earthSigil: { picture: "icon_earth-sigil.svg", label: "Earth Sigil" },
  multiAttack: { picture: "icon_multi-attack.svg", label: "attacks N times per turn" },
};

export function abilityLabel(ability: Ability, attacks: number): string {
  return MARKS[ability].label.replace("N", String(attacks));
}

export function Abilities({ abilities, attacks }: { abilities: Ability[]; attacks: number }) {
  if (!abilities.length) return null;
  return (
    <div class="abilities" data-several={abilities.length > 1 || undefined} style={{ "--n": abilities.length }}>
      <div class="abilities-strip">
        {abilities.map((a) => (
          <span key={a} class="ability" data-ability={a}>
            <img src={publicUrl(`images/${MARKS[a].picture}`)} alt="" draggable={false} />
            {a === "multiAttack" && <b>×{attacks}</b>}
          </span>
        ))}
      </div>
    </div>
  );
}

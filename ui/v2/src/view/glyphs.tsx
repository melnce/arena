/** Every drawn symbol in the client. Crafts are 48-unit, everything else 24-unit. */
import type { JSX } from "preact";
import type { Ability, FieldState } from "../model/table.ts";

const CRAFT: Record<string, JSX.Element> = {
  forestcraft: (
    <path d="M24 3c13 9 16 22 0 42C8 25 11 12 24 3zM24 12v33M24 21l8-6M24 21l-8-6M24 30l9-7M24 30l-9-7" />
  ),
  swordcraft: <path d="M24 3l6 8v20H18V11zM24 9v22M11 31h26M24 31v9M19 44h10l-5-4z" />,
  runecraft: <path d="M24 3l19 21-19 21L5 24zM24 13v22M24 13l8 8-8 6M24 24l-8 8" />,
  dragoncraft: <path d="M14 5c4 14 3 26-7 38M26 4c4 15 2 29-9 41M39 6c2 16-2 28-13 38" />,
  abysscraft: <path d="M32 5a20 20 0 1 0 5 32A16 16 0 0 1 32 5zM36 18c5 6 6 8 6 11a6 6 0 0 1-12 0c0-3 1-5 6-11z" />,
  havencraft: (
    <path d="M24 16a8 8 0 1 0 0 16 8 8 0 0 0 0-16zM24 3v8M24 37v8M3 24h8M37 24h8M9 9l6 6M33 33l6 6M39 9l-6 6M15 33l-6 6" />
  ),
  portalcraft: (
    <path d="M24 11a13 13 0 1 0 0 26 13 13 0 0 0 0-26zM24 19a5 5 0 1 0 0 10 5 5 0 0 0 0-10zM21 4h6v7h-6zM21 37h6v7h-6zM4 21h7v6H4zM37 21h7v6h-7zM8 12l4-4 5 5-4 4zM31 35l4-4 5 5-4 4zM36 8l4 4-5 5-4-4zM13 31l4 4-5 5-4-4z" />
  ),
  neutral: <path d="M24 4c2 13 7 18 20 20-13 2-18 7-20 20-2-13-7-18-20-20C17 22 22 17 24 4z" />,
};

export function CraftGlyph({ craft, class: cls }: { craft: string; class?: string }) {
  return (
    <svg class={`glyph craft-glyph ${cls ?? ""}`} viewBox="0 0 48 48" aria-hidden="true">
      {CRAFT[craft] ?? CRAFT.neutral}
    </svg>
  );
}

const EVOLVE_SHAPE = "M30 4l18.400 7.600L56 30l-7.600 18.400L30 56l-18.400-7.600L4 30l7.600-18.400z";
const SUPER_SHAPE = "M30 2l7 13 14-6-6 14 13 7-13 7 6 14-14-6-7 13-7-13-14 6 6-14L2 30l13-7L9 9l14 6z";

/** The evolve orb's shape, and the mark it leaves on an evolved follower. */
export function EvolveShape({ superEvolve, class: cls }: { superEvolve: boolean; class: string }) {
  return (
    <svg class={cls} data-kind={superEvolve ? "super" : "evolve"} viewBox="0 0 60 60" aria-hidden="true">
      <path d={superEvolve ? SUPER_SHAPE : EVOLVE_SHAPE} />
    </svg>
  );
}

const ABILITY: Record<Ability, { d: string; label: string }> = {
  bane: { d: "M7 4h10l-2 6c0 5-1 7-3 10-2-3-3-5-3-10zM12 9v6", label: "Bane" },
  drain: { d: "M12 3c5 6 7 9 7 12a7 7 0 0 1-14 0c0-3 2-6 7-12zM12 11v7M8.5 14.5h7", label: "Drain" },
  lastWords: {
    d: "M12 3a8 8 0 0 0-8 8c0 3 1.500 4.500 3 5.500V20h10v-3.500c1.500-1 3-2.500 3-5.500a8 8 0 0 0-8-8zM8.500 11h.01M15.500 11h.01M10.500 20v-2.500M13.500 20v-2.500",
    label: "Last Words",
  },
  ongoing: { d: "M19 12a7 7 0 1 1-2.500-5.400M17 2.500V7h-4.500", label: "Ongoing ability" },
};

export function AbilityGlyph({ ability }: { ability: Ability }) {
  const { d, label } = ABILITY[ability];
  return (
    <svg class="glyph ability" data-ability={ability} viewBox="0 0 24 24" role="img" aria-label={label}>
      <path d={d} />
    </svg>
  );
}

/** Ward, Barrier and Ambush are drawn on the piece itself; these get a small mark. */
const STATE: Partial<Record<FieldState, { d: string; label: string }>> = {
  aura: { d: "M12 4a8 8 0 1 0 0 16 8 8 0 0 0 0-16zM12 9v6M9 12h6", label: "Aura" },
  intimidate: { d: "M3 12c3-5 6-7 9-7s6 2 9 7c-3 5-6 7-9 7s-6-2-9-7zM12 9a3 3 0 1 0 0 6 3 3 0 0 0 0-6z", label: "Intimidate" },
  indestructible: { d: "M5 5h14v7c0 4-3 6-7 8-4-2-7-4-7-8zM9 11l2.500 2.500L15.500 9", label: "Can't be destroyed by abilities" },
  locked: { d: "M6 11h12v9H6zM8.500 11V8a3.500 3.500 0 0 1 7 0v3", label: "Can't attack" },
};

export function StateGlyph({ state }: { state: FieldState }) {
  const glyph = STATE[state];
  if (!glyph) return null;
  return (
    <svg class="glyph state-mark" data-state={state} viewBox="0 0 24 24" role="img" aria-label={glyph.label}>
      <path d={glyph.d} />
    </svg>
  );
}

const ICON = {
  menu: "M4 7h10M18 7h2M4 17h2M10 17h10M14 4.500v5M6 14.500v5",
  log: "M6 3h11a2 2 0 0 1 2 2v16l-3-2-2 2-2-2-2 2-2-2-3 2V5a2 2 0 0 0-1-2M9 8h7M9 12h7",
  undo: "M9 6L4 11l5 5M4 11h10a6 6 0 0 1 0 12",
  redo: "M15 6l5 5-5 5M20 11H10a6 6 0 0 0 0 12",
  flag: "M6 22V3M6 4h12l-3 4 3 4H6",
  back: "M6 5v14M20 5L9 12l11 7z",
  dice: "M5 5h14v14H5zM9 9h.01M15 15h.01M12 12h.01M15 9h.01M9 15h.01",
  play: "M7 4l13 8-13 8z",
  pause: "M8 5v14M16 5v14",
  step: "M6 5l9 7-9 7zM18 5v14",
  close: "M6 6l12 12M18 6L6 18",
  hand: "M4 8l9-3 5 13-9 3zM13 5l5-1 2 14-3 1",
  deck: "M5 7l7-4 7 4-7 4zM5 12l7 4 7-4M5 17l7 4 7-4",
  cemetery: "M6 21V10a6 6 0 0 1 12 0v11zM4 21h16M12 9v6M9.500 11.500h5",
  shadows: "M12 3c1 4 6 5 6 11a6 6 0 0 1-12 0c0-2 1-4 2-5 0 2 1 3 2 3 1-3 0-6 2-9z",
  swap: "M7 4L3 8l4 4M3 8h13M17 12l4 4-4 4M21 16H8",
  copy: "M9 9h11v11H9zM5 15H4V4h11v1",
  check: "M5 13l4 4L19 7",
} as const;

export type IconName = keyof typeof ICON;

export function Icon({ name }: { name: IconName }) {
  return (
    <svg class="glyph icon" viewBox="0 0 24 24" aria-hidden="true">
      <path d={ICON[name]} />
    </svg>
  );
}

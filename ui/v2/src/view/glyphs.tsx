/** Every drawn symbol in the client. Crafts are 48-unit, everything else 24-unit. */
import type { JSX } from "preact";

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
  left: "M15 5l-7 7 7 7",
  right: "M9 5l7 7-7 7",
  branch: "M6 21V3M6 15c0-6 11-3 11-9M13.5 8.5L17 5l3.5 3.5",
  look: "M10.5 4a6.5 6.5 0 1 0 0 13 6.5 6.5 0 0 0 0-13zM15.2 15.2L20 20",
  history: "M4 4v5h5M4.6 9a8 8 0 1 1-.5 5M12 8v4.5l3 2",
  close: "M6 6l12 12M18 6L6 18",
  hand: "M4 8l9-3 5 13-9 3zM13 5l5-1 2 14-3 1",
  deck: "M5 7l7-4 7 4-7 4zM5 12l7 4 7-4M5 17l7 4 7-4",
  cemetery: "M6 21V10a6 6 0 0 1 12 0v11zM4 21h16M12 9v6M9.500 11.500h5",
  shadows: "M12 3c1 4 6 5 6 11a6 6 0 0 1-12 0c0-2 1-4 2-5 0 2 1 3 2 3 1-3 0-6 2-9z",
  swap: "M7 4L3 8l4 4M3 8h13M17 12l4 4-4 4M21 16H8",
  copy: "M9 9h11v11H9zM5 15H4V4h11v1",
  down: "M12 5v13M6 12l6 6 6-6",
  again: "M4 4v5h5M4.6 9a8 8 0 1 1-.5 5",
  card: "M11 5h7.500v15.500h-12V9.500M6.500 3a3 3 0 1 0 0 6 3 3 0 0 0 0-6z",
  attack: "M4 4l11 11M20 4L9 15M12.500 17.500l5-5M11.500 17.500l-5-5M15 15l4.500 4.500M9 15l-4.500 4.500",
  engage: "M12 3l2.600 6 6.400.600-4.800 4.300 1.400 6.300L12 16.900l-5.600 3.300 1.400-6.300L3 9.600 9.400 9z",
  fuse: "M5 4c0 6 7 5 7 11M19 4c0 6-7 5-7 11v5M8.500 17l3.500 3.500 3.500-3.500",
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

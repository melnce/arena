/**
 * What protects, hides or holds a follower: one shape per state, drawn around the piece.
 * Piece units: the window is 2..98 wide, its tip at y = 2, its foot at y = 120.
 */
import type { JSX } from "preact";
import type { FieldState } from "../model/table.ts";

type Shape = { label: string; behind?: JSX.Element; front?: JSX.Element };

const CHAINS = "M1 44L99 108M99 44L1 108";

/** In painting order: broad shapes first, so the slimmer ones stay in sight. */
const SHAPES: Record<FieldState, Shape> = {
  // A cowl: the hood hangs over the piece and leaves a slit to look through.
  ambush: {
    label: "Ambush",
    behind: <path d="M50-9C24-3-7 20-8 54V126H108V54C107 20 76-3 50-9z" />,
    front: (
      <>
        <path class="state-cloth" d="M50 4C26 12 4 28 4 50V118H21C14 84 21 42 50 17C79 42 86 84 79 118H96V50C96 28 74 12 50 4z" />
        <path class="state-detail" d="M50 5V17M22 29C10 46 8 78 12 116M78 29C90 46 92 78 88 116" />
        <path class="state-slit" d="M21 118C14 84 21 42 50 17C79 42 86 84 79 118" />
      </>
    ),
  },
  indestructible: {
    label: "can't be destroyed by abilities",
    behind: (
      <>
        <path d="M18-6H82L107 19V103L82 128H18L-7 103V19z" />
        <path class="state-detail" d="M12 8h.01M88 8h.01M2 22h.01M98 22h.01" />
      </>
    ),
  },
  aura: {
    label: "Aura",
    behind: (
      <>
        <circle cx="50" cy="50" r="57.5" />
        <path
          class="state-detail"
          d="M55.7-.2L56.2-4.7M66.7 2.3L68.2-1.9M76.9 7.2L79.3 3.4M85.7 14.3L88.9 11.1M92.8 23.1L96.6 20.7M97.7 33.3L101.9 31.8M100.2 44.3L104.7 43.8M100.2 55.7L104.7 56.2M97.7 66.7L101.9 68.2M2.3 66.7L-1.9 68.2M-.2 55.7L-4.7 56.2M-.2 44.3L-4.7 43.8M2.3 33.3L-1.9 31.8M7.2 23.1L3.4 20.7M14.3 14.3L11.1 11.1M23.1 7.2L20.7 3.4M33.3 2.3L31.8-1.9M44.3-.2L43.8-4.7"
        />
      </>
    ),
  },
  intimidate: {
    label: "Intimidate",
    behind: (
      <path d="M32 12C18 12 5 4 0-12C-9 6-10 26-2 42L4 56L-9 60L3 74L-9 82L4 94L-6 106L10 118H90L106 106L96 94L109 82L97 74L109 60L96 56L102 42C110 26 109 6 100-12C95 4 82 12 68 12z" />
    ),
  },
  ward: {
    label: "Ward",
    behind: (
      <path d="M50-1.7C67.4 7 86.7 9.9 105.1 9.9V63c0 28-23.2 47.4-55.1 57C18.1 110.4-5.1 91.1-5.1 63V9.9C13.3 9.9 32.6 7 50-1.7z" />
    ),
  },
  barrier: {
    label: "Barrier",
    front: (
      <>
        <ellipse class="state-rim" cx="50" cy="60" rx="53" ry="64" />
        <ellipse cx="50" cy="60" rx="58" ry="69" />
        <path class="state-detail" d="M2 37C8 17 18 4 33-3M97 88c-4 12-10 21-18 28" />
      </>
    ),
  },
  locked: {
    label: "can't attack",
    front: (
      <>
        <path class="state-chain" d={CHAINS} />
        <path class="state-links" d={CHAINS} />
        <path d="M35 66h30v23H35zM41 66v-7a9 9 0 0 1 18 0v7" />
      </>
    ),
  },
};

const ORDER = Object.keys(SHAPES) as FieldState[];

export function stateLabel(state: FieldState): string {
  return SHAPES[state].label;
}

export function StateShapes({ states, layer }: { states: FieldState[]; layer: "behind" | "front" }) {
  return (
    <>
      {ORDER.filter((s) => states.includes(s) && SHAPES[s][layer]).map((s) => (
        <svg key={s} class="state" data-state={s} data-layer={layer} viewBox="0 0 100 122" aria-hidden="true">
          {SHAPES[s][layer]}
        </svg>
      ))}
    </>
  );
}

export function capLabel(most: number): string {
  return `takes at most ${most} damage at a time`;
}

/** "Can't take more than N damage at a time": a small shield on the defense it guards. */
export function DamageCap({ most }: { most: number }) {
  return (
    <span class="damage-cap" aria-hidden="true">
      <svg viewBox="0 0 40 48">
        <path d="M20 2c6 3 12 4 18 4v18c0 10-8 17-18 21C10 41 2 34 2 24V6c6 0 12-1 18-4z" />
      </svg>
      <b>≤{most}</b>
    </span>
  );
}

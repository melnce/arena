/** The line between the fields: what is looked through, in pieces that can be tapped, or gone through with a finger. */
import type { ComponentChildren } from "preact";
import { useRef } from "preact/hooks";
import type { Span } from "../model/turns.ts";
import { useApp } from "./context.ts";

type PieceOfLine = Span & {
  label: string;
  /** The bot's stand above the line, yours below it. */
  side: "top" | "bottom";
  sign: ComponentChildren;
  costly?: boolean;
  onPress(): void;
};

/** `at`: the position on the table, in the piece `now`. */
export function Pieces({ name, pieces, now, at }: { name: string; pieces: PieceOfLine[]; now: number; at: number }) {
  const { match } = useApp();
  return (
    <div class="turns" role="group" aria-label={name} {...useScrub(pieces, (to) => match.goTo(to))}>
      {pieces.map(({ from, to, label, side, sign, costly, onPress }, i) => {
        const done = i < now ? 1 : i > now ? 0 : (at - from) / Math.max(1, to - from);
        return (
          <button
            key={i}
            type="button"
            class="turn"
            data-side={side}
            data-costly={costly || undefined}
            aria-label={label}
            title={label}
            aria-current={i === now ? "step" : undefined}
            style={{ "--done": `${done * 100}%` }}
            onClick={onPress}
          >
            {sign}
          </button>
        );
      })}
    </div>
  );
}

/** How far a press may stray and still mean the piece it began on. */
const SCRUB_PX = 6;

/** A finger or a mouse drawn along the line takes the match with it, move by move. */
function useScrub(spans: Span[], go: (at: number) => void) {
  const press = useRef<{ x: number; at: number | null } | null>(null);
  const over = () => (press.current = null);
  return {
    onPointerDown: (e: PointerEvent) => (press.current = { x: e.clientX, at: null }),
    onPointerMove: (e: PointerEvent) => {
      const line = e.currentTarget as HTMLElement;
      const now = press.current;
      if (!now || (now.at == null && Math.abs(e.clientX - now.x) < SCRUB_PX)) return;
      line.setPointerCapture(e.pointerId);
      const pieces = [...line.children].map((el) => el.getBoundingClientRect());
      const i = Math.max(1, pieces.filter((r) => r.left <= e.clientX).length) - 1;
      const { from, to } = spans[i]!;
      const share = Math.min(1, Math.max(0, (e.clientX - pieces[i]!.left) / pieces[i]!.width));
      const at = from + Math.round(share * (to - from));
      if (at !== now.at) go(at);
      now.at = at;
    },
    onPointerUp: over,
    onPointerCancel: over,
  };
}

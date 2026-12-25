/**
 * The table top: a stone floor lit through stained-glass windows, one set per craft.
 * Drawn once per match; nothing here moves.
 */
import { memo } from "../lib/memo.ts";
import { CraftGlyph } from "./glyphs.tsx";

export const Floor = memo(function Floor({ top, bottom }: { top: string; bottom: string }) {
  return (
    <div class="floor" aria-hidden="true">
      <Half craft={top} side="top" />
      <Half craft={bottom} side="bottom" />
      <div class="floor-seam" />
    </div>
  );
});

function Half({ craft, side }: { craft: string; side: "top" | "bottom" }) {
  return (
    <div class="floor-half" data-side={side} data-craft={craft}>
      <svg class="floor-light" viewBox="0 0 1600 460" preserveAspectRatio="xMidYMax meet">
        <Lancets x={800} width={420} height={420} lean={0} />
        <Lancets x={330} width={330} height={360} lean={-16} />
        <Lancets x={1270} width={330} height={360} lean={16} />
      </svg>
      <CraftGlyph craft={craft} class="floor-emblem" />
    </div>
  );
}

type Window = { x: number; width: number; height: number; lean: number };

/** A pair of leaded lancets, cast on the floor from the player's edge. */
function Lancets({ x, width, height, lean }: Window) {
  const gap = width * 0.05;
  const light = (width - gap) / 2;
  return (
    <g transform={`translate(${x} 462) skewX(${lean})`}>
      <Lancet left={-width / 2} width={light} height={height} />
      <Lancet left={gap / 2} width={light} height={height} />
    </g>
  );
}

const PANES = 3;

function Lancet({ left, width: w, height: h }: { left: number; width: number; height: number }) {
  const right = left + w;
  const mid = left + w / 2;
  const spring = -h * 0.62;
  const outline = `M${left} 0V${spring}C${left} ${-h * 0.82} ${left + w * 0.24} ${-h * 0.93} ${mid} ${-h}C${right - w * 0.24} ${-h * 0.93} ${right} ${-h * 0.82} ${right} ${spring}V0z`;
  const cell = w / PANES;
  let lead = "";
  let bright = "";
  for (let row = 0; cell * row < h; row++) {
    for (let col = 0; col < PANES; col++) {
      const cx = left + cell * (col + 0.5);
      const cy = -cell * (row + 0.5);
      const pane = `M${cx} ${cy - cell / 2}L${cx + cell / 2} ${cy}L${cx} ${cy + cell / 2}L${cx - cell / 2} ${cy}z`;
      lead += pane;
      if (row % 3 === 1 && col === 1) bright += pane;
    }
  }
  // Same shape, same name: the other half of the floor may reuse it.
  const clip = `lancet-${Math.round(left)}-${Math.round(h)}`;
  return (
    <>
      <clipPath id={clip}>
        <path d={outline} />
      </clipPath>
      <g clip-path={`url(#${clip})`}>
        <path class="glass-pane" d={outline} />
        <path class="glass-bright" d={bright} />
        <path class="glass-lead" d={lead} />
      </g>
    </>
  );
}

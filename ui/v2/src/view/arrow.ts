/** A bent arrow from a card, a leader or an evolve orb to its target: drawn by you while you aim, and for the bot. */
const SVG = "http://www.w3.org/2000/svg";

export type Point = { x: number; y: number };

export class Arrow {
  readonly el: SVGSVGElement;
  private readonly paths: SVGPathElement[];
  private readonly tip: SVGCircleElement;

  constructor(kind: string) {
    this.el = document.createElementNS(SVG, "svg");
    this.el.setAttribute("class", "arrow");
    this.el.dataset.kind = kind;
    this.paths = ["arrow-under", "arrow-line"].map((cls) => {
      const path = document.createElementNS(SVG, "path");
      path.setAttribute("class", cls);
      path.setAttribute("pathLength", "1");
      this.el.append(path);
      return path;
    });
    this.tip = document.createElementNS(SVG, "circle");
    this.tip.setAttribute("class", "arrow-tip");
    this.tip.setAttribute("r", "13");
    this.el.append(this.tip);
  }

  /** `hit`: `to` is a target and not just where the pointer is. */
  point(from: Point, to: Point, hit: boolean): void {
    const bend = Math.min(90, Math.hypot(to.x - from.x, to.y - from.y) * 0.18);
    const side = to.x >= from.x ? -1 : 1;
    const mid = { x: (from.x + to.x) / 2 + side * bend, y: (from.y + to.y) / 2 };
    for (const p of this.paths) p.setAttribute("d", `M${from.x} ${from.y}Q${mid.x} ${mid.y} ${to.x} ${to.y}`);
    this.tip.setAttribute("cx", String(to.x));
    this.tip.setAttribute("cy", String(to.y));
    this.el.toggleAttribute("data-locked", hit);
  }
}

export function centre(el: Element): Point {
  const r = el.getBoundingClientRect();
  return { x: r.left + r.width / 2, y: r.top + r.height / 2 };
}

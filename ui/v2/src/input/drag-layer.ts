/** What follows the pointer: a lifted card, or an arrow from the attacker or evolve orb. */
const SVG = "http://www.w3.org/2000/svg";

export class DragLayer {
  private source: HTMLElement | null = null;
  private ghost: HTMLElement | null = null;
  private arrow: SVGSVGElement | null = null;

  beginCard(source: HTMLElement): void {
    const box = source.getBoundingClientRect();
    const ghost = source.cloneNode(true) as HTMLElement;
    ghost.removeAttribute("data-ref");
    ghost.classList.add("drag-card");
    ghost.style.width = `${box.width}px`;
    ghost.style.height = `${box.height}px`;
    this.begin(source);
    this.ghost = ghost;
    document.body.append(ghost);
  }

  beginArrow(source: HTMLElement, kind: string): void {
    const arrow = document.createElementNS(SVG, "svg");
    arrow.setAttribute("class", "drag-arrow");
    arrow.dataset.kind = kind;
    for (const cls of ["drag-arrow-under", "drag-arrow-line"]) {
      const path = document.createElementNS(SVG, "path");
      path.setAttribute("class", cls);
      arrow.append(path);
    }
    const tip = document.createElementNS(SVG, "circle");
    tip.setAttribute("class", "drag-arrow-tip");
    tip.setAttribute("r", "13");
    arrow.append(tip);
    this.begin(source);
    this.arrow = arrow;
    document.body.append(arrow);
  }

  private begin(source: HTMLElement): void {
    this.end();
    this.source = source;
    source.dataset.dragging = "";
  }

  move(x: number, y: number, target: HTMLElement | null): void {
    if (this.ghost) {
      this.ghost.style.transform = `translate(${x}px, ${y}px) translate(-50%, -60%)`;
      return;
    }
    if (!this.arrow || !this.source) return;
    const from = centre(this.source);
    // Over a legal target the arrow snaps to it, so it is clear what will be hit.
    const to = target ? centre(target) : { x, y };
    const bend = Math.min(90, Math.hypot(to.x - from.x, to.y - from.y) * 0.18);
    const side = to.x >= from.x ? -1 : 1;
    const mid = { x: (from.x + to.x) / 2 + side * bend, y: (from.y + to.y) / 2 };
    const d = `M${from.x} ${from.y}Q${mid.x} ${mid.y} ${to.x} ${to.y}`;
    this.arrow.querySelectorAll("path").forEach((p) => p.setAttribute("d", d));
    const tip = this.arrow.querySelector("circle")!;
    tip.setAttribute("cx", String(to.x));
    tip.setAttribute("cy", String(to.y));
    this.arrow.toggleAttribute("data-locked", target != null);
  }

  end(): void {
    this.ghost?.remove();
    this.arrow?.remove();
    if (this.source) delete this.source.dataset.dragging;
    this.source = this.ghost = this.arrow = null;
  }
}

function centre(el: HTMLElement): { x: number; y: number } {
  const r = el.getBoundingClientRect();
  return { x: r.left + r.width / 2, y: r.top + r.height / 2 };
}

/** What follows the pointer: a lifted card, or an arrow from the attacker or evolve orb. */
import { Arrow, centre } from "../view/arrow.ts";

export class DragLayer {
  private source: HTMLElement | null = null;
  private ghost: HTMLElement | null = null;
  private arrow: Arrow | null = null;

  beginCard(source: HTMLElement): void {
    const box = source.getBoundingClientRect();
    const ghost = source.cloneNode(true) as HTMLElement;
    ghost.removeAttribute("data-ref");
    ghost.removeAttribute("data-uid");
    ghost.classList.add("drag-card");
    ghost.style.width = `${box.width}px`;
    ghost.style.height = `${box.height}px`;
    this.begin(source);
    this.ghost = ghost;
    document.body.append(ghost);
  }

  beginArrow(source: HTMLElement, kind: string): void {
    this.begin(source);
    this.arrow = new Arrow(kind);
    document.body.append(this.arrow.el);
  }

  private begin(source: HTMLElement): void {
    this.end();
    this.source = source;
    source.dataset.dragging = "";
  }

  move(x: number, y: number, target: HTMLElement | null): void {
    if (this.ghost) this.ghost.style.transform = `translate(${x}px, ${y}px) translate(-50%, -60%)`;
    // Over a legal target the arrow snaps to it, so it is clear what will be hit.
    else if (this.source) this.arrow?.point(centre(this.source), target ? centre(target) : { x, y }, target != null);
  }

  /** Where the lifted card is. */
  get card(): DOMRect | null {
    return this.ghost?.getBoundingClientRect() ?? null;
  }

  end(): void {
    this.ghost?.remove();
    this.arrow?.el.remove();
    if (this.source) delete this.source.dataset.dragging;
    this.source = this.ghost = this.arrow = null;
  }
}

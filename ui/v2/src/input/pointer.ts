/**
 * One pointer recogniser for mouse, pen and touch. It knows gestures and `data-ref`
 * names; what a gesture means is looked up in the indexed legal actions.
 *
 * Tap a hand card: fuse if it can, else play. Right-click: play. Drag it onto the table: play.
 * Drop it back in the hand: fuse. Tap an attacker or an evolve orb, then its target, or drag.
 * Long press, or a tap on something without an action: read it. The next tap puts the text away.
 */
import type { Focus } from "../model/reader.ts";
import { NOTHING_READ, type App } from "../view/context.ts";
import type { NeutralAction } from "../../../src/types.ts";
import { parseRef, type Ref } from "../model/refs.ts";
import { occupant } from "../model/snapshot.ts";
import { DragLayer } from "./drag-layer.ts";

const DRAG_PX = 8;
const LONG_PRESS_MS = 400;
/** How far beside a target a drop still counts, as a share of its larger side. */
const MAGNET = 0.45;
/** Lists and texts that scroll under a finger. */
const SCROLLS = ".reader-text, .feed ol, .dialog, .sheet";
/** A list that moved this short a time ago still glides, unless the browser has said that it is at rest. */
const GLIDE_MS = 500;

type Press = {
  id: number;
  touch: boolean;
  /** What can be read under the finger: a thing on the table, or a card named in a list. */
  el: HTMLElement | null;
  /** Its name, when it is on the table. */
  ref: Ref | null;
  x: number;
  y: number;
  timer: number;
  /** The list that still glided when this finger came down, which stops it. */
  gliding: Node | null;
  /** This finger closed a pinned card text by going down. */
  closing: boolean;
  /** The text it closed. */
  closed: Focus;
  /** Held long enough to open the card text. */
  read: boolean;
  drag: "card" | "aim" | null;
};

export function bindPointer(root: HTMLElement, app: App): void {
  const { match, screen, shown, playback, stage } = app;
  const layer = new DragLayer();
  let press: Press | null = null;
  /** The last press was dealt with when it went up; the click that follows it is not a second one. */
  let handled = false;
  let hoverTimer = 0;
  /** Where the mouse last moved to. */
  let mouse = { x: NaN, y: NaN };
  /** The list that scrolled last, and when; null once it has come to rest. */
  let scrolled: { list: Node; at: number } | null = null;

  const touchMap = () => shown.get().touch;
  const readable = (target: EventTarget | null) =>
    target instanceof Element ? target.closest<HTMLElement>("[data-ref], [data-read]") : null;

  function read(el: HTMLElement | null, pinned: boolean): void {
    const focus = el && focusOf(el);
    const listed = el?.dataset.read != null && el.closest("[data-reads-aside]") != null;
    screen.set(focus ? { focus, focusPinned: pinned, beside: listed ? el.getBoundingClientRect() : null } : NOTHING_READ);
  }

  function focusOf({ dataset: { read, ref } }: HTMLElement): Focus {
    if (read) return { card: read };
    const { snap } = shown.get();
    // A card on its way out has given its name up.
    const who = ref && snap && occupant(snap, ref);
    return who ? { ref, occupant: who } : null;
  }

  // --- press and drag -----------------------------------------------------

  root.addEventListener("pointerdown", (e) => {
    handled = false;
    if (e.button !== 0 || press) return;
    const el = readable(e.target);
    const touch = e.pointerType !== "mouse";
    const { focus, focusPinned } = screen.get();
    const closing = focusPinned && !(e.target as Element).closest(".reader");
    if (closing) read(null, false);
    // The table may still be showing your last move. What is under the finger keeps its element, not its place.
    playback.makeWay();
    press = {
      id: e.pointerId,
      touch,
      el,
      ref: el?.dataset.ref ?? null,
      x: e.clientX,
      y: e.clientY,
      timer: 0,
      gliding: touch && scrolled && performance.now() - scrolled.at < GLIDE_MS ? scrolled.list : null,
      closing: closing && touch,
      closed: closing ? focus : null,
      read: false,
      drag: null,
    };
    if (el && touch) {
      const mine = press;
      mine.timer = window.setTimeout(() => {
        if (press !== mine || mine.drag) return;
        mine.read = true;
        read(el, true);
      }, LONG_PRESS_MS);
    }
  });

  window.addEventListener("pointermove", (e) => {
    if (e.pointerType === "mouse") mouse = { x: e.clientX, y: e.clientY };
    if (!press || e.pointerId !== press.id) return;
    if (!press.drag) {
      if (Math.hypot(e.clientX - press.x, e.clientY - press.y) < DRAG_PX) return;
      clearTimeout(press.timer);
      if (press.read || !beginDrag(press)) return;
    }
    e.preventDefault();
    const target = press.drag === "aim" ? aimedAt(press.ref!, e.clientX, e.clientY) : null;
    layer.move(e.clientX, e.clientY, target?.el ?? null);
  });

  // Chrome takes a quick drag for a fling and then swallows the next tap, such as End turn.
  root.addEventListener(
    "touchmove",
    (e) => {
      if (e.cancelable && !(e.target as Element).closest(SCROLLS)) e.preventDefault();
    },
    { passive: false },
  );

  window.addEventListener("pointerup", (e) => {
    if (!press || e.pointerId !== press.id) return;
    const done = press;
    const lifted = layer.card;
    endPress();
    let took = done.drag != null || done.read;
    if (done.drag) drop(done, e.clientX, e.clientY, lifted);
    else if (!done.read && Math.hypot(e.clientX - done.x, e.clientY - done.y) < DRAG_PX * 2) {
      took = tap(done, e.target) || (done.closing && done.el != null) || pressBeside(done.gliding, e.target);
    }
    if (took) handled = true;
  });

  root.addEventListener("scroll", (e) => (scrolled = { list: e.target as Node, at: performance.now() }), {
    capture: true,
    passive: true,
  });
  // It does not come for a list that got shorter and moved for that, nor in an older Safari.
  root.addEventListener("scrollend", () => (scrolled = null), { capture: true });

  // The browser sends a click after the finger lifts. By then a prompt may have opened right under
  // it, and its button would take the click that played the card. (Safari names the mouse as that
  // click's pointer, so there is no matching it to the finger; every new press starts afresh.)
  window.addEventListener(
    "click",
    (e) => {
      const byKeyboard = e.detail === 0;
      if (!handled || byKeyboard) return;
      handled = false;
      e.stopPropagation();
      e.preventDefault();
    },
    { capture: true },
  );

  const cancel = () => {
    if (press?.drag) match.aim(null);
    endPress();
  };
  window.addEventListener("pointercancel", cancel);
  window.addEventListener("blur", cancel);

  function endPress(): void {
    if (press) clearTimeout(press.timer);
    press = null;
    layer.end();
  }

  function beginDrag(p: Press): boolean {
    const map = touchMap();
    if (!p.ref || !p.el || !map || !playback.mayAct) return false;
    if (map.aim.has(p.ref)) {
      p.drag = "aim";
      match.aim(p.ref);
      layer.beginArrow(p.el, parseRef(p.ref).zone);
    } else if (map.play.has(p.ref) || map.fuse.has(p.ref)) {
      p.drag = "card";
      layer.beginCard(p.el);
    } else {
      return false;
    }
    // On a touch screen the text would lie over the table the finger is aiming at.
    read(p.touch ? null : p.el, false);
    return true;
  }

  function drop(p: Press, x: number, y: number, lifted: DOMRect | null): void {
    const ref = p.ref!;
    if (p.drag === "aim") {
      const target = aimedAt(ref, x, y);
      if (target) match.act(target.action);
      else match.aim(null);
      return;
    }
    const map = touchMap();
    const overHand = document
      .elementsFromPoint(x, y)
      .some((el) => el instanceof HTMLElement && el.dataset.handOf === parseRef(ref).player);
    stage.letGo = lifted;
    match.act(overHand ? map?.fuse.get(ref) : map?.play.get(ref));
  }

  /** The legal target under the pointer, or the nearest one it almost touches. */
  function aimedAt(from: Ref, x: number, y: number): { el: HTMLElement; action: NeutralAction } | null {
    let best: { el: HTMLElement; action: NeutralAction; miss: number } | null = null;
    for (const [ref, action] of touchMap()?.aim.get(from) ?? []) {
      const el = root.querySelector<HTMLElement>(`[data-ref="${ref}"]`);
      if (!el) continue;
      const r = el.getBoundingClientRect();
      const dx = Math.max(r.left - x, 0, x - r.right);
      const dy = Math.max(r.top - y, 0, y - r.bottom);
      const miss = Math.hypot(dx, dy);
      if (miss <= Math.max(r.width, r.height) * MAGNET && (!best || miss < best.miss)) {
        best = { el, action, miss };
      }
    }
    return best;
  }

  // --- taps ---------------------------------------------------------------

  /** True when the tap was dealt with here; a tap on a button is left to the button. */
  function tap(p: Press, target: EventTarget | null): boolean {
    const { aiming, touch: map } = shown.get();
    if (!map) return explain(p);
    const ref = playback.mayAct && p.ref ? p.ref : "";
    const action = aiming
      ? map.aim.get(aiming)?.get(ref)
      : (map.choose.get(ref) ?? map.fuse.get(ref) ?? map.play.get(ref) ?? map.engage.get(ref));
    if (action || (ref !== aiming && map.aim.has(ref))) {
      // Putting a card text away must not also play the card under the finger.
      if (p.closing) return true;
      if (action) match.act(action);
      else match.aim(ref);
      return true;
    }
    if (aiming) {
      if (!p.ref && (target as Element).closest("button")) return false;
      if (!p.closing) match.aim(null);
      return true;
    }
    return explain(p);
  }

  /** Nothing to do with it: on a touch screen a tap then explains it, and the next one puts that away. */
  function explain(p: Press): boolean {
    if (!p.touch || !p.el || p.el.closest("button")) return false;
    // On a list that still glided it did no more than stop it.
    if (p.gliding?.contains(p.el)) return true;
    if (JSON.stringify(focusOf(p.el)) !== JSON.stringify(p.closed)) read(p.el, true);
    return true;
  }

  /**
   * A finger that comes down while a list still glides stops it, and Chrome then sends no click. On a button outside
   * that list, such as End turn, it was meant for the button all the same.
   */
  function pressBeside(gliding: Node | null, target: EventTarget | null): boolean {
    const button = gliding && (target as Element).closest("button");
    if (!button || gliding.contains(button)) return false;
    button.click();
    return true;
  }

  root.addEventListener("contextmenu", (e) => {
    const el = readable(e.target);
    if (!el && !(e.target as Element).closest(".table")) return;
    e.preventDefault();
    if (press?.touch || !playback.mayAct) return;
    const map = touchMap();
    const ref = el?.dataset.ref ?? "";
    match.act(map?.play.get(ref) ?? map?.engage.get(ref));
  });

  // --- reading with a mouse -----------------------------------------------

  // The cursor has to stay on the card, so the wheel scrolls its text from there.
  root.addEventListener(
    "wheel",
    (e) => {
      const text = root.querySelector<HTMLElement>(".reader-text");
      if (text && !(e.target as Element).closest(SCROLLS)) text.scrollTop += e.deltaY;
    },
    { passive: true },
  );

  root.addEventListener("pointerover", (e) => {
    if (e.pointerType !== "mouse" || press?.drag || screen.get().focusPinned) return;
    const el = readable(e.target);
    clearTimeout(hoverTimer);
    const reading = screen.get().focus != null;
    // A card that lands or scrolls under a resting mouse has not been asked for.
    if (!reading && e.clientX === mouse.x && e.clientY === mouse.y) return;
    if (el) hoverTimer = window.setTimeout(() => read(el, false), reading ? 0 : 70);
    else if (reading && !(e.target as Element).closest(".reader")) {
      hoverTimer = window.setTimeout(() => read(null, false), 140);
    }
  });
}

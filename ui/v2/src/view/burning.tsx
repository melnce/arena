/**
 * Cards that found their hand full. As in the game each is held up over the end of that hand and then breaks, only
 * more slowly, so that it can be read. It goes by itself, and you can play on meanwhile.
 */
import { render } from "preact";
import type { PlayerId } from "../../../src/types.ts";
import type { Burned } from "../model/scene.ts";
import { CardImage } from "./art.tsx";

const COMES_MS = 280;
/** To be read, and a card back, which there is nothing to read on. */
const STANDS_MS = 1700;
const BACK_STANDS_MS = 500;
/** From one card to the next. */
const NEXT_MS = 220;
const FLASH_MS = 120;
const BREAKS_MS = 440;

/** `still`: without motion it is just there for a while. */
export function showBurned(root: HTMLElement, burned: Burned[], delay: number, still: boolean): void {
  const shown = burned.flatMap(({ seat, card, drawn }) => {
    const place = placeAt(root, seat);
    if (!place) return [];
    // Of a hidden hand you see only backs, and so of this card.
    const secret = place.dataset.hidden != null;
    const el = document.createElement("span");
    el.className = "burning-card";
    render(secret ? <Back /> : <Face card={card} />, el);
    place.append(el);
    place.style.setProperty("--gaps", String(Math.max(1, place.childElementCount - 1)));
    const deck = drawn ? root.querySelector(`.corner[data-seat="${seat}"] [data-count="Deck"]`) : null;
    return [{ el, deck, stands: secret ? BACK_STANDS_MS : STANDS_MS }];
  });
  shown.forEach(({ el, deck, stands }, i) => {
    const breaks = delay + stands + i * NEXT_MS + (still ? 0 : COMES_MS);
    if (!still) {
      come(el, deck, delay + i * 90);
      breakUp(el, breaks);
    }
    setTimeout(() => leave(el), breaks + (still ? 0 : FLASH_MS + BREAKS_MS));
  });
}

/** A step back or another match: whatever is still held up belongs to what is gone. */
export function dropBurned(root: HTMLElement): void {
  for (const place of root.querySelectorAll(".burning")) place.remove();
}

const Back = () => <span class="burning-face card-back" />;

const Face = ({ card }: { card: string }) => (
  <span class="burning-face">
    <CardImage card={card} />
    <span class="spotlight-form">Burned</span>
  </span>
);

/** Over the right end of an open hand, or beside the backs of a hidden one. */
function placeAt(root: HTMLElement, seat: PlayerId): HTMLElement | null {
  const hand = root.querySelector<HTMLElement>(`.hand[data-hand-of="${seat}"]`);
  const stage = root.querySelector<HTMLElement>(".stage");
  if (!hand || !stage) return null;
  const { side, hidden } = hand.dataset;
  const there = stage.querySelector<HTMLElement>(`.burning[data-side="${side}"]`);
  if (there) return there;
  const { right, top, bottom, height } = (hand.lastElementChild ?? hand).getBoundingClientRect();
  const place = document.createElement("div");
  place.className = "burning";
  place.dataset.side = side;
  const over = height * 0.08;
  if (hidden != null) {
    place.dataset.hidden = "";
    place.style.setProperty("--back-h", `${height}px`);
    Object.assign(place.style, { left: `${right + height * 0.1}px`, top: `${top}px` });
  } else {
    place.style.right = `${innerWidth - right}px`;
    if (side === "top") place.style.top = `${bottom - over}px`;
    else place.style.bottom = `${innerHeight - top - over}px`;
  }
  stage.append(place);
  return place;
}

function leave(el: HTMLElement): void {
  const place = el.parentElement;
  el.remove();
  if (place?.childElementCount === 0) place.remove();
}

function come(el: HTMLElement, deck: Element | null, delay: number): void {
  const [at, from] = [el, deck].map((e) => e?.getBoundingClientRect());
  const start = from
    ? `translate(${from.x + from.width / 2 - at!.x - at!.width / 2}px, ${from.y + from.height / 2 - at!.y - at!.height / 2}px) scale(0.2)`
    : "translateY(25%) scale(0.85)";
  el.animate([{ opacity: 0, transform: start }, { opacity: 1, offset: 0.35 }, { opacity: 1, transform: "none" }], {
    duration: COMES_MS,
    delay,
    easing: "ease-out",
    fill: "backwards",
  });
}

/** Corners of the pieces, in percent of the card. */
const NET = [
  [[0, 0], [38, 0], [70, 0], [100, 0]],
  [[0, 30], [30, 36], [72, 27], [100, 38]],
  [[0, 70], [41, 64], [62, 72], [100, 66]],
  [[0, 100], [33, 100], [67, 100], [100, 100]],
] as const;
type Corner = readonly [number, number];
const PIECES: Corner[][] = [0, 1, 2].flatMap((y) =>
  [0, 1, 2].flatMap((x) => {
    const [a, b, c, d] = [NET[y]![x]!, NET[y]![x + 1]!, NET[y + 1]![x + 1]!, NET[y + 1]![x]!];
    return (x + y) % 2 ? [[a, b, c], [a, c, d]] : [[a, b, d], [b, c, d]];
  }),
);

/** White light in the shape of the card, which flies apart. */
function breakUp(el: HTMLElement, at: number): void {
  const light = document.createElement("span");
  light.className = "burning-light";
  el.append(light);
  light.animate([{ opacity: 0 }, { opacity: 1 }], { duration: FLASH_MS, delay: at, fill: "both" });
  const gone = at + FLASH_MS;
  el.firstElementChild!.animate([{ opacity: 0 }, { opacity: 0 }], { duration: BREAKS_MS, delay: gone, fill: "forwards" });
  PIECES.forEach((corners, i) => {
    const [x, y] = [0, 1].map((k) => corners.reduce((sum, corner) => sum + corner[k]!, 0) / 3) as [number, number];
    const piece = document.createElement("i");
    piece.style.clipPath = `polygon(${corners.map(([px, py]) => `${px}% ${py}%`).join(", ")})`;
    piece.style.transformOrigin = `${x}% ${y}%`;
    light.append(piece);
    const away = `translate(${(x - 50) * 0.9}%, ${(y - 50) * 0.7 + 6}%) rotate(${(i % 2 ? 1 : -1) * (25 + ((i * 37) % 50))}deg) scale(0.45)`;
    piece.animate([{ opacity: 1, transform: "none" }, { opacity: 0.9, offset: 0.5 }, { opacity: 0, transform: away }], {
      duration: BREAKS_MS,
      delay: gone,
      easing: "cubic-bezier(0.2, 0.7, 0.5, 1)",
      fill: "forwards",
    });
  });
}

/** Preact draws a moment after a change. Whoever measures the page right after one cannot wait for that. */
import { options } from "preact";

export function drawNow(change: () => void): void {
  const later = options.debounceRendering;
  let draw: (() => void) | null = null;
  options.debounceRendering = (work) => {
    draw = work;
  };
  try {
    change();
  } finally {
    options.debounceRendering = later;
  }
  (draw as (() => void) | null)?.();
}

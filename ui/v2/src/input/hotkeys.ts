/** Keyboard: the same keys as in the old client, and the arrows and the space bar in a replay. */
import { closeReview, move, turn } from "../app/replay.ts";
import { NOTHING_READ, type App } from "../view/context.ts";

export function bindHotkeys(app: App): void {
  const { match, screen, review } = app;
  window.addEventListener("keydown", (e) => {
    const typing = e.target instanceof Element && e.target.closest("input, textarea, select");
    if (e.key === "Escape") {
      const { panel, focusPinned } = screen.get();
      if (review.state.get().open) closeReview(app);
      else if (panel) screen.set({ panel: null, ...NOTHING_READ });
      else if (focusPinned) screen.set(NOTHING_READ);
      else match.aim(null);
      return;
    }
    if (typing) return;
    const mod = e.ctrlKey || e.metaKey;
    const key = e.key.toLowerCase();
    const run = (action: () => void) => {
      e.preventDefault();
      action();
    };
    if (mod && e.shiftKey && key === "m") {
      run(() => screen.set({ panel: screen.get().panel === "settings" ? null : "settings", ...NOTHING_READ }));
    } else if (mod && key === "z") {
      run(() => (e.shiftKey ? match.redo() : match.undo()));
    } else if (e.ctrlKey && key === "y") {
      run(() => match.redo());
    } else if (e.key === "F6") {
      run(() => match.setCheckpoint());
    } else if (e.key === "F7") {
      run(() => match.restoreCheckpoint());
    } else if (e.key === "F8") {
      run(() => match.reroll());
    } else if (match.state.get().replay && !review.state.get().open && !screen.get().panel) {
      if (e.key === "ArrowLeft") run(() => (e.shiftKey ? turn : move)(app, -1));
      else if (e.key === "ArrowRight") run(() => (e.shiftKey ? turn : move)(app, 1));
      else if (e.key === " " && !(e.target as Element).closest("button")) run(() => match.playOrPause());
    }
  });
}

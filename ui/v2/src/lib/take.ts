/** A stretch of animation that can be ended at any moment and then leaves nothing behind. */

/** Thrown out of `wait` when the take is over, so nothing after it runs. */
export class TakeOver extends Error {}

export class Take {
  /** 2 is twice as fast. */
  readonly tempo: number;
  private over = false;
  private readonly atEnd = new Set<() => void>();

  constructor(tempo: number) {
    this.tempo = tempo;
  }

  wait(ms: number): Promise<void> {
    return new Promise((go, stop) => {
      if (this.over) {
        stop(new TakeOver());
        return;
      }
      const giveUp = () => {
        clearTimeout(timer);
        stop(new TakeOver());
      };
      const timer = setTimeout(() => {
        this.atEnd.delete(giveUp);
        go();
      }, ms / this.tempo);
      this.atEnd.add(giveUp);
    });
  }

  /** Puts something back when the take ends. */
  onEnd(undo: () => void): void {
    if (this.over) undo();
    else this.atEnd.add(undo);
  }

  /** By default it looks like the first frame until its delay is over, and like itself again afterwards. */
  animate(el: Element, frames: Keyframe[], timing: { ms: number; delay?: number; easing?: string; fill?: FillMode }): Animation {
    const animation = el.animate(frames, {
      duration: timing.ms / this.tempo,
      delay: (timing.delay ?? 0) / this.tempo,
      easing: timing.easing ?? "ease-out",
      fill: timing.fill ?? "backwards",
    });
    this.onEnd(() => animation.cancel());
    return animation;
  }

  end(): void {
    if (this.over) return;
    this.over = true;
    for (const undo of this.atEnd) undo();
    this.atEnd.clear();
  }
}

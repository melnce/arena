/** What has been practised in this sitting, in a trainer: how it went, and a way back to each of it, the latest last. */
import type { ComponentChildren } from "preact";
import type { Grade } from "../model/ways.ts";

type Props = {
  score: string;
  /** Null for one that there is nothing to see of yet. */
  past: Array<{ label: string; grade?: Grade } | null>;
  at: number | null;
  onShow(at: number): void;
  children?: ComponentChildren;
};

export function Sitting({ score, past, at, onShow, children }: Props) {
  return (
    <footer class="trainer-sitting">
      <p>{score}</p>
      <div class="trainer-past">
        {past.map(
          (one, i) =>
            one && (
              <button
                key={i}
                type="button"
                aria-label={one.label}
                aria-current={i === at || undefined}
                data-grade={one.grade}
                onClick={() => onShow(i)}
              />
            ),
        )}
      </div>
      {children}
    </footer>
  );
}

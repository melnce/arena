/** A side sheet over the table. A tap beside it or Escape closes it. */
import type { ComponentChildren } from "preact";
import { NOTHING_READ, useApp } from "./context.ts";
import { Icon } from "./glyphs.tsx";

export function Sheet({ title, children }: { title: string; children: ComponentChildren }) {
  const { screen } = useApp();
  const close = () => screen.set({ panel: null, ...NOTHING_READ });
  return (
    <div class="sheet-scrim" onClick={(e) => e.target === e.currentTarget && close()}>
      <section class="sheet" role="dialog" aria-label={title} data-reads-aside>
        <header>
          <h2>{title}</h2>
          <button type="button" class="icon-button" aria-label="Close" onClick={close}>
            <Icon name="close" />
          </button>
        </header>
        <div class="sheet-body">{children}</div>
      </section>
    </div>
  );
}

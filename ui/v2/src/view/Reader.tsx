/** Left column: what a card does while you point at it, and below it what just happened. */
import { useStore } from "../lib/store.ts";
import { isTurnLine, recentFeed } from "../model/feed.ts";
import { read } from "../model/reader.ts";
import { parseRef } from "../model/refs.ts";
import { seatName } from "../model/table.ts";
import type { TableView } from "../model/table.ts";
import { CardImage, LineArt } from "./art.tsx";
import { NOTHING_READ, useApp } from "./context.ts";
import { Icon } from "./glyphs.tsx";

const FEED_LINES = 9;

export function Reader({ table }: { table: TableView | null }) {
  const { match, screen } = useApp();
  const focus = useStore(screen, (s) => s.focus);
  const pinned = useStore(screen, (s) => s.focusPinned);
  const snap = useStore(match.state, (s) => s.snap);
  const isHidden = (ref: string) => {
    const { zone, player } = parseRef(ref);
    const seat = table?.top.seat === player ? table.top : table?.bottom;
    return zone === "hand" && !!seat?.handHidden;
  };
  const reading = read(focus, snap, isHidden);
  if (!reading) return null;
  return (
    <aside class="reader" key={reading.key} data-pinned={pinned || undefined}>
      {reading.card && <CardImage card={reading.card} evolved={reading.evolved} />}
      <div class="reader-text" dangerouslySetInnerHTML={{ __html: reading.html }} />
      {pinned && (
        <button type="button" class="reader-close" aria-label="Close" onClick={() => screen.set(NOTHING_READ)}>
          <Icon name="close" />
        </button>
      )}
    </aside>
  );
}

export function Feed() {
  const { match, screen } = useApp();
  useStore(match.state, (s) => s.revision);
  const spotlight = useStore(screen, (s) => s.spotlight);
  const session = match.session;
  if (!session) return null;
  const lines = recentFeed(session, FEED_LINES);
  return (
    <aside class="feed" aria-label="Last moves">
      {spotlight && (
        <div class="spotlight" key={spotlight.key} data-card={spotlight.card}>
          <CardImage card={spotlight.card} />
          {spotlight.form && <span class="spotlight-form">{spotlight.form}</span>}
        </div>
      )}
      <ol>
        {lines.map((line) =>
          isTurnLine(line) ? (
            <li key={line.key} class="feed-turn">
              {seatName(session, line.seat)}, turn {line.turn}
            </li>
          ) : (
            <li key={line.key} class="feed-move" data-read={line.card || undefined}>
              <LineArt card={line.card} />
              <b>{line.name}</b>
              <span class="feed-what">
                {line.verb}
                {line.detail && ` → ${line.detail}`}
              </span>
            </li>
          ),
        )}
      </ol>
    </aside>
  );
}

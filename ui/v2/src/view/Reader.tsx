/** Left column: what a card does while you point at it, and below it the match so far. */
import { useEffect, useLayoutEffect, useRef, useState } from "preact/hooks";
import { useStore } from "../lib/store.ts";
import { isBurnLine, isTurnLine, matchLog } from "../model/log.ts";
import { MULLIGAN } from "../model/review.ts";
import { read, type Reading } from "../model/reader.ts";
import { parseRef } from "../model/refs.ts";
import { seatName } from "../model/table.ts";
import type { TableView } from "../model/table.ts";
import { CardImage } from "./art.tsx";
import { NOTHING_READ, useApp } from "./context.ts";
import { Icon } from "./glyphs.tsx";
import { BurnStrip, MoveStrip } from "./MoveStrip.tsx";

/** What lies on the table is read in the left column. Without a table it is one card of a hand. */
export function Reader({ table }: { table?: TableView }) {
  const { shown, screen } = useApp();
  const { focus, beside } = useStore(screen, (s) => s);
  const snap = useStore(shown, (s) => s.snap);
  const isHidden = (ref: string) => {
    if (!table) return false;
    const { zone, player } = parseRef(ref);
    const seat = table.top.seat === player ? table.top : table.bottom;
    return zone === "hand" && seat.handHidden;
  };
  const reading = beside ? null : read(focus, snap, isHidden);
  return reading && <Text key={reading.key} reading={reading} />;
}

/** What is named in a list is read right beside its name. */
export function Aside() {
  const { screen } = useApp();
  const { focus, beside } = useStore(screen, (s) => s);
  const reading = beside && read(focus, null, () => false);
  return reading && <Text key={reading.key} reading={reading} at={beside} />;
}

function Text({ reading, at }: { reading: Reading; at?: DOMRect }) {
  const { screen } = useApp();
  const pinned = useStore(screen, (s) => s.focusPinned);
  const el = useRef<HTMLElement>(null);
  useLayoutEffect(() => {
    if (at && el.current) placeBeside(el.current, at);
  }, [at]);
  return (
    <aside ref={el} class="reader" data-beside={at ? "" : undefined} data-pinned={pinned || undefined}>
      {reading.card && <CardImage card={reading.card} evolved={reading.evolved} />}
      <div class="reader-text card-text" dangerouslySetInnerHTML={{ __html: reading.html }} />
      {pinned && (
        <button type="button" class="reader-close" aria-label="Close" onClick={() => screen.set(NOTHING_READ)}>
          <Icon name="close" />
        </button>
      )}
    </aside>
  );
}

const GAP = 8;

/** To the side with more room, or above or below where a screen is too narrow for that. Never over the name. */
function placeBeside(el: HTMLElement, name: DOMRect): void {
  const { offsetWidth: w, offsetHeight: h } = el;
  const within = (at: number, size: number, room: number) => Math.max(GAP, Math.min(at, room - size - GAP));
  const [left, right] = [name.left, innerWidth - name.right];
  const aside = Math.max(left, right) >= w + 2 * GAP;
  const x = !aside ? name.left : right >= left ? name.right + GAP : name.left - GAP - w;
  const y = aside
    ? name.top + name.height / 2 - h / 2
    : innerHeight - name.bottom >= name.top
      ? name.bottom + GAP
      : name.top - GAP - h;
  el.style.left = `${within(x, w, innerWidth)}px`;
  el.style.top = `${within(y, h, innerHeight)}px`;
}

/** Everything played so far. It stays at the latest move until you scroll back. */
export function Log() {
  const { shown } = useApp();
  const { session, played } = useStore(shown, (s) => s);
  const list = useRef<HTMLOListElement>(null);
  const [atEnd, setAtEnd] = useState(true);
  const toEnd = () => {
    if (list.current) list.current.scrollTop = list.current.scrollHeight;
  };
  useLayoutEffect(() => {
    if (atEnd) toEnd();
  }, [played, atEnd]);
  useEffect(() => {
    // The card text above it takes some of its height.
    const sized = new ResizeObserver(() => list.current?.dataset.atEnd != null && toEnd());
    sized.observe(list.current!);
    return () => sized.disconnect();
  }, []);
  const toLatest = () => {
    setAtEnd(true);
    // The last bit of a glide that this press has stopped may come after it.
    list.current!.addEventListener("scrollend", toEnd, { once: true });
  };
  const lines = matchLog(session!, played);
  return (
    <aside class="feed" aria-label="Moves so far" data-reads-aside>
      <ol
        ref={list}
        data-at-end={atEnd ? "" : undefined}
        onScroll={({ currentTarget: el }) => setAtEnd(el.scrollHeight - el.scrollTop - el.clientHeight < 16)}
      >
        {lines.map((line, i) =>
          isBurnLine(line) ? (
            <BurnStrip key={`burned ${i}`} line={line} owner={seatName(session!, line.seat)} />
          ) : isTurnLine(line) ? (
            <li key={`turn ${line.seat} ${line.turn}`} class="feed-turn">
              {seatName(session!, line.seat)}, {line.turn === MULLIGAN ? "opening hand" : `turn ${line.turn}`}
            </li>
          ) : (
            <MoveStrip key={line.key} line={line} />
          ),
        )}
      </ol>
      {!atEnd && (
        <button type="button" class="feed-latest" aria-label="To the latest move" onClick={toLatest}>
          <Icon name="down" />
        </button>
      )}
    </aside>
  );
}

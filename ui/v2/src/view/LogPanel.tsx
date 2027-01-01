/** Every card played, destroyed and burned so far, per player. */
import { getCatalog, lookupText } from "../../../src/catalog.ts";
import type { Session } from "../../../src/session.ts";
import type { PlayerId } from "../../../src/types.ts";
import { useStore } from "../lib/store.ts";
import { isBurnLine, matchLog } from "../model/log.ts";
import { seatName, type TableView } from "../model/table.ts";
import { LineArt } from "./art.tsx";
import { useApp } from "./context.ts";
import { Sheet } from "./Sheet.tsx";

type Group = { card: string; name: string; cost: number; count: number };

function grouped(cards: string[]): Group[] {
  const groups = new Map<string, Group>();
  for (const card of cards) {
    const text = lookupText(card);
    const name = text.name || card;
    const cost = text.cost ?? getCatalog(card)?.cost ?? 0;
    const key = `${name}|${cost}`;
    const g = groups.get(key) ?? { card, name, cost, count: 0 };
    g.count += 1;
    groups.set(key, g);
  }
  return [...groups.values()].sort((a, b) => a.cost - b.cost || a.name.localeCompare(b.name));
}

export function LogPanel({ session, table }: { session: Session; table: TableView }) {
  const { shown } = useApp();
  const { snap, played } = useStore(shown, (s) => s);
  const lines = matchLog(session, played).filter(isBurnLine);
  const column = (seat: PlayerId) => {
    const burned = lines.filter((line) => line.seat === seat);
    const known = burned.flatMap(({ who }) => who.card ?? []);
    const count = burned.reduce((sum, line) => sum + line.burned, 0);
    return (
      <section class="log-side" data-log-of={seat}>
        <h3>{seatName(session, seat)}</h3>
        <CardList title="Played" cards={session.played[seat]} />
        <CardList title="Destroyed" cards={snap!.full.players[seat].destroyed_history.map((d) => d.card)} />
        {count > 0 && <CardList title="Burned" cards={known} count={count} none={`Only ${session.cfg.ranked ? "they know" : "the bot knows"} which`} />}
      </section>
    );
  };
  return (
    <Sheet title="Battle log">
      <div class="log">
        {column(table.top.seat)}
        {column(table.bottom.seat)}
      </div>
    </Sheet>
  );
}

type List = { title: string; cards: string[]; count?: number; none?: string };

function CardList({ title, cards, count = cards.length, none = "Nothing yet" }: List) {
  return (
    <>
      <h4>
        {title} <span>{count}</span>
      </h4>
      {cards.length === 0 ? (
        <p class="log-empty">{none}</p>
      ) : (
        <ul>
          {grouped(cards).map((g) => (
            <li key={g.card} class="strip" data-read={g.card}>
              <LineArt card={g.card} />
              <span class="log-cost">{g.cost}</span>
              <span class="log-name">{g.name}</span>
              {g.count > 1 && <b>×{g.count}</b>}
            </li>
          ))}
        </ul>
      )}
    </>
  );
}

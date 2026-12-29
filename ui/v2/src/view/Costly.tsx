/** The turns that cost you most, over many matches: in short what you did and what the bot would, to be watched or played again. */
import { useEffect, useRef } from "preact/hooks";
import { reviewTheRest } from "../app/backlog.ts";
import { openCostly } from "../app/replay.ts";
import { useIntoView } from "../lib/into-view.ts";
import { useStore } from "../lib/store.ts";
import type { Deed, Gist } from "../model/gist.ts";
import { clock, dayName, ENDINGS, type CostlyTurn, type DeckFace, type PastMatch } from "../model/history.ts";
import { moveWords } from "../model/log.ts";
import { Banner } from "./art.tsx";
import { useApp } from "./context.ts";
import { CraftGlyph } from "./glyphs.tsx";
import { Sign } from "./Line.tsx";

export function CostlyTurns({ turns, opened }: { turns: CostlyTurn[]; opened: string | null }) {
  return (
    <ul class="costly-turns">
      {turns.map((turn) => (
        <Turn key={turn.key} turn={turn} opened={turn.key === opened} />
      ))}
    </ul>
  );
}

function Turn({ turn, opened }: { turn: CostlyTurn; opened: boolean }) {
  const app = useApp();
  const { match, row, gist } = turn;
  const { yours, bots, started, ending } = match;
  const intoView = useIntoView(opened);
  return (
    <li ref={intoView} class="costly" data-turn={turn.key} aria-current={opened || undefined}>
      <b class="costly-loss">{row.cost}</b>
      <div class="costly-where">
        <span>
          <b>Turn {row.turn}</b>
          {row.after && <small> after {row.after}</small>}
          <small class="costly-when">
            {dayName(started, new Date())}, {clock(started)}, {ENDINGS[ending].toLowerCase()}
          </small>
        </span>
        <span>
          <Deck deck={yours} /> <small>against</small> <Deck deck={bots} />
        </span>
      </div>
      <dl class="costly-gist">
        {gist ? (
          <>
            <InShort who="You" gist={gist.you} />
            <InShort who="Bot" gist={gist.better} />
          </>
        ) : (
          <div>
            <dt>Bot</dt>
            <dd>The same cards, in another order or at other targets</dd>
          </div>
        )}
      </dl>
      <div class="costly-do">
        <button type="button" class="button" title="See on the table what the bot would play" onClick={() => openCostly(app, turn, "watch")}>
          Watch
        </button>
        <button type="button" class="button" title="Play it again, against the bot" onClick={() => openCostly(app, turn, "play")}>
          Open
        </button>
      </div>
    </li>
  );
}

function Deck({ deck: { name, craft } }: { deck: DeckFace }) {
  return (
    <span class="costly-deck" data-craft={craft}>
      <CraftGlyph craft={craft} />
      {name}
    </span>
  );
}

function InShort({ who, gist: { deeds, attacks, extra } }: { who: string; gist: Gist }) {
  return (
    <div>
      <dt>{who}</dt>
      <dd>
        {deeds.map((deed) => (
          <DeedChip key={deed.who.name} deed={deed} />
        ))}
        {extra && (
          <span class="deed" data-plain title="The extra play point">
            <Sign act="bonus" />
          </span>
        )}
        {attacks != null && (
          <span class="deed" data-plain title={attacks === 1 ? "1 attack" : `${attacks} attacks`}>
            <Sign act="attack" /> {attacks}
          </span>
        )}
        {deeds.length === 0 && !extra && attacks == null && "Nothing else"}
      </dd>
    </div>
  );
}

/** Short names: what comes after the comma says no more to whoever knows the card, and the picture says it to the others. */
function DeedChip({ deed: { who, acts, form, times } }: { deed: Deed }) {
  const sign = (["super", "evolve", "fuse", "engage"] as const).find((act) => acts.includes(act));
  const all = [...new Set(acts)].map((act) => moveWords({ act, form: act === "play" ? form : null }));
  return (
    <span class="deed" data-read={who.card} title={`${who.name}: ${all.join(", ")}`}>
      {who.card && <Banner card={who.card} />}
      {sign && <Sign act={sign} />}
      <span>{who.name.split(",")[0]}</span>
      {form && <small>{moveWords({ act: "play", form })}</small>}
      {times > 1 && <b>×{times}</b>}
    </span>
  );
}

/** The list knows only what has been reviewed. The rest can be, one match after the other, for as long as it is open. */
export function Unreviewed({ matches }: { matches: PastMatch[] }) {
  const app = useApp();
  const { history, review } = app;
  const reviewing = useStore(history.state, (s) => s.reviewing);
  const turns = useStore(review.state, (s) => s.turns);
  const missing = matches.filter(({ unreviewed }) => unreviewed).map(({ key }) => key);
  const latest = useRef(missing);
  latest.current = missing;
  useEffect(() => {
    if (reviewing) return reviewTheRest(app, () => latest.current, () => history.state.set({ reviewing: false }));
  }, [reviewing]);
  if (missing.length === 0) return null;
  const [one, them] = missing.length === 1 ? ["1 match has", "it"] : [`${missing.length} matches have`, "them"];
  return (
    <div class="unreviewed" role="status">
      <p>
        {one} not been reviewed yet.{" "}
        {reviewing && (
          <small>
            Looking at {turns ? `turn ${Math.min(turns.done + 1, turns.total)} of ${turns.total}` : "an opening hand"}. This goes on while the
            list is open.
          </small>
        )}
      </p>
      <button type="button" class="button" onClick={() => history.state.set({ reviewing: !reviewing })}>
        {reviewing ? "Stop" : `Review ${them}`}
      </button>
    </div>
  );
}

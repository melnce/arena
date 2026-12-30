/** The turns that cost you most, over many matches, and those with a missed lethal: in short what you did and what the bot would, to be watched or played again. */
import { openCostly } from "../app/replay.ts";
import { useIntoView } from "../lib/into-view.ts";
import { useStore } from "../lib/store.ts";
import type { Deed, Gist } from "../model/gist.ts";
import { clock, dayName, ENDINGS, type CostlyTurn, type DeckFace, type PastMatch } from "../model/history.ts";
import { moveWords } from "../model/log.ts";
import { nowAt } from "../model/review.ts";
import { Banner } from "./art.tsx";
import { useApp } from "./context.ts";
import { CraftGlyph } from "./glyphs.tsx";
import { Sign } from "./Line.tsx";
import { MissedLethal } from "./Review.tsx";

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
      <b class="costly-loss" data-even={row.cost === "even" || undefined}>
        {row.cost}
      </b>
      <div class="costly-where">
        <span class="costly-turn">
          <span>
            <b>Turn {row.turn}</b>
            {row.after && <small> after {row.after}</small>}
          </span>
          {row.missedLethal && <MissedLethal />}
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

/** The list knows only what has been reviewed. Older matches are when somebody asks for it. */
export function Unreviewed({ matches }: { matches: PastMatch[] }) {
  const { backlog, review } = useApp();
  const waiting = useStore(backlog.state, (s) => s.waiting);
  const { of, working, turns } = useStore(review.state, (s) => s);
  const missing = matches.filter(({ unreviewed }) => unreviewed).map(({ id }) => id);
  if (missing.length === 0) return null;
  const wanted = missing.filter((id) => waiting.includes(id)).length;
  const [one, them] = missing.length === 1 ? ["1 match has", "it"] : [`${missing.length} matches have`, "them"];
  return (
    <div class="unreviewed" role="status">
      <p>
        {one} not been reviewed yet.{" "}
        {working && missing.includes(of!) && <small>Looking at {nowAt(turns)}. You can play meanwhile.</small>}
      </p>
      <div class="unreviewed-do">
        {wanted > 0 && (
          <button type="button" class="button" onClick={() => backlog.drop(...missing)}>
            Stop
          </button>
        )}
        {wanted < missing.length && (
          <button type="button" class="button" onClick={() => backlog.add(...[...missing].reverse())}>
            Review {them}
          </button>
        )}
      </div>
    </div>
  );
}

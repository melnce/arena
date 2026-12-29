/** One turn of a match that is over, as you played it or as the bot would: its moves between the fields, and in words beside the table. */
import { useEffect, useLayoutEffect, useRef } from "preact/hooks";
import { showMove, showOther } from "../app/replay.ts";
import { useStore } from "../lib/store.ts";
import { moveText } from "../model/log.ts";
import type { Act } from "../model/moves.ts";
import { moveAt } from "../model/turns.ts";
import { useApp } from "./context.ts";
import { EvolveShape, Icon, type IconName } from "./glyphs.tsx";
import { MoveStrip } from "./MoveStrip.tsx";
import { Pieces } from "./Pieces.tsx";

/** `now`: the move that is being shown, or was shown last. -1 before the first. */
export function useLine() {
  const { shown, playback } = useApp();
  const line = useStore(shown, (s) => s.replay?.line ?? null);
  const at = useStore(playback.state, (s) => s.at);
  return line && { ...line, at, now: moveAt(line.moves, at) };
}

/** The line between the fields is the turn, with a piece for each move. A tap on one shows that move. */
export function Moves() {
  const app = useApp();
  const { moves, at, now } = useLine()!;
  const pieces = moves.map(({ move, ...span }, i) => ({
    ...span,
    label: `Move ${i + 1}, ${moveText(move)}`,
    side: "bottom" as const,
    sign: <Sign act={move.act} />,
    onPress: () => showMove(app, span),
  }));
  return <Pieces name="Moves" pieces={pieces} now={now} at={at} />;
}

const SIGNS: Partial<Record<Act, IconName>> = { play: "card", attack: "attack", engage: "engage", fuse: "fuse" };

/** What kind of move it is. */
export function Sign({ act }: { act: Act }) {
  if (act === "evolve" || act === "super") return <EvolveShape superEvolve={act === "super"} class="sign" />;
  const icon = SIGNS[act];
  return icon ? <Icon name={icon} /> : <b class="extra-point">+1</b>;
}

/** The moves in words, as in the review. The one that is being shown is marked and stays in view. */
export function Script() {
  const app = useApp();
  const { row, whose, now } = useLine()!;
  const list = useRef<HTMLOListElement>(null);
  const toNow = useRef(() => {});
  toNow.current = () => {
    const [box, strip] = [list.current!, list.current!.children[Math.max(0, now)]!];
    const [b, s] = [box.getBoundingClientRect(), strip.getBoundingClientRect()];
    box.scrollTop += (s.top + s.bottom - b.top - b.bottom) / 2;
  };
  useLayoutEffect(() => toNow.current(), [now, row, whose]);
  useEffect(() => {
    // A card text above it takes some of its height, and a tablet can be turned.
    const sized = new ResizeObserver(() => toNow.current());
    sized.observe(list.current!);
    return () => sized.disconnect();
  }, []);
  return (
    <aside class="feed script" aria-label="Moves of this turn" data-reads-aside>
      <p class="feed-turn">
        Turn {row.turn}
        {row.after && ` after ${row.after}`}, played by
      </p>
      <div class="segmented segmented--small" role="radiogroup" aria-label="Played by">
        {(["you", "better"] as const).map((who) => (
          <button key={who} type="button" role="radio" aria-checked={who === whose} onClick={() => showOther(app, who)}>
            {who === "you" ? "You" : "The bot"}
          </button>
        ))}
      </div>
      <ol ref={list}>
        {row[whose].map((move, i) => (
          <MoveStrip
            key={move.key}
            line={move}
            planned={whose === "better"}
            marked={move.only}
            luck={move.luck}
            later={move.later}
            now={i === now}
          />
        ))}
        {row[whose].length === 0 && <li>{whose === "you" ? "Ended the turn" : "End the turn"}</li>}
      </ol>
    </aside>
  );
}

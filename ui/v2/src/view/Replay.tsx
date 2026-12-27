/** A match that is over, looked through again: the way through it, and what can be done from any point of it. */
import { useRef } from "preact/hooks";
import { openHistory, reviewMatch, turn as toTurn } from "../app/replay.ts";
import { useStore } from "../lib/store.ts";
import { costlyTurns, MULLIGAN, reviewRecord } from "../model/review.ts";
import type { TableView } from "../model/table.ts";
import { turnAt, type TurnSpan } from "../model/turns.ts";
import { useApp } from "./context.ts";
import { Icon } from "./glyphs.tsx";
import { IconButton } from "./IconButton.tsx";

/** The line between the fields is the match: a piece for each turn, the bot's number above it and yours below. */
export function Timeline() {
  const { match, shown } = useApp();
  const { turns } = useStore(shown, (s) => s.replay)!;
  const at = useStore(shown, (s) => s.played.length);
  const costly = useCostly();
  const you = match.session!.cfg.humanSide;
  const now = turnAt(turns, at);
  return (
    <div class="turns" role="group" aria-label="Turns" {...useScrub(turns, (to) => match.goTo(to))}>
      {turns.map(({ seat, turn, from, to }, i) => {
        const cost = costly.get(turn);
        const whose = turn === MULLIGAN ? "Opening hands" : `${seat === you ? "Your" : "The bot’s"} turn ${turn}`;
        const yours = seat === you || turn === MULLIGAN;
        const label = yours && cost ? `${whose}, ${cost}` : whose;
        const done = i < now ? 1 : i > now ? 0 : (at - from) / Math.max(1, to - from);
        return (
          <button
            key={i}
            type="button"
            class="turn"
            data-side={yours ? "bottom" : "top"}
            data-costly={(yours && cost) || undefined}
            aria-label={label}
            title={label}
            aria-current={i === now ? "step" : undefined}
            style={{ "--done": `${done * 100}%` }}
            onClick={() => match.goTo(from)}
          >
            {turn === MULLIGAN ? <Icon name="hand" /> : <b>{turn}</b>}
          </button>
        );
      })}
    </div>
  );
}

/** Your turns that cost the most, if the match has been reviewed, now or earlier. */
function useCostly(): Map<number, string> {
  const { match, review } = useApp();
  const { mulligan, turns } = useStore(review.state, (s) => s);
  const known = turns ? reviewRecord(mulligan, turns.rows) : match.played?.review;
  return known ? costlyTurns(known) : new Map();
}

/** How far a press may stray and still mean the turn it began on. */
const SCRUB_PX = 6;

/** A finger or a mouse drawn along the line takes the match with it, move by move. */
function useScrub(turns: TurnSpan[], go: (at: number) => void) {
  const press = useRef<{ x: number; at: number | null } | null>(null);
  const over = () => (press.current = null);
  return {
    onPointerDown: (e: PointerEvent) => (press.current = { x: e.clientX, at: null }),
    onPointerMove: (e: PointerEvent) => {
      const line = e.currentTarget as HTMLElement;
      const now = press.current;
      if (!now || (now.at == null && Math.abs(e.clientX - now.x) < SCRUB_PX)) return;
      line.setPointerCapture(e.pointerId);
      const pieces = [...line.children].map((el) => el.getBoundingClientRect());
      const i = Math.max(1, pieces.filter((r) => r.left <= e.clientX).length) - 1;
      const { from, to } = turns[i]!;
      const share = Math.min(1, Math.max(0, (e.clientX - pieces[i]!.left) / pieces[i]!.width));
      const at = from + Math.round(share * (to - from));
      if (at !== now.at) go(at);
      now.at = at;
    },
    onPointerUp: over,
    onPointerCancel: over,
  };
}

export function ReplayTools() {
  const app = useApp();
  const { match, shown, settings } = app;
  const { canUndo, canRedo } = useStore(shown, (s) => s);
  const over = useStore(shown, (s) => s.snap?.phase === "terminal");
  const open = useStore(settings, (s) => s.replayBotHand);
  return (
    <div class="tools">
      <div class="tools-row">
        <IconButton class="tools-turn" icon="back" label="One turn back" shown="Turn" onClick={() => toTurn(app, -1)} disabled={!canUndo} />
        <IconButton icon="left" label="One move back" shown="Move" onClick={() => match.undo()} disabled={!canUndo} />
        <IconButton icon="right" label="One move on" shown="Move" onClick={() => match.redo()} disabled={!canRedo} />
        <IconButton class="tools-turn" icon="step" label="One turn on" shown="Turn" onClick={() => toTurn(app, 1)} disabled={!canRedo} />
      </div>
      <div class="tools-row">
        <IconButton icon="hand" label="Bot’s hand" shown pressed={open} onClick={() => match.showBotHand(!open)} />
        <IconButton
          icon="branch"
          label="Take over"
          title="Play on from here in your own way, against the bot"
          shown
          onClick={() => match.takeOver()}
          disabled={over}
        />
        <IconButton icon="look" label="Review my turns" shown="Review" onClick={() => reviewMatch(app)} />
        <IconButton class="tools-back" icon="history" label="Match history" onClick={() => openHistory(app)} />
      </div>
    </div>
  );
}

/** In the middle of the dial. */
export function ReplayButton({ table }: { table: TableView }) {
  const { match, shown } = useApp();
  const playing = useStore(shown, (s) => s.watchPlaying);
  const over = useStore(shown, (s) => !s.canRedo);
  const cutShort = useStore(shown, (s) => s.replay?.cutShort);
  const where = table.phase === "mulligan" ? "Opening hands" : `Turn ${table.turn}`;
  const end = table.outcome?.title ?? (cutShort ? "Cut short" : "Left here");
  return (
    <button
      type="button"
      class="dial-button"
      disabled={over}
      onClick={() => match.playOrPause()}
    >
      {!over && <Icon name={playing ? "pause" : "play"} />}
      <span class="dial-label">{over ? end : playing ? "Pause" : "Play"}</span>
      <small>{where}</small>
    </button>
  );
}

/** A match that is over, looked through again: the way through it, and what can be done from any point of it. */
import { backToMatch, move, openHistory, reviewFromHere, turn as toTurn } from "../app/replay.ts";
import { useStore } from "../lib/store.ts";
import { costlyTurns, MULLIGAN, reviewRecord } from "../model/review.ts";
import type { TableView } from "../model/table.ts";
import { turnAt } from "../model/turns.ts";
import { useApp } from "./context.ts";
import { Icon } from "./glyphs.tsx";
import { IconButton } from "./IconButton.tsx";
import { useLine } from "./Line.tsx";
import { Pieces } from "./Pieces.tsx";
import { backTo } from "./Review.tsx";

/** The line between the fields is the match: a piece for each turn, the other side's number above it and yours below. */
export function Timeline() {
  const { match, shown } = useApp();
  const { turns } = useStore(shown, (s) => s.replay)!;
  const at = useStore(shown, (s) => s.played.length);
  const costly = useCostly();
  const { humanSide: you, ranked } = match.session!.cfg;
  const pieces = turns.map(({ seat, turn, from, to }) => {
    const cost = costly.get(turn);
    const whose = turn === MULLIGAN ? "Opening hands" : `${seat === you ? "Your" : ranked ? "The opponent’s" : "The bot’s"} turn ${turn}`;
    const yours = seat === you || turn === MULLIGAN;
    return {
      from,
      to,
      label: yours && cost ? `${whose}, ${cost}` : whose,
      side: yours ? ("bottom" as const) : ("top" as const),
      sign: turn === MULLIGAN ? <Icon name="hand" /> : <b>{turn}</b>,
      costly: yours && !!cost,
      onPress: () => match.goTo(from),
    };
  });
  return <Pieces name="Turns" pieces={pieces} now={turnAt(turns, at)} at={at} />;
}

/** Your turns that cost the most, if the match has been reviewed, now or earlier. */
function useCostly(): Map<number, string> {
  const { match, review } = useApp();
  const { of, mulligan, turns } = useStore(review.state, (s) => s);
  const { played } = match;
  const known = turns && of === played?.id ? reviewRecord(mulligan, turns.rows) : played?.review;
  return known ? costlyTurns(known) : new Map();
}

export function ReplayTools() {
  const app = useApp();
  const { match, shown, settings } = app;
  const { canUndo, canRedo, replay, behind } = useStore(shown, (s) => s);
  const over = useStore(shown, (s) => s.snap?.phase === "terminal");
  const open = useStore(settings, (s) => s.replayBotHand);
  const ranked = useStore(shown, (s) => s.session?.cfg.ranked);
  const [back, on] = replay?.line ? ["To the beginning", "To the end"] : ["One turn back", "One turn on"];
  const [first, last] = replay?.line ? ["Start", "End"] : ["Turn", "Turn"];
  return (
    <div class="tools">
      <div class="tools-row">
        <IconButton class="tools-turn" icon="back" label={back} shown={first} onClick={() => toTurn(app, -1)} disabled={!canUndo} />
        <IconButton icon="left" label="One move back" shown="Move" onClick={() => move(app, -1)} disabled={!canUndo} />
        <IconButton icon="right" label="One move on" shown="Move" onClick={() => move(app, 1)} disabled={!canRedo} />
        <IconButton class="tools-turn" icon="step" label={on} shown={last} onClick={() => toTurn(app, 1)} disabled={!canRedo} />
      </div>
      <div class="tools-row">
        <IconButton
          icon="hand"
          label={ranked ? "Their hand" : "Bot’s hand"}
          title={ranked ? "Their hand. Cards they have never shown are a guess." : undefined}
          shown
          pressed={open}
          onClick={() => match.showBotHand(!open)}
        />
        <IconButton
          icon="branch"
          label="Take over"
          title="Play on from here in your own way, against the bot"
          shown
          onClick={() => match.takeOver()}
          disabled={over}
        />
        {behind ? (
          <IconButton class="tools-back" icon="history" label={backTo(behind)} onClick={() => backToMatch(app)} />
        ) : (
          <>
            <IconButton icon="look" label="Review my turns" shown="Review" onClick={() => reviewFromHere(app)} />
            <IconButton class="tools-back" icon="history" label="Match history" onClick={() => openHistory(app)} />
          </>
        )}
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
  const conceded = useStore(shown, (s) => s.replay?.conceded);
  const line = useLine();
  const turn = table.phase === "mulligan" ? "Opening hands" : `Turn ${table.turn}`;
  const resigned = conceded ? (conceded === match.session!.cfg.humanSide ? "You gave up" : "They gave up") : null;
  const outcome = table.outcome?.title ?? (cutShort ? "Cut short" : resigned);
  const of = line?.moves.length ?? 0;
  const move = line && line.now >= 0 && (
    <>
      <span class="dial-word">Move </span>
      {line.now + 1} of {of}
    </>
  );
  const [end, where] = !line
    ? [outcome ?? "Left here", turn]
    : of === 0
      ? ["End turn", turn]
      : ["Again", move || `${of} ${of === 1 ? "move" : "moves"}`];
  // One turn that has been seen to its end can be seen again.
  const ended = line ? of === 0 || (over && !playing) : over;
  return (
    <button type="button" class="dial-button" disabled={ended && of === 0} onClick={() => match.playOrPause()}>
      {!(ended && of === 0) && <Icon name={ended ? "again" : playing ? "pause" : "play"} />}
      <span class="dial-label">{ended ? end : playing ? "Pause" : "Play"}</span>
      <small>{(line && ended && outcome) || where}</small>
    </button>
  );
}

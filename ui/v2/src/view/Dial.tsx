/**
 * The turn dial: whose turn it is, both players' play points as beads around the rim,
 * and End turn in the middle. The lower half is always the player at this screen.
 */
import { useEffect, useState } from "preact/hooks";
import { bestofThinkingProgress } from "../../../src/bot-client.ts";
import { useStore } from "../lib/store.ts";
import type { SeatView, TableView } from "../model/table.ts";
import { useApp } from "./context.ts";
import { Icon } from "./glyphs.tsx";
import { ReplayButton } from "./Replay.tsx";

const BEADS = 10;

export function Dial({ table }: { table: TableView }) {
  const { match, shown, playback } = useApp();
  const skipTo = useStore(playback.state, (s) => s.skipTo);
  const endTurn = useStore(shown, (s) => s.touch?.endTurn ?? null);
  const idle = useStore(shown, ({ touch: t }) => !!t && t.play.size + t.fuse.size + t.engage.size + t.aim.size === 0);
  const mode = useStore(shown, (s) => s.session?.cfg.mode);
  const { top, bottom } = table;
  const active = bottom.active ? "bottom" : top.active ? "top" : "none";
  return (
    <div class="dial" data-active={active}>
      <PlayPoints seat={top} side="top" />
      <div class="dial-face">
        <svg class="dial-rim" viewBox="0 0 200 200" aria-hidden="true">
          <circle class="dial-ring" cx="100" cy="100" r="88" />
          <path class="dial-half" data-half="top" d="M12 100a88 88 0 0 1 176 0" />
          <path class="dial-half" data-half="bottom" d="M12 100a88 88 0 0 0 176 0" />
          <Beads seat={top} from={-1} />
          <Beads seat={bottom} from={1} />
        </svg>
        {mode === "watch" ? (
          <WatchButton />
        ) : mode === "replay" ? (
          <ReplayButton table={table} />
        ) : skipTo ? (
          <button key="skip" type="button" class="dial-button" data-skip onClick={() => playback.finish()}>
            <span class="dial-label">Skip</span>
            <small>to {skipTo}</small>
          </button>
        ) : (
          <button
            key="end"
            type="button"
            class="dial-button"
            data-idle={idle || undefined}
            disabled={!endTurn || !table.yourMove}
            onClick={() => playback.justCaughtUp || match.act(endTurn)}
          >
            <DialLabel table={table} />
          </button>
        )}
      </div>
      <PlayPoints seat={bottom} side="bottom" />
    </div>
  );
}

function DialLabel({ table }: { table: TableView }) {
  const { shown } = useApp();
  const since = useStore(shown, (s) => s.thinkingSince);
  const thinking = useThinking(since);
  if (table.phase === "terminal") return <span class="dial-label">Match over</span>;
  if (table.phase === "mulligan") return <span class="dial-label">Opening hand</span>;
  if (table.yourMove) {
    const who = table.bottom.active ? table.bottom : table.top;
    return (
      <>
        <span class="dial-label">End turn</span>
        <small>{who.name === "You" ? `Turn ${table.turn}` : `${who.name}, turn\u00a0${table.turn}`}</small>
      </>
    );
  }
  return (
    <>
      <span class="dial-label">{thinking ? "Thinking" : "Bot’s turn"}</span>
      <small>{thinking ?? `Turn ${table.turn}`}</small>
    </>
  );
}

/** Seconds spent on the current decision, once it is long enough to wonder about. */
function useThinking(since: number | null): string | null {
  const [, tick] = useState(0);
  useEffect(() => {
    if (since == null) return;
    const timer = setInterval(() => tick((n) => n + 1), 250);
    return () => clearInterval(timer);
  }, [since]);
  if (since == null) return null;
  const elapsed = performance.now() - since;
  if (elapsed < 600) return null;
  const plan = bestofThinkingProgress();
  const seconds = `${Math.max(1, Math.floor(elapsed / 1000))} s`;
  return plan ? `${seconds}, plan ${plan.plan} of ${plan.n}` : seconds;
}

function WatchButton() {
  const { match, shown } = useApp();
  const playing = useStore(shown, (s) => s.watchPlaying);
  const over = useStore(shown, (s) => s.snap?.phase === "terminal");
  const since = useStore(shown, (s) => s.thinkingSince);
  const thinking = useThinking(since);
  return (
    <button
      type="button"
      class="dial-button"
      disabled={over}
      onClick={() => match.playOrPause()}
    >
      <Icon name={playing ? "pause" : "play"} />
      <span class="dial-label">{over ? "Match over" : playing ? "Pause" : "Play"}</span>
      {thinking && <small>{thinking}</small>}
    </button>
  );
}

/** Ten beads on this player's half of the rim, filled left to right. */
function Beads({ seat, from }: { seat: SeatView; from: 1 | -1 }) {
  const boosted = seat.bonus?.active ?? false;
  const own = seat.pp - (boosted ? 1 : 0);
  return (
    <g class="beads">
      {Array.from({ length: BEADS }, (_, i) => {
        const angle = Math.PI * (1 - (i + 0.75) / (BEADS + 0.5));
        const state = i < own ? "full" : i < seat.ppMax ? "spent" : "locked";
        return (
          <circle
            key={i}
            class="bead"
            data-state={state}
            cx={100 + 88 * Math.cos(angle)}
            cy={100 + from * 88 * Math.sin(angle)}
            r={state === "locked" ? 2.5 : 7}
          />
        );
      })}
    </g>
  );
}

function PlayPoints({ seat, side }: { seat: SeatView; side: "top" | "bottom" }) {
  return (
    <div class="pp" data-side={side}>
      <span class="pp-value" aria-label={`${seat.name}: ${seat.pp} of ${seat.ppMax} play points`}>
        <b key={seat.pp}>{seat.pp}</b>
        <span>/{seat.ppMax}</span>
        <small>PP</small>
      </span>
      {seat.bonus && <Bonus seat={seat} />}
    </div>
  );
}

/** The second player's extra play point: one charge up to turn 5, one from turn 6. */
function Bonus({ seat }: { seat: SeatView }) {
  const { match, shown } = useApp();
  const action = useStore(shown, (s) => s.touch?.bonusPp ?? null);
  const bonus = seat.bonus!;
  return (
    <button
      type="button"
      class="bonus"
      data-on={bonus.active || undefined}
      disabled={!bonus.available}
      onClick={() => match.act(action)}
      aria-pressed={bonus.active}
    >
      <b>+1</b>
      <span class="bonus-charge" data-used={!bonus.early || undefined} data-now={(bonus.tier === "early" && bonus.early) || undefined}>
        1–5
      </span>
      <span class="bonus-charge" data-used={!bonus.late || undefined} data-now={(bonus.tier === "late" && bonus.late) || undefined}>
        6+
      </span>
    </button>
  );
}

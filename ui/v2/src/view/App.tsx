/** The screen: floor, table, and whatever is open on top of it. */
import type { ComponentChildren } from "preact";
import { useEffect } from "preact/hooks";
import { deckById } from "../app/decks.ts";
import { watchDelay } from "../app/match.ts";
import { backToMatch, openHistory } from "../app/replay.ts";
import { useStore } from "../lib/store.ts";
import { buildTable, type TableView } from "../model/table.ts";
import { AppContext, NOTHING_READ, useApp, type App as AppHandles, type Panel } from "./context.ts";
import { Corner } from "./Corner.tsx";
import { DeckPanel } from "./DeckViewer.tsx";
import { Dial } from "./Dial.tsx";
import { Floor } from "./Floor.tsx";
import { Hand } from "./Hand.tsx";
import { HistoryPanel } from "./History.tsx";
import { IconButton } from "./IconButton.tsx";
import { LogPanel } from "./LogPanel.tsx";
import { MatchupsPanel, openMatchups } from "./Matchups.tsx";
import { Defs, Piece } from "./Piece.tsx";
import { Choice, OpeningHand, PromptRibbon } from "./Prompts.tsx";
import { Aside, Log, Reader } from "./Reader.tsx";
import { Moves, Script } from "./Line.tsx";
import { ReplayTools, Timeline } from "./Replay.tsx";
import { Result } from "./Result.tsx";
import { backTo, BackToMatch, ReviewPanel } from "./Review.tsx";
import { Seat } from "./Seat.tsx";
import { SettingsPanel } from "./SettingsPanel.tsx";
import { Setup } from "./Setup.tsx";
import { TrainerScreen } from "./Trainer.tsx";
import { TurnTrainerScreen } from "./TurnTrainer.tsx";

export function App({ app }: { app: AppHandles }) {
  return (
    <AppContext.Provider value={app}>
      <Defs />
      <Screen />
    </AppContext.Provider>
  );
}

function Screen() {
  const { shown, settings, screen, trainer, turnTrainer } = useApp();
  const { session, snap, touch, aiming, handChosen, decks } = useStore(shown, (s) => s);
  const practising = useStore(trainer.state, (s) => s.drill !== null);
  const again = useStore(turnTrainer.state, (s) => s.open);
  const flipToActive = useStore(settings, (s) => s.flipToActive);
  const panel = useStore(screen, (s) => s.panel);
  const table =
    session && snap && touch && decks
      ? buildTable({ session, snap, touch, aiming, handChosen, decks, flipToActive })
      : null;
  return (
    <>
      {table ? <Table table={table} /> : again ? <TurnTrainerScreen /> : practising ? <TrainerScreen /> : <SetupScreen />}
      {panel === "log" && session && table && <LogPanel session={session} table={table} />}
      {panel === "settings" && <SettingsPanel />}
      {panel === "history" && <HistoryPanel />}
      {panel === "matchups" && <MatchupsPanel />}
      {panel === "deck" && <DeckPanel />}
      <ReviewPanel />
      <Aside />
      <Toast />
    </>
  );
}

function SetupScreen() {
  const { settings } = useApp();
  const { deckA, deckB } = useStore(settings, (s) => s);
  return (
    <div class="table table--setup">
      <Floor top={deckById(deckB)?.craft ?? "neutral"} bottom={deckById(deckA)?.craft ?? "neutral"} />
      <Menu />
      <Setup />
    </div>
  );
}

function Table({ table }: { table: TableView }) {
  const { shown, playback, review } = useApp();
  const { mode, oneTurnFrom } = shown.get().session!.cfg;
  const { top, bottom, prompt, dialog, mulligan, outcome } = table;
  const reviewing = useStore(review.state, (s) => s.open);
  const line = useStore(shown, (s) => s.replay?.line != null);
  // The last blow is seen to its end before the result covers it.
  const busy = useStore(playback.state, (s) => s.busy);
  return (
    <div
      class="table"
      data-phase={table.phase}
      data-hands={top.handHidden ? "closed" : "open"}
      data-replay={mode === "replay" ? (line ? "turn" : "match") : undefined}
      data-choosing={prompt ? "" : undefined}
      data-opening={mulligan ? "" : undefined}
    >
      <Floor top={top.craft} bottom={bottom.craft} />
      <div class="column column--left">
        <Menu log />
        <Reader table={table} />
        {line ? <Script /> : <Log />}
        <Corner seat={bottom} side="bottom" />
      </div>
      <div class="middle">
        <Hand seat={top} side="top" />
        <Seat seat={top} side="top" />
        <FieldRow side="top" seat={top.seat}>
          {top.field.map((p) => (
            <Piece key={p.uid} piece={p} />
          ))}
        </FieldRow>
        <div class="seam">{line ? <Moves /> : mode === "replay" && <Timeline />}</div>
        {prompt && <PromptRibbon prompt={prompt} side={top.active ? "top" : "bottom"} />}
        <FieldRow side="bottom" seat={bottom.seat}>
          {bottom.field.map((p) => (
            <Piece key={p.uid} piece={p} />
          ))}
        </FieldRow>
        <Seat seat={bottom} side="bottom" />
        <Hand seat={bottom} side="bottom" />
      </div>
      <div class="column column--right">
        <Corner seat={top} side="top" />
        <Dial table={table} />
        {mode === "watch" ? <WatchTools /> : mode === "replay" ? <ReplayTools /> : <Tools />}
      </div>
      {mulligan && <OpeningHand mulligan={mulligan} />}
      {dialog && <Choice dialog={dialog} />}
      {outcome && mode !== "replay" && oneTurnFrom == null && !reviewing && !busy && <Result outcome={outcome} />}
      <div class="stage" aria-hidden="true" />
    </div>
  );
}

/** Each player's row starts at that player's own left, as if seated across a table. */
function FieldRow({ side, seat, children }: { side: "top" | "bottom"; seat: string; children: ComponentChildren }) {
  return (
    <div class="field" data-side={side} data-field-of={seat}>
      {children}
    </div>
  );
}

function Menu({ log }: { log?: boolean }) {
  const app = useApp();
  const { screen, shown } = app;
  const replay = useStore(shown, (s) => s.replay != null && !s.behind);
  const open = (panel: Panel) => screen.set({ panel, ...NOTHING_READ });
  return (
    <nav class="menu">
      <IconButton icon="menu" label="Settings" onClick={() => open("settings")} />
      {log && <IconButton icon="log" label="Battle log" onClick={() => open("log")} />}
      <BackToMatch look="button--go" />
      {(replay || !log) && (
        <button type="button" class={`button ${replay ? "button--go" : ""}`} onClick={() => openHistory(app)}>
          Match history
        </button>
      )}
      {!log && (
        <button type="button" class="button menu-matchups" onClick={() => openMatchups(app)}>
          Matchups
        </button>
      )}
    </nav>
  );
}

function Tools() {
  const app = useApp();
  const { match, shown } = app;
  const { canUndo, canRedo, checkpoint, behind } = useStore(shown, (s) => s);
  return (
    <div class="tools">
      <div class="tools-row">
        <IconButton icon="undo" label="Undo" shown onClick={() => match.undo()} disabled={!canUndo} />
        <IconButton icon="redo" label="Redo" shown onClick={() => match.redo()} disabled={!canRedo} />
      </div>
      <div class="tools-row">
        <IconButton icon="flag" label="Mark" title="Mark this spot to come back to (F6)" shown onClick={() => match.setCheckpoint()} />
        {checkpoint && (
          <>
            <IconButton icon="back" label="Return" title="Return to the mark (F7)" shown onClick={() => match.restoreCheckpoint()} />
            <IconButton icon="dice" label="Reroll" title="Return to the mark with new luck (F8)" shown onClick={() => match.reroll()} />
          </>
        )}
        {behind && <IconButton class="tools-back" icon="history" label={backTo(behind)} onClick={() => backToMatch(app)} />}
      </div>
      <p class="tools-note">{checkpoint && markNote(checkpoint)}</p>
    </div>
  );
}

function markNote({ turn, rerolls }: { turn: number; rerolls: number }): string {
  const luck = rerolls === 0 ? "" : `, ${rerolls} ${rerolls === 1 ? "reroll" : "rerolls"}`;
  return `Mark on turn ${turn}${luck}`;
}

function WatchTools() {
  const { match, shown, settings } = useApp();
  const canUndo = useStore(shown, (s) => s.canUndo);
  const speed = useStore(settings, (s) => s.watchSpeed);
  const delay = watchDelay(speed);
  return (
    <div class="tools">
      <div class="tools-row">
        <IconButton icon="undo" label="Undo" shown onClick={() => match.undo()} disabled={!canUndo} />
        <IconButton icon="step" label="Step" shown onClick={() => match.stepWatch()} />
      </div>
      <label class="speed">
        <span>{delay === 0 ? "As fast as possible" : `${(delay / 1000).toFixed(delay >= 1000 ? 1 : 2)} s per move`}</span>
        <input
          type="range"
          min="1"
          max="20"
          value={speed}
          aria-label="Speed"
          onInput={(e) => settings.change({ watchSpeed: Number(e.currentTarget.value) })}
        />
      </label>
    </div>
  );
}

function Toast() {
  const { screen } = useApp();
  const message = useStore(screen, (s) => s.toast);
  useEffect(() => {
    if (!message) return;
    const timer = setTimeout(() => screen.set({ toast: "" }), 2600);
    return () => clearTimeout(timer);
  }, [message]);
  return (
    <div class="toast" role="status" data-shown={message ? "" : undefined}>
      {message}
    </div>
  );
}

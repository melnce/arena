/** The screen: floor, table, and whatever is open on top of it. */
import type { ComponentChildren } from "preact";
import { useEffect } from "preact/hooks";
import { deckById } from "../app/decks.ts";
import { watchDelay } from "../app/match.ts";
import { backToReview } from "../app/replay.ts";
import { useStore } from "../lib/store.ts";
import { buildTable, type TableView } from "../model/table.ts";
import { AppContext, NOTHING_READ, useApp, type App as AppHandles, type Panel } from "./context.ts";
import { Corner } from "./Corner.tsx";
import { Dial } from "./Dial.tsx";
import { Floor } from "./Floor.tsx";
import { Icon, type IconName } from "./glyphs.tsx";
import { Hand } from "./Hand.tsx";
import { LogPanel } from "./LogPanel.tsx";
import { Defs, Piece } from "./Piece.tsx";
import { Choice, OpeningHand, PromptRibbon } from "./Prompts.tsx";
import { Feed, Reader } from "./Reader.tsx";
import { Result, ReviewPanel } from "./Result.tsx";
import { Seat } from "./Seat.tsx";
import { SettingsPanel } from "./SettingsPanel.tsx";
import { Setup } from "./Setup.tsx";

export function App({ app }: { app: AppHandles }) {
  return (
    <AppContext.Provider value={app}>
      <Defs />
      <Screen />
    </AppContext.Provider>
  );
}

function Screen() {
  const { match, settings, screen } = useApp();
  const { session, snap, touch, aiming, decks } = useStore(match.state, (s) => s);
  const flipToActive = useStore(settings, (s) => s.flipToActive);
  const panel = useStore(screen, (s) => s.panel);
  const table =
    session && snap && touch && decks
      ? buildTable({ session, snap, touch, aiming, decks, flipToActive })
      : null;
  return (
    <>
      {table ? <Table table={table} /> : <SetupScreen />}
      {panel === "log" && session && table && <LogPanel session={session} table={table} />}
      {panel === "settings" && <SettingsPanel />}
      {panel === "log" && <Reader table={table} />}
      <ReviewPanel />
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
  const { match, review } = useApp();
  const session = match.session!;
  const { top, bottom, prompt, dialog, mulligan, outcome } = table;
  const reviewing = useStore(review.state, (s) => s.open);
  return (
    <div
      class="table"
      data-phase={table.phase}
      data-hands={top.handHidden ? "closed" : "open"}
      data-choosing={prompt ? "" : undefined}
      data-opening={mulligan ? "" : undefined}
    >
      <Floor top={top.craft} bottom={bottom.craft} />
      <div class="column column--left">
        <Menu log />
        <Reader table={table} />
        <Feed />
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
        <div class="seam" />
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
        {session.cfg.mode === "watch" ? <WatchTools /> : <Tools />}
      </div>
      {mulligan && <OpeningHand mulligan={mulligan} />}
      {dialog && <Choice dialog={dialog} />}
      {outcome && !reviewing && <Result outcome={outcome} />}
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
  const { match, screen } = app;
  const replaying = useStore(match.state, (s) => s.replaying);
  const open = (panel: Panel) => screen.set({ panel, ...NOTHING_READ });
  return (
    <nav class="menu">
      <IconButton icon="menu" label="Settings" onClick={() => open("settings")} />
      {log && <IconButton icon="log" label="Battle log" onClick={() => open("log")} />}
      {replaying && (
        <button type="button" class="button button--go" onClick={() => backToReview(app)}>
          Back to review
        </button>
      )}
    </nav>
  );
}

function Tools() {
  const { match } = useApp();
  const { canUndo, canRedo, checkpoint } = useStore(match.state, (s) => s);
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
  const { match, settings } = useApp();
  const canUndo = useStore(match.state, (s) => s.canUndo);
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

type IconButtonProps = {
  icon: IconName;
  label: string;
  title?: string;
  /** Show the label under the icon. */
  shown?: boolean;
  disabled?: boolean;
  onClick(): void;
};

function IconButton({ icon, label, title, shown, disabled, onClick }: IconButtonProps) {
  return (
    <button type="button" class="icon-button" aria-label={label} title={title ?? label} disabled={disabled} onClick={onClick}>
      <Icon name={icon} />
      {shown && <small>{label}</small>}
    </button>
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

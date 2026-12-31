/** Everything that asks the player for a decision: ribbon, choice dialog, opening hand. */
import { useEffect, useMemo } from "preact/hooks";
import { hasGuide } from "../app/guides.ts";
import { useStore } from "../lib/store.ts";
import { archetypeOf } from "../model/matchups.ts";
import type { ChoiceDialog, Prompt } from "../model/prompts.ts";
import type { Swap } from "../model/review.ts";
import type { TableView } from "../model/table.ts";
import { CardImage } from "./art.tsx";
import { useApp } from "./context.ts";
import { lookAtSide } from "./DeckViewer.tsx";
import { CardFace } from "./Hand.tsx";
import { BotsWord, chosenText, FourCards, useWord } from "./Opening.tsx";

export function PromptRibbon({ prompt, side }: { prompt: Prompt; side: "top" | "bottom" }) {
  const { match, shown } = useApp();
  return (
    <div class="ribbon" role="status" data-place={prompt.place} data-side={side}>
      <span class="ribbon-text">{prompt.text}</span>
      {prompt.confirm && (
        <button type="button" class="button button--go" onClick={() => match.act(shown.get().touch?.confirm)}>
          {prompt.confirm}
        </button>
      )}
      {prompt.undo && (
        <button type="button" class="button" onClick={() => match.undo()}>
          Undo
        </button>
      )}
      {prompt.cancel && (
        <button type="button" class="button" onClick={() => match.aim(null)}>
          Cancel
        </button>
      )}
    </div>
  );
}

export function Choice({ dialog }: { dialog: ChoiceDialog }) {
  const { match, shown } = useApp();
  const cards = dialog.options.every((o) => "card" in o);
  return (
    <div class="dialog" data-choice={cards ? "cards" : "effects"} role="dialog" aria-label={dialog.title}>
      <div class="dialog-body">
        <h2>{dialog.title}</h2>
        <div class={cards ? "choice-cards" : "choice-list"}>
          {dialog.options.map((o) =>
            "card" in o ? (
              <button key={o.key} type="button" class="choice-card" data-read={o.card} onClick={() => match.act(o.action)}>
                <CardImage card={o.card} />
              </button>
            ) : (
              <button key={o.key} type="button" class="choice-option" onClick={() => match.act(o.action)}>
                {o.text}
              </button>
            ),
          )}
        </div>
        <div class="dialog-actions">
          {dialog.confirm && (
            <button type="button" class="button button--go" onClick={() => match.act(shown.get().touch?.confirm)}>
              {dialog.confirm}
            </button>
          )}
          <button type="button" class="button" onClick={() => match.undo()}>
            Undo
          </button>
        </div>
      </div>
    </div>
  );
}

export function OpeningHand({ mulligan }: { mulligan: NonNullable<TableView["mulligan"]> }) {
  const app = useApp();
  const { match, shown, settings, adviser } = app;
  const { session, decks } = useStore(shown, (s) => s);
  const canUndo = useStore(shown, (s) => s.canUndo && !s.behind);
  const { seat, hand, goesFirst, name } = mulligan;
  const dealt = useMemo(() => ({ ...session!.cfg, seat }), [session, seat]);
  const swap = hand.map((card) => card.marked) as Swap;
  const word = useWord(
    dealt,
    hand.map(({ card }) => card),
    swap,
  );
  // Another hand is on the table, or this one is chosen.
  useEffect(() => () => adviser.close(), [dealt]);
  return (
    <div class="dialog dialog--hand" role="dialog" aria-label="Opening hand">
      <div class="dialog-body">
        <h2>{name === "You" ? `You go ${goesFirst ? "first" : "second"}` : `${name} goes ${goesFirst ? "first" : "second"}`}</h2>
        <BotsWord word={word} />
        <FourCards
          cards={hand.map((card) => ({ key: card.uid, picture: <CardFace card={card} />, read: { "data-ref": card.ref } }))}
          swap={swap}
          marked={word && word.marked}
          onToggle={(i) => match.toggleSwap(i)}
        />
        <div class="dialog-actions">
          <button type="button" class="button button--go button--large" onClick={() => match.confirmMulligan()}>
            {chosenText(swap)}
          </button>
          <button
            type="button"
            class="button"
            title="What it would send back, and what your choice costs"
            disabled={word !== null && !word.failed}
            onClick={() => void adviser.ask(dealt)}
          >
            Ask the bot
          </button>
          {decks && hasGuide(archetypeOf(decks[seat].name)) && (
            <button
              type="button"
              class="button"
              title="What to keep with this deck, against that one"
              onClick={() => {
                settings.change({ deckView: "guide" });
                lookAtSide(app, seat);
              }}
            >
              Guide
            </button>
          )}
          {canUndo && (
            <button type="button" class="button" onClick={() => match.undo()}>
              Undo
            </button>
          )}
        </div>
      </div>
    </div>
  );
}

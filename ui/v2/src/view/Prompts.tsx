/** Everything that asks the player for a decision: ribbon, choice dialog, opening hand. */
import { hasGuide } from "../app/guides.ts";
import { useStore } from "../lib/store.ts";
import { archetypeOf } from "../model/matchups.ts";
import type { ChoiceDialog, Prompt } from "../model/prompts.ts";
import type { TableView } from "../model/table.ts";
import { CardImage } from "./art.tsx";
import { useApp } from "./context.ts";
import { lookAtSide } from "./DeckViewer.tsx";
import { Icon } from "./glyphs.tsx";
import { CardFace } from "./Hand.tsx";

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
  const { match, shown, settings } = app;
  const canUndo = useStore(shown, (s) => s.canUndo && !s.behind);
  const decks = useStore(shown, (s) => s.decks);
  const { seat, hand, swaps, goesFirst, name } = mulligan;
  return (
    <div class="dialog dialog--hand" role="dialog" aria-label="Opening hand">
      <div class="dialog-body">
        <h2>{name === "You" ? `You go ${goesFirst ? "first" : "second"}` : `${name} goes ${goesFirst ? "first" : "second"}`}</h2>
        <p>Tap the cards you want to send back.</p>
        <div class="opening-cards">
          {hand.map((card, i) => (
            <button
              key={card.uid}
              type="button"
              class="opening-card"
              data-ref={card.ref}
              aria-pressed={card.marked}
              onClick={() => match.toggleSwap(i)}
            >
              <CardFace card={card} />
              {card.marked && (
                <span class="opening-swap">
                  <Icon name="swap" /> Send back
                </span>
              )}
            </button>
          ))}
        </div>
        <div class="dialog-actions">
          <button type="button" class="button button--go button--large" onClick={() => match.confirmMulligan()}>
            {swaps === 0 ? "Keep this hand" : `Send back ${swaps} ${swaps === 1 ? "card" : "cards"}`}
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

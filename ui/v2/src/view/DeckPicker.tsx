/** Pick a deck: every list with its craft's colour and its strongest card. */
import { useEffect, useRef, useState } from "preact/hooks";
import { allDecks, deckAsText, deckById, importDeck, type Deck } from "../app/decks.ts";
import { copyText } from "../lib/clipboard.ts";
import { Banner } from "./art.tsx";
import { useApp } from "./context.ts";
import { DeckViewer } from "./DeckViewer.tsx";
import { CraftGlyph, Icon } from "./glyphs.tsx";

type Props = { title: string; value: string; onPick(id: string): void; onClose(): void };

export function DeckPicker({ title, value, onPick, onClose }: Props) {
  const app = useApp();
  const file = useRef<HTMLInputElement>(null);
  const [looking, setLooking] = useState<Deck | null>(null);
  const back = looking ? () => setLooking(null) : onClose;
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => e.key === "Escape" && back();
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [back]);
  const bring = async (picked: File | undefined) => {
    if (!picked) return;
    try {
      onPick(importDeck(picked.name, await picked.text()).id);
    } catch (err) {
      app.toast(`That file is not a deck list: ${err instanceof Error ? err.message : String(err)}`);
    }
  };
  const copy = async () => {
    const deck = deckById(value);
    if (!deck) return;
    app.toast((await copyText(deckAsText(deck.cards))) ? `Copied ${deck.name}` : "The browser did not allow copying.");
  };
  return (
    <div class="dialog" role="dialog" aria-label={title} onClick={(e) => e.target === e.currentTarget && onClose()}>
      <div class="dialog-body dialog-body--wide">
        <h2>{title}</h2>
        <div class="deck-grid">
          {allDecks().map((deck) => (
            <div key={deck.id} class="deck-choice">
              <button
                type="button"
                class="deck-tile"
                data-craft={deck.craft}
                data-deck={deck.id}
                aria-pressed={deck.id === value}
                onClick={() => onPick(deck.id)}
              >
                {deck.ace && <Banner card={deck.ace} />}
                <CraftGlyph craft={deck.craft} />
                <span>{deck.name}</span>
              </button>
              <button type="button" class="deck-look" aria-label={`${deck.name}: see the cards`} title="See the cards" onClick={() => setLooking(deck)}>
                <Icon name="deck" />
              </button>
            </div>
          ))}
        </div>
        <div class="dialog-actions">
          <button type="button" class="button" onClick={() => file.current?.click()}>
            Import a deck file
          </button>
          <button type="button" class="button" disabled={!value} onClick={() => void copy()}>
            Copy this list
          </button>
          <button type="button" class="button" onClick={onClose}>
            Close
          </button>
          <input
            ref={file}
            type="file"
            accept="application/json,.json"
            hidden
            onChange={(e) => void bring(e.currentTarget.files?.[0])}
          />
        </div>
      </div>
      {looking && <DeckViewer deck={looking} onClose={back} onChoose={() => onPick(looking.id)} />}
    </div>
  );
}

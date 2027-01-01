/** Before a match: the same table, with both seats waiting for a deck. */
import { useLayoutEffect, useState } from "preact/hooks";
import { allDecks, deckById, type Deck } from "../app/decks.ts";
import { botLevels } from "../app/settings.ts";
import { practise } from "../app/trainer.ts";
import { practiseTurns } from "../app/turn-trainer.ts";
import { updateWhileIdle } from "../app/update.ts";
import { useStore } from "../lib/store.ts";
import type { First, Mode, PlayerId } from "../../../src/types.ts";
import { Portrait } from "./art.tsx";
import { useApp } from "./context.ts";
import { DeckPicker } from "./DeckPicker.tsx";
import { lookAtDeck } from "./DeckViewer.tsx";
import { CraftGlyph, Icon } from "./glyphs.tsx";

const MODES: Array<[Mode, string]> = [
  ["vs-bot", "Play the bot"],
  ["hotseat", "Play both sides"],
  ["watch", "Watch two bots"],
];

const SEATS: Record<Mode, Record<PlayerId, string>> = {
  "vs-bot": { a: "You", b: "Bot" },
  hotseat: { a: "Blue", b: "Red" },
  watch: { a: "Bot A", b: "Bot B" },
};

export function Setup() {
  const app = useApp();
  const { match, screen, settings, toast } = app;
  const s = useStore(settings, (v) => v);
  const panel = useStore(screen, (v) => v.panel);
  const [picking, setPicking] = useState<PlayerId | null>(null);
  const [seed, setSeed] = useState("");
  // Nothing here would be lost. An imported deck would: only this page has it.
  const idle = !panel && !picking && !seed && !allDecks().some((deck) => deck.imported);
  // Not one frame later, or it could still go for the new version when something has just been opened.
  useLayoutEffect(() => (idle ? updateWhileIdle() : undefined), [idle]);
  const names = SEATS[s.mode];
  const start = () => {
    try {
      match.startFromSettings(seed.trim() ? BigInt(seed.trim()) : null);
    } catch (err) {
      toast(err instanceof SyntaxError ? "The seed must be a whole number." : String(err instanceof Error ? err.message : err));
    }
  };
  const seat = (player: PlayerId) => (
    <SetupSeat
      player={player}
      name={names[player]}
      deck={deckById(player === "a" ? s.deckA : s.deckB)}
      onPick={() => setPicking(player)}
      onLook={(deck) => {
        const other = player === "a" ? "b" : "a";
        lookAtDeck(app, deck, deckById(other === "a" ? s.deckA : s.deckB), s.first !== other);
      }}
      bot={s.mode === "watch" ? (player === "a" ? s.watchA : s.watchB) : s.mode === "vs-bot" && player === "b" ? s.bot : null}
      onBot={(value) =>
        settings.change(s.mode === "watch" ? (player === "a" ? { watchA: value } : { watchB: value }) : { bot: value })
      }
    />
  );
  return (
    <main class="setup">
      <div class="segmented" role="radiogroup" aria-label="Mode">
        {MODES.map(([mode, label]) => (
          <button key={mode} type="button" role="radio" aria-checked={s.mode === mode} onClick={() => settings.change({ mode })}>
            {label}
          </button>
        ))}
      </div>
      {seat("b")}
      <div class="setup-middle">
        <div class="setup-first">
          <span>First turn</span>
          <div class="segmented segmented--small" role="radiogroup" aria-label="First turn">
            {(["coin", "a", "b"] as First[]).map((first) => (
              <button key={first} type="button" role="radio" aria-checked={s.first === first} onClick={() => settings.change({ first })}>
                {first === "coin" ? "Coin" : names[first]}
              </button>
            ))}
          </div>
        </div>
        <div class="setup-go">
          <button type="button" class="setup-start" onClick={start}>
            Start match
          </button>
          <div class="setup-train">
            <button type="button" class="button" onClick={() => practise(app)}>
              Practise mulligans
            </button>
            <button type="button" class="button" onClick={() => practiseTurns(app)}>
              Practise turns
            </button>
          </div>
        </div>
        <label class="setup-seed">
          <span>Seed</span>
          <input
            type="text"
            inputMode="numeric"
            placeholder="random"
            value={seed}
            onInput={(e) => setSeed(e.currentTarget.value)}
          />
        </label>
      </div>
      {seat("a")}
      {picking && (
        <DeckPicker
          title={`${names[picking]}: choose a deck`}
          value={picking === "a" ? s.deckA : s.deckB}
          onPick={(id) => {
            settings.change(picking === "a" ? { deckA: id } : { deckB: id, anyFoe: false });
            setPicking(null);
          }}
          onClose={() => setPicking(null)}
        />
      )}
    </main>
  );
}

type SeatProps = {
  player: PlayerId;
  name: string;
  deck: Deck | undefined;
  onPick(): void;
  onLook(deck: Deck): void;
  bot: string | null;
  onBot(value: string): void;
};

function SetupSeat({ player, name, deck, onPick, onLook, bot, onBot }: SeatProps) {
  const custom = useStore(useApp().settings, (v) => v.customSpec);
  const levels = botLevels(custom);
  return (
    <section class="setup-seat" data-craft={deck?.craft ?? "neutral"} data-seat={player}>
      <button type="button" class="setup-portrait" onClick={onPick} aria-label={`${name}: choose a deck`}>
        <CraftGlyph craft={deck?.craft ?? "neutral"} />
        {deck?.ace && <Portrait card={deck.ace} />}
      </button>
      <div class="setup-choice">
        <div class="setup-title">
          <span class="setup-name">{name}</span>
          <button type="button" class="setup-deck" onClick={onPick}>
            {deck?.name ?? "Choose a deck"}
          </button>
          {deck && (
            <button type="button" class="button setup-cards" aria-label={`${name}: see the cards`} onClick={() => onLook(deck)}>
              <Icon name="deck" /> Cards
            </button>
          )}
        </div>
        {bot != null && (
          <label class="setup-bot">
            <select value={bot} onChange={(e) => onBot(e.currentTarget.value)} aria-label={`${name}: strength`}>
              {levels.map((l) => (
                <option key={l.value} value={l.value}>
                  {l.label}
                </option>
              ))}
            </select>
            <small>{levels.find((l) => l.value === bot)?.hint}</small>
          </label>
        )}
      </div>
    </section>
  );
}

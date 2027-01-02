/** Settings, grouped by when you need them. */
import type { ComponentChildren } from "preact";
import { useEffect, useRef, useState } from "preact/hooks";
import { bundleInfo, version } from "../../../pkg/arena_wasm.js";
import { initBenchUi } from "../../../src/bench.ts";
import {
  autoBotCores,
  botWorkerState,
  prewarmBotWorker,
  terminateBotWorker,
} from "../../../src/bot-client.ts";
import {
  captureQueueStats,
  clearCaptureKey,
  exportAllCapturesDownload,
  flushCaptures,
  refreshQueueStats,
  saveCaptureKey,
  setUploadsEnabled,
  uploadsEnabled,
} from "../../../src/captures.ts";
import { playTurnPing } from "../../../src/sound.ts";
import {
  deletePosition,
  downloadPosition,
  importPosition,
  positions,
  renamePosition,
  savePosition,
} from "../app/positions.ts";
import { botLevels, type Animations, type Settings } from "../app/settings.ts";
import { checkBotSpec } from "../app/custom-bot.ts";
import { copyText } from "../lib/clipboard.ts";
import { useStore } from "../lib/store.ts";
import { readKey } from "../lib/storage.ts";
import { useApp } from "./context.ts";
import { Sheet } from "./Sheet.tsx";

export function SettingsPanel() {
  const { shown, screen } = useApp();
  const inMatch = useStore(shown, (s) => s.session != null);
  return (
    <Sheet title="Settings">
      {inMatch && <ThisMatch />}
      <Group title="Bot">
        <BotChoice />
      </Group>
      <Group title="Table">
        <Toggle name="hideBotHand" label="Hide the bot’s hand" note="Applies from the next match." />
        <Toggle name="flipToActive" label="Turn the table to the active player" note="When you play both sides." />
        <Speed />
        <Toggle name="damageNumbers" label="Show damage and healing numbers" />
        <Toggle name="spotlight" label="Show the card the bot just played" />
        <Toggle name="turnPing" label="Chime when your turn starts" onOn={playTurnPing} />
      </Group>
      <Positions onLoad={() => screen.set({ panel: null })} />
      <Engine />
      <GameRecord />
      <About />
    </Sheet>
  );
}

function Group({ title, children }: { title: string; children: ComponentChildren }) {
  return (
    <section class="group">
      <h3>{title}</h3>
      {children}
    </section>
  );
}

type Flag = { [K in keyof Settings]: Settings[K] extends boolean ? K : never }[keyof Settings];

function Toggle({ name, label, note, onOn }: { name: Flag; label: string; note?: string; onOn?(): void }) {
  const { settings } = useApp();
  const on = useStore(settings, (s) => s[name]);
  return (
    <label class="toggle">
      <input
        type="checkbox"
        checked={on}
        onChange={(e) => {
          settings.change({ [name]: e.currentTarget.checked });
          if (e.currentTarget.checked) onOn?.();
        }}
      />
      <span>
        {label}
        {note && <small>{note}</small>}
      </span>
    </label>
  );
}

const SPEEDS: Array<[Animations, string]> = [
  ["slow", "Slow"],
  ["normal", "Normal"],
  ["fast", "Fast"],
  ["off", "Off"],
];

function Speed() {
  const { settings } = useApp();
  const speed = useStore(settings, (s) => s.animations);
  return (
    <label class="field-row">
      <span>Animations</span>
      <select value={speed} onChange={(e) => settings.change({ animations: e.currentTarget.value as Animations })}>
        {SPEEDS.map(([value, label]) => (
          <option key={value} value={value}>
            {label}
          </option>
        ))}
      </select>
    </label>
  );
}

function ThisMatch() {
  const { match, shown, screen, toast } = useApp();
  const session = useStore(shown, (s) => s.session);
  if (!session) return null;
  const seed = session.cfg.seed.toString();
  return (
    <Group title="This match">
      <p class="field-row">
        <span>
          Seed <code>{seed}</code>
        </span>
        <button
          type="button"
          class="button"
          onClick={() => void copyText(seed).then((copied) => toast(copied ? "Seed copied" : seed))}
        >
          Copy
        </button>
      </p>
      <button
        type="button"
        class="button"
        onClick={() => {
          screen.set({ panel: null });
          match.leave();
        }}
      >
        Leave this match
      </button>
    </Group>
  );
}

function BotChoice() {
  const { match, shown, settings } = useApp();
  const { bot, customSpec } = useStore(settings, (s) => s);
  useStore(shown, (s) => s.revision);
  const session = match.session;
  const [draft, setDraft] = useState<string | null>(null);
  const [problem, setProblem] = useState("");
  const levels = botLevels(customSpec);
  const playing = session?.cfg.mode === "vs-bot" ? session.cfg.policyB : null;
  const save = () => {
    const spec = (draft ?? "").trim();
    const error = checkBotSpec(spec);
    setProblem(error ?? "");
    if (error) return;
    settings.change({ customSpec: spec, bot: spec });
    setDraft(null);
  };
  return (
    <>
      <select value={bot} aria-label="Bot strength" onChange={(e) => settings.change({ bot: e.currentTarget.value })}>
        {levels.map((l) => (
          <option key={l.value} value={l.value}>
            {l.label}
          </option>
        ))}
      </select>
      <p class="note">
        {levels.find((l) => l.value === bot)?.hint}
        {playing != null && playing !== bot && " Applies from the next match."}
      </p>
      {match.server.serves(bot) && (
        <p class="note">
          Your PC’s bot server is running and plays its own bot instead: <code>{match.server.specFor(bot)}</code>
        </p>
      )}
      {draft == null ? (
        <button type="button" class="button" onClick={() => setDraft(customSpec || "h0:nodes=")}>
          Write your own bot spec
        </button>
      ) : (
        <div class="custom-spec">
          <input type="text" value={draft} spellcheck={false} onInput={(e) => setDraft(e.currentTarget.value)} aria-label="Bot spec" />
          <button type="button" class="button button--go" onClick={save}>
            Use it
          </button>
          <button type="button" class="button" onClick={() => setDraft(null)}>
            Cancel
          </button>
          {problem && <p class="note note--bad">{problem}</p>}
        </div>
      )}
    </>
  );
}

function Positions({ onLoad }: { onLoad(): void }) {
  const { match, shown, toast } = useApp();
  const list = useStore(positions, (s) => s.list);
  const session = useStore(shown, (s) => s.session);
  const file = useRef<HTMLInputElement>(null);
  const load = (run: () => string | null) => {
    try {
      const warning = run();
      if (warning) toast(warning);
      onLoad();
    } catch (err) {
      toast(`Could not open that position: ${err instanceof Error ? err.message : String(err)}`);
    }
  };
  return (
    <Group title="Saved positions">
      <div class="field-row">
        <button
          type="button"
          class="button"
          disabled={!session}
          onClick={() => {
            const name = prompt("Name this position", `Position ${list.length + 1}`);
            if (name && session) savePosition(session, name);
          }}
        >
          Save this position
        </button>
        <button type="button" class="button" onClick={() => file.current?.click()}>
          Open a file
        </button>
        <input
          ref={file}
          type="file"
          accept="application/json,.json"
          hidden
          onChange={async (e) => {
            const picked = e.currentTarget.files?.[0];
            if (!picked) return;
            const text = await picked.text();
            load(() => match.load(importPosition(picked.name, text)));
          }}
        />
      </div>
      <ul class="positions">
        {list.map(({ id, log }) => (
          <li key={id}>
            <button type="button" class="position-name" onClick={() => load(() => match.load(log))}>
              {log.name || "Position"}
              <small>
                Turn {log.turn ?? "?"}
                {log.savedAt && `, ${new Date(log.savedAt).toLocaleDateString()}`}
              </small>
            </button>
            <button type="button" class="button" onClick={() => {
              const name = prompt("Rename this position", log.name);
              if (name) renamePosition(id, name);
            }}>
              Rename
            </button>
            <button type="button" class="button" onClick={() => downloadPosition(log)}>
              Save file
            </button>
            <button type="button" class="button" onClick={() => deletePosition(id)}>
              Delete
            </button>
          </li>
        ))}
      </ul>
    </Group>
  );
}

function Engine() {
  const { match, shown, settings } = useApp();
  const cores = useStore(settings, (s) => s.botCores);
  useStore(shown, (s) => s.revision);
  const bench = useRef<HTMLDivElement>(null);
  const { health, gameError } = match.server;
  const worker = botWorkerState().error;
  useEffect(() => {
    if (bench.current) initBenchUi();
  }, []);
  return (
    <Group title="Bot engine">
      <Toggle name="localServer" label="Use the bot server on this PC when it runs" />
      <p class="note">
        {gameError
          ? `The server failed (${gameError}); the browser plays this match.`
          : health
            ? `Server found: ${health.cpus ?? "?"} processors.`
            : "No server found; the bot runs in this browser."}
        {worker && ` Browser bot problem: ${worker}`}
      </p>
      <label class="field-row">
        <span>Processor cores for the bot</span>
        <select
          value={cores}
          onChange={(e) => {
            settings.change({ botCores: e.currentTarget.value });
            terminateBotWorker();
            if (match.session?.cfg.mode === "vs-bot") prewarmBotWorker();
          }}
        >
          {["auto", "1", "2", "4", "6", "8"].map((n) => (
            <option key={n} value={n}>
              {n === "auto" ? `Automatic (${autoBotCores()})` : n}
            </option>
          ))}
        </select>
      </label>
      <details>
        <summary>Speed test</summary>
        <p class="note">Ten fixed positions, once on one core and once on your setting. A match in progress is not touched.</p>
        <div class="field-row" ref={bench}>
          <button type="button" class="button" id="benchRunBtn">
            Run
          </button>
          <button type="button" class="button" id="benchStopBtn">
            Stop
          </button>
          <button type="button" class="button" id="benchCopyBtn">
            Copy results
          </button>
        </div>
        <pre id="benchOutput" />
      </details>
    </Group>
  );
}

function GameRecord() {
  const { toast } = useApp();
  const [on, setOn] = useState(uploadsEnabled());
  const [hasKey, setHasKey] = useState(() => !!readKey("svwb.captureKey"));
  const [stats, setStats] = useState(captureQueueStats());
  const key = useRef<HTMLInputElement>(null);
  const refresh = () => void refreshQueueStats().then(setStats);
  useEffect(refresh, []);
  const status = !hasKey
    ? "Off: this device has no upload key."
    : !on
      ? `Off. ${stats.waiting} waiting.`
      : `On. ${stats.waiting} waiting, ${stats.uploaded} uploaded.${stats.lastError ? ` Last problem: ${stats.lastError}.` : ""}`;
  return (
    <Group title="Game record">
      <Toggle
        name="autoReview"
        label="Review every match when it is over"
        note="Also finds out how often a deal you lost can be won. Runs in the background: during the next match it uses half of the processor and pauses while the bot thinks."
      />
      <label class="toggle">
        <input
          type="checkbox"
          checked={on}
          onChange={(e) => {
            setUploadsEnabled(e.currentTarget.checked);
            setOn(e.currentTarget.checked);
          }}
        />
        <span>
          Upload my games against the bot
          <small>{status}</small>
        </span>
      </label>
      <div class="field-row">
        <input ref={key} type="password" autocomplete="off" placeholder={hasKey ? "Replace the upload key" : "Upload key"} aria-label="Upload key" />
        <button
          type="button"
          class="button"
          onClick={() => {
            const value = key.current?.value.trim();
            if (!value || !key.current) return;
            saveCaptureKey(value);
            key.current.value = "";
            setHasKey(true);
            toast("Upload key saved");
          }}
        >
          Save
        </button>
        {hasKey && (
          <button type="button" class="button" onClick={() => { clearCaptureKey(); setHasKey(false); }}>
            Forget
          </button>
        )}
      </div>
      <div class="field-row">
        <button type="button" class="button" onClick={() => void flushCaptures().then(refresh)}>
          Upload now
        </button>
        <button type="button" class="button" onClick={() => void exportAllCapturesDownload()}>
          Save all games as a file
        </button>
      </div>
    </Group>
  );
}

function About() {
  const { cards } = JSON.parse(bundleInfo()) as { cards: number };
  return (
    <Group title="About">
      <p class="note">
        Engine {version()}, {cards} cards.
      </p>
      <a class="button" href={`${import.meta.env.BASE_URL}old/`}>
        Open the old arena
      </a>
    </Group>
  );
}

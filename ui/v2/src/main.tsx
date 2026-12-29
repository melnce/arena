/** Boot: engine, cards and decks, then the screen. */
import { render } from "preact";
import { initCaptures } from "../../src/captures.ts";
import { loadCatalog } from "../../src/catalog.ts";
import { loadEngine } from "../../src/engine.ts";
import { readShareParams } from "../../src/share.ts";
import { installAudioUnlock } from "../../src/sound.ts";
import { allDecks, deckById, ensureDeck, loadDecks } from "./app/decks.ts";
import { exposeDebug } from "./app/debug.ts";
import { History } from "./app/history.ts";
import { Match } from "./app/match.ts";
import { Playback } from "./app/playback.ts";
import { openPastMatch, showLine } from "./app/replay.ts";
import { Review } from "./app/review.ts";
import { createSettings, type SettingsStore } from "./app/settings.ts";
import { tellOfUpdate } from "./app/update.ts";
import { bindHotkeys } from "./input/hotkeys.ts";
import { bindPointer } from "./input/pointer.ts";
import { keepScreenOn } from "./lib/screen-on.ts";
import { App } from "./view/App.tsx";
import { createScreen, type App as AppHandles } from "./view/context.ts";
import { Stage } from "./view/stage.tsx";
import "./styles/index.css";

async function boot(root: HTMLElement): Promise<void> {
  initCaptures();
  installAudioUnlock();
  keepScreenOn();
  await loadEngine();
  await loadCatalog();
  await loadDecks();
  const share = readShareParams();
  if (share.deckA) await ensureDeck(share.deckA);
  if (share.deckB) await ensureDeck(share.deckB);

  const settings = createSettings();
  chooseDecks(settings);
  const screen = createScreen();
  const match = new Match(settings);
  const review = new Review();
  const stage = new Stage(root, settings);
  const playback = new Playback(match, settings, stage);
  const app: AppHandles = {
    match,
    shown: playback.shown,
    playback,
    stage,
    settings,
    review,
    history: new History(),
    screen,
    toast: (message) => screen.set({ toast: message }),
  };
  match.onError = app.toast;
  clearReviewOnNewMatch(app);
  keepAddress(app);
  stopForReader(app);
  bindPointer(root, app);
  bindHotkeys(app);
  exposeDebug(app);
  window.addEventListener("arena-bot-backend", () => match.announce());
  settings.subscribe(() => void probeWhenAskedFor(app));
  void match.server.probe();
  root.replaceChildren(); // the loading note
  render(<App app={app} />, root);
  tellOfUpdate(app.toast);
  openSharedMatch(app);
  void openLinkedMatch(app).catch((err) => app.toast(String(err)));
}

/** Decks from a shared link, else the last ones used, else the first two offered. */
function chooseDecks(settings: SettingsStore): void {
  const share = readShareParams();
  const { deckA, deckB } = settings.get();
  const [first, second] = allDecks();
  settings.set({
    deckA: [share.deckA, deckA].find((id) => id && deckById(id)) ?? first?.id ?? "",
    deckB: [share.deckB, deckB].find((id) => id && deckById(id)) ?? second?.id ?? first?.id ?? "",
    ...(share.mode ? { mode: share.mode } : {}),
  });
}

/** A link that names a seed and both decks opens that match. */
function openSharedMatch({ match, toast }: AppHandles): void {
  const share = readShareParams();
  if (!share.seed || !share.deckA || !share.deckB) return;
  try {
    match.startFromSettings(BigInt(share.seed));
  } catch (err) {
    toast(`That link does not open a match: ${err instanceof Error ? err.message : String(err)}`);
  }
}

/** A link that names a match in the record, and `at` how many steps into it. With `watch` the bot plays the turn from there. */
async function openLinkedMatch(app: AppHandles): Promise<void> {
  const link = new URLSearchParams(location.search);
  const key = link.get("match");
  if (!key) return;
  await app.history.load();
  if (!app.history.has(key)) await app.history.fetchOthers();
  if (!app.history.has(key)) return app.toast("That match is not in the record of this device.");
  openPastMatch(app, key);
  const at = Number(link.get("at") ?? 0);
  app.match.goTo(at);
  const row = app.history.state.get().matches?.find((match) => match.key === key)?.losses.find(({ startAt }) => startAt === at);
  if (link.has("watch") && row) showLine(app, { row, whose: "better" }, "replay");
}

/**
 * While a match is looked through the address names it, so that a reload comes back to it. Once the table is left it
 * names none, so that a reload comes back to the start screen.
 */
function keepAddress({ match, history }: AppHandles): void {
  let named: string | null = null;
  let laid = false;
  match.state.subscribe(() => {
    const key = match.lookingBack ? history.state.get().opened : null;
    const left = laid && !match.session;
    laid = !!match.session;
    if (key === named && !left) return;
    named = key;
    const url = new URL(location.href);
    for (const name of ["match", "at", "watch", "seed", "deckA", "deckB", "a", "b", "mode"]) url.searchParams.delete(name);
    if (key) url.searchParams.set("match", key);
    window.history.replaceState(null, "", url);
  });
}

function clearReviewOnNewMatch({ match, review }: AppHandles): void {
  let session = match.session;
  match.state.subscribe(() => {
    if (match.session === session) return;
    session = match.session;
    // Another line of a match that is over, and the way back, also change the session; the review stays.
    const { played } = match;
    if (played && !match.state.get().behind) review.clearUnlessAbout(played.id);
  });
}

/** A match that goes by itself stops for whoever wants to read a card. */
function stopForReader({ match, screen }: AppHandles): void {
  screen.subscribe(() => {
    if (screen.get().focusPinned && match.state.get().replay) match.pauseWatch();
  });
}

let serverWanted: boolean | null = null;
async function probeWhenAskedFor({ match, settings }: AppHandles): Promise<void> {
  const wanted = settings.get().localServer;
  if (serverWanted === wanted) return;
  serverWanted = wanted;
  await match.server.probe();
}

const root = document.getElementById("app");
if (root) {
  boot(root).catch((err: unknown) => {
    root.textContent = `Arena could not start: ${err instanceof Error ? err.message : String(err)}`;
  });
}

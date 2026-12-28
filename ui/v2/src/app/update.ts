/**
 * An open page stays the version it was opened as. Between two matches nobody misses it for a moment, so there it
 * becomes the one that is on the site by now: on the start screen by itself, and when a rematch is asked for.
 */
import { matchesStored } from "../../../src/captures.ts";
import { writeShareParams } from "../../../src/share.ts";
import type { SessionConfig } from "../../../src/types.ts";
import { readKey, writeKey } from "../lib/storage.ts";
import type { App } from "../view/context.ts";
import { isOffered } from "./decks.ts";
import { randomSeed } from "./match.ts";

/** The version this device has last gone for. If it does not come, it is not tried again. */
const GOAL = "arena2.updatingTo";
const AGAIN_MS = 10 * 60_000;
/** Longer than that a rematch does not wait. */
const PATIENCE_MS = 5000;

/** Set in long browser tests so a version check does not reload the page midway. */
const updatesOn = () => !readKey("arena2.noAutoUpdate");

/** Every build has a name of its own for the script a page starts with. */
const versionOf = (page: Document) => page.querySelector("script[type=module][src]")?.getAttribute("src") ?? null;

/** The version on the site, if it is another one. */
async function otherVersion(signal?: AbortSignal): Promise<string | null> {
  const answer = await fetch(location.pathname, { cache: "no-store", signal });
  if (!answer.ok) return null;
  const version = versionOf(new DOMParser().parseFromString(await answer.text(), "text/html"));
  return version === versionOf(document) || version === readKey(GOAL) ? null : version;
}

/** Opens the address anew, once nothing is lost by it. */
async function become(version: string, signal?: AbortSignal): Promise<void> {
  if (!updatesOn()) return;
  await matchesStored();
  if (signal?.aborted) return;
  writeKey(GOAL, version);
  location.reload();
}

/** Now, when somebody or the network comes back, and from time to time, but never out of sight. */
function nowAndThen(look: () => void, signal: AbortSignal): void {
  const seen = () => {
    if (!document.hidden) look();
  };
  window.addEventListener("online", seen, { signal });
  document.addEventListener("visibilitychange", seen, { signal });
  const timer = setInterval(seen, AGAIN_MS);
  signal.addEventListener("abort", () => clearInterval(timer));
  seen();
}

/** A page that has just been opened is the newest one. */
let justOpened = true;

/**
 * Updates the page for as long as nothing on the start screen would be lost, until the returned function is called.
 * Whoever touches it while it looks keeps the version that is there.
 */
export function updateWhileIdle(): () => void {
  if (!updatesOn()) return () => {};
  const idle = new AbortController();
  let looking = new AbortController();
  const stop = () => looking.abort();
  const on = { capture: true, signal: idle.signal };
  window.addEventListener("pointerdown", stop, on);
  window.addEventListener("keydown", stop, on);
  idle.signal.addEventListener("abort", stop);
  nowAndThen(() => {
    stop();
    looking = new AbortController();
    if (!justOpened) update(looking.signal).catch(() => {}); // Touched, or offline: another time.
    justOpened = false;
  }, idle.signal);
  return () => idle.abort();
}

async function update(signal: AbortSignal): Promise<void> {
  const version = await otherVersion(signal);
  if (version) await become(version, signal);
}

/** The rematch would begin in another version. */
let waiting = false;

/** While the result of a match is there, until the returned function is called: a rematch must not wait for the answer. */
export function lookAhead(): () => void {
  if (!updatesOn()) return () => {};
  const result = new AbortController();
  nowAndThen(async () => {
    waiting = !!(await otherVersion().catch(() => null));
  }, result.signal);
  return () => result.abort();
}

/** The address names the decks of a match, not their cards. */
const fitsAddress = ({ deckAId, deckA, deckBId, deckB }: SessionConfig) =>
  isOffered(deckAId, deckA) && isOffered(deckBId, deckB);

/** The same decks once more, in the version that is on the site by now. */
export async function rematch({ match, toast }: App): Promise<void> {
  const session = match.session!;
  const { deckAId: deckA, deckBId: deckB, mode } = session.cfg;
  if (waiting && fitsAddress(session.cfg)) {
    waiting = false; // Whoever presses again wants to play now.
    toast("Getting the new version…");
    // The network may be gone since.
    const version = await otherVersion(AbortSignal.timeout(PATIENCE_MS)).catch(() => null);
    if (match.session !== session) return;
    if (version) {
      writeShareParams({ seed: randomSeed().toString(), deckA, deckB, mode });
      return become(version);
    }
  }
  match.rematch(false);
}

/** Says so once, or the reload would look like a crash. */
export function tellOfUpdate(tell: (message: string) => void): void {
  const goal = readKey(GOAL);
  if (!goal || goal !== versionOf(document)) return;
  writeKey(GOAL, "");
  tell("The arena has been updated.");
}

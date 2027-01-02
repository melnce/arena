import { version } from "../pkg/arena_wasm.js";
import { actionPlayer } from "./legal.ts";
import { LATEST } from "./patches.ts";
import type { Session } from "./session.ts";
import type { LogStep, NeutralAction, PlayerId, SessionConfig } from "./types.ts";
import { isReseedStep } from "./types.ts";

const DB_NAME = "arena-captures";
const STORE = "captures";
const DB_VERSION = 2;
/** They are the match history too. At 12 KB each, this many are a few years of it. */
const MAX_RECORDS = 3000;
const UPLOAD_INTERVAL_MS = 5 * 60 * 1000;
/** Matches of other devices come so many at a time. */
const FETCH_AT_ONCE = 20;

export type BotBackend = "worker" | "worker-retry" | "main" | "server";

export type BotMetaEntry = {
  ply: number;
  backend: BotBackend;
  ms: number | null;
  value: number | null;
  error?: string;
};

/** What "Review my turns" made of the human's decisions, for whoever improves the bot. */
export type CaptureReview = {
  /** The bot they are compared with. */
  policy: string;
  created: string;
  /** Turns the human had. `turns` holds the decisions looked at so far, one or more of each turn. */
  total: number;
  /** Where the human did better than the bot: numbers of turns, 0 is the opening hand. */
  better: number[];
  /** Null until it has been looked at. */
  mulligan: { at: number; cost: number; human: boolean[]; bot: boolean[] } | null;
  turns: ReviewedTurn[];
};

export type ReviewedTurn = {
  turn: number;
  /** Where in `actions` it begins. */
  at: number;
  /** The action of the same turn whose luck it follows. Null: the first decision of its turn. */
  after: number | null;
  /** Win chance lost to the bot's line, 0.05 for 5 %, however luck fell. Below 0 the human's was better. */
  cost: number;
  /** Its standard error, and in how many deals both lines were played to the end. */
  error: number;
  deals: number;
  /** The bot's line wins in this very turn, whatever luck does, and the human did not. Not said before 30 December 2026. */
  missed_lethal?: boolean;
  /** Both lines to the end of the turn. The decision ends with the step whose luck is up to chance, if there is one. */
  human: LogStep[];
  bot: NeutralAction[];
  human_luck: number | null;
  bot_luck: number | null;
  human_text: string[];
  bot_text: string[];
};

/** Bots have played the deal of a match among themselves, one of them with the human's cards: how often that one won. */
export type Odds = {
  won: number;
  of: number;
  /** Who played it, on both sides. */
  policy: string;
};

export type GameCapture = {
  v: 1;
  game_id: string;
  seed: string;
  deckA: Record<string, number>;
  deckB: Record<string, number>;
  /** Since 28 December 2026. A list may change or go; the match keeps what it was called. */
  deckAId?: string;
  deckBId?: string;
  /** Since 28 December 2026: the day of the patch whose cards it was played with (patches.ts). */
  patch?: string;
  first: string;
  actions: LogStep[];
  policy: string;
  strong: string;
  engine: string;
  humanSide: "a" | "b";
  winner: "a" | "b" | null;
  final: boolean;
  /** Who gave up. Then the last action is not the end of the game. Only ranked matches say so. */
  conceded?: "a" | "b";
  created: string;
  updated: string;
  finished?: string;
  /** `ranked`: played in the game itself, and written down from a recording of its replay (docs/captures.md). */
  source: "browser" | "ranked";
  session_id: string;
  /** Since 2 January 2027: it is another try at a match that had ended. */
  retry?: Retry;
  bot_meta: BotMetaEntry[];
  device: { cores: number; standalone: boolean; ua: string };
  review?: CaptureReview;
  /** Since 2 January 2027, of matches that were lost to the bot. */
  odds?: Odds;
};

/** The match of the session `of` was taken back from its end, and played on in another way from this step of `actions` on. */
export type Retry = { of: string; from: number };

/** What a match is known by in the record. */
type Place = { id: string; created: string; retry?: Retry };

type StoredRecord = {
  key: string;
  capture: GameCapture;
  uploaded: boolean;
  uploadedFlag: 0 | 1;
  uploadedAt: string | null;
  storedAt: string;
  lastUploadedActionsLen: number | null;
  lastUploadedFinal: boolean | null;
  lastUploadedReviewed?: number;
};

type SessionSnapshot = {
  cfg: SessionConfig;
  actions: LogStep[];
  botMeta: BotMetaEntry[];
  place: Place;
  phase: string;
  winner: "a" | "b" | null;
};

let idbAvailable = true;
let uploadRejected = false;
let lastError: string | null = null;
let lastUploadAt: string | null = null;
let uploadInFlight = false;
let uploadAgain = false;
const uploadKeyInFlight = new Set<string>();
let uploadTimer: number | null = null;

/** The place of what is played now. */
let active: Place | null = null;
let botMeta: BotMetaEntry[] = [];
/** How a match has ended, each time with its steps. That stays in the record, whatever is played after Undo. */
const ended = new WeakMap<Session, Array<{ place: Place; steps: LogStep[] }>>();

function shortUa(): string {
  const ua = navigator.userAgent;
  return ua.length > 120 ? `${ua.slice(0, 117)}…` : ua;
}

function deviceInfo(): GameCapture["device"] {
  return {
    cores: navigator.hardwareConcurrency ?? 0,
    standalone: window.matchMedia("(display-mode: standalone)").matches,
    ua: shortUa(),
  };
}

export function canonicalDeckJson(deck: Record<string, number>): string {
  const keys = Object.keys(deck).sort();
  const parts = keys.map((k) => `${JSON.stringify(k)}:${JSON.stringify(deck[k])}`);
  return `{${parts.join(",")}}`;
}

export async function sha1Hex(text: string): Promise<string> {
  const data = new TextEncoder().encode(text);
  const buf = await crypto.subtle.digest("SHA-1", data);
  return Array.from(new Uint8Array(buf))
    .map((b) => b.toString(16).padStart(2, "0"))
    .join("");
}

export async function makeGameId(
  seed: string,
  deckA: Record<string, number>,
  deckB: Record<string, number>,
  first: string,
): Promise<string> {
  const blob = `${canonicalDeckJson(deckA)}|${canonicalDeckJson(deckB)}|${first}`;
  const digest = (await sha1Hex(blob)).slice(0, 8);
  return `${seed}-${digest}`;
}

export function newSessionId(): string {
  const bytes = new Uint8Array(8);
  crypto.getRandomValues(bytes);
  let n = 0n;
  for (const b of bytes) n = (n << 8n) | BigInt(b);
  return n.toString(36).padStart(10, "0").slice(-10);
}

/** Matches between two people or two bots are not, nor is another line tried out from a match that is over. */
const isRecorded = ({ mode, unrecorded }: SessionConfig): boolean => mode === "vs-bot" && !unrecorded;

function captureKey(): string | null {
  try {
    return localStorage.getItem("svwb.captureKey");
  } catch {
    return null;
  }
}

export function uploadsEnabled(): boolean {
  try {
    return localStorage.getItem("svwb.captureUploads") !== "0";
  } catch {
    return true;
  }
}

export function setUploadsEnabled(on: boolean): void {
  try {
    localStorage.setItem("svwb.captureUploads", on ? "1" : "0");
  } catch {
    /* private mode */
  }
  refreshCaptureStatusUi();
  if (on) void scheduleUploadDrain();
}

export function saveCaptureKey(key: string): void {
  try {
    localStorage.setItem("svwb.captureKey", key);
  } catch {
    /* */
  }
  uploadRejected = false;
  refreshCaptureStatusUi();
  void scheduleUploadDrain();
}

export function clearCaptureKey(): void {
  try {
    localStorage.removeItem("svwb.captureKey");
  } catch {
    /* */
  }
  refreshCaptureStatusUi();
}

export function applyCaptureKeyFromHash(): void {
  try {
    const hash = location.hash.replace(/^#/, "");
    if (!hash) return;
    const params = new URLSearchParams(hash);
    const key = params.get("capturekey");
    if (!key) return;
    saveCaptureKey(key);
    params.delete("capturekey");
    const rest = params.toString();
    const newHash = rest ? `#${rest}` : "";
    const url = `${location.pathname}${location.search}${newHash}`;
    history.replaceState(null, "", url);
  } catch {
    /* */
  }
}

function stepBody(step: LogStep): Record<string, unknown> {
  if (isReseedStep(step)) return { reseed: step.reseed };
  const raw = JSON.parse(JSON.stringify(step)) as Record<string, unknown>;
  delete raw.value;
  delete raw.bot_value;
  return raw;
}

function stepsMatch(a: LogStep, b: LogStep): boolean {
  return JSON.stringify(stepBody(a)) === JSON.stringify(stepBody(b));
}

function botPolicyForCfg(cfg: SessionConfig): string {
  const human = cfg.humanSide;
  const botSide = human === "a" ? "b" : "a";
  return botSide === "a" ? cfg.policyA : cfg.policyB;
}

function isMulliganAction(action: LogStep): boolean {
  return typeof action === "object" && action !== null && "mulligan" in action;
}

function hasPostMulliganBotAction(s: Session): boolean {
  if (s.game.phase() === "mulligan") return false;
  return s.past.some((p) => !p.human && !isMulliganAction(p.action));
}

/** Without what was noted of moves that have been taken back since: there stands one of yours now, or none. */
function filterBotMeta(actions: LogStep[], meta: BotMetaEntry[], you: PlayerId): BotMetaEntry[] {
  return meta.filter(({ ply }) => {
    const step = actions[ply];
    return step && !isReseedStep(step) && actionPlayer(step) !== you;
  });
}

function annotateActionsForCapture(actions: LogStep[], meta: BotMetaEntry[]): LogStep[] {
  const copy = JSON.parse(JSON.stringify(actions)) as LogStep[];
  for (const m of meta) {
    if (m.value == null || m.ply >= copy.length) continue;
    const step = copy[m.ply];
    if (!step || typeof step !== "object" || isReseedStep(step)) continue;
    (step as Record<string, unknown>).bot_value = m.value;
  }
  return copy;
}

function captureIsFinal(phase: string): boolean {
  return phase === "terminal";
}

async function buildCaptureFromParts(
  cfg: SessionConfig,
  actions: LogStep[],
  meta: BotMetaEntry[],
  { id, created, retry }: Place,
  phase: string,
  winner: "a" | "b" | null,
): Promise<GameCapture> {
  const now = new Date().toISOString();
  const final = captureIsFinal(phase);
  const seed = cfg.seed.toString();
  const gameId = await makeGameId(seed, cfg.deckA, cfg.deckB, cfg.first);
  const filtered = filterBotMeta(actions, meta, cfg.humanSide);
  return {
    v: 1,
    game_id: gameId,
    seed,
    deckA: cfg.deckA,
    deckB: cfg.deckB,
    deckAId: cfg.deckAId,
    deckBId: cfg.deckBId,
    patch: LATEST.day,
    first: cfg.first,
    actions: annotateActionsForCapture(actions, filtered),
    policy: botPolicyForCfg(cfg),
    strong: __SERVED_STRONG__,
    engine: version(),
    humanSide: cfg.humanSide,
    winner: final ? winner : null,
    final,
    created,
    updated: now,
    ...(final ? { finished: now } : {}),
    source: "browser",
    session_id: id,
    ...(retry && { retry }),
    bot_meta: filtered,
    device: deviceInfo(),
  };
}

const newPlace = (): Place => ({ id: newSessionId(), created: new Date().toISOString() });

/** With how many of the same steps two logs begin. */
function inCommon(a: LogStep[], b: LogStep[]): number {
  const parting = a.findIndex((step, i) => step !== b[i] && !(b[i] && stepsMatch(step, b[i])));
  return parting < 0 ? a.length : parting;
}

/**
 * Where the match on the table belongs. Taken back from its end it is only looked back on: null. Played on in another way
 * it is a retry, which is a match of its own.
 */
function placeOf(s: Session): Place | null {
  active ??= newPlace();
  const ends = ended.get(s) ?? [];
  const common = ends.map(({ steps }) => inCommon(s.actions, steps));
  const from = Math.max(...common);
  const nearest = ends[common.indexOf(from)]?.place;
  if (!nearest) return active;
  if (from === s.actions.length) return s.game.phase() === "terminal" ? nearest : null;
  if (ends.some(({ place }) => place.id === active!.id)) active = newPlace();
  return { ...active, retry: { of: nearest.id, from } };
}

/** A retry is kept once the bot has ended a turn in it, or when it is won. Until then something is only tried out. */
function isKept(s: Session, { retry }: Place): boolean {
  const you = s.cfg.humanSide;
  if (!retry || s.game.winner() === you) return true;
  return s.actions.slice(retry.from).some((step) => "end_turn" in step && step.end_turn.player !== you);
}

/** Null: as it stands the match does not go into the record. */
function placeInRecord(s: Session): Place | null {
  if (!isRecorded(s.cfg) || !(hasPostMulliganBotAction(s) || s.game.phase() === "terminal")) return null;
  const place = placeOf(s);
  return place && isKept(s, place) ? place : null;
}

function buildCaptureFromSession(s: Session, place: Place): Promise<GameCapture> {
  const winner = (s.game.winner() as "a" | "b" | null) ?? null;
  return buildCaptureFromParts(s.cfg, s.actions.slice(), botMeta, place, s.game.phase(), winner);
}

function takeSessionSnapshot(s: Session): SessionSnapshot | null {
  const place = placeInRecord(s);
  if (!place) return null;
  return {
    cfg: {
      ...s.cfg,
      deckA: { ...s.cfg.deckA },
      deckB: { ...s.cfg.deckB },
    },
    actions: JSON.parse(JSON.stringify(s.actions)) as LogStep[],
    botMeta: botMeta.map((m) => ({ ...m })),
    place,
    phase: s.game.phase(),
    winner: (s.game.winner() as "a" | "b" | null) ?? null,
  };
}

async function openDb(): Promise<IDBDatabase | null> {
  if (!idbAvailable) return null;
  try {
    return await new Promise((resolve, reject) => {
      const req = indexedDB.open(DB_NAME, DB_VERSION);
      req.onerror = () => reject(req.error);
      req.onupgradeneeded = () => {
        const db = req.result;
        let store: IDBObjectStore;
        if (!db.objectStoreNames.contains(STORE)) {
          store = db.createObjectStore(STORE, { keyPath: "key" });
        } else {
          store = req.transaction!.objectStore(STORE);
        }
        if (!store.indexNames.contains("byUploaded")) {
          store.createIndex("byUploaded", "uploadedFlag", { unique: false });
        }
      };
      req.onsuccess = () => resolve(req.result);
    });
  } catch {
    idbAvailable = false;
    return null;
  }
}

function normalizeRecord(rec: StoredRecord): StoredRecord {
  if (rec.uploadedFlag === 0 || rec.uploadedFlag === 1) return rec;
  return { ...rec, uploadedFlag: rec.uploaded ? 1 : 0 };
}

async function idbPut(record: StoredRecord): Promise<void> {
  const db = await openDb();
  if (!db) return;
  const row = normalizeRecord(record);
  row.uploadedFlag = row.uploaded ? 1 : 0;
  try {
    await new Promise<void>((resolve, reject) => {
      const tx = db.transaction(STORE, "readwrite");
      tx.oncomplete = () => resolve();
      tx.onerror = () => reject(tx.error);
      tx.objectStore(STORE).put(row);
    });
  } catch {
    idbAvailable = false;
  } finally {
    db.close();
  }
}

/** Changes a stored record in one transaction, so that two changes cannot undo each other. */
async function idbUpdate(
  key: string,
  change: (record: StoredRecord) => StoredRecord | null,
): Promise<StoredRecord | null> {
  const db = await openDb();
  if (!db) return null;
  try {
    return await new Promise((resolve, reject) => {
      const tx = db.transaction(STORE, "readwrite");
      const store = tx.objectStore(STORE);
      const req = store.get(key);
      let changed: StoredRecord | null = null;
      req.onsuccess = () => {
        changed = req.result ? change(req.result as StoredRecord) : null;
        if (changed) store.put({ ...changed, uploadedFlag: changed.uploaded ? 1 : 0 });
      };
      tx.oncomplete = () => resolve(changed);
      tx.onerror = () => reject(tx.error);
    });
  } catch {
    idbAvailable = false;
    return null;
  } finally {
    db.close();
  }
}

async function idbGet(key: string): Promise<StoredRecord | null> {
  const db = await openDb();
  if (!db) return null;
  try {
    return await new Promise((resolve, reject) => {
      const tx = db.transaction(STORE, "readonly");
      const req = tx.objectStore(STORE).get(key);
      req.onsuccess = () => resolve((req.result as StoredRecord | undefined) ?? null);
      req.onerror = () => reject(req.error);
    });
  } catch {
    idbAvailable = false;
    return null;
  } finally {
    db.close();
  }
}

/** `flag`: only those that have gone up (1) or have yet to (0). */
async function idbGetAll(flag?: 0 | 1): Promise<StoredRecord[]> {
  const db = await openDb();
  if (!db) return [];
  try {
    return await new Promise((resolve, reject) => {
      const store = db.transaction(STORE, "readonly").objectStore(STORE);
      const req = (flag == null ? store : store.index("byUploaded")).getAll(flag);
      req.onsuccess = () => resolve((req.result as StoredRecord[]) ?? []);
      req.onerror = () => reject(req.error);
    });
  } catch {
    idbAvailable = false;
    return [];
  } finally {
    db.close();
  }
}

async function idbKeys(): Promise<string[]> {
  const db = await openDb();
  if (!db) return [];
  try {
    return await new Promise((resolve, reject) => {
      const req = db.transaction(STORE, "readonly").objectStore(STORE).getAllKeys();
      req.onsuccess = () => resolve(req.result as string[]);
      req.onerror = () => reject(req.error);
    });
  } catch {
    idbAvailable = false;
    return [];
  } finally {
    db.close();
  }
}

async function idbCount(): Promise<number> {
  const db = await openDb();
  if (!db) return 0;
  try {
    return await new Promise((resolve, reject) => {
      const tx = db.transaction(STORE, "readonly");
      const req = tx.objectStore(STORE).count();
      req.onsuccess = () => resolve(req.result);
      req.onerror = () => reject(req.error);
    });
  } catch {
    idbAvailable = false;
    return 0;
  } finally {
    db.close();
  }
}

async function idbCountByUploaded(flag: 0 | 1): Promise<number> {
  const db = await openDb();
  if (!db) return 0;
  try {
    return await new Promise((resolve, reject) => {
      const tx = db.transaction(STORE, "readonly");
      const idx = tx.objectStore(STORE).index("byUploaded");
      const req = idx.count(IDBKeyRange.only(flag));
      req.onsuccess = () => resolve(req.result);
      req.onerror = () => reject(req.error);
    });
  } catch {
    return flag === 0 ? 0 : 0;
  } finally {
    db.close();
  }
}

function captureActionsLen(capture: GameCapture): number {
  return capture.actions.length;
}

/** How many decisions its review has looked at. */
function captureReviewed({ review }: GameCapture): number {
  return review ? review.turns.length + (review.mulligan ? 1 : 0) : 0;
}

async function pruneRecords(): Promise<void> {
  const n = await idbCount();
  if (n <= MAX_RECORDS) return;
  const all = await idbGetAll();
  const sorted = [...all].sort((a, b) => {
    if (a.uploaded !== b.uploaded) return a.uploaded ? -1 : 1;
    return a.storedAt.localeCompare(b.storedAt);
  });
  const drop = sorted.slice(0, n - MAX_RECORDS);
  const db = await openDb();
  if (!db) return;
  try {
    await new Promise<void>((resolve, reject) => {
      const tx = db.transaction(STORE, "readwrite");
      tx.oncomplete = () => resolve();
      tx.onerror = () => reject(tx.error);
      const store = tx.objectStore(STORE);
      for (const rec of drop) store.delete(rec.key);
    });
  } catch {
    idbAvailable = false;
  } finally {
    db.close();
  }
}

let hear: (match: GameCapture) => void = () => {};

/** `listener` hears of every match played here when it is in the record, and again when it is there with more in it. */
export function whenRecorded(listener: typeof hear): void {
  hear = listener;
}

async function persistCapture(capture: GameCapture): Promise<void> {
  const key = `${capture.game_id}-${capture.session_id}`;
  const existing = await idbGet(key);
  if (existing?.capture.final) return;

  const record: StoredRecord = {
    key,
    capture,
    uploaded: existing?.uploaded ?? false,
    uploadedFlag: existing?.uploaded ? 1 : 0,
    uploadedAt: existing?.uploadedAt ?? null,
    storedAt: new Date().toISOString(),
    lastUploadedActionsLen: existing?.lastUploadedActionsLen ?? null,
    lastUploadedFinal: existing?.lastUploadedFinal ?? null,
  };

  const len = captureActionsLen(capture);
  if (existing) {
    const grew = len > captureActionsLen(existing.capture);
    const becameFinal = capture.final && !existing.capture.final;
    if (!grew && !becameFinal) {
      record.uploaded = existing.uploaded;
      record.uploadedAt = existing.uploadedAt;
      record.lastUploadedActionsLen = existing.lastUploadedActionsLen;
      record.lastUploadedFinal = existing.lastUploadedFinal;
    } else {
      record.uploaded = false;
      record.uploadedFlag = 0;
    }
  }

  const unchanged =
    existing &&
    captureActionsLen(existing.capture) === len &&
    existing.capture.final === capture.final &&
    existing.capture.winner === capture.winner;
  if (unchanged) return;

  await idbPut(record);
  hear(capture);
  await pruneRecords();
  void refreshQueueStats().then(() => refreshCaptureStatusUi());
  void scheduleUploadDrain();
}

async function persistSnapshot(snap: SessionSnapshot): Promise<void> {
  const capture = await buildCaptureFromParts(
    snap.cfg,
    snap.actions,
    snap.botMeta,
    snap.place,
    snap.phase,
    snap.winner,
  );
  await persistCapture(capture);
}

/** Done when whatever is on its way into the store is there. */
let storing: Promise<unknown> = Promise.resolve();

function onItsWay<T>(stored: Promise<T>): Promise<T> {
  storing = Promise.allSettled([storing, stored]);
  return stored;
}

/** Nothing of a match or its review is lost if the page goes after this. */
export const matchesStored = (): Promise<unknown> => storing;

export async function storeCaptureFromSession(s: Session): Promise<void> {
  const place = placeInRecord(s);
  if (!place) return;
  const ends = ended.get(s) ?? [];
  if (s.game.phase() === "terminal" && !ends.some(({ place: { id } }) => id === place.id)) {
    ended.set(s, [...ends, { place, steps: s.actions.slice() }]);
  }
  await onItsWay(buildCaptureFromSession(s, place).then(persistCapture));
}

/** A match in the record of this device, by its session. */
export async function recordedMatch(session: string): Promise<GameCapture | null> {
  await storing;
  const key = (await idbKeys()).find((key) => key.endsWith(`-${session}`));
  return (key && (await idbGet(key))?.capture) || null;
}

/** What is known of a deal from any match with the same cards and the same seed. */
export async function recordedOdds(gameId: string): Promise<Odds | null> {
  await storing;
  const tries = (await idbKeys()).filter((key) => key.startsWith(`${gameId}-`));
  for (const key of tries) {
    const odds = (await idbGet(key))?.capture.odds;
    if (odds) return odds;
  }
  return null;
}

/** Every match in the record of this device, the one just over included. */
export async function recordedMatches(): Promise<GameCapture[]> {
  await storing;
  return (await idbGetAll()).map(({ capture }) => capture).filter(({ actions }) => actions.length > 0);
}

/**
 * Brings what was played on other devices into the record of this one. They have sent it up with the same key.
 * `onSome` hears after every few matches how many are still to come.
 */
export async function fetchOtherMatches(onSome: (left: number) => Promise<void>): Promise<void> {
  const key = captureKey();
  if (!key) return;
  const ask = async (query: string) => {
    const res = await fetch(`/api/capture${query}`, { headers: { "x-capture-key": key } });
    if (!res.ok) throw new Error(`the record answers ${res.status}`);
    return (await res.json()) as { names?: string[]; matches?: GameCapture[] };
  };
  const [{ names = [] }, here] = [await ask(""), new Set(await idbKeys())];
  // The month comes first in a name, so these are the latest.
  const missing = names.filter((name) => !here.has(name.slice(name.indexOf("/") + 1))).sort().reverse();
  missing.length = Math.min(missing.length, Math.max(0, MAX_RECORDS - here.size));
  while (missing.length > 0) {
    const { matches = [] } = await ask(`?${new URLSearchParams(missing.splice(0, FETCH_AT_ONCE).map((name) => ["name", name]))}`);
    for (const capture of matches) {
      await idbPut({
        key: `${capture.game_id}-${capture.session_id}`,
        capture,
        uploaded: true,
        uploadedFlag: 1,
        uploadedAt: capture.updated,
        storedAt: capture.updated,
        lastUploadedActionsLen: captureActionsLen(capture),
        lastUploadedFinal: capture.final,
        lastUploadedReviewed: captureReviewed(capture),
      });
    }
    await onSome(missing.length);
  }
}

/** What was played, without what the record has written beside it. */
export function playedSteps({ actions }: Pick<GameCapture, "actions">): LogStep[] {
  return actions.map((step) => stepBody(step) as LogStep);
}

export function recordBotStep(
  s: Session,
  backend: BotBackend,
  ms: number | null,
  value: number | null,
  error?: string | null,
  ply = s.actions.length - 1,
): void {
  if (!isRecorded(s.cfg) || ply < 0) return;
  const entry: BotMetaEntry = { ply, backend, ms, value };
  if (error) entry.error = error;
  botMeta = [...botMeta.filter((m) => m.ply < ply), entry];
}

export function onSessionStart(cfg: SessionConfig, previous: Session | null): void {
  const snap = previous ? takeSessionSnapshot(previous) : null;
  active = cfg.mode === "vs-bot" ? newPlace() : null;
  botMeta = [];
  if (snap) void persistSnapshot(snap);
}

export function onGameEnd(s: Session): void {
  void storeCaptureFromSession(s);
}

/**
 * Tells the match on the table from others with the same cards and seed. Null: it does not go into the record as it
 * stands. `retry`: it is another try at one that had ended.
 */
export function placeOnTable(s: Session): { id: string | null; retry?: Retry } {
  const place = isRecorded(s.cfg) ? placeOf(s) : null;
  const over = s.game.phase() === "terminal";
  return { id: place && (!over || isKept(s, place)) ? place.id : null, retry: place?.retry };
}

/** Puts the review of a recorded match beside it, unless a fuller one is there. It goes up with the next upload. */
export async function storeReview(
  { cfg, actions }: Pick<Session, "cfg" | "actions">,
  sessionId: string,
  review: CaptureReview,
  sendNow: boolean,
): Promise<void> {
  const { seed, deckA, deckB, first } = cfg;
  const beside = (record: StoredRecord): StoredRecord | null => {
    const reviewed = record.capture.actions;
    const same = reviewed.length === actions.length && reviewed.every((step, i) => stepsMatch(step, actions[i]!));
    const capture = { ...record.capture, review };
    if (!same || captureReviewed(capture) <= captureReviewed(record.capture)) return null;
    return { ...record, capture, uploaded: false };
  };
  await onItsWay(makeGameId(seed.toString(), deckA, deckB, first).then((id) => idbUpdate(`${id}-${sessionId}`, beside)));
  refreshCaptureStatusUi();
  if (sendNow) await scheduleUploadDrain();
}

/** Puts into a review what was not written down when it was made. It has been sent up as it was, and once is enough. */
export async function amendReview(key: string, review: CaptureReview): Promise<void> {
  const amend = (record: StoredRecord): StoredRecord | null =>
    record.capture.review?.created === review.created ? { ...record, capture: { ...record.capture, review } } : null;
  await onItsWay(idbUpdate(key, amend));
}

/** They go up with the review of the match, which comes after them. */
export async function storeOdds(key: string, odds: Odds): Promise<void> {
  await onItsWay(idbUpdate(key, (record) => ({ ...record, capture: { ...record.capture, odds } })));
}

let cachedStats = { waiting: 0, uploaded: 0, lastError: null as string | null };

export function captureQueueStats(): { waiting: number; uploaded: number; lastError: string | null } {
  return { ...cachedStats, lastError };
}

export async function refreshQueueStats(): Promise<{ waiting: number; uploaded: number; lastError: string | null }> {
  const waiting = await idbCountByUploaded(0);
  const uploaded = await idbCountByUploaded(1);
  cachedStats = { waiting, uploaded, lastError };
  return cachedStats;
}

function shouldSkipUpload(record: StoredRecord): boolean {
  const len = captureActionsLen(record.capture);
  const prevLen = record.lastUploadedActionsLen ?? -1;
  const prevFinal = record.lastUploadedFinal ?? false;
  if (!record.uploaded) return false;
  if (len > prevLen) return false;
  if (record.capture.final && !prevFinal) return false;
  if (captureReviewed(record.capture) > (record.lastUploadedReviewed ?? 0)) return false;
  return true;
}

async function uploadOne(record: StoredRecord): Promise<boolean> {
  if (shouldSkipUpload(record)) return true;
  if (uploadKeyInFlight.has(record.key)) return false;
  const key = captureKey();
  if (!key || !uploadsEnabled() || uploadRejected) return false;
  uploadKeyInFlight.add(record.key);
  const sent = record.capture;
  try {
    const res = await fetch("/api/capture", {
      method: "POST",
      headers: { "content-type": "application/json", "x-capture-key": key },
      body: JSON.stringify(sent),
    });
    if (res.status === 401) {
      uploadRejected = true;
      lastError = "upload key rejected";
      refreshCaptureStatusUi();
      return false;
    }
    if (!res.ok) {
      lastError = `upload failed (${res.status})`;
      refreshCaptureStatusUi();
      return false;
    }
    const uploadedAt = new Date().toISOString();
    // Meanwhile the match may have gone on or been reviewed. Then there is more to send.
    await idbUpdate(record.key, (current) => {
      const updated: StoredRecord = {
        ...current,
        uploaded: true,
        uploadedAt,
        lastUploadedActionsLen: captureActionsLen(sent),
        lastUploadedFinal: sent.final,
        lastUploadedReviewed: captureReviewed(sent),
      };
      return { ...updated, uploaded: shouldSkipUpload(updated) };
    });
    lastUploadAt = uploadedAt;
    lastError = null;
    refreshCaptureStatusUi();
    return true;
  } catch {
    lastError = "offline";
    refreshCaptureStatusUi();
    return false;
  } finally {
    uploadKeyInFlight.delete(record.key);
  }
}

export async function flushCaptures(): Promise<void> {
  if (!captureKey() || !uploadsEnabled() || uploadRejected) return;
  if (uploadInFlight) {
    uploadAgain = true;
    return;
  }
  uploadInFlight = true;
  try {
    const pending = (await idbGetAll(0)).sort((a, b) => a.storedAt.localeCompare(b.storedAt));
    for (const rec of pending) {
      const ok = await uploadOne(rec);
      if (!ok && uploadRejected) break;
      if (!ok && lastError === "offline") break;
    }
  } finally {
    uploadInFlight = false;
    void refreshQueueStats().then(() => refreshCaptureStatusUi());
    if (uploadAgain) {
      uploadAgain = false;
      void flushCaptures();
    }
  }
}

export function scheduleUploadDrain(): Promise<void> {
  return flushCaptures();
}

function formatStatusLine(stats: { waiting: number; uploaded: number }): string {
  if (!idbAvailable) return "Uploads: unavailable — IndexedDB blocked on this device";
  const key = captureKey();
  if (!key) return "Uploads: off — no key on this device";
  if (!uploadsEnabled()) return `Uploads: off · ${stats.waiting} waiting`;
  if (uploadRejected || lastError === "upload key rejected") {
    return "Uploads: upload key rejected";
  }
  if (lastError) return `Uploads: on · ${stats.waiting} waiting · ${lastError}`;
  const last = lastUploadAt ? new Date(lastUploadAt).toLocaleTimeString([], { hour: "2-digit", minute: "2-digit" }) : "—";
  return `Uploads: on · ${stats.waiting} waiting · last ${last}`;
}

export function refreshCaptureStatusUi(): void {
  void refreshQueueStats().then((stats) => {
    const el = document.getElementById("captureUploadStatus");
    if (el) el.textContent = formatStatusLine(stats);
    const toggle = document.getElementById("captureUploadToggle") as HTMLInputElement | null;
    if (toggle) toggle.checked = uploadsEnabled();
  });
}

export async function exportAllCapturesDownload(): Promise<void> {
  const all = await idbGetAll();
  const captures = all.map((r) => r.capture);
  const blob = new Blob([JSON.stringify(captures, null, 2)], { type: "application/json" });
  const a = document.createElement("a");
  a.href = URL.createObjectURL(blob);
  a.download = `arena-captures-${new Date().toISOString().slice(0, 10)}.json`;
  a.click();
  URL.revokeObjectURL(a.href);
}

export function initCaptures(): void {
  applyCaptureKeyFromHash();
  window.addEventListener("online", () => void scheduleUploadDrain());
  document.addEventListener("visibilitychange", () => {
    if (document.visibilityState === "hidden" && sessionRef) {
      void storeCaptureFromSession(sessionRef);
    }
    if (document.visibilityState === "visible") void scheduleUploadDrain();
  });
  window.addEventListener("pagehide", () => {
    if (sessionRef) void storeCaptureFromSession(sessionRef);
  });
  if (uploadTimer != null) window.clearInterval(uploadTimer);
  uploadTimer = window.setInterval(() => {
    if (document.visibilityState === "visible") void scheduleUploadDrain();
  }, UPLOAD_INTERVAL_MS);
  void scheduleUploadDrain();
  refreshCaptureStatusUi();
}

let sessionRef: Session | null = null;

export function setCaptureSessionRef(s: Session | null): void {
  sessionRef = s;
}

/** Test-only: current session bot decision metadata (not persisted until store). */
export function captureBotMetaForTests(): BotMetaEntry[] {
  return botMeta.map((m) => ({ ...m }));
}

/** Test-only: persist the active session capture and wait for IndexedDB. */
export async function storeCaptureNowForTest(): Promise<void> {
  if (!sessionRef) return;
  await storeCaptureFromSession(sessionRef);
}

export function initCapturesSettingsUi(): void {
  const toggle = document.getElementById("captureUploadToggle") as HTMLInputElement | null;
  toggle?.addEventListener("change", (e) => {
    setUploadsEnabled((e.target as HTMLInputElement).checked);
  });
  document.getElementById("captureUploadNowBtn")?.addEventListener("click", () => {
    void flushCaptures();
  });
  document.getElementById("captureExportBtn")?.addEventListener("click", () => {
    void exportAllCapturesDownload();
  });
  document.getElementById("captureUploadKeySave")?.addEventListener("click", () => {
    const input = document.getElementById("captureUploadKeyInput") as HTMLInputElement | null;
    const v = input?.value.trim() ?? "";
    if (v) saveCaptureKey(v);
    if (input) input.value = "";
  });
  document.getElementById("captureUploadKeyClear")?.addEventListener("click", () => {
    clearCaptureKey();
    const input = document.getElementById("captureUploadKeyInput") as HTMLInputElement | null;
    if (input) input.value = "";
  });
  refreshCaptureStatusUi();
}

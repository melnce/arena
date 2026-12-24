/** Saved positions: replayable logs with a name, kept in this browser. */
import { toPositionLog, type Session } from "../../../src/session.ts";
import type { PositionLog } from "../../../src/types.ts";
import { createStore } from "../lib/store.ts";
import { readKey, writeKey } from "../lib/storage.ts";

const KEY = "arena2.positions";
const LIMIT = 50;

export type SavedPosition = { id: string; log: PositionLog };

function stored(): SavedPosition[] {
  try {
    const list = JSON.parse(readKey(KEY) ?? "[]") as unknown;
    return Array.isArray(list) ? (list as SavedPosition[]) : [];
  } catch {
    return [];
  }
}

export const positions = createStore<{ list: SavedPosition[] }>({ list: stored() });

function save(list: SavedPosition[]): void {
  const kept = list.slice(0, LIMIT);
  positions.set({ list: kept });
  writeKey(KEY, JSON.stringify(kept));
}

export function savePosition(session: Session, name: string): void {
  const savedAt = new Date().toISOString();
  add(toPositionLog(session, { name, savedAt, includeRedoTail: true }));
}

function add(log: PositionLog): void {
  save([{ id: `${Date.now().toString(36)}-${log.actions.length}`, log }, ...positions.get().list]);
}

export function renamePosition(id: string, name: string): void {
  save(positions.get().list.map((p) => (p.id === id ? { ...p, log: { ...p.log, name } } : p)));
}

export function deletePosition(id: string): void {
  save(positions.get().list.filter((p) => p.id !== id));
}

export function importPosition(fileName: string, json: string): PositionLog {
  const log = JSON.parse(json) as PositionLog;
  if (log?.kind !== "replay-log" || !Array.isArray(log.actions)) throw new Error("not a saved position");
  const named = { ...log, name: log.name || fileName.replace(/\.json$/i, "") };
  add(named);
  return named;
}

export function downloadPosition(log: PositionLog): void {
  const url = URL.createObjectURL(new Blob([JSON.stringify(log, null, 2)], { type: "application/json" }));
  const link = document.createElement("a");
  link.href = url;
  link.download = `${log.name || "position"}.json`;
  link.click();
  URL.revokeObjectURL(url);
}

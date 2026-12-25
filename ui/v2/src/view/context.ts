/** What every component can reach: the match, the settings, and what is open on screen. */
import { createContext } from "preact";
import { useContext } from "preact/hooks";
import type { Match } from "../app/match.ts";
import type { Review } from "../app/review.ts";
import type { SettingsStore } from "../app/settings.ts";
import { createStore, type Store } from "../lib/store.ts";
import type { Focus } from "../model/reader.ts";

export type Panel = "log" | "settings" | null;

export type ScreenState = {
  panel: Panel;
  focus: Focus;
  /** Opened by a long press or a tap; stays until the next tap elsewhere. */
  focusPinned: boolean;
  /** The bot's card on show, newest last. */
  spotlight: { card: string; form: string | null; key: number } | null;
  toast: string;
};

export const NOTHING_READ = { focus: null, focusPinned: false } as const;

export type App = {
  match: Match;
  settings: SettingsStore;
  review: Review;
  screen: Store<ScreenState>;
  toast(message: string): void;
};

export function createScreen(): Store<ScreenState> {
  return createStore<ScreenState>({
    panel: null,
    focus: null,
    focusPinned: false,
    spotlight: null,
    toast: "",
  });
}

export const AppContext = createContext<App | null>(null);

export function useApp(): App {
  const app = useContext(AppContext);
  if (!app) throw new Error("no app");
  return app;
}

/** What every component can reach: the match, the settings, and what is open on screen. */
import { createContext } from "preact";
import { useContext } from "preact/hooks";
import type { Backlog } from "../app/backlog.ts";
import type { Deck } from "../app/decks.ts";
import type { Guides } from "../app/guides.ts";
import type { History } from "../app/history.ts";
import type { Match, MatchState } from "../app/match.ts";
import type { Matchups } from "../app/matchups.ts";
import type { DealOdds } from "../app/odds.ts";
import type { Playback } from "../app/playback.ts";
import type { Review } from "../app/review.ts";
import type { SettingsStore } from "../app/settings.ts";
import type { Trainer } from "../app/trainer.ts";
import type { TurnTrainer } from "../app/turn-trainer.ts";
import { createStore, type Store } from "../lib/store.ts";
import type { Focus } from "../model/reader.ts";
import type { Versus } from "./Guide.tsx";
import type { Stage } from "./stage.tsx";

export type Panel = "log" | "settings" | "history" | "matchups" | "deck" | null;

export type ScreenState = {
  panel: Panel;
  /** The one that is looked at in the panel of that name, and against which it is played. */
  deck: { deck: Deck; versus?: Versus } | null;
  focus: Focus;
  /** Opened by a long press or a tap; stays until the next tap elsewhere. */
  focusPinned: boolean;
  /** Where the name being read stands, when it is one in a list. */
  beside: DOMRect | null;
  toast: string;
};

export const NOTHING_READ = { focus: null, focusPinned: false, beside: null } as const;

export type App = {
  match: Match;
  /** The match as the table shows it. Everything on screen reads this, not `match.state`. */
  shown: Store<MatchState>;
  playback: Playback;
  stage: Stage;
  settings: SettingsStore;
  review: Review;
  trainer: Trainer;
  turnTrainer: TurnTrainer;
  backlog: Backlog;
  odds: DealOdds;
  history: History;
  matchups: Matchups;
  guides: Guides;
  screen: Store<ScreenState>;
  toast(message: string): void;
};

export function createScreen(): Store<ScreenState> {
  return createStore<ScreenState>({
    panel: null,
    deck: null,
    ...NOTHING_READ,
    toast: "",
  });
}

export const AppContext = createContext<App | null>(null);

export function useApp(): App {
  const app = useContext(AppContext);
  if (!app) throw new Error("no app");
  return app;
}

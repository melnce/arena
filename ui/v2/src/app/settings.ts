/**
 * Every setting the player can change, typed and persisted.
 * `svwb.*` keys are shared with the old client, so both open with the same choices.
 */
import {
  CUSTOM_SPEC_MENU_VALUE,
  FULL_STRENGTH_TIME_HINT,
  MAX_TIME_HINT,
  POLICY_CHEAT_H0,
  POLICY_STRONG_H0,
  STORED_SERVED_CHEAT,
  STORED_SERVED_MAX,
  STORED_SERVED_STRONG,
  policyOptionLabel,
  resolveStoredBotPolicy,
} from "../../../src/policy-labels.ts";
import type { First, Mode } from "../../../src/types.ts";
import { createStore, type Store } from "../lib/store.ts";
import { readKey, writeKey } from "../lib/storage.ts";

/** How fast a move is shown. */
export type Animations = "off" | "fast" | "normal" | "slow";

export type Settings = {
  mode: Mode;
  /** Seat A: the player's deck against the bot, Blue in hotseat, the lower bot when watching. */
  deckA: string;
  deckB: string;
  /** The mulligan trainer takes another enemy for each hand. */
  anyFoe: boolean;
  first: First;
  bot: string;
  customSpec: string;
  watchA: string;
  watchB: string;
  watchSpeed: number;
  hideBotHand: boolean;
  /** The bot's hand lies open when a match is looked through again. */
  replayBotHand: boolean;
  flipToActive: boolean;
  animations: Animations;
  /** What a deck is opened with. */
  deckView: "cards" | "guide";
  damageNumbers: boolean;
  spotlight: boolean;
  turnPing: boolean;
  /** Every match is reviewed when it is over. */
  autoReview: boolean;
  localServer: boolean;
  botCores: string;
};

export type BotLevel = { value: string; label: string; hint: string };

const bool = (key: string, fallback: boolean): boolean => {
  const raw = readKey(key);
  return raw == null ? fallback : raw !== "0";
};

const oneOf = <T extends string>(raw: string | null, allowed: readonly T[], fallback: T): T =>
  allowed.includes(raw as T) ? (raw as T) : fallback;

export function isDesktopClass(): boolean {
  return matchMedia("(pointer: fine)").matches && !matchMedia("(hover: none)").matches;
}

export function botLevels(customSpec: string): BotLevel[] {
  const label = (v: string) =>
    policyOptionLabel(v, __SERVED_STRONG__, __SERVED_MAX__, __SERVED_CHEAT__);
  const levels: BotLevel[] = [
    { value: "h0", label: label("h0"), hint: "Answers almost at once. The default on a phone." },
    { value: POLICY_STRONG_H0, label: label(POLICY_STRONG_H0), hint: "About twice as slow as Quick." },
    { value: __SERVED_STRONG__, label: label(__SERVED_STRONG__), hint: FULL_STRENGTH_TIME_HINT },
    { value: __SERVED_MAX__, label: label(__SERVED_MAX__), hint: MAX_TIME_HINT },
    { value: POLICY_CHEAT_H0, label: label(POLICY_CHEAT_H0), hint: "Knows your hand and both decks. For sparring, not a fair match." },
    { value: __SERVED_CHEAT__, label: label(__SERVED_CHEAT__), hint: "Full strength and it knows your hand and both decks." },
    { value: "random", label: label("random"), hint: "Any legal move, at random." },
    { value: "first-legal", label: label("first-legal"), hint: "The first legal move in engine order." },
  ];
  if (customSpec) levels.push({ value: customSpec, label: label(customSpec), hint: "Your own search settings." });
  return levels;
}

function storedBot(key: string, fallback: string, customSpec: string): string {
  return resolveStoredBotPolicy(
    readKey(key),
    new Set(botLevels(customSpec).map((l) => l.value)),
    __SERVED_STRONG__,
    __SERVED_MAX__,
    __SERVED_CHEAT__,
    fallback,
  );
}

/** Served bots are stored by role, so a new serving picks up without a new choice. */
function storableBot(value: string): string {
  if (value === __SERVED_STRONG__) return STORED_SERVED_STRONG;
  if (value === __SERVED_MAX__) return STORED_SERVED_MAX;
  if (value === __SERVED_CHEAT__) return STORED_SERVED_CHEAT;
  return value;
}

const flag = (on: unknown): string => (on ? "1" : "0");

const PERSIST: { [K in keyof Settings]: [key: string, write: (value: Settings[K]) => string] } = {
  mode: ["arena2.mode", String],
  deckA: ["svwb.deckA", String],
  deckB: ["svwb.deckB", String],
  anyFoe: ["arena2.anyFoe", flag],
  first: ["arena2.first", String],
  bot: ["svwb.botPolicy", storableBot],
  customSpec: ["svwb.customBotSpec", String],
  watchA: ["arena2.watchA", storableBot],
  watchB: ["arena2.watchB", storableBot],
  watchSpeed: ["svwb.watchSpeed", String],
  hideBotHand: ["arena2.hideBotHand", flag],
  replayBotHand: ["arena2.replayBotHand", flag],
  flipToActive: ["svwb.activeOnBottom", flag],
  animations: ["arena2.animations", String],
  deckView: ["arena2.deckView", String],
  damageNumbers: ["svwb.floatingCombatText", flag],
  spotlight: ["svwb.botPlaySpotlight", flag],
  turnPing: ["svwb.turnPing", flag],
  autoReview: ["arena2.autoReview", flag],
  localServer: ["svwb.localBot", flag],
  botCores: ["svwb.botCores", String],
};

export function createSettings(): Store<Settings> & { change(patch: Partial<Settings>): void } {
  const custom = readKey("svwb.customBotSpec") ?? "";
  const speed = Math.round(Number(readKey("svwb.watchSpeed") ?? 5));
  const store = createStore<Settings>({
    mode: oneOf(readKey("arena2.mode"), ["vs-bot", "hotseat", "watch"], "vs-bot"),
    deckA: readKey("svwb.deckA") ?? "",
    deckB: readKey("svwb.deckB") ?? "",
    anyFoe: bool("arena2.anyFoe", false),
    first: oneOf(readKey("arena2.first"), ["coin", "a", "b"], "coin"),
    bot: storedBot("svwb.botPolicy", isDesktopClass() ? POLICY_STRONG_H0 : "h0", custom),
    customSpec: custom === CUSTOM_SPEC_MENU_VALUE ? "" : custom,
    watchA: storedBot("arena2.watchA", "h0", custom),
    watchB: storedBot("arena2.watchB", "h0", custom),
    watchSpeed: speed >= 1 && speed <= 20 ? speed : 5,
    hideBotHand: bool("arena2.hideBotHand", true),
    replayBotHand: bool("arena2.replayBotHand", true),
    flipToActive: bool("svwb.activeOnBottom", false),
    animations: oneOf(
      readKey("arena2.animations"),
      ["off", "fast", "normal", "slow"],
      matchMedia("(prefers-reduced-motion: reduce)").matches ? "off" : "normal",
    ),
    deckView: oneOf(readKey("arena2.deckView"), ["cards", "guide"], "cards"),
    damageNumbers: bool("svwb.floatingCombatText", true),
    spotlight: bool("svwb.botPlaySpotlight", true),
    turnPing: bool("svwb.turnPing", true),
    autoReview: bool("arena2.autoReview", true),
    localServer: bool("svwb.localBot", true),
    botCores: readKey("svwb.botCores") ?? "auto",
  });
  return {
    ...store,
    /** Player-made change: apply and remember it. */
    change(patch) {
      store.set(patch);
      const all = store.get();
      for (const k of Object.keys(patch) as Array<keyof Settings>) {
        // An imported deck lives only in this tab; remembering its id would point at nothing.
        if ((k === "deckA" || k === "deckB") && String(all[k]).startsWith("import-")) continue;
        const [key, write] = PERSIST[k] as [string, (value: unknown) => string];
        writeKey(key, write(all[k]));
      }
    },
  };
}

export type SettingsStore = ReturnType<typeof createSettings>;

/** The match history as it is read: one line for each match against the bot, by day, and how they came out. */
import type { GameCapture } from "../../../src/captures.ts";
import { actionPlayer } from "../../../src/legal.ts";
import { POLICY_STRONG_H0 } from "../../../src/policy-labels.ts";
import { isReseedStep, type NeutralAction } from "../../../src/types.ts";
import { costlyTurns } from "./review.ts";

/** A deck by its name and the card that stands for it. */
export type DeckFace = { name: string; craft: string; ace: string | null };

/** `left`: the table was left before it was over. */
export type Ending = "won" | "lost" | "draw" | "left";

export type PastMatch = {
  key: string;
  started: Date;
  ending: Ending;
  yours: DeckFace;
  bots: DeckFace;
  /** The number of its last turn. */
  turns: number;
  youBegan: boolean;
  /** How strong the bot was. */
  level: string;
  /** What its review found, turn and cost. Null: it has not been reviewed. */
  costly: Map<number, string> | null;
};

export const keyOf = ({ game_id, session_id }: GameCapture): string => `${game_id}-${session_id}`;

export function pastMatch(match: GameCapture, faceOf: (cards: Record<string, number>, id?: string) => DeckFace): PastMatch {
  const { humanSide: you, final, winner, review } = match;
  const yours = you === "a";
  const played = match.actions.filter((step) => !isReseedStep(step) && !("mulligan" in step)) as NeutralAction[];
  const ended = played.filter((action, i) => "end_turn" in action && i < played.length - 1).length;
  return {
    key: keyOf(match),
    started: new Date(match.created),
    ending: !final ? "left" : winner == null ? "draw" : winner === you ? "won" : "lost",
    yours: faceOf(yours ? match.deckA : match.deckB, yours ? match.deckAId : match.deckBId),
    bots: faceOf(yours ? match.deckB : match.deckA, yours ? match.deckBId : match.deckAId),
    turns: Math.floor(ended / 2) + 1,
    youBegan: (played[0] ? actionPlayer(played[0]) : match.first) === you,
    level: levelOf(match),
    costly: review ? costlyTurns(review) : null,
  };
}

/** The served bots change their settings with almost every release; the record says which one was Full strength then. */
function levelOf({ policy, strong }: GameCapture): string {
  if (policy === strong) return "Full strength";
  if (policy === "h0") return "Quick";
  if (policy === POLICY_STRONG_H0) return "Medium";
  if (policy.includes("info=all")) return "Sees your hand";
  // It has had more time than Full strength since 10 December 2026, first for deeper answers, then for whole plans.
  return /,(hres|plans)=/.test(policy) ? "Max" : "Another bot";
}

/** Null: any. */
export type Filter = { yours: string | null; bots: string | null; ending: Ending | null };

export function matching(matches: PastMatch[], { yours, bots, ending }: Filter): PastMatch[] {
  return matches.filter(
    (m) => m.yours.name === (yours ?? m.yours.name) && m.bots.name === (bots ?? m.bots.name) && m.ending === (ending ?? m.ending),
  );
}

/** The decks to choose from, the most played first. */
export function deckNames(matches: PastMatch[], whose: "yours" | "bots"): Array<{ name: string; matches: number }> {
  const count = new Map<string, number>();
  for (const { [whose]: deck } of matches) count.set(deck.name, (count.get(deck.name) ?? 0) + 1);
  return [...count].map(([name, matches]) => ({ name, matches })).sort((a, b) => b.matches - a.matches || a.name.localeCompare(b.name));
}

export type Score = { won: number; of: number };

/** Matches that were left count for nobody. */
export function score(matches: PastMatch[]): Score {
  const over = matches.filter(({ ending }) => ending !== "left");
  return { won: over.filter(({ ending }) => ending === "won").length, of: over.length };
}

export type Day = { name: string; matches: PastMatch[] };

/** The matches in the order they come, with a heading for each day on this device's calendar. */
export function byDay(matches: PastMatch[], today: Date): Day[] {
  const days: Day[] = [];
  let last = "";
  for (const match of matches) {
    const day = match.started.toDateString();
    if (day !== last) days.push({ name: dayName(match.started, today), matches: [] });
    last = day;
    days.at(-1)!.matches.push(match);
  }
  return days;
}

function dayName(day: Date, today: Date): string {
  const yesterday = new Date(today);
  yesterday.setDate(today.getDate() - 1);
  if (day.toDateString() === today.toDateString()) return "Today";
  if (day.toDateString() === yesterday.toDateString()) return "Yesterday";
  const year = day.getFullYear() === today.getFullYear() ? undefined : "numeric";
  return day.toLocaleDateString("en-GB", { weekday: "long", day: "numeric", month: "long", year });
}

export const clock = (at: Date): string => at.toLocaleTimeString("en-GB", { hour: "2-digit", minute: "2-digit" });

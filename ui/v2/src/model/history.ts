/** The match history as it is read: one line for each match against the bot, or played ranked in the game itself, by day, how they came out, and what cost most in them. */
import type { GameCapture, Odds } from "../../../src/captures.ts";
import { actionPlayer } from "../../../src/legal.ts";
import { LATEST, PATCHES, type Patch } from "../../../src/patches.ts";
import { POLICY_STRONG_H0 } from "../../../src/policy-labels.ts";
import { isReseedStep, type NeutralAction } from "../../../src/types.ts";
import { gistOf, type Gist } from "./gist.ts";
import { chanceOf, wantsOdds } from "./odds.ts";
import { itsOwn } from "./retry.ts";
import { costlyRows, costlyTurns, isWhole, type TurnRow, type Whose } from "./review.ts";
import { turnOfStep } from "./turns.ts";

/** A deck by its name and the card that stands for it. */
export type DeckFace = { name: string; craft: string; ace: string | null };

/** `left`: the table was left before it was over. */
export type Ending = "won" | "lost" | "draw" | "left";
export const ENDINGS: Record<Ending, string> = { won: "Won", lost: "Lost", draw: "Draw", left: "Left" };

export type PastMatch = {
  key: string;
  /** Its session, which is what a match is known by while it is played. */
  id: string;
  /** The same for every match with these cards and this seed. */
  deal: string;
  started: Date;
  patch: Patch;
  ending: Ending;
  yours: DeckFace;
  bots: DeckFace;
  /** The number of its last turn. */
  turns: number;
  youBegan: boolean;
  /** It is another try at a match that had ended, from this turn on. */
  retry: number | null;
  /** Played in the game itself, against another player. */
  ranked: boolean;
  /** How strong the bot was. */
  level: string;
  /** How often the bot wins this deal with your cards, if you have lost it. Undefined: nobody knows yet. */
  chance: number | undefined | null;
  /** What its review found, turn and cost. Null: it has not been reviewed. */
  costly: Map<number, string> | null;
  /** Every turn that cost something, as far as it has been reviewed. */
  losses: TurnRow[];
  /** There are turns of yours that no review has looked at. */
  unreviewed: boolean;
};

export const keyOf = ({ game_id, session_id }: GameCapture): string => `${game_id}-${session_id}`;

/** `odds`: what is known of its deal, from whichever match. */
export function pastMatch(match: GameCapture, faceOf: (cards: Record<string, number>, id?: string) => DeckFace, odds?: Odds): PastMatch {
  const { humanSide: you, final, winner, review, source, retry } = match;
  const yours = you === "a";
  const played = match.actions.filter((step) => !isReseedStep(step) && !("mulligan" in step)) as NeutralAction[];
  const own = review && retry ? itsOwn(review, retry) : review;
  return {
    key: keyOf(match),
    id: match.session_id,
    deal: match.game_id,
    started: new Date(match.created),
    patch: patchOf(match),
    ending: !final ? "left" : winner == null ? "draw" : winner === you ? "won" : "lost",
    yours: faceOf(yours ? match.deckA : match.deckB, yours ? match.deckAId : match.deckBId),
    bots: faceOf(yours ? match.deckB : match.deckA, yours ? match.deckBId : match.deckAId),
    turns: turnOfStep(played, played.length - 1),
    youBegan: (played[0] ? actionPlayer(played[0]) : match.first) === you,
    retry: retry ? turnOfStep(match.actions, retry.from) : null,
    ranked: source === "ranked",
    level: source === "ranked" ? "Not reviewed yet" : levelOf(match),
    chance: wantsOdds(match) ? odds && chanceOf(odds) : null,
    costly: own ? costlyTurns(own) : null,
    losses: review ? costlyRows(review).filter(({ startAt }) => own!.turns.some(({ at }) => at === startAt)) : [],
    unreviewed: needsReview(match),
  };
}

/** Only whole turns are reviewed, and not every match that was left has one. */
export function needsReview({ humanSide: you, final, actions, review }: GameCapture): boolean {
  if (review && isWhole(review)) return false;
  return final || actions.some((step) => "end_turn" in step && step.end_turn.player === you);
}

/** Matches from before the record named the patch go by their time. A patch this build does not know yet is later than all of them. */
function patchOf({ patch, created }: GameCapture): Patch {
  if (patch) return PATCHES.find(({ day }) => day === patch) ?? LATEST;
  return PATCHES.find(({ here }) => here && here <= created) ?? PATCHES.at(-1)!;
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

/** Null: any. `ranked`: only those. */
export type Filter = { patch: Patch | null; yours: string | null; bots: string | null; ending: Ending | null; ranked: boolean };

/** How the list opens. What was played with other cards is still there, but nobody has to look at it. */
export const AT_FIRST: Filter = { patch: LATEST, yours: null, bots: null, ending: null, ranked: false };

export function matching(matches: PastMatch[], { patch, yours, bots, ending, ranked }: Filter): PastMatch[] {
  return onPatch(matches, patch).filter(
    (m) =>
      m.yours.name === (yours ?? m.yours.name) &&
      m.bots.name === (bots ?? m.bots.name) &&
      m.ending === (ending ?? m.ending) &&
      (m.ranked || !ranked),
  );
}

/** Only then is there anything to choose, and a score for each of the two. */
export const ofBothKinds = (matches: PastMatch[]): boolean => matches.some((m) => m.ranked) && matches.some((m) => !m.ranked);

export const onPatch = (matches: PastMatch[], patch: Patch | null): PastMatch[] => (patch ? matches.filter((m) => m.patch === patch) : matches);

/** The patches to choose from: the latest, and every other that has matches. */
export function patchesOf(matches: PastMatch[]): Array<{ patch: Patch; matches: number }> {
  return PATCHES.map((patch) => ({ patch, matches: onPatch(matches, patch).length })).filter(({ patch, matches }) => matches > 0 || patch === LATEST);
}

export function patchName({ day, set, name }: Patch, today: Date): string {
  return set ? `Set ${set}: ${name}` : `Patch of ${date(new Date(`${day}T12:00`), today)}`;
}

/** What was not played on the other patch is not looked for there. */
export function toPatch(matches: PastMatch[], filter: Filter, patch: Patch | null): Filter {
  const there = onPatch(matches, patch);
  const still = (whose: "yours" | "bots") => (there.some((m) => m[whose].name === filter[whose]) ? filter[whose] : null);
  return { ...filter, patch, yours: still("yours"), bots: still("bots"), ranked: filter.ranked && ofBothKinds(there) };
}

/** The decks to choose from, the most played first. */
export function deckNames(matches: PastMatch[], whose: "yours" | "bots"): Array<{ name: string; matches: number }> {
  const count = new Map<string, number>();
  for (const { [whose]: deck } of matches) count.set(deck.name, (count.get(deck.name) ?? 0) + 1);
  return [...count].map(([name, matches]) => ({ name, matches })).sort((a, b) => b.matches - a.matches || a.name.localeCompare(b.name));
}

export type Score = { won: number; of: number };

/** Matches that were left count for nobody, and one that was taken back counts as it ended the first time. */
export function score(matches: PastMatch[]): Score {
  const over = matches.filter(({ ending, retry }) => ending !== "left" && retry === null);
  return { won: over.filter(({ ending }) => ending === "won").length, of: over.length };
}

/** One of your turns that cost something, and the match it is from. `gist`: how the bot would have played it, in short. */
export type CostlyTurn = { key: string; match: PastMatch; row: TurnRow; gist: Record<Whose, Gist> | null };

/** The most expensive first. */
export function turnsByLoss(matches: PastMatch[]): CostlyTurn[] {
  const turns = matches.flatMap((match) => match.losses.map((row) => ({ key: `${match.key} ${row.startAt}`, match, row, gist: gistOf(row) })));
  return turns.sort((a, b) => b.row.loss - a.row.loss);
}

export type Day = { name: string; matches: PastMatch[] };

/** The matches in the order they come, with a heading for each day on this device's calendar. */
export function byDay(matches: PastMatch[], today: Date): Day[] {
  const days: Day[] = [];
  let last = "";
  for (const match of matches) {
    const day = match.started.toDateString();
    if (day !== last) days.push({ name: dayName(match.started, today, "long"), matches: [] });
    last = day;
    days.at(-1)!.matches.push(match);
  }
  return days;
}

/** `weekday`: for a day that is neither today nor yesterday. */
export function dayName(day: Date, today: Date, weekday?: "long"): string {
  const yesterday = new Date(today);
  yesterday.setDate(today.getDate() - 1);
  if (day.toDateString() === today.toDateString()) return "Today";
  if (day.toDateString() === yesterday.toDateString()) return "Yesterday";
  return date(day, today, { weekday });
}

/** "Yesterday, 18:04, won ranked" */
export const whenPlayed = ({ started, ending, ranked, retry }: PastMatch, today: Date): string =>
  `${dayName(started, today)}, ${clock(started)}, ${retry ? "retry " : ""}${ENDINGS[ending].toLowerCase()}${ranked ? " ranked" : ""}`;

function date(day: Date, today: Date, more: Intl.DateTimeFormatOptions = {}): string {
  const year = day.getFullYear() === today.getFullYear() ? undefined : "numeric";
  return day.toLocaleDateString("en-GB", { ...more, day: "numeric", month: "long", year });
}

export const clock = (at: Date): string => at.toLocaleTimeString("en-GB", { hour: "2-digit", minute: "2-digit" });

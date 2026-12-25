/** Short-lived feedback: damage and healing numbers, and the bot's card on show. */
import type { EngineEvent, PlayerId } from "../../../src/types.ts";
import { fieldRef, leaderRef } from "../model/refs.ts";
import type { App } from "./context.ts";

const STAGGER_MS = 130;
const NUMBER_MS = 1300;
const SPOTLIGHT_MS = 1500;
const SPOTLIGHT_MIN_MS = 900;
const SPOTLIGHT_QUEUE = 3;

type Target = { leader?: PlayerId; slot?: number; player?: PlayerId };

export function bindEffects(app: App): void {
  const spotlight = new Spotlight(app);
  // Runs before the redraw, so a follower that dies still has a place to show its number.
  app.match.onEvents((events, { bot, session }) => {
    if (app.settings.get().damageNumbers) showNumbers(events);
    if (bot && session.cfg.mode === "vs-bot" && app.settings.get().spotlight) {
      spotlight.add(events, session.cfg.humanSide);
    }
  });
  let session = app.match.session;
  app.match.state.subscribe(() => {
    if (app.match.session === session) return;
    session = app.match.session;
    spotlight.clear();
  });
}

function showNumbers(events: EngineEvent[]): void {
  let delay = 0;
  for (const event of events) {
    const kind = "damage" in event ? "damage" : "heal";
    const hit = (event.damage ?? event.restore) as { target: Target; amount: number } | undefined;
    if (!hit || (kind === "heal" && hit.amount === 0)) continue;
    const place = placeOf(hit.target);
    if (place) showNumber(place, kind, hit.amount, delay);
    delay += STAGGER_MS;
  }
}

function placeOf({ leader, slot, player }: Target): DOMRect | null {
  const ref = leader ? leaderRef(leader) : player && slot != null ? fieldRef(player, slot) : null;
  return ref ? (document.querySelector(`[data-ref="${ref}"]`)?.getBoundingClientRect() ?? null) : null;
}

function showNumber(at: DOMRect, kind: "damage" | "heal", amount: number, delay: number): void {
  const sign = amount === 0 ? "" : kind === "damage" ? "−" : "+";
  const el = document.createElement("span");
  el.className = "number";
  el.dataset.kind = kind;
  el.textContent = `${sign}${amount}`;
  el.style.left = `${at.left + at.width / 2}px`;
  el.style.top = `${at.top + at.height * 0.4}px`;
  el.style.animationDelay = `${delay}ms`;
  document.body.append(el);
  setTimeout(() => el.remove(), delay + NUMBER_MS);
}

/** Shows the bot's plays one after another; a new one may cut the current one short. */
class Spotlight {
  private readonly app: App;
  private queue: Array<{ card: string; form: string | null }> = [];
  private shownAt = 0;
  private timer = 0;
  private count = 0;

  constructor(app: App) {
    this.app = app;
  }

  add(events: EngineEvent[], human: PlayerId): void {
    for (const event of events) {
      const play = event.play as { player: PlayerId; card: string; form?: unknown } | undefined;
      if (!play || play.player === human) continue;
      this.queue.push({ card: play.card, form: formName(play.form) });
    }
    this.queue = this.queue.slice(-SPOTLIGHT_QUEUE);
    if (this.queue.length > 0) this.schedule();
  }

  clear(): void {
    clearTimeout(this.timer);
    this.queue = [];
    this.shownAt = 0;
    this.app.screen.set({ spotlight: null });
  }

  private schedule(): void {
    clearTimeout(this.timer);
    const since = performance.now() - this.shownAt;
    const hold = this.queue.length > 0 ? SPOTLIGHT_MIN_MS : SPOTLIGHT_MS;
    this.timer = window.setTimeout(() => this.next(), Math.max(0, hold - since));
  }

  private next(): void {
    const play = this.queue.shift();
    if (!play) {
      this.app.screen.set({ spotlight: null });
      return;
    }
    this.shownAt = performance.now();
    this.count += 1;
    this.app.screen.set({ spotlight: { ...play, key: this.count } });
    this.schedule();
  }
}

function formName(form: unknown): string | null {
  if (!form || typeof form !== "object") return null;
  const kind = Object.keys(form)[0] ?? "";
  return kind ? kind.charAt(0).toUpperCase() + kind.slice(1) : null;
}

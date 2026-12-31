/** The full-strength bot server on the player's own PC, when it is running. */
import type { Session } from "../../../src/session.ts";
import { botPolicyFor } from "../../../src/session.ts";
import type { PlayerId } from "../../../src/types.ts";
import type { SettingsStore } from "./settings.ts";

export const LOCAL_SERVER = "http://127.0.0.1:8765";

type Health = { strong: string; cheat?: string; cpus: number | null };

export const seesYourHand = (policy: string): boolean =>
  policy.startsWith("h0:") &&
  policy
    .slice(3)
    .split(",")
    .some((part) => part.trim() === "info=all");

export class LocalServer {
  health: Health | null = null;
  /** Set when the server failed mid-game; the browser bot finishes that game. */
  gameError: string | null = null;

  private readonly settings: SettingsStore;
  private readonly changed: () => void;

  constructor(settings: SettingsStore, changed: () => void) {
    this.settings = settings;
    this.changed = changed;
  }

  private get wanted(): boolean {
    return (
      this.settings.get().localServer &&
      new URLSearchParams(location.search).get("localbot") !== "0"
    );
  }

  async probe(): Promise<void> {
    if (!this.wanted || document.visibilityState === "hidden") {
      this.health = null;
      this.changed();
      return;
    }
    const quick = await this.ask(400);
    // A busy server answers late, so a timeout gets one patient second try.
    const answer = quick === "slow" ? await this.ask(30_000) : quick;
    this.health = answer === "slow" ? null : answer;
    this.changed();
  }

  private async ask(timeoutMs: number): Promise<Health | "slow" | null> {
    try {
      const res = await fetch(`${LOCAL_SERVER}/health`, { signal: AbortSignal.timeout(timeoutMs) });
      const data = (await res.json()) as Partial<Health> & { ok?: boolean };
      if (!res.ok || !data.ok || !data.strong) return null;
      return { strong: data.strong, cheat: data.cheat, cpus: data.cpus ?? null };
    } catch (err) {
      const name = err instanceof Error ? err.name : "";
      return name === "TimeoutError" || name === "AbortError" ? "slow" : null;
    }
  }

  serves(policy: string): boolean {
    if (!this.wanted || !this.health || this.gameError || !policy.startsWith("h0")) return false;
    return !seesYourHand(policy) || !!this.health.cheat;
  }

  servesTurnOf(s: Session): boolean {
    return this.serves(botPolicyFor(s, s.game.acting() as PlayerId));
  }

  /** The spec the server plays for a menu choice (it always plays its own bot). */
  specFor(policy: string): string {
    if (!this.health) return "";
    return seesYourHand(policy) && this.health.cheat ? this.health.cheat : this.health.strong;
  }
}

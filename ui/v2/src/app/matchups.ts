/** Where the matchup table comes from: a branch of the repository that the PC writes to while the bots train on it. */
import { readKey, writeKey } from "../lib/storage.ts";
import { createStore } from "../lib/store.ts";
import { readTable, type MatchupTable } from "../model/matchups.ts";

/** Not a file of the site: the table changes all day long and the site need not. */
const NEWEST = "https://raw.githubusercontent.com/melnce/arena/matchups/table.json";
const KEPT = "arena2.matchups";
/** So long nobody asks again. GitHub itself hands out the same answer for five minutes. */
const FRESH = 10 * 60_000;

export class Matchups {
  /** `failed`: there is no table yet and none could be had. */
  readonly state = createStore<{ table: MatchupTable | null; failed: boolean }>({ table: kept(), failed: false });
  private asked = -Infinity;

  /** Whenever the table is opened. The last one is shown until a newer one is here. */
  async refresh(): Promise<void> {
    if (performance.now() - this.asked < FRESH) return;
    this.asked = performance.now();
    this.state.set({ failed: false });
    try {
      const answer = await fetch(NEWEST, { cache: "no-cache" });
      const table = answer.ok ? readTable(await answer.json()) : null;
      if (!table) throw new Error(`no matchup table (${answer.status})`);
      this.state.set({ table });
      writeKey(KEPT, JSON.stringify(table));
    } catch {
      this.asked = -Infinity;
      this.state.set({ failed: true });
    }
  }
}

function kept(): MatchupTable | null {
  try {
    return readTable(JSON.parse(readKey(KEPT) ?? "null"));
  } catch {
    return null;
  }
}

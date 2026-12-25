/** What the log and the animations make of a move, held against the engine over whole matches. No browser. */
import { expect, test } from "@playwright/test";
import type { EngineEvent, FullState } from "../src/types.ts";
import { readMove } from "../v2/src/model/moves.ts";
import { readScene } from "../v2/src/model/scene.ts";
import { playMatch } from "./v2-engine.ts";

const cards = (full: FullState, zone: "field" | "hand") =>
  (["a", "b"] as const).flatMap((seat) => full.players[seat][zone].flatMap((c) => (c ? [c.id] : [])));

const count = (events: EngineEvent[], name: string) => events.filter((e) => name in e).length;

const MATCHES = [
  ["wgp-sword-pirate", "wgp-forest-combo", 4242],
  ["meta-haven-amulet", "meta-abyss-midrange", 5],
  ["wgp-rune-test-subject", "meta-portal-evo", 7],
  ["meta-dragon-ramp", "wgp-portal-fusion", 9],
] as const;

test("every hit lands on a card or a leader, and every card that leaves the field is seen to leave", () => {
  test.setTimeout(120_000);
  const seen = { hits: 0, destroyed: 0, single: 0, aimedAt: 0 };
  for (const [a, b, seed] of MATCHES) {
    let n = 0;
    for (const { action, events, before, after } of playMatch(a, b, seed)) {
      const at = `${a} – ${b} ${seed}, move ${n++}: ${JSON.stringify(action)} ${JSON.stringify(events)}`;
      const move = readMove(action, before, () => []);
      const scene = readScene(move, events, before, after);
      const hits = [...scene.closing, ...scene.hits].flat();

      expect(hits.length, at).toBe(events.filter((e) => e.damage || e.restore?.amount).length);
      // Nobody is hit twice at the same moment.
      for (const group of scene.hits) expect(new Set(group.map((h) => h.on)).size, at).toBe(group.length);

      const [then, now] = [cards(before, "field"), cards(after, "field")];
      for (const uid of scene.destroyed) expect(now, at).not.toContain(uid);
      const left = then.filter((uid) => !now.includes(uid) && !cards(after, "hand").includes(uid));
      const told = left.filter((uid) => scene.destroyed.has(uid) || scene.turned.some((t) => t.was === uid));
      expect(left.length - told.length, at).toBeLessThanOrEqual(count(events, "banish"));

      // An effect with one victim hits the one that was chosen for it.
      if (move.act === "choose" && move.at && "uid" in move.at && !move.secret) {
        const victims = [...hits.map((h) => h.on), ...scene.destroyed].filter((v) => typeof v === "number");
        if (new Set(victims).size === 1) {
          seen.single++;
          if (victims[0] === move.at.uid) seen.aimedAt++;
        }
      }
      seen.hits += hits.length;
      seen.destroyed += scene.destroyed.size;
    }
  }
  expect(seen.hits).toBeGreaterThan(200);
  expect(seen.destroyed).toBeGreaterThan(80);
  expect(seen).toMatchObject({ aimedAt: seen.single });
  expect(seen.single).toBeGreaterThan(10);
});

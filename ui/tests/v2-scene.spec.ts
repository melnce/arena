/** What the log and the animations make of a move, held against the engine over whole matches. No browser. */
import { expect, test } from "@playwright/test";
import type { EngineEvent, FullState } from "../src/types.ts";
import { readMove, type Move } from "../v2/src/model/moves.ts";
import { readScene, withGiven } from "../v2/src/model/scene.ts";
import { burned, playMatch, type Step } from "./v2-engine.ts";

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

/** A follower wherever it is by now: a dead one lies in the cemetery with the numbers it died with. */
const anywhere = (full: FullState, uid: number) =>
  (["a", "b"] as const)
    .flatMap((seat) => [...full.players[seat].field, ...full.players[seat].cemetery, ...full.players[seat].banished])
    .find((c) => c?.id === uid)!;

const attackOf = ({ action, before }: Step): Move | null => ("attack" in action ? readMove(action, before, () => []) : null);

test("what a Strike or a crest gives an attacker is known before the blow, also if it does not survive it", () => {
  test.setTimeout(120_000);
  const seen = { given: 0, gone: 0 };
  // Crest: Bergent gives Snowmen +1/+0, High-Spirited Marauder gives it to itself.
  for (const [a, b] of [["s11-rune-spell", "s11-forest-tempo"], ["s11-dragon-aggro", "s11-abyss-midrange"]] as const) {
    for (let seed = 1; seed <= 5; seed++) {
      for (const step of playMatch(a, b, seed)) {
        const move = attackOf(step);
        if (!move) continue;
        const at = `${a} against ${b}, seed ${seed}: ${JSON.stringify(step.action)} ${JSON.stringify(step.events)}`;
        const { uid } = move.by!;
        const { given } = readScene(move, step.events, step.before, step.after);
        // Both decks give nothing after the blow, so this is what it ends with.
        expect(anywhere(withGiven(step.before, given), uid).attack, at).toBe(anywhere(step.after, uid).attack);
        if (!given.length) continue;
        expect(given, at).toEqual([{ uid, attack: 1, defense: 0 }]);
        seen.given++;
        if (!cards(step.after, "field").includes(uid)) seen.gone++;
      }
    }
  }
  expect(seen.given).toBeGreaterThan(20);
  expect(seen.gone).toBeGreaterThan(10);
});

test("what was given is told apart from hits before the blow", () => {
  const isFight = (step: Step) => "attack" in step.action && step.action.attack.target !== "leader";
  const step = [...playMatch("wgp-sword-pirate", "wgp-forest-combo", 4242)].find(isFight)!;
  const { before, after, events } = step;
  const move = attackOf(step)!;
  const [by, at] = [move.by!.uid, (move.at as { uid: number }).uid];
  const blow = events.findIndex((e) => "combat" in e);
  type Fighter = { player: "a" | "b"; slot: number; attack: number; defense: number };
  const { attacker, defender } = events[blow]!.combat as { attacker: Fighter; defender: Fighter };
  const read = (first: EngineEvent[], combat: { attacker: Fighter; defender: Fighter }) =>
    readScene(move, [...first, { combat }, ...events.slice(blow + 1)], before, after).given;
  expect(read([], { attacker, defender })).toEqual([]);

  // A Strike that hits the target for 3 and heals it by 1, and gives the attacker +2/+2.
  const target = { player: defender.player, slot: defender.slot };
  const hits = [{ damage: { target, amount: 3, lethal: false } }, { restore: { target, amount: 1 } }];
  const stronger = { ...attacker, attack: attacker.attack + 2, defense: attacker.defense + 2 };
  expect(read(hits, { attacker: stronger, defender: { ...defender, defense: defender.defense - 2 } })).toEqual([
    { uid: by, attack: 2, defense: 2 },
  ]);
  // Both sides can be given something, and it can be less than nothing.
  const weaker = { ...defender, attack: defender.attack - 3 };
  expect(read(hits, { attacker: stronger, defender: { ...weaker, defense: weaker.defense - 2 } })).toEqual([
    { uid: by, attack: 2, defense: 2 },
    { uid: at, attack: -3, defense: 0 },
  ]);
  const plain = anywhere(before, by);
  const strong = { attack: plain.attack + 2, defense: plain.defense + 2, max_defense: plain.max_defense + 2 };
  expect(anywhere(withGiven(before, [{ uid: by, attack: 2, defense: 2 }]), by)).toEqual({ ...plain, ...strong });
});

test("a card that finds the hand full is told, with where it came from", () => {
  const seen = { drawn: 0, added: 0 };
  const matches = [
    ["s11-rune-spell", "s11-rune-spell", 9],
    ["meta-dragon-ramp", "wgp-portal-fusion", 4],
    ["meta-dragon-ramp", "wgp-portal-fusion", 6],
  ] as const;
  for (const [a, b, seed] of matches) {
    for (const { action, events, before, after } of playMatch(a, b, seed)) {
      const at = `${a} – ${b} ${seed}: ${JSON.stringify(action)} ${JSON.stringify(events)}`;
      const told = readScene(readMove(action, before, () => []), events, before, after).burned;
      expect(told.map(({ seat, card }) => ({ player: seat, card })), at).toEqual(burned(events));
      for (const seat of ["a", "b"] as const) {
        const his = told.filter((c) => c.seat === seat);
        const { deck, hand, field, cemetery } = before.players[seat];
        const from = (cards: Array<{ id: number } | null>) => (c: { id: number }) => cards.some((d) => d?.id === c.id);
        const gone = after.players[seat].cemetery.filter((c) => !from(cemetery)(c));
        // Nothing else in these matches goes from the deck straight to the cemetery.
        const straight = gone.filter(from(deck));
        expect(his.filter((c) => c.drawn).map((c) => c.card).sort(), at).toEqual(straight.map((c) => c.card).sort());
        const made = gone.filter((c) => !from([...deck, ...hand, ...field])(c)).map((c) => c.card);
        for (const { card } of his.filter((c) => !c.drawn)) expect(made, at).toContain(card);
        seen.drawn += straight.length;
        seen.added += his.length - straight.length;
      }
    }
  }
  expect(seen.drawn).toBeGreaterThan(5);
  expect(seen.added).toBeGreaterThan(1);
});

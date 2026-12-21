import { expect, test } from "@playwright/test";
import { lineTextFromSnaps, type LineSnap } from "../src/review-line.ts";
import type { NeutralAction, PlayerId } from "../src/types.ts";

function snap(opts: {
  board?: Record<string, string>;
  hand?: Record<string, string>;
  form?: Record<string, string>;
  modes?: string[];
  cards?: Record<string, string>;
}): LineSnap {
  return {
    nameOnBoard: (p: PlayerId, slot: number) => opts.board?.[`${p}${slot}`] ?? `slot ${slot}`,
    nameInHand: (p: PlayerId, pos: number) => opts.hand?.[`${p}${pos}`] ?? `card ${pos}`,
    playForm: (p: PlayerId, pos: number) => opts.form?.[`${p}${pos}`] ?? null,
    modeName: (i: number) => opts.modes?.[i] ?? null,
    cardName: (id: string) => opts.cards?.[id] ?? id,
  };
}

function text(actions: NeutralAction[], snaps: LineSnap | LineSnap[]): string {
  const list = Array.isArray(snaps) ? snaps : actions.map(() => snaps);
  return lineTextFromSnaps(actions, list);
}

test("line text covers play, evolve, attack, engage, fuse, enhance, crests, choices", () => {
  const s = snap({
    board: { a0: "Olivia", a1: "Bat", b0: "Ward", b1: "Mitilykket" },
    hand: { a0: "Olivia", a1: "Itsurugi & Taketsumi", a2: "Istyndet vs. Mitilykket", a3: "Spark", a4: "Host", a5: "Y", a6: "Z" },
    form: { a3: "enhanced" },
    modes: ["Drain", "Bane"],
    cards: { "90001110": "Crest of the Dragon" },
  });

  const cases: Array<{ name: string; actions: NeutralAction[]; want: string }> = [
    {
      name: "play",
      actions: [{ play: { player: "a", hand_pos: 0, card: "1" } }],
      want: "Olivia",
    },
    {
      name: "evolve",
      actions: [{ evolve: { player: "a", slot: 0, super: false } }],
      want: "evolve Olivia",
    },
    {
      name: "super-evolve",
      actions: [{ evolve: { player: "a", slot: 0, super: true } }],
      want: "super-evolve Olivia",
    },
    {
      name: "attack follower",
      actions: [{ attack: { player: "a", attacker_slot: 0, target: { slot: 0 } } }],
      want: "Olivia attacks Ward",
    },
    {
      name: "attack leader",
      actions: [{ attack: { player: "a", attacker_slot: 0, target: "leader" } }],
      want: "Olivia attacks the leader",
    },
    {
      name: "engage",
      actions: [{ engage: { player: "a", slot: 1 } }],
      want: "engage Bat",
    },
    {
      name: "fuse",
      actions: [{ fuse: { player: "a", host_pos: 4, partner_pos: [5, 6] } }],
      want: "fuse Host with Y and Z",
    },
    {
      name: "bonus pp",
      actions: [{ bonus_pp: { player: "a" } }],
      want: "use the bonus play point",
    },
    {
      name: "enhanced play",
      actions: [{ play: { player: "a", hand_pos: 3, card: "2" } }],
      want: "Spark (enhanced)",
    },
    {
      name: "choose mode",
      actions: [
        { play: { player: "a", hand_pos: 1, card: "3" } },
        { choose: { player: "a", option: { mode: 0 } } },
      ],
      want: "Itsurugi & Taketsumi (Drain)",
    },
    {
      name: "choose slot",
      actions: [
        { play: { player: "a", hand_pos: 2, card: "4" } },
        { choose: { player: "a", option: { slot: 1, player: "b" } } },
      ],
      want: "Istyndet vs. Mitilykket on Mitilykket",
    },
    {
      name: "crest choose",
      actions: [{ choose: { player: "a", option: { card: "90001110" } } }],
      want: "(Crest of the Dragon)",
    },
    {
      name: "skip end_turn and confirm",
      actions: [
        { play: { player: "a", hand_pos: 0, card: "1" } },
        { confirm: { player: "a" } },
        { end_turn: { player: "a" } },
      ],
      want: "Olivia",
    },
    {
      name: "pronoun after play",
      actions: [
        { play: { player: "a", hand_pos: 0, card: "1" } },
        { evolve: { player: "a", slot: 0, super: true } },
        { attack: { player: "a", attacker_slot: 0, target: "leader" } },
      ],
      want: "Olivia, super-evolve it, it attacks the leader",
    },
    {
      name: "merge same-attacker attacks",
      actions: [
        { attack: { player: "a", attacker_slot: 0, target: { slot: 0 } } },
        { attack: { player: "a", attacker_slot: 0, target: "leader" } },
      ],
      want: "Olivia attacks Ward and the leader",
    },
    {
      name: "merge consecutive leader attacks",
      actions: [
        { attack: { player: "a", attacker_slot: 0, target: "leader" } },
        { attack: { player: "a", attacker_slot: 1, target: "leader" } },
      ],
      want: "Olivia and Bat attack the leader",
    },
  ];

  expect(cases.length).toBeGreaterThanOrEqual(15);
  for (const c of cases) {
    expect(text(c.actions, s), c.name).toBe(c.want);
  }
});

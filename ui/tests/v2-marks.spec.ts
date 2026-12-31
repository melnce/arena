/** What a card can do and what protects it: the marks at its foot and the shapes around it. */
import { expect, test, type Page } from "@playwright/test";
import { openTable, startMatch } from "./v2-helpers.ts";

const POOLS = { deckA: "sword-pool", deckB: "forest-pool" };

type Look = { card?: string; kind?: string; traits?: string[]; printed_tags?: string[]; tribes?: string[]; attacks_per_turn?: number; damage_cap?: number };

/** A late table whose own field shows these cards instead. */
async function showField(page: Page, looks: Look[]): Promise<void> {
  await startMatch(page, { ...POOLS, seed: "101" });
  await page.evaluate((looks) => {
    const { act, botAction, full, match } = window.__arena2!;
    for (let n = 0; !full()!.players.a.field.some((c) => c?.kind === "follower"); n++) act(botAction("h0", String(n)));
    const { state } = match;
    const snap = structuredClone(state.get().snap!);
    const seat = snap.full.players.a;
    const sample = seat.field.find((c) => c?.kind === "follower")!;
    seat.field = looks.map((look, i) => ({
      ...structuredClone(sample),
      id: 9000 + i,
      traits: [],
      printed_tags: [],
      granted: [],
      tribes: [],
      attacks_per_turn: undefined,
      ...look,
    }));
    snap.board.a = [];
    state.set({ snap });
  }, looks);
  await expect(page.locator(".field[data-side='bottom'] .piece")).toHaveCount(looks.length);
}

const piece = (page: Page, slot: number) => page.locator(`.piece[data-ref="field:a:${slot}"]`);
const marks = (page: Page, slot: number) =>
  piece(page, slot).locator(".ability").evaluateAll((all) => all.map((el) => el.getAttribute("data-ability")));

test("each ability has its mark, and every picture loads", async ({ page }) => {
  await openTable(page);
  await showField(page, [
    { traits: ["bane"], attacks_per_turn: 3 },
    { traits: ["drain"], printed_tags: ["lastWords"] },
    { printed_tags: ["endOfTurn"] },
    { kind: "amulet", printed_tags: ["engage"], tribes: ["earth sigil"] },
    {},
  ]);
  expect(await marks(page, 0)).toEqual(["bane", "multiAttack"]);
  expect(await marks(page, 1)).toEqual(["drain", "lastWords"]);
  expect(await marks(page, 2)).toEqual(["timed"]);
  expect(await marks(page, 3)).toEqual(["engage", "earthSigil"]);
  expect(await marks(page, 4)).toEqual([]);
  await expect(piece(page, 0).locator('[data-ability="multiAttack"]')).toHaveText("×3");
  await expect(piece(page, 0)).toHaveAttribute("aria-label", /Bane, attacks 3 times per turn/);
  await expect
    .poll(() => page.locator(".ability img").evaluateAll((all) => all.every((img) => (img as HTMLImageElement).naturalWidth > 0)))
    .toBe(true);
});

test("the flag means the field: abilities that work in the hand or the deck do not count", async ({ page }) => {
  await openTable(page);
  await showField(page, [
    { card: "10404110", printed_tags: ["fanfare", "invoked", "startOfTurn"] }, // Sandalphon: "Activates in deck."
    { card: "10574110", printed_tags: ["startOfTurn"] }, // Slaus
    { card: "11032110", printed_tags: ["fanfare", "when"] }, // Leisurely Attendant: one in the hand, one on the field
    { card: "10522110", printed_tags: ["when"] }, // Swift Staffmaster: "When you draw this card"
  ]);
  expect([await marks(page, 0), await marks(page, 1), await marks(page, 2), await marks(page, 3)]).toEqual([[], ["timed"], ["timed"], []]);
});

/** The marks of a card that can be seen right now. */
const inSight = (page: Page, slot: number) =>
  piece(page, slot).evaluate((el) =>
    [...el.querySelectorAll(".ability")]
      .filter((mark) => {
        const { left, top, width, height } = mark.getBoundingClientRect();
        return mark.contains(document.elementFromPoint(left + width / 2, top + height / 2));
      })
      .map((mark) => mark.getAttribute("data-ability")),
  );

test("several marks take turns in one place, and stand side by side without motion", async ({ page }) => {
  await openTable(page);
  const all = ["bane", "drain", "lastWords", "timed"];
  await showField(page, [{ traits: ["bane", "drain"], printed_tags: ["lastWords", "endOfTurn"] }]);
  // The card lands first.
  await expect.poll(() => inSight(page, 0)).toHaveLength(1);
  // One second each, once round and on into the second round.
  for (let second = 0; second < 6; second++) {
    await page.evaluate((ms) => {
      for (const animation of document.querySelector(".abilities-strip")!.getAnimations()) {
        animation.pause();
        animation.currentTime = ms;
      }
    }, second * 1000 + 500);
    expect(await inSight(page, 0), `after ${second} s`).toEqual([all[second % all.length]]);
  }

  await page.evaluate(() => document.querySelector(".abilities-strip")!.getAnimations().forEach((a) => a.play()));
  await page.emulateMedia({ reducedMotion: "reduce" });
  await expect.poll(() => inSight(page, 0)).toEqual(all);
});

test("each state draws its own shape, and all of them together leave the numbers free", async ({ page }) => {
  await openTable(page);
  const STATES = {
    ward: ["ward", "Ward"],
    barrier: ["barrier", "Barrier"],
    ambush: ["ambush", "Ambush"],
    aura: ["aura", "Aura"],
    intimidate: ["intimidate", "Intimidate"],
    cantBeDestroyedByAbilities: ["indestructible", "can't be destroyed by abilities"],
    cantAttack: ["locked", "can't attack"],
  };
  const traits = Object.keys(STATES);
  for (const group of [traits.slice(0, 4), traits.slice(4)]) {
    await showField(page, group.map((t) => ({ traits: [t] })));
    for (const [slot, trait] of group.entries()) {
      const [shape, label] = STATES[trait as keyof typeof STATES];
      const drawn = await piece(page, slot).locator(".state").evaluateAll((el) => el.map((e) => e.getAttribute("data-state")));
      expect(new Set(drawn)).toEqual(new Set([shape]));
      await expect(piece(page, slot)).toHaveAttribute("aria-label", new RegExp(label!));
    }
  }
  await showField(page, [{ traits: [...traits, "bane"], damage_cap: 3 }]);
  await expect(piece(page, 0).locator(".damage-cap")).toHaveText("≤3");
  const covered = await piece(page, 0).evaluate((el) =>
    [".stat--attack", ".stat--defense", ".damage-cap b", ".ability"].filter((selector) => {
      const box = el.querySelector(selector)!.getBoundingClientRect();
      const { left, top, width, height } = box;
      // Shapes let the pointer through, so ask the painter instead: nothing later in the card may lie on it.
      const all = [...el.querySelectorAll<HTMLElement | SVGElement>(".state, .stat, .damage-cap, .abilities")];
      const own = all.findIndex((other) => other.contains(el.querySelector(selector)));
      return all.slice(own + 1).some((other) => {
        const o = other.getBoundingClientRect();
        const x = left + width / 2;
        const y = top + height / 2;
        return x > o.left && x < o.right && y > o.top && y < o.bottom;
      });
    }),
  );
  expect(covered).toEqual([]);
});

test("attacks per turn and the most damage at a time come from the engine", async ({ page }) => {
  await openTable(page);
  const wanted = { attacks: /attack (\d) times per turn/i, cap: /take more than (\d+) damage at a time/i };
  const found = new Set<string>();
  for (let seed = 100; seed < 112 && found.size < 2; seed++) {
    await startMatch(page, { ...POOLS, seed: String(seed) });
    for (const what of ["cap", "attacks"] as const) {
      if (found.has(what)) continue;
      // On to a follower that has it, if this match brings one.
      const at = await page.evaluate((what) => {
        const { act, botAction, full, match } = window.__arena2!;
        while (match.state.get().canUndo) match.undo();
        for (let n = 0; n < 400 && full()!.phase !== "terminal"; n++) {
          for (const player of ["a", "b"] as const) {
            for (const [slot, c] of full()!.players[player].field.entries()) {
              const { attacks_per_turn, damage_cap } = (c ?? {}) as { attacks_per_turn?: number; damage_cap?: number };
              const value = what === "cap" ? damage_cap : attacks_per_turn;
              if (value != null) return { ref: `field:${player}:${slot}`, card: c!.card, value };
            }
          }
          act(botAction("h0", String(n)));
        }
        return null;
      }, what);
      if (!at) continue;
      const shown = page.locator(`.piece[data-ref="${at.ref}"] ${what === "cap" ? ".damage-cap" : '[data-ability="multiAttack"]'}`);
      await expect(shown).toHaveText(`${what === "cap" ? "≤" : "×"}${at.value}`);
      const box = await page.locator(`.piece[data-ref="${at.ref}"]`).boundingBox();
      await page.mouse.move(box!.x + box!.width / 2, box!.y + box!.height / 3);
      const text = (await page.locator(".reader").textContent()) ?? "";
      const printed = text.match(wanted[what])?.[1];
      // A follower that got its attacks from another card does not print them.
      if (printed) expect(Number(printed)).toBe(at.value);
      if (printed || what === "attacks") found.add(what);
    }
  }
  expect([...found].sort()).toEqual(["attacks", "cap"]);
});

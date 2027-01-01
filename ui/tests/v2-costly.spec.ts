/** The turns that cost most, over all matches: what the list says of each, what it leaves out, and how it is filled. */
import { readFileSync } from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { expect, test, type Page } from "@playwright/test";
import type { GameCapture } from "../src/captures.ts";
import { makeGameFromLog } from "../src/review-driver.ts";
import { createStore } from "../v2/src/lib/store.ts";
import { gistOf, type Gist } from "../v2/src/model/gist.ts";
import { lineOfPlay } from "../v2/src/model/log.ts";
import { compareDecision, type Compared } from "../v2/src/model/review.ts";
import { openTable, SCREENS } from "./v2-helpers.ts";
import { inRecord, openHistory, played, putAway, record, reviewed } from "./v2-records.ts";

const button = (page: Page, name: string) => page.getByRole("button", { name, exact: true });
const rows = (page: Page) => page.locator(".costly");
const total = (page: Page) => page.locator(".history-head p");
const note = (page: Page) => page.locator(".unreviewed");
const keyOf = ({ game_id, session_id }: GameCapture) => `${game_id}-${session_id}`;
const costs = (by: Record<number, number>) => (turn: number) => ({ cost: by[turn] ?? 0 });

async function openCostly(page: Page): Promise<void> {
  await openHistory(page);
  await page.getByRole("tab", { name: "Costly turns" }).click();
  await expect(page.getByRole("dialog", { name: "Costly turns" })).toBeVisible();
}

test.describe("on a tablet", () => {
  test.use({ viewport: { width: 1180, height: 820 }, hasTouch: true, timezoneId: "Europe/Zurich" });

  test("the most expensive first, of the matches that are looked for", async ({ page }) => {
    await page.clock.setFixedTime("2026-12-29T12:00:00.000Z");
    const errors = await openTable(page);
    const pirates = record({ ...played(5), created: "2026-12-28T17:05:00.000Z" }, 1);
    const spells = record({ ...played(2, "wgp-rune-test-subject"), winner: "b", created: "2026-12-29T09:30:00.000Z" }, 2);
    const earlier = record({ ...played(4), patch: "2026-10-28", created: "2026-11-02T10:00:00.000Z" }, 3);
    const waits = record({ ...played(6), created: "2026-12-27T10:00:00.000Z" }, 4);
    // The bot began, and you left before your first turn was over. There is nothing to review in it.
    const begun = played(8, undefined, undefined, "b");
    const ended = begun.actions.findIndex((step) => "end_turn" in step);
    const left = record({ ...begun, first: "b", actions: begun.actions.slice(0, ended + 2), winner: null, final: false }, 5);
    await putAway(page, [
      reviewed(pirates, costs({ 1: 0.0199, 3: 0.04, 5: 0.2, 7: 0.111, 8: -0.3 })),
      reviewed(spells, costs({ 4: 0.111 })),
      reviewed(earlier, costs({ 2: 0.5 })),
      waits,
      left,
    ]);
    await openCostly(page);
    const told = () =>
      rows(page).evaluateAll((all) =>
        all.map((row) => [row.querySelector(".costly-loss")!, ...row.querySelectorAll(".costly-where b, .costly-when, .costly-deck")].map((el) => el.textContent)),
      );
    const [pirate, rune, forest] = ["Pirate Sword", "Test Subject Rune", "Combo Forest"];
    // Of two that cost the same, the one from the later match comes first.
    expect(await told()).toEqual([
      ["-20 %", "Turn 5", "Yesterday, 18:05, won", pirate, forest],
      ["-11 %", "Turn 4", "Today, 10:30, lost", rune, forest],
      ["-11 %", "Turn 7", "Yesterday, 18:05, won", pirate, forest],
      ["-4 %", "Turn 3", "Yesterday, 18:05, won", pirate, forest],
    ]);
    await expect(total(page)).toHaveText("4 turns");
    await expect(note(page)).toHaveText("1 match has not been reviewed yet. Review it");

    await page.getByLabel("Your deck").selectOption({ label: "Test Subject Rune (1)" });
    await expect(total(page)).toHaveText("1 turn");
    await expect(note(page)).toHaveCount(0);
    await page.getByRole("radio", { name: "Won" }).click();
    await expect(rows(page)).toHaveCount(0);
    await expect(page.locator(".history-days")).toHaveText("No such match.");
    // The same matches in the other list, and back.
    await page.getByRole("radio", { name: "Lost" }).click();
    await page.getByRole("tab", { name: "Match history" }).click();
    await expect(page.locator(".past")).toHaveCount(1);
    await expect(total(page)).toHaveText("You won 0 of 1, 0 %");
    await page.getByRole("tab", { name: "Costly turns" }).click();
    await page.getByRole("radio", { name: "All" }).click();
    await page.getByLabel("Your deck").selectOption("");
    await page.getByLabel("Patch").selectOption({ label: "All patches (5)" });
    await expect(rows(page).first().locator(".costly-loss")).toHaveText("-50 %");
    await expect(total(page)).toHaveText("5 turns");
    // It opens as it was left, for as long as the page is open.
    await page.keyboard.press("Escape");
    await button(page, "Match history").click();
    await expect(rows(page)).toHaveCount(5);
    expect(errors).toEqual([]);
  });

  test("nothing found: it says whether there was nothing to find", async ({ page }) => {
    const errors = await openTable(page);
    const [first, second] = [record(played(5), 1), record(played(6), 2)];
    await putAway(page, [first, second]);
    await openCostly(page);
    // Only matches without a review: that is all there is to say.
    await expect(note(page)).toContainText("2 matches have not been reviewed yet.");
    await expect(page.locator(".history-empty")).toHaveCount(0);
    await page.keyboard.press("Escape");
    await putAway(page, [reviewed(first, costs({ 3: 0.01, 4: -0.1 })), reviewed(second, costs({}))]);
    await button(page, "Match history").click();
    await expect(page.locator(".history-days")).toHaveText("No turn here cost you anything.");
    await expect(total(page)).toHaveText("");
    expect(errors).toEqual([]);
  });

  test("the matches without a review get one, one after the other, and what has been found stays found", async ({ page }) => {
    test.setTimeout(180_000);
    const errors = await openTable(page);
    // The shortest there are, for the sake of time.
    const matches = Array.from({ length: 12 }, (_, i) => record(played(i + 1), i + 1)).sort((a, b) => a.actions.length - b.actions.length);
    const [none, half] = [matches[0]!, matches[1]!];
    // Another bot has begun it. What that one has found is of no use to this one.
    const { review } = reviewed(half, costs({ 1: 0.9, 2: 0.9 }));
    const begun = { ...half, review: { ...review!, turns: review!.turns.slice(0, 2) } };
    // Under the rules of today this one breaks off. Its review could not be kept.
    const file = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "match-under-old-rules.json");
    const old = JSON.parse(readFileSync(file, "utf8")) as GameCapture;
    const nonsense = { attack: { player: "a", attacker_slot: 4, target: "leader" } } as const;
    const broken = record({ ...old, final: true, review: undefined, actions: old.actions.map((step, i) => (i === 30 ? nonsense : step)) }, 20);
    await putAway(page, [none, begun, broken]);
    await page.evaluate(() => window.__arena2!.quickReviews());
    await openCostly(page);
    await expect(rows(page)).toHaveCount(2);
    const reviews = async () => new Map((await inRecord(page)).map(({ capture }) => [keyOf(capture), capture.review]));

    await button(page, "Review them").click();
    await expect(note(page)).toContainText(/Looking at turn 4 of \d+\. You can play meanwhile\./, { timeout: 60_000 });
    await button(page, "Stop").click();
    await expect(note(page)).toHaveText("3 matches have not been reviewed yet. Review them");
    const keys = [keyOf(none), keyOf(begun)];
    // The latest comes first.
    const [first, second] = none.created > begun.created ? keys : keys.toReversed();
    await expect.poll(async () => (await reviews()).get(first!)?.turns.length ?? 0).toBeGreaterThan(2);
    const soFar = (await reviews()).get(first!)!;
    expect(new Set(soFar.turns.map(({ turn }) => turn)).size).toBeLessThan(soFar.total);

    // It goes on when the list is closed, and stands in it when it is opened again.
    await button(page, "Review them").click();
    await button(page, "Close").click();
    const found = async () => [...(await reviews()).values()].reduce((sum, review) => sum + (review?.turns.length ?? 0), 0);
    const closed = await found();
    await expect.poll(found, { timeout: 60_000 }).toBeGreaterThan(closed);
    await button(page, "Match history").click();
    await expect(page.locator(".toast")).toHaveText("1 match could not be reviewed.", { timeout: 120_000 });
    await expect(note(page)).toHaveText("1 match has not been reviewed yet. Review it");

    const after = await reviews();
    // Taken up where it was left, not begun again.
    expect(after.get(first!)!.turns.slice(0, soFar.turns.length)).toEqual(soFar.turns);
    for (const key of [first!, second!]) {
      const { total, turns, mulligan } = after.get(key)!;
      expect([new Set(turns.map(({ turn }) => turn)).size, mulligan != null]).toEqual([total, true]);
    }
    expect(after.get(keyOf(broken))).toBeUndefined();
    const dear = [first!, second!].flatMap((key) => after.get(key)!.turns.filter(({ cost }) => cost >= 0.02).map(({ at }) => `${key} ${at}`));
    await expect(rows(page)).toHaveCount(dear.length);
    expect((await rows(page).evaluateAll((all) => all.map((row) => row.getAttribute("data-turn")))).sort()).toEqual(dear.sort());
    expect(errors).toEqual([]);
  });

  test("the words of the record are read as the moves they were, whatever the deck", async ({ page }) => {
    const decks = [
      ["wgp-sword-pirate", "wgp-forest-combo"], ["wgp-rune-test-subject", "wgp-portal-fusion"], ["s11-portal-puppet-artifact", "s11bot-portal-extinction"],
      ["meta-haven-amulet", "meta-abyss-midrange"], ["s11-rune-spell", "wgp-sword-pirate"], ["meta-abyss-midrange", "meta-haven-amulet"],
      ["wgp-forest-combo", "wgp-rune-spell"], ["s11bot-portal-extinction", "s11-rune-spell"],
    ] as const;
    // In every other one the bot begins, and you have the extra play point.
    const matches = decks.map(([a, b], i) => {
      const first = i % 2 ? "b" : "a";
      return reviewed(record({ ...played(i + 1, a, b, first), first }, i + 1), () => ({ cost: 0.05 }));
    });
    const byEngine = matches.flatMap((match) =>
      match.review!.turns.map(({ at, human, bot }) => {
        const game = makeGameFromLog(match.seed, JSON.stringify(match.deckA), JSON.stringify(match.deckB), match.first, match.actions, at);
        const lines = compareDecision(lineOfPlay(game, human), lineOfPlay(game, bot), { you: null, better: null });
        game.free();
        return { key: `${keyOf(match)} ${at}`, ...lines };
      }),
    );
    const errors = await openTable(page);
    await putAway(page, matches);
    await openCostly(page);
    const inWords = await page.evaluate(() =>
      window.__arena2!.history.state.get().matches!.flatMap(({ key, losses }) => losses.map(({ startAt, you, better }) => ({ key: `${key} ${startAt}`, you, better }))),
    );
    const sorted = <T extends { key: string }>(all: T[]) => all.sort((a, b) => a.key.localeCompare(b.key));
    const moves = byEngine.flatMap(({ you, better }) => [...you, ...better]);
    expect(moves.length).toBeGreaterThan(250);
    const acts = new Set(moves.map(({ act }) => act));
    expect([...acts].sort()).toEqual(["attack", "bonus", "engage", "evolve", "fuse", "play", "super"]);
    expect(moves.some(({ form }) => form)).toBe(true);
    expect(moves.some(({ at }) => at.length > 1)).toBe(true);
    expect(sorted(inWords)).toEqual(sorted(byEngine));
    expect(errors).toEqual([]);
  });
});

test("on every screen the list keeps to its lines, and grows as you go down", async ({ page }) => {
  await openTable(page);
  const matches = [1, 2, 3, 4, 5, 6].map((seed) => {
    const match = record(played(seed, seed % 2 ? "s11-portal-puppet-artifact" : "wgp-sword-pirate", "s11bot-portal-extinction"), seed);
    const review = (turn: number) => ({ cost: 0.02 + 0.03 * turn, missed_lethal: turn % 3 === 0 });
    return reviewed(seed === 3 ? { ...match, source: "ranked" } : match, review);
  });
  await putAway(page, [...matches, record(played(7), 7)]);
  await openCostly(page);
  const all = matches.flatMap(({ review }) => review!.turns).length;
  expect(all).toBeGreaterThan(40);
  await expect(total(page)).toHaveText(`${all} turns`);
  for (const [width, height] of SCREENS) {
    await page.setViewportSize({ width, height });
    const faults = await page.evaluate(() => {
      const out: string[] = [];
      const box = (el: Element) => el.getBoundingClientRect();
      const inside = (el: Element, frame: Element) => {
        const [a, b] = [box(el), box(frame)];
        if (a.left < b.left - 1 || a.right > b.right + 1 || a.top < b.top - 1 || a.bottom > b.bottom + 1) out.push(`${el.className || el.textContent} sticks out`);
      };
      const list = document.querySelector(".history-days")!;
      if (list.scrollWidth > list.clientWidth) out.push("the list is too wide");
      if (list.clientHeight < innerHeight * 0.4) out.push("the list is too low");
      for (const el of document.querySelectorAll('[role="tab"]')) if (box(el).height < 30) out.push(`${el.textContent} is too low for a finger`);
      for (const el of document.querySelectorAll(".unreviewed > *")) inside(el, document.querySelector(".unreviewed")!);
      for (const row of [...document.querySelectorAll(".costly")].slice(0, 12)) {
        const parts = [...row.querySelectorAll(":scope > *, .deed, button")];
        for (const el of parts) inside(el, row);
        for (const el of row.querySelectorAll("button")) if (box(el).height < 30) out.push("a button is too low for a finger");
        const [loss, where, gist, buttons] = [...row.children].map(box);
        const apart = (a: DOMRect, b: DOMRect) => a.right <= b.left + 1 || b.right <= a.left + 1 || a.bottom <= b.top + 1 || b.bottom <= a.top + 1;
        for (const [a, b] of [[loss, where], [loss, gist], [where, gist], [where, buttons], [gist, buttons], [loss, buttons]]) {
          if (!apart(a!, b!)) out.push("parts of a line lie on each other");
        }
      }
      return out;
    });
    expect(faults, `${width} × ${height}`).toEqual([]);
  }
  await expect(rows(page)).toHaveCount(25);
  const list = page.locator(".history-days");
  await list.evaluate((el) => (el.scrollTop = el.scrollHeight));
  await expect(rows(page)).toHaveCount(Math.min(50, all));
  // A turn from far down is where the list opens again.
  const far = rows(page).nth(40);
  const key = await far.getAttribute("data-turn");
  await far.getByRole("button", { name: "Watch what the bot would play" }).click();
  await button(page, "Back to the list").click();
  const back = page.locator('.costly[aria-current="true"]');
  await expect(back).toHaveAttribute("data-turn", key!);
  await expect(back).toBeInViewport();
});

test("a turn in short: what only one of the two did, and with what", () => {
  const move = (text: string): Compared => {
    const [act, name = "", form = null] = text.split(" ");
    return { act, form, who: { name }, seat: "a", key: 0, at: [], only: true } as unknown as Compared;
  };
  const read = (you: string[], better: string[]) => {
    const tell = ({ deeds, attacks, extra }: Gist) => [
      ...deeds.map(({ who, acts, form, times }) => [who.name, acts.join("+"), form, times > 1 && `×${times}`].filter(Boolean).join(" ")),
      ...(extra ? ["+1"] : []),
      ...(attacks == null ? [] : [`${attacks} attacks`]),
    ];
    const gist = gistOf({ you: you.map(move), better: better.map(move) });
    return gist && [tell(gist.you), tell(gist.better)];
  };
  // In another order, or at other targets, it is the same.
  expect(read(["play x", "attack y", "play z"], ["play z", "play x", "attack x"])).toBeNull();
  expect(read(["play x", "play y"], ["play y", "evolve y", "attack y"])).toEqual([["x play", "0 attacks"], ["y evolve", "1 attacks"]]);
  // One card, whatever was done with it, and how often if it was more than one.
  expect(read([], ["play x", "evolve x", "play y", "play y", "super y"])).toEqual([[], ["x play+evolve", "y play+play+super ×2"]]);
  expect(read(["play x"], ["play x enhance"])).toEqual([["x play"], ["x play enhance"]]);
  expect(read(["fuse x"], ["engage x"])).toEqual([["x fuse"], ["x engage"]]);
  // Pressed twice, the extra play point is not used.
  expect(read(["bonus", "play x"], ["bonus", "play x", "bonus"])).toEqual([["+1"], []]);
  // What follows luck is another decision.
  const later = { ...move("play y"), later: true };
  expect(gistOf({ you: [move("play x")], better: [move("play x"), later] })).toBeNull();
});

test("several changes at once are one for whoever looks on", () => {
  const store = createStore({ a: 1, b: 1 });
  const seen: Array<{ a: number; b: number }> = [];
  store.subscribe(() => seen.push(store.get()));
  store.atOnce(() => {
    store.set({ a: 2 });
    store.atOnce(() => store.set({ b: 2 }));
    expect(store.get()).toEqual({ a: 2, b: 2 });
  });
  expect(seen).toEqual([{ a: 2, b: 2 }]);
  store.atOnce(() => store.set({ a: 2 }));
  expect(seen.length).toBe(1);
  // Whatever goes wrong in between, nobody is left behind.
  expect(() =>
    store.atOnce(() => {
      store.set({ a: 3 });
      throw new Error("in between");
    }),
  ).toThrow("in between");
  store.set({ b: 3 });
  expect(seen.slice(1)).toEqual([{ a: 3, b: 2 }, { a: 3, b: 3 }]);
});

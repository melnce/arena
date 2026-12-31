/** A card that finds the hand full, on the table: yours is there to be read, of the bot's you see the back. */
import { expect, test, type Page } from "@playwright/test";
import type { PlayerId } from "../src/types.ts";
import { burned, comesUp, type Step } from "./v2-engine.ts";
import { advance, openTable, SCREENS, startMatch } from "./v2-helpers.ts";

const RUNE = "s11-rune-spell";
const FOREST = "s11-forest-tempo";

/** The move with which a card of this player burns. */
const burnsOf = (player: PlayerId) => ({ events }: Step) => burned(events).find((c) => c.player === player)?.card ?? null;

type Place = { deckA: string; deckB: string; seed: string; n: number };

/** The match against the bot after `n` moves, and back to your last decision. A step on shows what came after it. */
async function stepBack(page: Page, { n, ...match }: Place, you: "both sides" | PlayerId = "both sides"): Promise<void> {
  await startMatch(page, match);
  await advance(page, n);
  await page.evaluate((you) => {
    const { match } = window.__arena2!;
    const session = match.session!;
    for (const step of session.past) step.human = you === "both sides" || Object.values(step.action)[0].player === you;
    Object.assign(session.cfg, { mode: "vs-bot", humanSide: "a", hideBotHand: true });
    match.refresh();
    match.undo();
  }, you);
}

const stepOn = (page: Page) => page.evaluate(() => window.__arena2!.match.redo());
const animate = (page: Page, rate = 1) =>
  page.evaluate((rate) => {
    window.__arena2!.settings.change({ animations: "normal" });
    window.__arena2!.playback.rate = rate;
  }, rate);
const cards = (page: Page) => page.locator(".burning-card");

test("yours is held up over the end of your hand for long enough to be read, and keeps nobody waiting", async ({ page }) => {
  const { card, ...place } = comesUp(RUNE, FOREST, burnsOf("a"));
  const errors = await openTable(page);
  await stepBack(page, place);
  await animate(page);
  const seen = await page.evaluate(async () => {
    const { match, playback } = window.__arena2!;
    const all = (what: string) => [...document.querySelectorAll<HTMLElement>(what)];
    const until = async (is: () => boolean) => {
      while (!is()) await new Promise(requestAnimationFrame);
      return performance.now();
    };
    match.redo();
    const came = await until(() => all(".burning-card").length > 0);
    await until(() => !playback.state.get().busy);
    const there = all(".burning-card").length;
    await until(() => performance.now() > came + 600);
    const [held, last] = [".burning-card", ".hand[data-side=bottom] > :last-child"].map((el) => all(el)[0]!.getBoundingClientRect());
    const name = all(".burning-card .card-image-name")[0]!.textContent;
    const broke = await until(() => Number(getComputedStyle(all(".burning-light")[0]!).opacity) > 0);
    await until(() => all(".burning").length === 0);
    return { there, name, stood: broke - came, aside: held!.right - last!.right, over: last!.top - held!.bottom, high: held!.height };
  });
  const line = page.locator(".feed .burned").last();
  await expect(line).toHaveAttribute("data-read", card);
  await expect(line.locator("b")).toHaveText(seen.name!);
  expect(seen.there).toBe(1);
  expect(seen.stood).toBeGreaterThan(1500);
  expect(Math.abs(seen.aside)).toBeLessThan(2);
  // Its foot reaches a little into the hand, as in the game.
  expect(seen.over).toBeLessThan(0);
  expect(seen.over).toBeGreaterThan(-0.2 * seen.high);

  // It stays while you go on, and goes with a step back.
  await page.evaluate(() => window.__arena2!.match.undo());
  await stepOn(page);
  await expect(cards(page)).toHaveCount(1);
  await page.waitForFunction(() => window.__arena2!.playback.mayAct);
  await page.evaluate(() => window.__arena2!.act(window.__arena2!.legal().find((a) => "play" in a)!));
  await expect(cards(page)).not.toHaveCount(0);
  await page.keyboard.press("Control+z");
  expect(await cards(page).count()).toBe(0);
  expect(errors).toEqual([]);
});

test("of the bot's you see only the back", async ({ page }) => {
  const { card: _, ...place } = comesUp(RUNE, RUNE, burnsOf("b"));
  const errors = await openTable(page);
  await stepBack(page, place);
  await animate(page);
  await page.evaluate(() => {
    const seen = new Set<string>();
    Object.assign(window, { seen });
    const look = () => document.querySelectorAll(".burning").forEach((el) => seen.add(el.outerHTML));
    new MutationObserver(look).observe(document.querySelector(".stage")!, { childList: true, subtree: true, attributes: true });
  });
  await stepOn(page);
  await expect(cards(page).locator(".card-back")).toHaveCount(1);
  await expect(cards(page)).toHaveCount(0);
  const seen = await page.evaluate(() => [...(window as never as { seen: Set<string> }).seen]);
  expect(seen.length).toBeGreaterThan(0);
  for (const html of seen) expect(html).not.toMatch(/<img|data-card|data-read|card-image|Burned/);
  expect(errors).toEqual([]);
});

test("Skip does not take it away, and does not show it twice", async ({ page }) => {
  const { card: _, ...place } = comesUp(RUNE, FOREST, burnsOf("a"));
  await openTable(page);
  await stepBack(page, place);
  // At this speed a move can be skipped at any moment.
  await animate(page, 0.02);
  const skip = () => page.evaluate(() => window.__arena2!.playback.finish());

  // Skipped before it came to that: this time the move gets nowhere.
  await page.evaluate(() => {
    const { playback } = window.__arena2! as unknown as { playback: { performer: { play(): Promise<void> } } };
    const { performer } = playback;
    const { play } = performer;
    performer.play = () => ((performer.play = play), new Promise(() => {}));
  });
  await stepOn(page);
  expect(await cards(page).count()).toBe(0);
  await skip();
  await expect(cards(page)).toHaveCount(1);
  await expect(cards(page)).toHaveCount(0);

  // Skipped while it stands there.
  await page.evaluate(() => window.__arena2!.match.undo());
  await stepOn(page);
  await expect(cards(page)).toHaveCount(1);
  await cards(page).evaluate((el) => (el.dataset.first = ""));
  await skip();
  await expect(cards(page)).toHaveCount(1);
  await expect(cards(page)).toHaveAttribute("data-first", "");
  await expect(cards(page)).toHaveCount(0);
});

test("the bot's next move leaves you time to see what its last one burned of yours", async ({ page }) => {
  test.setTimeout(90_000);
  const { n, card: _, ...match } = comesUp("wgp-rune-spell", RUNE, (step) => {
    const [kind, { player }] = Object.entries(step.action)[0] as [string, { player: PlayerId }];
    return player === "b" && kind !== "end_turn" ? burnsOf("a")(step) : null;
  }, 7);
  await openTable(page);
  await stepBack(page, { ...match, n: n + 1 }, "a");
  await animate(page, 8);
  const waited = await page.evaluate(async (n) => {
    const { match, playback } = window.__arena2!;
    let [came, next] = [0, 0];
    type Performer = { play(step: { to: { played: readonly unknown[] } }, ...rest: unknown[]): Promise<void> };
    const { performer } = playback as unknown as { performer: Performer };
    const play = performer.play.bind(performer);
    performer.play = (step, ...rest) => {
      const { length } = step.to.played;
      // The one that burns it comes at a quarter of the speed, so a slow machine adds little to it.
      playback.rate = length === n - 1 ? 0.25 : 8;
      if (length === n + 1) next = performance.now();
      return play(step, ...rest);
    };
    match.redo();
    while (!next) {
      if (!came && document.querySelector(".burning[data-side=bottom]")) came = performance.now();
      await new Promise((go) => setTimeout(go, 5));
    }
    return came && (next - came) * 0.25;
  }, n);
  // The rest of the move is over after some 300 ms.
  expect(waited).toBeGreaterThan(850);
});

test("without animations it is simply there for a while, clear of the leader on every screen", async ({ page }) => {
  test.setTimeout(90_000);
  const { card: _, ...place } = comesUp(RUNE, FOREST, burnsOf("a"));
  await openTable(page);
  await stepBack(page, place);
  await stepOn(page);
  expect(await cards(page).count()).toBe(1);
  const scripted = () => document.getAnimations().filter((a) => !(a instanceof CSSAnimation) && !(a instanceof CSSTransition)).length;
  expect(await page.evaluate(scripted)).toBe(0);
  await expect(cards(page)).toHaveCount(0);

  for (const [width, height] of SCREENS) {
    await page.setViewportSize({ width, height });
    await page.evaluate(() => window.__arena2!.match.undo());
    await stepOn(page);
    const held = (await cards(page).boundingBox())!;
    const at = `${width} × ${height}: ${JSON.stringify(held)}`;
    expect(held.x >= 0 && held.y >= 0 && held.x + held.width <= width + 1 && held.y + held.height <= height, at).toBe(true);
    for (const thing of await page.locator(".leader, .orb, .dial-button, .field[data-side=top]").all()) {
      const box = (await thing.boundingBox())!;
      const apart =
        box.x >= held.x + held.width - 3 || box.x + box.width <= held.x + 3 || box.y >= held.y + held.height - 3 || box.y + box.height <= held.y + 3;
      expect(apart, `${at} covers ${await thing.getAttribute("class")} ${JSON.stringify(box)}`).toBe(true);
    }
  }
});

test("with both hands open both players' cards are shown", async ({ page }) => {
  const { card: _, ...place } = comesUp(RUNE, RUNE, burnsOf("b"));
  await openTable(page);
  await startMatch(page, place);
  await advance(page, place.n - 1);
  await expect(cards(page)).toHaveCount(0);
  await advance(page, 1, place.n - 1);
  const line = page.locator(".feed .burned").last();
  await expect(cards(page).locator(".card-image-name")).toHaveText((await line.locator("b").textContent())!);
  await expect(line).toContainText("Red’s hand was full");
  const [held, hand] = [(await cards(page).boundingBox())!, (await page.locator(".hand[data-side=top] > :last-child").boundingBox())!];
  expect(Math.abs(held.x + held.width - hand.x - hand.width)).toBeLessThan(2);
  expect(held.y - hand.y - hand.height).toBeLessThan(0);
  expect(held.y - hand.y).toBeGreaterThan(0.8 * hand.height);
});

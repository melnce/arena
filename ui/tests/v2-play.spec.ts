/**
 * Whole matches played by hand in the second client. After every move the position must be the one
 * the engine gives for that move, so a wrong target, a swallowed tap or a move made twice all fail.
 */
import { expect, test } from "@playwright/test";
import { finger, makeMove, mouse, openTable, startMatch, tableHash } from "./v2-helpers.ts";

const SCREENS = [
  { name: "desktop, mouse", width: 1600, height: 900, touch: false, deckA: "wgp-rune-test-subject", deckB: "meta-haven-evo", seed: "1002" },
  { name: "tablet, finger", width: 1280, height: 800, touch: true, deckA: "wgp-portal-fusion", deckB: "wgp-portal-artifact", seed: "1001" },
  { name: "phone on its side, finger", width: 915, height: 412, touch: true, deckA: "wgp-dragon-ramp", deckB: "wgp-rune-chimera", seed: "1004" },
  { name: "upright phone, finger", width: 412, height: 915, touch: true, deckA: "wgp-sword-pirate", deckB: "wgp-portal-highlander", seed: "1007" },
];

for (const screen of SCREENS) {
  test.describe(screen.name, () => {
    test.use({ viewport: { width: screen.width, height: screen.height }, hasTouch: screen.touch });

    test("a whole match by hand lands on the engine's position after every move", async ({ page }) => {
      test.setTimeout(240_000);
      const errors = await openTable(page);
      const hand = screen.touch ? await finger(page) : mouse(page);
      await startMatch(page, screen);
      const ways = new Set<string>();
      let moves = 0;
      for (; moves < 400; moves++) {
        const next = await page.evaluate((n) => {
          const { match, botAction } = window.__arena2!;
          const game = match.session!.game;
          if (game.phase() === "terminal") return null;
          const action = botAction("h0", String(n));
          const after = game.clone();
          after.apply(JSON.stringify(action));
          const hash = after.hash();
          after.free();
          return { action, hash };
        }, moves);
        if (!next) break;
        // Long enough for the last move to be drawn, short enough to catch a late click of the last tap.
        await page.waitForTimeout(40);
        const way = await makeMove(page, hand, next.action, moves);
        ways.add(way);
        await expect
          .poll(() => tableHash(page), { message: `move ${moves}: ${way} ${JSON.stringify(next.action)}`, timeout: 5000 })
          .toBe(next.hash);
      }
      await expect(page.locator(".dialog--result h1")).toBeVisible();
      expect(moves).toBeGreaterThan(40);
      expect([...ways]).toEqual(expect.arrayContaining(["play, drag", "aim, drag", "aim, two taps", "choose on the table", "end turn"]));
      expect(errors).toEqual([]);
    });
  });
}

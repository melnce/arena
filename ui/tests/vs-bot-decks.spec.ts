import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { expect, test, type Page } from "@playwright/test";
import { ART, artShot, openSettings } from "./helpers.ts";

const repo = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "../..");

function loadDeckStem(stem: string): Record<string, number> {
  const raw = JSON.parse(
    fs.readFileSync(path.join(repo, "oracle/decks", `${stem}.json`), "utf8"),
  ) as Record<string, number>;
  return raw;
}

function expandDeck(raw: Record<string, number>): string[] {
  const ids: string[] = [];
  for (const [id, n] of Object.entries(raw)) {
    for (let i = 0; i < n; i++) ids.push(id);
  }
  ids.sort();
  return ids;
}

const FOREST_ONLY = ["10011110", "10011120", "10011130", "10011210", "10012110", "10012120", "10012310"];
const RUNE_ONLY = ["10031110", "10031210", "10031310", "10031320", "10032110", "10032120", "10032310"];

async function boot(page: Page) {
  await page.goto("/old/");
  await expect(page.locator("#bundleMeta")).toContainText("cards", { timeout: 30_000 });
}

async function playerCardIds(page: Page) {
  return page.evaluate(() => {
    const full = window.__arena!.full() as {
      players: {
        a: {
          deck: Array<{ card: string }>;
          hand: Array<{ card: string }>;
          field: Array<{ card?: string } | null>;
          cemetery: Array<{ card: string }>;
        };
        b: {
          deck: Array<{ card: string }>;
          hand: Array<{ card: string }>;
          field: Array<{ card?: string } | null>;
          cemetery: Array<{ card: string }>;
        };
      };
    };
    const ids = (p: typeof full.players.a) => [
      ...p.deck.map((c) => c.card),
      ...p.hand.map((c) => c.card),
      ...p.cemetery.map((c) => c.card),
      ...p.field.filter((c): c is { card: string } => !!c && !!c.card).map((c) => c.card),
    ];
    return { a: ids(full.players.a), b: ids(full.players.b) };
  });
}

function expectDeck(ids: string[], only: string[], forbidden: string[]) {
  expect(ids.some((id) => only.includes(id))).toBeTruthy();
  expect(ids.some((id) => forbidden.includes(id))).toBeFalsy();
}

async function startVsBot(page: Page, human: "a" | "b" | "coin", seed: string) {
  await openSettings(page);
  await page.locator("#modeSelect").selectOption("vs-bot");
  await page.locator("#humanSideSelect").selectOption(human);
  await page.locator("#blueDeckSelect").selectOption("basic-forest");
  await page.locator("#redDeckSelect").selectOption("basic-rune");
  await page.locator("#seedInput").fill(seed);
  await page.locator("#firstSelect").selectOption("a");
  await page.locator("#startGameBtn").click();
  await expect(page.locator("#turnCounter")).toHaveAttribute("data-phase", /mulligan|main/, {
    timeout: 15_000,
  });
}

const WGP_MENU = [
  { id: "wgp-forest-combo", label: "Forest Combo (WGP)" },
  { id: "wgp-rune-test-subject", label: "Test Subject Rune (WGP)" },
  { id: "wgp-haven-bunny", label: "Bunny Haven (WGP)" },
  { id: "wgp-dragon-ramp", label: "Dragon Ramp (WGP)" },
  { id: "wgp-portal-fusion", label: "Fusion Portal (WGP)" },
  { id: "wgp-rune-dawnblossom", label: "Dawnblossom Rune (WGP)" },
  { id: "wgp-abyss-midrange", label: "Abyss Midrange (WGP)" },
  { id: "wgp-sword-pirate", label: "Pirate Sword (WGP)" },
  { id: "wgp-rune-earth", label: "Earth Rune (WGP)" },
  { id: "wgp-forest-tempo", label: "Forest Tempo (WGP)" },
  { id: "wgp-portal-artifact", label: "Artifact Portal (WGP)" },
  { id: "wgp-rune-chimera", label: "Chimera Rune (WGP)" },
  { id: "wgp-portal-highlander", label: "Highlander Portal (WGP)" },
  { id: "wgp-rune-spell", label: "Spell Rune (WGP)" },
] as const;

const OTHER_LEGAL_MENU = [
  { id: "basic-forest", label: "basic-forest" },
  { id: "basic-portal", label: "basic-portal" },
  { id: "basic-rune", label: "basic-rune" },
  { id: "meta-dragon-aggro", label: "meta-dragon-aggro" },
  { id: "meta-rune-crystal", label: "meta-rune-crystal" },
] as const;

const EXPECTED_MENU = [...WGP_MENU, ...OTHER_LEGAL_MENU];

test("deck menu lists only Rotation-legal decks, WGP first, and omits sidecars", async ({
  page,
}) => {
  await boot(page);
  await openSettings(page);
  const opts = await page.locator("#blueDeckSelect option").evaluateAll((els) =>
    (els as HTMLOptionElement[]).map((o) => ({ id: o.value, label: o.textContent ?? "" })),
  );
  const red = await page.locator("#redDeckSelect option").evaluateAll((els) =>
    (els as HTMLOptionElement[]).map((o) => ({ id: o.value, label: o.textContent ?? "" })),
  );
  expect(opts.map((o) => o.id)).not.toContain("POOLS");
  expect(opts.map((o) => o.id)).not.toContain("meta-pool");
  expect(opts.map((o) => o.id)).not.toContain("abyss-pool");
  expect(opts.map((o) => o.id)).not.toContain("pro-forest-lind");
  expect(opts.map((o) => o.id)).not.toContain("meta-forest-combo");
  expect(opts).toEqual([...EXPECTED_MENU]);
  expect(red).toEqual([...EXPECTED_MENU]);
  await artShot(page.locator(".deck-picker-row"), `${ART}/wgp_deck_menu.png`);
});

test("saved choice of a rotated-out deck falls back to the first menu deck", async ({
  page,
}) => {
  await page.addInitScript(() => {
    localStorage.setItem("svwb.deckA", "meta-haven-kukishiro");
    localStorage.setItem("svwb.deckB", "pro-forest-lind");
  });
  await boot(page);
  await openSettings(page);
  await expect(page.locator("#blueDeckSelect")).toHaveValue("wgp-forest-combo");
  await expect(page.locator("#redDeckSelect")).toHaveValue("wgp-forest-combo");
});

test("vs-bot: blue/red deck mapping stays fixed; labels follow human side", async ({ page }) => {
  test.setTimeout(90_000);
  await boot(page);
  await openSettings(page);
  await page.locator("#modeSelect").selectOption("hotseat");
  await expect(page.locator("#blueDeckLabel")).toHaveText("Blue (A):");
  await expect(page.locator("#redDeckLabel")).toHaveText("Red (B):");

  await startVsBot(page, "a", "1");
  await openSettings(page);
  await expect(page.locator("#blueDeckLabel")).toHaveText("Your deck (Blue A)");
  await expect(page.locator("#redDeckLabel")).toHaveText("Bot deck (Red B)");
  await expect(page.locator("#vsBotPolicyLabel")).toHaveText("Bot policy (Red B)");
  await artShot(page.locator(".deck-picker-row"), `${ART}/vs_bot_deck_labels.png`);
  expect(await page.evaluate(() => window.__arena!.humanSide())).toBe("a");
  const first = await playerCardIds(page);
  expectDeck(first.a, FOREST_ONLY, RUNE_ONLY);
  expectDeck(first.b, RUNE_ONLY, FOREST_ONLY);

  await page.locator("#humanSideSelect").selectOption("b");
  await expect(page.locator("#blueDeckLabel")).toHaveText("Bot deck (Blue A)");
  await expect(page.locator("#redDeckLabel")).toHaveText("Your deck (Red B)");
  await expect(page.locator("#vsBotPolicyLabel")).toHaveText("Bot policy (Blue A)");

  await startVsBot(page, "b", "2");
  await openSettings(page);
  await expect(page.locator("#blueDeckLabel")).toHaveText("Bot deck (Blue A)");
  await expect(page.locator("#redDeckLabel")).toHaveText("Your deck (Red B)");
  expect(await page.evaluate(() => window.__arena!.humanSide())).toBe("b");
  const second = await playerCardIds(page);
  expectDeck(second.a, FOREST_ONLY, RUNE_ONLY);
  expectDeck(second.b, RUNE_ONLY, FOREST_ONLY);
});

test("vs-bot coin: session human side matches post-start labels (no re-roll)", async ({ page }) => {
  test.setTimeout(180_000);
  await boot(page);
  await openSettings(page);
  await page.locator("#modeSelect").selectOption("vs-bot");
  await page.locator("#humanSideSelect").selectOption("coin");
  await expect(page.locator("#blueDeckLabel")).toHaveText("Your deck (coin — decided at start)");
  await expect(page.locator("#redDeckLabel")).toHaveText("Bot deck (Red B)");

  const seen = new Set<string>();
  for (let i = 0; i < 10; i++) {
    await startVsBot(page, "coin", String(i + 1));
    await openSettings(page);
    const side = await page.evaluate(() => window.__arena!.humanSide());
    expect(side === "a" || side === "b").toBeTruthy();
    if (side) seen.add(side);
    const blue = await page.locator("#blueDeckLabel").innerText();
    const red = await page.locator("#redDeckLabel").innerText();
    expect(blue).not.toContain("coin — decided at start");
    if (side === "a") {
      expect(blue).toBe("Your deck (Blue A)");
      expect(red).toBe("Bot deck (Red B)");
      await expect(page.locator("#vsBotPolicyLabel")).toHaveText("Bot policy (Red B)");
    } else {
      expect(blue).toBe("Bot deck (Blue A)");
      expect(red).toBe("Your deck (Red B)");
      await expect(page.locator("#vsBotPolicyLabel")).toHaveText("Bot policy (Blue A)");
    }
    const cards = await playerCardIds(page);
    expectDeck(cards.a, FOREST_ONLY, RUNE_ONLY);
    expectDeck(cards.b, RUNE_ONLY, FOREST_ONLY);
  }
  expect(seen.size).toBeGreaterThan(0);
});

function sortedMultiset(ids: string[]): string[] {
  return [...ids].sort();
}

const WGP_PORTAL = expandDeck(loadDeckStem("wgp-portal-fusion"));
const WGP_HAVEN = expandDeck(loadDeckStem("wgp-haven-bunny"));

test("vs-bot: WGP portal fusion loads 40 cards and the bot plays its first turn", async ({
  page,
}) => {
  test.setTimeout(90_000);
  await boot(page);
  await openSettings(page);
  await page.locator("#modeSelect").selectOption("vs-bot");
  await page.locator("#humanSideSelect").selectOption("a");
  await page.locator("#blueDeckSelect").selectOption("wgp-portal-fusion");
  await page.locator("#redDeckSelect").selectOption("wgp-haven-bunny");
  await page.locator("#seedInput").fill("99002");
  await page.locator("#firstSelect").selectOption("b");
  await page.locator("#vsBotPolicy").selectOption("random");
  await page.locator("#policyBSelect").selectOption("random", { force: true });
  await page.locator("#startGameBtn").click();
  await expect(page.locator("#turnCounter")).toHaveAttribute("data-phase", /mulligan|main/, {
    timeout: 15_000,
  });
  const cards = await playerCardIds(page);
  expect(sortedMultiset(cards.a)).toEqual(WGP_PORTAL);
  expect(sortedMultiset(cards.b)).toEqual(WGP_HAVEN);
  const mull = page.locator("#blueMulliganConfirm");
  await expect(mull).toBeVisible({ timeout: 15_000 });
  await mull.click();
  await expect(mull).toBeHidden({ timeout: 5_000 });
  await expect(page.locator("#turnCounter")).toHaveAttribute("data-acting", "a", {
    timeout: 60_000,
  });
  await expect(page.locator("#turnCounter")).toHaveAttribute("data-phase", "main");
});

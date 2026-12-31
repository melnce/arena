import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { expect, test, type Page } from "@playwright/test";
import { openSettings } from "./helpers.ts";

const repo = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "../..");

function readServePolicies(): { strong: string; max: string; cheat: string } {
  const text = fs.readFileSync(path.join(repo, "py/serve.py"), "utf8");
  const strongM = text.match(/^DEFAULT_STRONG = "(.*)"$/m);
  const maxM = text.match(/^DEFAULT_MAX = "(.*)"$/m);
  const cheatM = text.match(/^DEFAULT_CHEAT = "(.*)"$/m);
  if (!strongM || !maxM || !cheatM) throw new Error("serve.py policies missing");
  return { strong: strongM[1], max: maxM[1], cheat: cheatM[1] };
}

const PC = readServePolicies();
const STRONG_OFF = PC.strong.replace(",mullcards=h0-mullcards-v4", "");

const DECK_A = JSON.parse(
  fs.readFileSync(path.join(repo, "oracle/decks/basic-forest.json"), "utf8"),
) as Record<string, number>;
const DECK_B = JSON.parse(
  fs.readFileSync(path.join(repo, "oracle/decks/basic-rune.json"), "utf8"),
) as Record<string, number>;

async function boot(page: Page, query = "localbot=0") {
  await page.goto(`/old/${query ? `?${query}` : ""}`);
  await expect(page.locator("#bundleMeta")).toContainText("cards", { timeout: 30_000 });
}

async function openingMulliganBody(page: Page) {
  return page.evaluate(
    ({ deckA, deckB }) => {
      window.__arena!.loadLog({
        v: 1,
        kind: "replay-log",
        seed: "1",
        deckA,
        deckB,
        first: "a",
        actions: [],
      });
      const hash = window.__arena!.hash();
      if (!hash) throw new Error("loadLog left no session hash");
      const phase = document.getElementById("turnCounter")?.getAttribute("data-phase");
      if (phase !== "mulligan") throw new Error(`expected mulligan, got ${phase}`);
      return {
        seed: "1",
        deckA: JSON.stringify(deckA),
        deckB: JSON.stringify(deckB),
        first: "a",
        actions: window.__arena!.actions(),
        hash,
      };
    },
    { deckA: DECK_A, deckB: DECK_B },
  );
}

test("served Full / Max specs include mullcards; cheat does not", async ({ page }) => {
  await boot(page);
  const strong = await page.evaluate(() => window.__arena!.servedStrong());
  const max = await page.evaluate(() => window.__arena!.servedMax());
  expect(strong).toBe(PC.strong);
  expect(max).toBe(PC.max);
  expect(strong).toContain("mulls=256,mullcards=h0-mullcards-v4,mulldeals=256");
  expect(strong).toContain("endpts=h0-endpts-v7");
  expect(strong).toContain("hand=h0-hand-v2");
  expect(strong).toContain("plans=24");
  expect(strong).toContain("rounds=3");
  expect(strong).toContain("roundavg=4-4");
  expect(strong).toContain("endcap=5");
  expect(max).toContain("mulls=256,mullcards=h0-mullcards-v4,mulldeals=512");
  expect(max).toContain("endpts=h0-endpts-v7");
  expect(PC.cheat).not.toContain("mull");
  const mulliganPolicy = await page.evaluate(
    ([policy, phase]) => window.__arena!.decisionPolicyForMenu(policy, phase),
    [PC.strong, "mulligan"] as const,
  );
  expect(mulliganPolicy).toBe(PC.strong);
});

test("vs-bot: bot-first opening mulligan uses served DEFAULT_STRONG", async ({ page }) => {
  test.setTimeout(150_000);
  await boot(page);
  await openSettings(page);
  await page.locator("#modeSelect").selectOption("vs-bot");
  await page.locator("#seedInput").fill("1");
  await page.locator("#firstSelect").selectOption("b");
  await page.locator("#humanSideSelect").selectOption("a");
  await page.locator("#blueDeckSelect").selectOption("basic-forest");
  await page.locator("#redDeckSelect").selectOption("basic-rune");
  await page.locator("#vsBotPolicy").selectOption(PC.strong);
  await page.locator("#policyBSelect").selectOption(PC.strong, { force: true });
  await page.locator("#startGameBtn").click();
  // Bot is first: the human confirm appears only after the bot finishes its served mulligan.
  await expect(page.locator("#blueMulliganConfirm")).toBeVisible({ timeout: 120_000 });
  const log = await page.evaluate(() => window.__arena!.actions());
  expect(log.some((step) => step && typeof step === "object" && "mulligan" in step)).toBe(true);
  const policies = await page.evaluate(() => window.__arena!.policies());
  expect(policies).toEqual([PC.strong, PC.strong]);
});

test("browser bench: one mulligan with served string vs without mullcards", async ({ page }) => {
  test.setTimeout(300_000);
  await boot(page, "localbot=0&botcores=1");
  const body = await openingMulliganBody(page);
  expect(STRONG_OFF).not.toContain("mullcards");
  expect(PC.strong).toContain("mullcards=h0-mullcards-v4");
  expect(PC.strong).toContain("endpts=h0-endpts-v7");

  async function timeSpec(spec: string): Promise<number> {
    return page.evaluate(
      async ({ body: b, policy: pol }) => {
        const out = await window.__arena!.benchDecideAtPosition(b, pol, "1", 1);
        return out.ms;
      },
      { body, policy: spec },
    );
  }

  // Warm the WASM / network once; then interleaved timed passes.
  await timeSpec(STRONG_OFF);
  const offMs: number[] = [];
  const onMs: number[] = [];
  for (let i = 0; i < 2; i++) {
    offMs.push(await timeSpec(STRONG_OFF));
    onMs.push(await timeSpec(PC.strong));
  }
  const mean = (xs: number[]) => xs.reduce((a, b) => a + b, 0) / xs.length;
  const off = mean(offMs);
  const on = mean(onMs);
  // eslint-disable-next-line no-console
  console.log(
    `mulligan bench ms off=${off.toFixed(1)} (${offMs.map((x) => x.toFixed(1)).join(",")}) ` +
      `on=${on.toFixed(1)} (${onMs.map((x) => x.toFixed(1)).join(",")})`,
  );
  expect(off).toBeGreaterThan(0);
  expect(on).toBeGreaterThan(0);
});

import { expect, test } from "@playwright/test";

function expectedAutoCores(hw: number): number {
  return Math.max(1, Math.min(8, hw));
}

for (const hw of [1, 4, 8, 28] as const) {
  test(`auto bot cores label uses min(8, hw) when hardwareConcurrency=${hw}`, async ({
    page,
  }) => {
    await page.addInitScript((concurrency) => {
      Object.defineProperty(navigator, "hardwareConcurrency", {
        get: () => concurrency,
        configurable: true,
      });
    }, hw);
    await page.goto("/old/");
    await expect(page.locator("#bundleMeta")).toContainText("cards", { timeout: 30_000 });
    const autoOpt = page.locator('#botCoresSelect option[value="auto"]');
    await expect(autoOpt).toHaveText(`Auto (${expectedAutoCores(hw)})`);
  });
}
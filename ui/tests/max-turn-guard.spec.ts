import { expect, test } from "@playwright/test";
import { MAX_TURN_GUARD_MS } from "../src/max-turn-guard.ts";
import { MAX_POLICY_LABEL } from "../src/policy-labels.ts";

test("Max guard is six minutes; menu label describes today's Max", () => {
  expect(MAX_TURN_GUARD_MS).toBe(360_000);
  expect(MAX_POLICY_LABEL).toBe("Max (very slow, up to about five minutes per turn)");
});

test("Max turn guard switches to Full strength after threshold", async ({ page }) => {
  await page.goto("/");
  await expect(page.locator("#bundleMeta")).toContainText("cards", { timeout: 30_000 });

  const max = await page.evaluate(() => window.__arena!.servedMax());
  const strong = await page.evaluate(() => window.__arena!.servedStrong());
  expect(max).not.toBe(strong);

  let t = 1_000_000;
  await page.evaluate((start) => {
    window.__arena!.resetMaxTurnGuard();
    window.__arena!.setMaxTurnGuardClock(() => start);
  }, t);

  const under = await page.evaluate(
    ([policy, phase]) => window.__arena!.decisionPolicyForMenu(policy, phase),
    [max, "main"] as const,
  );
  expect(under).toBe(max);

  t = 1_000_000 + MAX_TURN_GUARD_MS + 1;
  await page.evaluate((start) => {
    window.__arena!.setMaxTurnGuardClock(() => start);
  }, t);

  const over = await page.evaluate(
    ([policy, phase]) => window.__arena!.decisionPolicyForMenu(policy, phase),
    [max, "main"] as const,
  );
  expect(over).toBe(strong);

  const mulligan = await page.evaluate(
    ([policy, phase]) => window.__arena!.decisionPolicyForMenu(policy, phase),
    [max, "mulligan"] as const,
  );
  expect(mulligan).toBe(max);
});
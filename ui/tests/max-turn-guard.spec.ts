import { expect, test } from "@playwright/test";
import { MAX_TURN_GUARD_MS } from "../src/max-turn-guard.ts";
import {
  FULL_STRENGTH_TIME_HINT,
  MAX_POLICY_LABEL,
  stripPlanFollowKeys,
} from "../src/policy-labels.ts";
import { readServeSpecs } from "./pool-determinism-helpers.ts";
import { openTable, startMatch } from "./v2-helpers.ts";

test("Max guard is six minutes; menu label describes today's Max", () => {
  expect(MAX_TURN_GUARD_MS).toBe(360_000);
  expect(MAX_POLICY_LABEL).toBe("Max (slower, up to about 40 seconds per turn)");
  expect(FULL_STRENGTH_TIME_HINT).toMatch(
    /May use up to about (?:\d+ seconds|two minutes) of wall time per turn\./,
  );
});

test("stripPlanFollowKeys drops plan keys so a fallback never plans", () => {
  const served =
    "h0:nodes=64000,plans=16,planw=24,planin=12,planoopen=3,planhres=1600,rounds=2,roundw=64,roundp=8,roundin=12,roundshare=0.65/0.85/0.45/0.75/0.7,roundn0=8,roundeps=0.3,roundsd=6,roundgrow=1,planadapt=1,roundline=1,planrace=1,roundbot=h0-quick-v1,k=16";
  const stripped = stripPlanFollowKeys(served);
  expect(stripped).toBe("h0:nodes=64000,k=16");
  expect(stripped.includes("plans=")).toBe(false);
  expect(stripped.includes("rounds=")).toBe(false);
  expect(stripped.includes("roundbot=")).toBe(false);
  expect(stripped.includes("bestof=")).toBe(false);
  expect(stripPlanFollowKeys("h0:nodes=100,bestof=2,bestofk=8,bestofre=0")).toBe("h0:nodes=100");
  expect(stripPlanFollowKeys("h0")).toBe("h0");
  expect(stripPlanFollowKeys("random")).toBe("random");
  const { strong, strongNoPlans } = readServeSpecs();
  expect(strong).toContain("plans=24");
  expect(strong).toContain("rounds=3");
  expect(strong).toContain("roundavg=4-4");
  expect(strong).toContain("endcap=5");
  expect(strong).toContain("endsd=27");
  expect(strong).toContain("mulldeals=256");
  expect(strongNoPlans.includes("mulldeals=")).toBe(false);
  expect(strongNoPlans.includes("roundavg=")).toBe(false);
  expect(strongNoPlans.includes("endcap=")).toBe(false);
  expect(strongNoPlans.includes("endsd=")).toBe(false);
  expect(strongNoPlans.includes("endpk=")).toBe(false);
  expect(strong).toContain("roundown=0.4");
  expect(strong).toContain("roundline=1");
  expect(strongNoPlans).toBe(stripPlanFollowKeys(strong));
  expect(strongNoPlans.includes("plans=")).toBe(false);
  expect(strongNoPlans.includes("rounds=")).toBe(false);
  expect(strongNoPlans.includes("roundbot=")).toBe(false);
  expect(strongNoPlans.includes("roundown=")).toBe(false);
  expect(strongNoPlans.includes("roundline=")).toBe(false);
  expect(strongNoPlans.includes("endabs=")).toBe(false);
  expect(strongNoPlans.includes("endscreen=")).toBe(false);
  expect(strongNoPlans.includes("endearly=")).toBe(false);
  expect(strongNoPlans.includes("vardraw=")).toBe(false);
  expect(strongNoPlans.includes("drawfirst=")).toBe(false);
  expect(strongNoPlans.includes("planopen=")).toBe(false);
  expect(strongNoPlans.includes("earlycap=")).toBe(false);
  expect(strongNoPlans).toContain("nodes=8000");
  expect(strongNoPlans).toContain("hand=h0-hand-v2");
  expect(strongNoPlans).toContain("endpts=h0-endpts-v7");
  expect(strongNoPlans).toContain("beam=12");
  expect(strongNoPlans).toContain("k=4");
  expect(strongNoPlans).toContain("depth=10");
});

test("Max turn guard switches to Full strength after threshold", async ({ page }) => {
  await page.goto("/old/");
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
  const fallback = stripPlanFollowKeys(strong);
  expect(fallback.includes("plans=")).toBe(false);
  expect(fallback.includes("rounds=")).toBe(false);
  expect(over).toBe(fallback);

  const mulligan = await page.evaluate(
    ([policy, phase]) => window.__arena!.decisionPolicyForMenu(policy, phase),
    [max, "mulligan"] as const,
  );
  expect(mulligan).toBe(max);
});

test("Full strength tooltip names think time; Max stays slower than Full", async ({ page }) => {
  await page.goto("/old/");
  await expect(page.locator("#bundleMeta")).toContainText("cards", { timeout: 30_000 });
  const strong = await page.evaluate(() => window.__arena!.servedStrong());
  const max = await page.evaluate(() => window.__arena!.servedMax());
  const fullTitle = await page.locator(`#vsBotPolicy option[value="${strong}"]`).getAttribute("title");
  const maxTitle = await page.locator(`#vsBotPolicy option[value="${max}"]`).getAttribute("title");
  expect(fullTitle).toContain(FULL_STRENGTH_TIME_HINT);
  expect(maxTitle).toContain("Slower than Full strength");
  expect(maxTitle).toContain("may use up to about 40 seconds of wall time per turn");
  expect(maxTitle).toContain("Slower than Full strength");
});

test("stripped served Full strength parses as a plain search in the browser", async ({ page }) => {
  await openTable(page);
  await startMatch(page, {
    deckA: "wgp-sword-pirate",
    deckB: "wgp-forest-combo",
    seed: "1",
  });
  const { strongNoPlans } = readServeSpecs();
  expect(strongNoPlans.includes("vardraw=")).toBe(false);
  expect(strongNoPlans.includes("drawfirst=")).toBe(false);
  expect(strongNoPlans.includes("planopen=")).toBe(false);
  expect(strongNoPlans.includes("earlycap=")).toBe(false);
  const cheap = strongNoPlans.replace(/nodes=\d+/, "nodes=1");
  const action = await page.evaluate((spec) => window.__arena2!.botAction(spec, "0"), cheap);
  expect(action).toBeTruthy();
});
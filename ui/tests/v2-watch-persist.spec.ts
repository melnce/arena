/** Watch-mode strengths must survive a new serving the same way vs-bot does. */
import { expect, test } from "@playwright/test";
import {
  FORMER_SERVED_MAX_ENDGAMES,
  FORMER_SERVED_STRONG_FEWER,
  MAX_POLICY_LABEL,
  STORED_SERVED_STRONG,
} from "../src/policy-labels.ts";
import { openTable } from "./v2-helpers.ts";

test("watch strengths: former served strings become Max and Full; choosing Full stores served:strong", async ({
  page,
}) => {
  await page.addInitScript(
    ([mode, watchA, watchB]) => {
      localStorage.setItem("arena2.mode", mode);
      localStorage.setItem("arena2.watchA", watchA);
      localStorage.setItem("arena2.watchB", watchB);
    },
    ["watch", FORMER_SERVED_MAX_ENDGAMES, FORMER_SERVED_STRONG_FEWER] as const,
  );
  await openTable(page);
  await expect(page.getByRole("radio", { name: "Watch two bots" })).toHaveAttribute(
    "aria-checked",
    "true",
  );
  const a = page.getByLabel("Bot A: strength");
  const b = page.getByLabel("Bot B: strength");
  await expect(a.locator("option:checked")).toHaveText(MAX_POLICY_LABEL);
  await expect(b.locator("option:checked")).toHaveText("Full strength");
  await a.selectOption({ label: "Full strength" });
  expect(await page.evaluate(() => localStorage.getItem("arena2.watchA"))).toBe(
    STORED_SERVED_STRONG,
  );
});

test("watch strengths: an unknown saved string becomes Quick", async ({ page }) => {
  await page.addInitScript(() => {
    localStorage.setItem("arena2.mode", "watch");
    localStorage.setItem("arena2.watchA", "h0:nodes=999999999");
    localStorage.setItem("arena2.watchB", "not-a-bot");
  });
  await openTable(page);
  await expect(page.getByLabel("Bot A: strength").locator("option:checked")).toHaveText(
    /^Quick/,
  );
  await expect(page.getByLabel("Bot B: strength").locator("option:checked")).toHaveText(
    /^Quick/,
  );
  expect(await page.evaluate(() => window.__arena2!.settings.get().watchA)).toBe("h0");
  expect(await page.evaluate(() => window.__arena2!.settings.get().watchB)).toBe("h0");
});

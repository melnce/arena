import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { expect, test, type Page } from "@playwright/test";
import {
  CUSTOM_SPEC_MENU_VALUE,
  FORMER_SERVED_CHEAT,
  FORMER_SERVED_CHEAT_OCUT,
  FORMER_SERVED_CHEAT_V107,
  FORMER_SERVED_CHEAT_V108,
  FORMER_SERVED_MAX,
  FORMER_SERVED_MAX_BESTOF,
  FORMER_SERVED_MAX_ROUNDS,
  FORMER_SERVED_MAX_V107,
  FORMER_SERVED_MAX_V108,
  FORMER_SERVED_MAX_PLANS,
  FORMER_SERVED_MAX_RACE,
  FORMER_SERVED_STRONG,
  FORMER_SERVED_STRONG_OCUT,
  FORMER_SERVED_STRONG_ROUNDS,
  FORMER_SERVED_STRONG_V107,
  FORMER_SERVED_STRONG_V108,
  FORMER_SERVED_STRONG_PLANS,
  FORMER_SERVED_STRONG_RACE,
  FORMER_SERVED_STRONG_OKCHECK,
  FORMER_SERVED_MAX_OKCHECK,
  FORMER_SERVED_STRONG_ENDGAMES,
  FORMER_SERVED_MAX_ENDGAMES,
  FORMER_SERVED_STRONG_FEWER,
  FORMER_SERVED_MAX_FEWER,
  FORMER_SERVED_STRONG_SET11,
  FORMER_SERVED_MAX_SET11,
  FORMER_SERVED_CHEAT_SET11,
  FORMER_SERVED_STRONG_V111,
  FORMER_SERVED_MAX_V111,
  FORMER_SERVED_CHEAT_V111,
  FORMER_SERVED_STRONG_V112,
  FORMER_SERVED_MAX_V112,
  FORMER_SERVED_STRONG_V113,
  FORMER_SERVED_MAX_V113,
  FORMER_SERVED_STRONG_V114,
  FORMER_SERVED_MAX_V114,
  FORMER_SERVED_STRONG_V115,
  FORMER_SERVED_MAX_V115,
  FORMER_SERVED_STRONG_V116,
  FORMER_SERVED_MAX_V116,
  FORMER_SERVED_STRONG_V117,
  FORMER_SERVED_STRONG_V118,
  FORMER_SERVED_MAX_V117,
  FORMER_SERVED_MAX_V118,
  resolveStoredBotPolicy,
  STORED_SERVED_CHEAT,
  STORED_SERVED_MAX,
  STORED_SERVED_STRONG,
} from "../src/policy-labels.ts";
import { openSettings } from "./helpers.ts";

const STRONG_H0 = "h0:nodes=6000";
const CHEAT_H0 = "h0:nodes=6000,info=all";
const SUNDAY_STRONG =
  "h0:nodes=32000,horizon=3,k=8,tkill=10000,tkroll=8,hbcheck=2000,fuseguard=1,okill=8,hbk=16,alloc=world,threads=8";
const SUNDAY_CHEAT =
  "h0:nodes=32000,horizon=3,k=8,info=all,tkill=10000,tkroll=8,hbcheck=2000,fuseguard=1,okill=8,hbk=16,alloc=world,threads=8";

function readPcPolicies(): { strong: string; max: string; cheat: string } {
  const servePath = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "../../py/serve.py");
  const text = fs.readFileSync(servePath, "utf8");
  const strongM = text.match(/^DEFAULT_STRONG = "(.*)"$/m);
  const maxM = text.match(/^DEFAULT_MAX = "(.*)"$/m);
  const cheatM = text.match(/^DEFAULT_CHEAT = "(.*)"$/m);
  if (!strongM || !maxM || !cheatM) throw new Error("serve.py policies missing");
  return { strong: strongM[1], max: maxM[1], cheat: cheatM[1] };
}

const PC = readPcPolicies();

async function boot(page: Page) {
  await page.goto("/old/");
  await expect(page.locator("#bundleMeta")).toContainText("cards", { timeout: 30_000 });
}

async function openVsBot(page: Page) {
  await openSettings(page);
  await page.locator("#modeSelect").selectOption("vs-bot");
}

test.describe("resolveStoredBotPolicy", () => {
  const servedStrong = PC.strong;
  const servedMax = PC.max;
  const servedCheat = PC.cheat;
  const allowed = new Set([
    "random",
    "first-legal",
    "h0",
    STRONG_H0,
    CHEAT_H0,
    servedStrong,
    servedMax,
    servedCheat,
    CUSTOM_SPEC_MENU_VALUE,
  ]);
  const fallbackDesktop = STRONG_H0;
  const fallbackTablet = "h0";

  const cases: Array<{ stored: string | null; fallback: string; want: string }> = [
    { stored: STORED_SERVED_STRONG, fallback: fallbackTablet, want: servedStrong },
    { stored: STORED_SERVED_MAX, fallback: fallbackTablet, want: servedMax },
    { stored: STORED_SERVED_CHEAT, fallback: fallbackTablet, want: servedCheat },
    { stored: "h0", fallback: fallbackDesktop, want: "h0" },
    { stored: STRONG_H0, fallback: fallbackTablet, want: STRONG_H0 },
    { stored: servedStrong, fallback: fallbackTablet, want: servedStrong },
    { stored: FORMER_SERVED_STRONG, fallback: fallbackTablet, want: servedStrong },
    { stored: FORMER_SERVED_STRONG_OCUT, fallback: fallbackTablet, want: servedStrong },
    { stored: FORMER_SERVED_STRONG_ROUNDS, fallback: fallbackTablet, want: servedStrong },
    { stored: FORMER_SERVED_STRONG_V107, fallback: fallbackTablet, want: servedStrong },
    { stored: FORMER_SERVED_STRONG_V108, fallback: fallbackTablet, want: servedStrong },
    { stored: FORMER_SERVED_STRONG_PLANS, fallback: fallbackTablet, want: servedStrong },
    { stored: FORMER_SERVED_STRONG_RACE, fallback: fallbackTablet, want: servedStrong },
    { stored: FORMER_SERVED_STRONG_OKCHECK, fallback: fallbackTablet, want: servedStrong },
    { stored: FORMER_SERVED_STRONG_ENDGAMES, fallback: fallbackTablet, want: servedStrong },
    { stored: FORMER_SERVED_STRONG_FEWER, fallback: fallbackTablet, want: servedStrong },
    { stored: FORMER_SERVED_STRONG_SET11, fallback: fallbackTablet, want: servedStrong },
    { stored: FORMER_SERVED_STRONG_V111, fallback: fallbackTablet, want: servedStrong },
    { stored: FORMER_SERVED_STRONG_V112, fallback: fallbackTablet, want: servedStrong },
    { stored: FORMER_SERVED_STRONG_V113, fallback: fallbackTablet, want: servedStrong },
    { stored: FORMER_SERVED_STRONG_V114, fallback: fallbackTablet, want: servedStrong },
    { stored: FORMER_SERVED_STRONG_V115, fallback: fallbackTablet, want: servedStrong },
    { stored: FORMER_SERVED_STRONG_V116, fallback: fallbackTablet, want: servedStrong },
    { stored: FORMER_SERVED_STRONG_V117, fallback: fallbackTablet, want: servedStrong },
    { stored: FORMER_SERVED_STRONG_V118, fallback: fallbackTablet, want: servedStrong },
    { stored: FORMER_SERVED_MAX, fallback: fallbackTablet, want: servedMax },
    { stored: FORMER_SERVED_MAX_BESTOF, fallback: fallbackTablet, want: servedMax },
    { stored: FORMER_SERVED_MAX_ROUNDS, fallback: fallbackTablet, want: servedMax },
    { stored: FORMER_SERVED_MAX_V107, fallback: fallbackTablet, want: servedMax },
    { stored: FORMER_SERVED_MAX_V108, fallback: fallbackTablet, want: servedMax },
    { stored: FORMER_SERVED_MAX_PLANS, fallback: fallbackTablet, want: servedMax },
    { stored: FORMER_SERVED_MAX_RACE, fallback: fallbackTablet, want: servedMax },
    { stored: FORMER_SERVED_MAX_OKCHECK, fallback: fallbackTablet, want: servedMax },
    { stored: FORMER_SERVED_MAX_ENDGAMES, fallback: fallbackTablet, want: servedMax },
    { stored: FORMER_SERVED_MAX_FEWER, fallback: fallbackTablet, want: servedMax },
    { stored: FORMER_SERVED_MAX_SET11, fallback: fallbackTablet, want: servedMax },
    { stored: FORMER_SERVED_MAX_V111, fallback: fallbackTablet, want: servedMax },
    { stored: FORMER_SERVED_MAX_V112, fallback: fallbackTablet, want: servedMax },
    { stored: FORMER_SERVED_MAX_V113, fallback: fallbackTablet, want: servedMax },
    { stored: FORMER_SERVED_MAX_V114, fallback: fallbackTablet, want: servedMax },
    { stored: FORMER_SERVED_MAX_V115, fallback: fallbackTablet, want: servedMax },
    { stored: FORMER_SERVED_MAX_V116, fallback: fallbackTablet, want: servedMax },
    { stored: FORMER_SERVED_MAX_V117, fallback: fallbackTablet, want: servedMax },
    { stored: FORMER_SERVED_MAX_V118, fallback: fallbackTablet, want: servedMax },
    { stored: FORMER_SERVED_CHEAT, fallback: fallbackDesktop, want: servedCheat },
    { stored: FORMER_SERVED_CHEAT_OCUT, fallback: fallbackDesktop, want: servedCheat },
    { stored: FORMER_SERVED_CHEAT_V107, fallback: fallbackDesktop, want: servedCheat },
    { stored: FORMER_SERVED_CHEAT_V108, fallback: fallbackDesktop, want: servedCheat },
    { stored: FORMER_SERVED_CHEAT_SET11, fallback: fallbackDesktop, want: servedCheat },
    { stored: FORMER_SERVED_CHEAT_V111, fallback: fallbackDesktop, want: servedCheat },
    { stored: SUNDAY_STRONG, fallback: fallbackTablet, want: servedStrong },
    { stored: SUNDAY_CHEAT, fallback: fallbackDesktop, want: servedCheat },
    { stored: "h0:nodes=999999999", fallback: fallbackDesktop, want: fallbackDesktop },
    { stored: "h0:nodes=4000", fallback: fallbackTablet, want: fallbackTablet },
    { stored: null, fallback: fallbackDesktop, want: fallbackDesktop },
  ];

  for (const { stored, fallback, want } of cases) {
    test(`stored=${stored ?? "null"} → ${want === servedStrong ? "servedStrong" : want === servedMax ? "servedMax" : want === servedCheat ? "servedCheat" : want}`, () => {
      expect(
        resolveStoredBotPolicy(stored, allowed, servedStrong, servedMax, servedCheat, fallback),
      ).toBe(want);
    });
  }
});

test.describe("tablet owner: former served spec", () => {
  test.use({ hasTouch: true, isMobile: true, viewport: { width: 1180, height: 820 } });

  test("Sunday Full strength → current DEFAULT_STRONG", async ({ page }) => {
    await page.addInitScript((spec) => {
      localStorage.setItem("svwb.botPolicy", spec);
    }, SUNDAY_STRONG);
    await boot(page);
    await expect(page.locator("#vsBotPolicy")).toHaveValue(PC.strong);
    const label = await page.locator("#vsBotPolicy option:checked").textContent();
    expect(label?.startsWith("Full strength")).toBe(true);
  });

  test("missing svwb.botPolicy still defaults to Quick (h0)", async ({ page }) => {
    await boot(page);
    await expect(page.locator("#vsBotPolicy")).toHaveValue("h0");
  });
});

test.describe("desktop: former served spec", () => {
  test("Sunday Full strength → current DEFAULT_STRONG", async ({ page }) => {
    await page.addInitScript((spec) => {
      localStorage.setItem("svwb.botPolicy", spec);
    }, SUNDAY_STRONG);
    await boot(page);
    await expect(page.locator("#vsBotPolicy")).toHaveValue(PC.strong);
    const label = await page.locator("#vsBotPolicy option:checked").textContent();
    expect(label?.startsWith("Full strength")).toBe(true);
  });

  test("Sunday cheater spec → current DEFAULT_CHEAT", async ({ page }) => {
    await page.addInitScript((spec) => {
      localStorage.setItem("svwb.botPolicy", spec);
    }, SUNDAY_CHEAT);
    await boot(page);
    await expect(page.locator("#vsBotPolicy")).toHaveValue(PC.cheat);
    const label = await page.locator("#vsBotPolicy option:checked").textContent();
    expect(label?.startsWith("Full strength, sees your hand")).toBe(true);
  });

  test("former served Full strength (ocut search) → current DEFAULT_STRONG", async ({ page }) => {
    await page.addInitScript((spec) => {
      localStorage.setItem("svwb.botPolicy", spec);
    }, FORMER_SERVED_STRONG_OCUT);
    await boot(page);
    await expect(page.locator("#vsBotPolicy")).toHaveValue(PC.strong);
    const label = await page.locator("#vsBotPolicy option:checked").textContent();
    expect(label?.startsWith("Full strength")).toBe(true);
  });

  test("former served Max → current DEFAULT_MAX", async ({ page }) => {
    await page.addInitScript((spec) => {
      localStorage.setItem("svwb.botPolicy", spec);
    }, FORMER_SERVED_MAX);
    await boot(page);
    await expect(page.locator("#vsBotPolicy")).toHaveValue(PC.max);
  });

  test("former served Max (bestof) → current DEFAULT_MAX", async ({ page }) => {
    await page.addInitScript((spec) => {
      localStorage.setItem("svwb.botPolicy", spec);
    }, FORMER_SERVED_MAX_BESTOF);
    await boot(page);
    await expect(page.locator("#vsBotPolicy")).toHaveValue(PC.max);
  });

  test("former served Full strength (plans/rounds) → current DEFAULT_STRONG", async ({
    page,
  }) => {
    await page.addInitScript((spec) => {
      localStorage.setItem("svwb.botPolicy", spec);
    }, FORMER_SERVED_STRONG_ROUNDS);
    await boot(page);
    await expect(page.locator("#vsBotPolicy")).toHaveValue(PC.strong);
    const label = await page.locator("#vsBotPolicy option:checked").textContent();
    expect(label?.startsWith("Full strength")).toBe(true);
  });

  test("former served Max (plans/rounds) → current DEFAULT_MAX", async ({ page }) => {
    await page.addInitScript((spec) => {
      localStorage.setItem("svwb.botPolicy", spec);
    }, FORMER_SERVED_MAX_ROUNDS);
    await boot(page);
    await expect(page.locator("#vsBotPolicy")).toHaveValue(PC.max);
  });

  test("former served cheat (ocut) → current DEFAULT_CHEAT", async ({ page }) => {
    await page.addInitScript((spec) => {
      localStorage.setItem("svwb.botPolicy", spec);
    }, FORMER_SERVED_CHEAT_OCUT);
    await boot(page);
    await expect(page.locator("#vsBotPolicy")).toHaveValue(PC.cheat);
  });

  test("former served Full strength (v107) → current DEFAULT_STRONG", async ({ page }) => {
    await page.addInitScript((spec) => {
      localStorage.setItem("svwb.botPolicy", spec);
    }, FORMER_SERVED_STRONG_V107);
    await boot(page);
    await expect(page.locator("#vsBotPolicy")).toHaveValue(PC.strong);
    const label = await page.locator("#vsBotPolicy option:checked").textContent();
    expect(label?.startsWith("Full strength")).toBe(true);
  });

  test("former served Max (v107) → current DEFAULT_MAX", async ({ page }) => {
    await page.addInitScript((spec) => {
      localStorage.setItem("svwb.botPolicy", spec);
    }, FORMER_SERVED_MAX_V107);
    await boot(page);
    await expect(page.locator("#vsBotPolicy")).toHaveValue(PC.max);
  });

  test("former served cheat (v107) → current DEFAULT_CHEAT", async ({ page }) => {
    await page.addInitScript((spec) => {
      localStorage.setItem("svwb.botPolicy", spec);
    }, FORMER_SERVED_CHEAT_V107);
    await boot(page);
    await expect(page.locator("#vsBotPolicy")).toHaveValue(PC.cheat);
  });

  test("former served Full strength (v108) → current DEFAULT_STRONG", async ({ page }) => {
    await page.addInitScript((spec) => {
      localStorage.setItem("svwb.botPolicy", spec);
    }, FORMER_SERVED_STRONG_V108);
    await boot(page);
    await expect(page.locator("#vsBotPolicy")).toHaveValue(PC.strong);
    const label = await page.locator("#vsBotPolicy option:checked").textContent();
    expect(label?.startsWith("Full strength")).toBe(true);
  });

  test("former served Max (v108) → current DEFAULT_MAX", async ({ page }) => {
    await page.addInitScript((spec) => {
      localStorage.setItem("svwb.botPolicy", spec);
    }, FORMER_SERVED_MAX_V108);
    await boot(page);
    await expect(page.locator("#vsBotPolicy")).toHaveValue(PC.max);
  });

  test("former served Full strength (plans/v4) → current DEFAULT_STRONG", async ({
    page,
  }) => {
    await page.addInitScript((spec) => {
      localStorage.setItem("svwb.botPolicy", spec);
    }, FORMER_SERVED_STRONG_PLANS);
    await boot(page);
    await expect(page.locator("#vsBotPolicy")).toHaveValue(PC.strong);
    const label = await page.locator("#vsBotPolicy option:checked").textContent();
    expect(label).toBe("Full strength");
  });

  test("former served Max (plans/v4) → current DEFAULT_MAX", async ({ page }) => {
    await page.addInitScript((spec) => {
      localStorage.setItem("svwb.botPolicy", spec);
    }, FORMER_SERVED_MAX_PLANS);
    await boot(page);
    await expect(page.locator("#vsBotPolicy")).toHaveValue(PC.max);
  });

  test("former served Full strength (race) → current DEFAULT_STRONG", async ({
    page,
  }) => {
    await page.addInitScript((spec) => {
      localStorage.setItem("svwb.botPolicy", spec);
    }, FORMER_SERVED_STRONG_RACE);
    await boot(page);
    await expect(page.locator("#vsBotPolicy")).toHaveValue(PC.strong);
    const label = await page.locator("#vsBotPolicy option:checked").textContent();
    expect(label).toBe("Full strength");
  });

  test("former served Max (race) → current DEFAULT_MAX", async ({ page }) => {
    await page.addInitScript((spec) => {
      localStorage.setItem("svwb.botPolicy", spec);
    }, FORMER_SERVED_MAX_RACE);
    await boot(page);
    await expect(page.locator("#vsBotPolicy")).toHaveValue(PC.max);
  });

  test("former served Full strength (okcheck) → current DEFAULT_STRONG", async ({
    page,
  }) => {
    await page.addInitScript((spec) => {
      localStorage.setItem("svwb.botPolicy", spec);
    }, FORMER_SERVED_STRONG_OKCHECK);
    await boot(page);
    await expect(page.locator("#vsBotPolicy")).toHaveValue(PC.strong);
    const label = await page.locator("#vsBotPolicy option:checked").textContent();
    expect(label).toBe("Full strength");
  });

  test("former served Max (okcheck) → current DEFAULT_MAX", async ({ page }) => {
    await page.addInitScript((spec) => {
      localStorage.setItem("svwb.botPolicy", spec);
    }, FORMER_SERVED_MAX_OKCHECK);
    await boot(page);
    await expect(page.locator("#vsBotPolicy")).toHaveValue(PC.max);
  });

  test("former served Full strength (endgames) → current DEFAULT_STRONG", async ({
    page,
  }) => {
    await page.addInitScript((spec) => {
      localStorage.setItem("svwb.botPolicy", spec);
    }, FORMER_SERVED_STRONG_ENDGAMES);
    await boot(page);
    await expect(page.locator("#vsBotPolicy")).toHaveValue(PC.strong);
    const label = await page.locator("#vsBotPolicy option:checked").textContent();
    expect(label).toBe("Full strength");
  });

  test("former served Max (endgames) → current DEFAULT_MAX", async ({ page }) => {
    await page.addInitScript((spec) => {
      localStorage.setItem("svwb.botPolicy", spec);
    }, FORMER_SERVED_MAX_ENDGAMES);
    await boot(page);
    await expect(page.locator("#vsBotPolicy")).toHaveValue(PC.max);
  });

  test("former served Full strength (fewer) → current DEFAULT_STRONG", async ({
    page,
  }) => {
    await page.addInitScript((spec) => {
      localStorage.setItem("svwb.botPolicy", spec);
    }, FORMER_SERVED_STRONG_FEWER);
    await boot(page);
    await expect(page.locator("#vsBotPolicy")).toHaveValue(PC.strong);
    const label = await page.locator("#vsBotPolicy option:checked").textContent();
    expect(label).toBe("Full strength");
  });

  test("former served Max (fewer) → current DEFAULT_MAX", async ({ page }) => {
    await page.addInitScript((spec) => {
      localStorage.setItem("svwb.botPolicy", spec);
    }, FORMER_SERVED_MAX_FEWER);
    await boot(page);
    await expect(page.locator("#vsBotPolicy")).toHaveValue(PC.max);
  });

  test("former served cheat (v108) → current DEFAULT_CHEAT", async ({ page }) => {
    await page.addInitScript((spec) => {
      localStorage.setItem("svwb.botPolicy", spec);
    }, FORMER_SERVED_CHEAT_V108);
    await boot(page);
    await expect(page.locator("#vsBotPolicy")).toHaveValue(PC.cheat);
  });

  test("former served Full strength (set 11) → current DEFAULT_STRONG", async ({
    page,
  }) => {
    await page.addInitScript((spec) => {
      localStorage.setItem("svwb.botPolicy", spec);
    }, FORMER_SERVED_STRONG_SET11);
    await boot(page);
    await expect(page.locator("#vsBotPolicy")).toHaveValue(PC.strong);
    const label = await page.locator("#vsBotPolicy option:checked").textContent();
    expect(label).toBe("Full strength");
  });

  test("former served Max (set 11) → current DEFAULT_MAX", async ({ page }) => {
    await page.addInitScript((spec) => {
      localStorage.setItem("svwb.botPolicy", spec);
    }, FORMER_SERVED_MAX_SET11);
    await boot(page);
    await expect(page.locator("#vsBotPolicy")).toHaveValue(PC.max);
  });

  test("former served cheat (set 11) → current DEFAULT_CHEAT", async ({ page }) => {
    await page.addInitScript((spec) => {
      localStorage.setItem("svwb.botPolicy", spec);
    }, FORMER_SERVED_CHEAT_SET11);
    await boot(page);
    await expect(page.locator("#vsBotPolicy")).toHaveValue(PC.cheat);
  });

  test("former served Full strength (v111) → current DEFAULT_STRONG", async ({
    page,
  }) => {
    await page.addInitScript((spec) => {
      localStorage.setItem("svwb.botPolicy", spec);
    }, FORMER_SERVED_STRONG_V111);
    await boot(page);
    await expect(page.locator("#vsBotPolicy")).toHaveValue(PC.strong);
    const label = await page.locator("#vsBotPolicy option:checked").textContent();
    expect(label).toBe("Full strength");
  });

  test("former served Max (v111) → current DEFAULT_MAX", async ({ page }) => {
    await page.addInitScript((spec) => {
      localStorage.setItem("svwb.botPolicy", spec);
    }, FORMER_SERVED_MAX_V111);
    await boot(page);
    await expect(page.locator("#vsBotPolicy")).toHaveValue(PC.max);
  });

  test("former served cheat (v111) → current DEFAULT_CHEAT", async ({ page }) => {
    await page.addInitScript((spec) => {
      localStorage.setItem("svwb.botPolicy", spec);
    }, FORMER_SERVED_CHEAT_V111);
    await boot(page);
    await expect(page.locator("#vsBotPolicy")).toHaveValue(PC.cheat);
  });

  test("former served Full strength (v112) → current DEFAULT_STRONG", async ({
    page,
  }) => {
    await page.addInitScript((spec) => {
      localStorage.setItem("svwb.botPolicy", spec);
    }, FORMER_SERVED_STRONG_V112);
    await boot(page);
    await expect(page.locator("#vsBotPolicy")).toHaveValue(PC.strong);
    const label = await page.locator("#vsBotPolicy option:checked").textContent();
    expect(label).toBe("Full strength");
  });

  test("former served Max (v112) → current DEFAULT_MAX", async ({ page }) => {
    await page.addInitScript((spec) => {
      localStorage.setItem("svwb.botPolicy", spec);
    }, FORMER_SERVED_MAX_V112);
    await boot(page);
    await expect(page.locator("#vsBotPolicy")).toHaveValue(PC.max);
  });

  test("former served Full strength (v113) → current DEFAULT_STRONG", async ({
    page,
  }) => {
    await page.addInitScript((spec) => {
      localStorage.setItem("svwb.botPolicy", spec);
    }, FORMER_SERVED_STRONG_V113);
    await boot(page);
    await expect(page.locator("#vsBotPolicy")).toHaveValue(PC.strong);
    const label = await page.locator("#vsBotPolicy option:checked").textContent();
    expect(label).toBe("Full strength");
  });

  test("former served Max (v113) → current DEFAULT_MAX", async ({ page }) => {
    await page.addInitScript((spec) => {
      localStorage.setItem("svwb.botPolicy", spec);
    }, FORMER_SERVED_MAX_V113);
    await boot(page);
    await expect(page.locator("#vsBotPolicy")).toHaveValue(PC.max);
  });

  test("former served Full strength (v114) → current DEFAULT_STRONG", async ({
    page,
  }) => {
    await page.addInitScript((spec) => {
      localStorage.setItem("svwb.botPolicy", spec);
    }, FORMER_SERVED_STRONG_V114);
    await boot(page);
    await expect(page.locator("#vsBotPolicy")).toHaveValue(PC.strong);
    const label = await page.locator("#vsBotPolicy option:checked").textContent();
    expect(label).toBe("Full strength");
  });

  test("former served Max (v114) → current DEFAULT_MAX", async ({ page }) => {
    await page.addInitScript((spec) => {
      localStorage.setItem("svwb.botPolicy", spec);
    }, FORMER_SERVED_MAX_V114);
    await boot(page);
    await expect(page.locator("#vsBotPolicy")).toHaveValue(PC.max);
  });

  test("former served Full strength (v115) → current DEFAULT_STRONG", async ({
    page,
  }) => {
    await page.addInitScript((spec) => {
      localStorage.setItem("svwb.botPolicy", spec);
    }, FORMER_SERVED_STRONG_V115);
    await boot(page);
    await expect(page.locator("#vsBotPolicy")).toHaveValue(PC.strong);
    const label = await page.locator("#vsBotPolicy option:checked").textContent();
    expect(label).toBe("Full strength");
  });

  test("former served Max (v115) → current DEFAULT_MAX", async ({ page }) => {
    await page.addInitScript((spec) => {
      localStorage.setItem("svwb.botPolicy", spec);
    }, FORMER_SERVED_MAX_V115);
    await boot(page);
    await expect(page.locator("#vsBotPolicy")).toHaveValue(PC.max);
  });

  test("former served Full strength (v116) → current DEFAULT_STRONG", async ({
    page,
  }) => {
    await page.addInitScript((spec) => {
      localStorage.setItem("svwb.botPolicy", spec);
    }, FORMER_SERVED_STRONG_V116);
    await boot(page);
    await expect(page.locator("#vsBotPolicy")).toHaveValue(PC.strong);
    const label = await page.locator("#vsBotPolicy option:checked").textContent();
    expect(label).toBe("Full strength");
  });

  test("former served Max (v116) → current DEFAULT_MAX", async ({ page }) => {
    await page.addInitScript((spec) => {
      localStorage.setItem("svwb.botPolicy", spec);
    }, FORMER_SERVED_MAX_V116);
    await boot(page);
    await expect(page.locator("#vsBotPolicy")).toHaveValue(PC.max);
  });

  test("former served Full strength (v117) → current DEFAULT_STRONG", async ({
    page,
  }) => {
    await page.addInitScript((spec) => {
      localStorage.setItem("svwb.botPolicy", spec);
    }, FORMER_SERVED_STRONG_V117);
    await boot(page);
    await expect(page.locator("#vsBotPolicy")).toHaveValue(PC.strong);
    const label = await page.locator("#vsBotPolicy option:checked").textContent();
    expect(label).toBe("Full strength");
  });

  test("former served Max (v117) → current DEFAULT_MAX", async ({ page }) => {
    await page.addInitScript((spec) => {
      localStorage.setItem("svwb.botPolicy", spec);
    }, FORMER_SERVED_MAX_V117);
    await boot(page);
    await expect(page.locator("#vsBotPolicy")).toHaveValue(PC.max);
  });

  test("former served Full strength (v118) → current DEFAULT_STRONG", async ({
    page,
  }) => {
    await page.addInitScript((spec) => {
      localStorage.setItem("svwb.botPolicy", spec);
    }, FORMER_SERVED_STRONG_V118);
    await boot(page);
    await expect(page.locator("#vsBotPolicy")).toHaveValue(PC.strong);
    const label = await page.locator("#vsBotPolicy option:checked").textContent();
    expect(label).toBe("Full strength");
  });

  test("former served Max (v118) → current DEFAULT_MAX", async ({ page }) => {
    await page.addInitScript((spec) => {
      localStorage.setItem("svwb.botPolicy", spec);
    }, FORMER_SERVED_MAX_V118);
    await boot(page);
    await expect(page.locator("#vsBotPolicy")).toHaveValue(PC.max);
  });
});

test("choosing Full strength stores served:strong; reload selects DEFAULT_STRONG", async ({
  page,
}) => {
  await boot(page);
  await openVsBot(page);
  await page.locator("#vsBotPolicy").selectOption(PC.strong);
  const stored = await page.evaluate(() => localStorage.getItem("svwb.botPolicy"));
  expect(stored).toBe(STORED_SERVED_STRONG);
  await page.reload();
  await expect(page.locator("#bundleMeta")).toContainText("cards", { timeout: 30_000 });
  await expect(page.locator("#vsBotPolicy")).toHaveValue(PC.strong);
});

test("choosing cheat Full strength stores served:cheat; reload selects DEFAULT_CHEAT", async ({
  page,
}) => {
  await boot(page);
  await openVsBot(page);
  await page.locator("#vsBotPolicy").selectOption(PC.cheat);
  const stored = await page.evaluate(() => localStorage.getItem("svwb.botPolicy"));
  expect(stored).toBe(STORED_SERVED_CHEAT);
  await page.reload();
  await expect(page.locator("#bundleMeta")).toContainText("cards", { timeout: 30_000 });
  await expect(page.locator("#vsBotPolicy")).toHaveValue(PC.cheat);
});

test("init script served:strong / served:cheat select current specs", async ({ page }) => {
  await page.addInitScript((strongKey) => {
    localStorage.setItem("svwb.botPolicy", strongKey);
  }, STORED_SERVED_STRONG);
  await boot(page);
  await expect(page.locator("#vsBotPolicy")).toHaveValue(PC.strong);

  await page.addInitScript((cheatKey) => {
    localStorage.setItem("svwb.botPolicy", cheatKey);
  }, STORED_SERVED_CHEAT);
  await page.reload();
  await expect(page.locator("#bundleMeta")).toContainText("cards", { timeout: 30_000 });
  await expect(page.locator("#vsBotPolicy")).toHaveValue(PC.cheat);
});

test("custom spec and Quick/Medium persist as plain values", async ({ page }) => {
  const customSpec =
    "h0:nodes=32000,horizon=3,k=8,tkill=10000,tkroll=8,hbcheck=2000";
  await boot(page);
  await openVsBot(page);
  await page.locator("#vsBotPolicy").selectOption("h0");
  await page.reload();
  await expect(page.locator("#bundleMeta")).toContainText("cards", { timeout: 30_000 });
  await expect(page.locator("#vsBotPolicy")).toHaveValue("h0");

  await openVsBot(page);
  await page.locator("#vsBotPolicy").selectOption(STRONG_H0);
  await page.reload();
  await expect(page.locator("#bundleMeta")).toContainText("cards", { timeout: 30_000 });
  await expect(page.locator("#vsBotPolicy")).toHaveValue(STRONG_H0);

  await page.evaluate((spec) => {
    localStorage.setItem("svwb.customBotSpec", spec);
    localStorage.setItem("svwb.botPolicy", spec);
  }, customSpec);
  await page.reload();
  await expect(page.locator("#bundleMeta")).toContainText("cards", { timeout: 30_000 });
  await expect(page.locator("#vsBotPolicy")).toHaveValue(customSpec);
  const label = await page.locator("#vsBotPolicy option:checked").textContent();
  expect(label).toContain("Custom:");
});

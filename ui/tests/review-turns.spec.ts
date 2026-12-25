import { readFileSync } from "node:fs";
import { expect, test, type Page } from "@playwright/test";
import { ART, artShot, openSettings } from "./helpers.ts";

type PositionLog = {
  v: 1;
  kind: "replay-log";
  seed: string;
  deckA: Record<string, number>;
  deckB: Record<string, number>;
  deckAId?: string;
  deckBId?: string;
  first: string;
  actions: unknown[];
};

const FIXTURE = "review11-10897487595688697553.json";
const CHEAP_BOT = "h0:nodes=80,k=1,alloc=world,threads=1,horizon=1,deal=block,tt=0";

function loadFixture(): PositionLog {
  return JSON.parse(readFileSync(new URL(`./fixtures/${FIXTURE}`, import.meta.url), "utf8")) as PositionLog;
}

async function boot(page: Page) {
  await page.goto("/old/");
  await expect(page.locator("#bundleMeta")).toContainText("cards", { timeout: 30_000 });
}

async function loadVsBotFinished(page: Page, log: PositionLog) {
  await page.evaluate((raw) => window.__arena!.loadLog(raw), log);
  await page.evaluate((policy) => {
    window.__arena!.setReviewSpec(window.__arena!.testReviewSpec());
    window.__arena!.setReviewCores(2);
    window.__arena!.armVsBot({ humanSide: "a", botPolicy: policy });
  }, CHEAP_BOT);
  await expect(page.locator("#gameOverOverlay")).toBeVisible({ timeout: 15_000 });
}

async function waitReviewRows(page: Page, min = 1, timeout = 120_000) {
  await expect
    .poll(async () => (await page.evaluate(() => window.__arena!.reviewState()?.done ?? 0)), {
      timeout,
    })
    .toBeGreaterThanOrEqual(min);
}

test.describe("review my turns", () => {
  test.describe.configure({ timeout: 180_000 });

  test("button only after a vs-bot game", async ({ page }) => {
    await boot(page);
    await openSettings(page);
    await page.locator("#modeSelect").selectOption("hotseat");
    await page.locator("#seedInput").fill("7");
    await page.locator("#firstSelect").selectOption("a");
    await page.locator("#startGameBtn").click();
    await expect(page.locator("#turnCounter")).toHaveAttribute("data-phase", /mulligan|main/, {
      timeout: 15_000,
    });
    await expect(page.locator("#reviewTurnsBtn")).toHaveCount(0);
    const log = loadFixture();
    await loadVsBotFinished(page, log);
    await expect(page.locator("#reviewTurnsBtn")).toBeVisible();
  });

  test("rows, same-line, summary, open turn, close, rematch", async ({ page }) => {
    const log = loadFixture();
    await boot(page);
    await loadVsBotFinished(page, log);
    await page.locator("#reviewTurnsBtn").click();
    await expect(page.locator("#reviewPanel")).toBeVisible();
    await waitReviewRows(page, 1);
    await expect
      .poll(async () => {
        const st = await page.evaluate(() => window.__arena!.reviewState());
        return st && !st.running && st.done === st.total && st.total > 0;
      }, { timeout: 150_000 })
      .toBeTruthy();

    const state = await page.evaluate(() => window.__arena!.reviewState());
    expect(state).toBeTruthy();
    const turns = state!.rows.map((r) => r.turn);
    const sorted = [...turns].sort((a, b) => a - b);
    expect(turns).toEqual(sorted);
    expect(state!.rows.some((r) => r.same && r.you.includes("the same line"))).toBeTruthy();
    expect(state!.summary).toMatch(/most expensive/);
    const top = state!.rows.filter((r) => r.expensive).map((r) => r.turn);
    expect(top.length).toBeLessThanOrEqual(3);
    expect(top.length).toBeGreaterThan(0);
    for (const t of top) expect(state!.summary).toContain(String(t));

    const samples = await page.evaluate((raw) => window.__arena!.describeLogActions(raw), {
      seed: log.seed,
      deckA: log.deckA,
      deckB: log.deckB,
      first: log.first,
      actions: log.actions,
    });
    const spoken = samples.filter((s) => s.text);
    expect(spoken.length).toBeGreaterThanOrEqual(15);
    expect(spoken.some((s) => s.kind === "choose")).toBeTruthy();
    expect(spoken.some((s) => s.kind === "evolve")).toBeTruthy();
    expect(spoken.some((s) => s.kind === "attack")).toBeTruthy();
    expect(spoken.some((s) => s.kind === "bonus_pp")).toBeTruthy();

    const openTurn = state!.rows[0]!;
    await page.locator(".review-open-btn").first().click();
    await expect(page.locator("#reviewPanel")).toBeHidden();
    await expect(page.locator("#redoBtn")).toBeEnabled({ timeout: 15_000 });
    const afterOpen = await page.evaluate(() => ({
      phase: document.getElementById("turnCounter")?.dataset.phase,
      canRedo: window.__arena!.canRedo(),
      canUndo: window.__arena!.canUndo(),
      turn: Number(document.getElementById("turnCounter")?.dataset.turn),
    }));
    expect(afterOpen.canRedo).toBe(true);
    expect(afterOpen.phase).not.toBe("terminal");
    expect(afterOpen.turn).toBe(openTurn.turn);
  });

  test("close stops jobs; rematch during review matches a clean rematch", async ({ browser }) => {
    const log = loadFixture();
    const collect = async (page: Page, withReview: boolean) => {
      await boot(page);
      await loadVsBotFinished(page, log);
      if (withReview) {
        await page.locator("#reviewTurnsBtn").click();
        await expect(page.locator("#reviewPanel")).toBeVisible();
        await waitReviewRows(page, 1, 60_000);
      }
      if (withReview) {
        await page.locator("#reviewRematchBtn").click();
      } else {
        await page.locator("#rematchSameSeedBtn").click();
      }
      await expect(page.locator("#turnCounter")).toHaveAttribute("data-phase", /mulligan|main/, {
        timeout: 20_000,
      });
      const btn = page.locator("#blueMulliganConfirm");
      if (await btn.isVisible().catch(() => false)) {
        await btn.click();
        await expect(btn).toBeHidden({ timeout: 15_000 });
      }
      await expect
        .poll(async () => (await page.evaluate(() => window.__arena!.actions().length)), {
          timeout: 20_000,
        })
        .toBeGreaterThanOrEqual(2);
      await page.evaluate(() => {
        const legal = window.__arena!.legal() as Array<Record<string, unknown>>;
        const end = legal.find((a) => "end_turn" in a);
        if (end) window.__arena!.apply(end);
      });
      await expect
        .poll(async () => (await page.evaluate(() => window.__arena!.actions().length)), {
          timeout: 60_000,
        })
        .toBeGreaterThan(3);
      return page.evaluate(() =>
        (window.__arena!.actions() as unknown[]).slice(0, 4).map((a) => JSON.stringify(a)),
      );
    };

    const control = await browser.newPage();
    const treated = await browser.newPage();
    try {
      const [a, b] = await Promise.all([collect(control, false), collect(treated, true)]);
      expect(b).toEqual(a);
    } finally {
      await control.close();
      await treated.close();
    }
  });

  test("close aborts an in-flight review", async ({ page }) => {
    const log = loadFixture();
    await boot(page);
    await loadVsBotFinished(page, log);
    await page.locator("#reviewTurnsBtn").click();
    await expect(page.locator("#reviewPanel")).toBeVisible();
    await waitReviewRows(page, 1, 60_000);
    await page.locator("#reviewCloseBtn").click();
    await expect(page.locator("#reviewPanel")).toBeHidden();
    expect(await page.evaluate(() => window.__arena!.reviewActive())).toBe(false);
    const done = await page.evaluate(() => window.__arena!.reviewState()?.done ?? 0);
    await expect
      .poll(async () => {
        const st = await page.evaluate(() => ({
          running: window.__arena!.reviewActive(),
          done: window.__arena!.reviewState()?.done ?? 0,
        }));
        return st;
      }, { timeout: 3_000 })
      .toEqual({ running: false, done });
    await page.locator("#reviewTurnsBtn").click();
    await expect(page.locator("#reviewPanel")).toBeVisible();
    const reopened = await page.evaluate(() => window.__arena!.reviewState()?.done ?? 0);
    expect(reopened).toBeGreaterThanOrEqual(done);
  });
});

test("review panel screenshots", async ({ page }) => {
  test.setTimeout(180_000);
  const log = loadFixture();
  await boot(page);
  await loadVsBotFinished(page, log);
  await page.locator("#reviewTurnsBtn").click();
  await expect
    .poll(async () => {
      const st = await page.evaluate(() => window.__arena!.reviewState());
      return st && !st.running && st.done === st.total && st.total > 0;
    }, { timeout: 150_000 })
    .toBeTruthy();
  await page.setViewportSize({ width: 1280, height: 800 });
  await artShot(page, `${ART}/review-desktop.png`, { fullPage: true });
  await page.setViewportSize({ width: 390, height: 844 });
  await artShot(page, `${ART}/review-phone.png`, { fullPage: true });
});

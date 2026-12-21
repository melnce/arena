import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { expect, type Page } from "@playwright/test";

const repo = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "../..");

const PLAN_FOLLOW_KEYS = new Set([
  "bestof",
  "bestofk",
  "bestofre",
  "plans",
  "planw",
  "planin",
  "planoopen",
  "planhres",
  "rounds",
  "roundw",
  "roundp",
  "roundin",
  "roundshare",
  "roundn0",
  "roundbot",
]);

/** Drop bestof / plans / rounds keys. Local serve.py uses the same set. */
export function stripPlanFollowKeys(spec: string): string {
  if (spec === "h0" || !spec.startsWith("h0:")) return spec;
  const kept = spec
    .slice(3)
    .split(",")
    .map((p) => p.trim())
    .filter((p) => p && !PLAN_FOLLOW_KEYS.has(p.split("=")[0] ?? ""));
  return kept.length ? `h0:${kept.join(",")}` : "h0";
}

export function readServeSpecs(): { max: string; maxNoBestof: string; strong: string } {
  const text = fs.readFileSync(path.join(repo, "py/serve.py"), "utf8");
  const strongM = text.match(/^DEFAULT_STRONG = "(.*)"$/m);
  const maxM = text.match(/^DEFAULT_MAX = "(.*)"$/m);
  if (!strongM || !maxM) throw new Error("serve policies missing");
  const max = maxM[1];
  return {
    max,
    maxNoBestof: stripPlanFollowKeys(max),
    strong: strongM[1],
  };
}

export type ReplayLog = {
  seed: string;
  deckA: Record<string, number>;
  deckB: Record<string, number>;
  first: string;
  actions: unknown[];
};

export async function boot(page: Page, query: string) {
  await page.goto(`/${query ? `?${query}` : ""}`);
  await expect(page.locator("#bundleMeta")).toContainText("cards", { timeout: 30_000 });
  // Freeze the Max wall-clock guard so a 1-worker search is not cut over to Full.
  await page.evaluate(() => {
    window.__arena!.resetMaxTurnGuard();
    const t0 = Date.now();
    window.__arena!.setMaxTurnGuardClock(() => t0);
  });
}

export async function bodyFromLog(page: Page, log: ReplayLog) {
  return page.evaluate((replay) => {
    window.__arena!.loadLog({
      v: 1,
      kind: "replay-log",
      seed: String(replay.seed),
      deckA: replay.deckA,
      deckB: replay.deckB,
      first: replay.first,
      actions: replay.actions,
    });
    const hash = window.__arena!.hash();
    if (!hash) throw new Error("loadLog left no session hash");
    return {
      seed: String(replay.seed),
      deckA: JSON.stringify(replay.deckA),
      deckB: JSON.stringify(replay.deckB),
      first: replay.first,
      actions: window.__arena!.actions(),
      hash,
    };
  }, log);
}

export async function nativeAction(
  page: Page,
  log: ReplayLog,
  policy: string,
  botSeed: string,
): Promise<unknown> {
  await boot(page, "localbot=0&botworker=0");
  return page.evaluate(
    ({ replay, policy: pol, botSeed: seed }) => {
      window.__arena!.loadLog({
        v: 1,
        kind: "replay-log",
        seed: String(replay.seed),
        deckA: replay.deckA,
        deckB: replay.deckB,
        first: replay.first,
        actions: replay.actions,
      });
      return JSON.parse(window.__arena!.botAction(pol, seed));
    },
    { replay: log, policy, botSeed },
  );
}

export async function poolAction(
  page: Page,
  log: ReplayLog,
  policy: string,
  botSeed: string,
  cores: number,
): Promise<{ action: unknown; ms: number; trace: unknown }> {
  await boot(page, `localbot=0&botcores=${cores}`);
  const body = await bodyFromLog(page, log);
  return page.evaluate(
    async ({ body: b, policy: pol, botSeed: seed, cores: n }) => {
      const out = await window.__arena!.benchDecideAtPosition(b, pol, seed, n, { forcePool: true });
      return {
        action: JSON.parse(out.actionJson),
        ms: out.ms,
        trace: window.__arena!.lastBestofTrace(),
      };
    },
    { body, policy, botSeed, cores },
  );
}

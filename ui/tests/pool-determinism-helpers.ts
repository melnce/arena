import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { expect, type Page } from "@playwright/test";
import { stripPlanFollowKeys } from "../src/policy-labels.ts";

const repo = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "../..");

export { stripPlanFollowKeys };

/** Served string plus `planadapt=2` immediately before `planfirst=1`. */
export function withPlanadapt2(spec: string): string {
  if (!spec.includes("planfirst=1")) {
    throw new Error(`withPlanadapt2 needs planfirst=1: ${spec}`);
  }
  if (spec.includes("planadapt=")) {
    throw new Error(`withPlanadapt2 on a spec that already has planadapt: ${spec}`);
  }
  return spec.replace("planfirst=1", "planadapt=2,planfirst=1");
}

export function readServeSpecs(): {
  max: string;
  maxNoBestof: string;
  strong: string;
  strongNoPlans: string;
} {
  const text = fs.readFileSync(path.join(repo, "py/serve.py"), "utf8");
  const strongM = text.match(/^DEFAULT_STRONG = "(.*)"$/m);
  const maxM = text.match(/^DEFAULT_MAX = "(.*)"$/m);
  if (!strongM || !maxM) throw new Error("serve policies missing");
  const max = maxM[1];
  const strong = strongM[1];
  return {
    max,
    maxNoBestof: stripPlanFollowKeys(max),
    strong,
    strongNoPlans: stripPlanFollowKeys(strong),
  };
}

export type ReplayLog = {
  seed: string;
  deckA: Record<string, number>;
  deckB: Record<string, number>;
  first: string;
  actions: unknown[];
  /** E47 recording switch — load with `"as_recorded"` for pre-fix captures. */
  boundaryDeaths?: "rulebook" | "as_recorded";
};

export async function boot(page: Page, query: string) {
  await page.goto(`/old/${query ? `?${query}` : ""}`);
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
      boundaryDeaths: replay.boundaryDeaths,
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
      boundaryDeaths: replay.boundaryDeaths,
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
        boundaryDeaths: replay.boundaryDeaths,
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
  if (log.boundaryDeaths && body.boundaryDeaths !== log.boundaryDeaths) {
    throw new Error(
      `poolAction dropped boundaryDeaths (log=${log.boundaryDeaths} body=${body.boundaryDeaths})`,
    );
  }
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

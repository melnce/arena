import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { expect, test } from "@playwright/test";
import {
  boot,
  bodyFromLog,
  readServeSpecs,
  withPlanadapt2,
  type ReplayLog,
} from "./pool-determinism-helpers.ts";

const FIXTURE = path.resolve(
  path.dirname(fileURLToPath(import.meta.url)),
  "fixtures/pool-determinism-captures.json",
);

type CapturePos = ReplayLog & {
  id: string;
  botSeed: string;
  humanSide?: "a" | "b";
};

const { positions } = JSON.parse(fs.readFileSync(FIXTURE, "utf8")) as { positions: CapturePos[] };
const { strong: SERVED_STRONG } = readServeSpecs();

function patchSpec(spec: string, patches: Record<string, string>): string {
  const parts = spec
    .slice(3)
    .split(",")
    .map((p) => p.trim())
    .filter(Boolean);
  for (const [k, v] of Object.entries(patches)) {
    const i = parts.findIndex((p) => p.split("=")[0] === k);
    if (i >= 0) parts[i] = `${k}=${v}`;
    else parts.push(`${k}=${v}`);
  }
  return `h0:${parts.join(",")}`;
}

/** Served Full strength keys (built-ins, plans, rounds) at a CI-safe node budget. */
function cheapServedStrong(spec: string): string {
  return patchSpec(spec, {
    nodes: "80",
    k: "2",
    threads: "1",
    mulldeals: "2",
    tkill: "0",
    tkroll: "0",
    hbcheck: "0",
    hbk: "0",
    okill: "0",
    lostrank: "0",
    plans: "8",
    planw: "4",
    planin: "4",
    roundw: "8",
    roundp: "8",
    roundin: "4",
    beam: "1",
    depth: "1",
    planpol: "2",
    endscreen: "4",
  });
}

async function nativePlayBotTurn(
  page: import("@playwright/test").Page,
  pos: CapturePos,
  policy: string,
  botSide: string,
): Promise<unknown[]> {
  await boot(page, "localbot=0&botworker=0");
  await page.evaluate((replay) => {
    window.__arena!.loadLog({
      v: 1,
      kind: "replay-log",
      seed: String(replay.seed),
      deckA: replay.deckA,
      deckB: replay.deckB,
      first: replay.first,
      actions: replay.actions,
    });
  }, pos);
  return page.evaluate(
    ({ policy: pol, seed, side }) => {
      const actions: unknown[] = [];
      let s = BigInt(seed);
      const startTurn = document.getElementById("turnCounter")?.getAttribute("data-turn");
      for (let i = 0; i < 40; i++) {
        const tc = document.getElementById("turnCounter");
        const phase = tc?.getAttribute("data-phase") ?? "";
        const acting = tc?.getAttribute("data-acting") ?? "";
        const turn = tc?.getAttribute("data-turn");
        if (phase === "terminal" || acting !== side || turn !== startTurn) break;
        const act = JSON.parse(window.__arena!.botAction(pol, s.toString())) as unknown;
        window.__arena!.apply(act);
        actions.push(act);
        s += 1n;
      }
      return actions;
    },
    { policy, seed: pos.botSeed, side: botSide },
  );
}

test("served Full strength parses in the browser (built-ins, plans, rounds)", async ({ page }) => {
  await boot(page, "localbot=0");
  const served = await page.evaluate(() => window.__arena!.servedStrong());
  expect(served).toBe(SERVED_STRONG);
  expect(served).toContain("plans=24");
  expect(served).toContain("planw=4");
  expect(served).toContain("rounds=3");
  expect(served).toContain("roundavg=4-4");
  expect(served).toContain("roundw=32");
  expect(served).toContain("endw=4096");
  expect(served).toContain("endp=12");
  expect(served).toContain("endcost=0.0002");
  expect(served.includes("planadapt=")).toBe(false);
  expect(served).toContain("endpk=8");
  expect(served).toContain("endcap=5");
  expect(served).toContain("endsd=27");
  expect(served).toContain("roundp=24");
  expect(served).toContain("roundown=0.4");
  expect(served).toContain("endpts=h0-endpts-v7");
  expect(served).toContain("hand=h0-hand-v2");
  expect(served).toContain("roundbot=h0-quick-v9");
  expect(served).toContain("beam=12");
  expect(served).toContain("k=4");
  expect(served).toContain("roundline=1");
  expect(served).toContain("planfirst=1");
  expect(served).toContain("planvar=3");
  expect(served).toContain("planvarof=2");
  expect(served).toContain("planvarp=24");
  expect(served).toContain("planvarin=60");
  expect(served).toContain("planbot=h0-quick-v8");
  expect(served).toContain("planpol=8");
  expect(served).toContain("okcheck=32");
  expect(served).toContain("planrace=1");
  expect(served.includes("planadapt=")).toBe(false);
  expect(served.includes(".json")).toBe(false);
});

test("one own turn: cheapened served Full, native vs plan driver 1w/8w", async ({ page }) => {
  test.setTimeout(300_000);
  const pos = positions[0];
  expect(pos).toBeTruthy();
  const spec = cheapServedStrong(SERVED_STRONG);
  expect(spec).toContain("endpts=h0-endpts-v7");
  expect(spec).toContain("hand=h0-hand-v2");
  expect(spec).toContain("roundbot=h0-quick-v9");
  expect(spec).toContain("plans=8");
  expect(spec).toContain("rounds=3");
  const side = pos.humanSide === "a" ? "b" : "a";
  const native = await nativePlayBotTurn(page, pos, spec, side);
  expect(native.length, "need a complete own turn").toBeGreaterThan(0);

  const byCores: unknown[][] = [];
  for (const cores of [1, 3, 8]) {
    await boot(page, `localbot=0&botcores=${cores}`);
    const body = await bodyFromLog(page, pos);
    const out = await page.evaluate(
      async ({ body: b, policy, seed, cores: n, botSide }) => {
        return window.__arena!.benchPlayBotTurn(b, policy, seed, n, botSide);
      },
      {
        body,
        policy: spec,
        seed: pos.botSeed,
        cores,
        botSide: side,
      },
    );
    byCores.push(out.decisions.map((d) => d.action));
  }
  expect(byCores[0], "1 worker vs native").toEqual(native);
  expect(byCores[1], "3 workers vs native").toEqual(native);
  expect(byCores[2], "8 workers vs native").toEqual(native);
});

test("one own turn: cheapened Full + roundline=1, native vs plan driver 1w/8w", async ({
  page,
}) => {
  test.setTimeout(300_000);
  const pos = positions[0];
  expect(pos).toBeTruthy();
  const spec = `${cheapServedStrong(SERVED_STRONG)},roundline=1`;
  expect(spec).toContain("roundline=1");
  expect(spec).toContain("roundbot=h0-quick-v9");
  const side = pos.humanSide === "a" ? "b" : "a";
  const native = await nativePlayBotTurn(page, pos, spec, side);
  expect(native.length, "need a complete own turn").toBeGreaterThan(0);

  const byCores: unknown[][] = [];
  for (const cores of [1, 3, 8]) {
    await boot(page, `localbot=0&botcores=${cores}`);
    const body = await bodyFromLog(page, pos);
    const out = await page.evaluate(
      async ({ body: b, policy, seed, cores: n, botSide }) => {
        return window.__arena!.benchPlayBotTurn(b, policy, seed, n, botSide);
      },
      {
        body,
        policy: spec,
        seed: pos.botSeed,
        cores,
        botSide: side,
      },
    );
    byCores.push(out.decisions.map((d) => d.action));
  }
  expect(byCores[0], "1 worker vs native").toEqual(native);
  expect(byCores[1], "3 workers vs native").toEqual(native);
  expect(byCores[2], "8 workers vs native").toEqual(native);
});

test("one own turn: cheapened Full + planrace=1, native vs plan driver 1w/8w", async ({
  page,
}) => {
  test.setTimeout(300_000);
  const pos = positions[0];
  expect(pos).toBeTruthy();
  const spec = `${cheapServedStrong(SERVED_STRONG)},planrace=1`;
  expect(spec).toContain("planrace=1");
  expect(spec).toContain("planvar=3");
  expect(spec).toContain("planvarof=2");
  const side = pos.humanSide === "a" ? "b" : "a";
  const native = await nativePlayBotTurn(page, pos, spec, side);
  expect(native.length, "need a complete own turn").toBeGreaterThan(0);

  const byCores: unknown[][] = [];
  for (const cores of [1, 3, 8]) {
    await boot(page, `localbot=0&botcores=${cores}`);
    const body = await bodyFromLog(page, pos);
    const out = await page.evaluate(
      async ({ body: b, policy, seed, cores: n, botSide }) => {
        return window.__arena!.benchPlayBotTurn(b, policy, seed, n, botSide);
      },
      {
        body,
        policy: spec,
        seed: pos.botSeed,
        cores,
        botSide: side,
      },
    );
    byCores.push(out.decisions.map((d) => d.action));
  }
  expect(byCores[0], "1 worker vs native").toEqual(native);
  expect(byCores[1], "3 workers vs native").toEqual(native);
  expect(byCores[2], "8 workers vs native").toEqual(native);
});

test("one own turn: cheapened Full + rounddrop/roundeps/roundgrow/planrace, native vs 1w/3w/8w", async ({
  page,
}) => {
  test.setTimeout(300_000);
  const pos = positions[0];
  expect(pos).toBeTruthy();
  const spec = patchSpec(cheapServedStrong(SERVED_STRONG), {
    roundw: "64",
    roundshare: "0.9/0.9/0.9/0.9/0.9",
    rounddrop: "0.1",
    roundeps: "0.2",
    roundgrow: "1",
    planrace: "1",
  });
  expect(spec).toContain("rounddrop=0.1");
  expect(spec).toContain("roundeps=0.2");
  expect(spec).toContain("roundgrow=1");
  expect(spec).toContain("planrace=1");
  expect(spec).toContain("roundshare=0.9/0.9/0.9/0.9/0.9");
  const side = pos.humanSide === "a" ? "b" : "a";
  const native = await nativePlayBotTurn(page, pos, spec, side);
  expect(native.length, "need a complete own turn").toBeGreaterThan(0);

  const byCores: unknown[][] = [];
  for (const cores of [1, 3, 8]) {
    await boot(page, `localbot=0&botcores=${cores}`);
    const body = await bodyFromLog(page, pos);
    const out = await page.evaluate(
      async ({ body: b, policy, seed, cores: n, botSide }) => {
        return window.__arena!.benchPlayBotTurn(b, policy, seed, n, botSide);
      },
      {
        body,
        policy: spec,
        seed: pos.botSeed,
        cores,
        botSide: side,
      },
    );
    byCores.push(out.decisions.map((d) => d.action));
  }
  expect(byCores[0], "1 worker vs native").toEqual(native);
  expect(byCores[1], "3 workers vs native").toEqual(native);
  expect(byCores[2], "8 workers vs native").toEqual(native);
});

test("missile ply73: cheap Full with planadapt=2, native vs plan driver 1w/8w", async ({
  page,
}) => {
  test.setTimeout(300_000);
  const missilePath = path.resolve(
    path.dirname(fileURLToPath(import.meta.url)),
    "../../engine/tests/data/planadapt_chance_capture.json",
  );
  const cap = JSON.parse(fs.readFileSync(missilePath, "utf8")) as {
    seed: string;
    deckA: Record<string, number>;
    deckB: Record<string, number>;
    first: string;
    actions: unknown[];
  };
  const pos = {
    id: "missile-ply73",
    seed: String(cap.seed),
    deckA: cap.deckA,
    deckB: cap.deckB,
    first: cap.first,
    actions: (cap.actions ?? []).slice(0, 73),
    botSeed: "6",
    humanSide: "b" as const,
  };
  const spec = withPlanadapt2(
    patchSpec(cheapServedStrong(SERVED_STRONG), { depth: "10", nodes: "2000" }),
  );
  expect(spec).toContain("planadapt=2");
  expect(spec).toContain("depth=10");
  const side = "a";
  const native = await nativePlayBotTurn(page, pos, spec, side);
  expect(native.length, "need a complete own turn").toBeGreaterThan(0);

  const byCores: unknown[][] = [];
  for (const cores of [1, 8]) {
    await boot(page, `localbot=0&botcores=${cores}`);
    const body = await bodyFromLog(page, pos);
    const out = await page.evaluate(
      async ({ body: b, policy, seed, cores: n, botSide }) => {
        return window.__arena!.benchPlayBotTurn(b, policy, seed, n, botSide);
      },
      {
        body,
        policy: spec,
        seed: pos.botSeed,
        cores,
        botSide: side,
      },
    );
    byCores.push(out.decisions.map((d) => d.action));
  }
  expect(byCores[0], "1 worker vs native").toEqual(native);
  expect(byCores[1], "8 workers vs native").toEqual(native);
});


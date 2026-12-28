/** Everything around the cards: history, reading, the bot, watching, links, positions. */
import { expect, test, type Page } from "@playwright/test";
import { readServeSpecs } from "./pool-determinism-helpers.ts";
import {
  advance,
  fillCorners,
  finger,
  layoutFaults,
  mouse,
  openTable,
  pointOn,
  SCREENS,
  startMatch,
  tableHash,
} from "./v2-helpers.ts";

const SWORD_FOREST = { deckA: "wgp-sword-pirate", deckB: "wgp-forest-combo", seed: "4242" };

const button = (page: Page, name: string) => page.getByRole("button", { name, exact: true });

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

/** Served Full strength keys at a CI-safe node budget, still with plans and `drawfirst`. */
function cheapServedStrong(spec: string): string {
  return patchSpec(spec, {
    nodes: "2000",
    threads: "1",
    roundw: "16",
    plans: "8",
    planw: "4",
    planpol: "2",
    endw: "16",
    endp: "2",
    endscreen: "4",
    tkill: "0",
    tkroll: "0",
    hbcheck: "0",
    hbk: "0",
    okill: "0",
    lostrank: "0",
  });
}

function firstTurnOfB(actions: Array<Record<string, { player?: string }>>): typeof actions {
  let i = 0;
  while (i < actions.length && "mulligan" in actions[i]!) i++;
  while (
    i < actions.length &&
    !("end_turn" in actions[i]! && actions[i]!.end_turn?.player === "a")
  ) {
    i++;
  }
  if (i < actions.length) i++;
  const out: typeof actions = [];
  while (i < actions.length) {
    const a = actions[i]!;
    out.push(a);
    if ("end_turn" in a && a.end_turn?.player === "b") break;
    i++;
  }
  return out;
}

test.describe("history", () => {
  test("undo, redo, mark, return and reroll", async ({ page }) => {
    await openTable(page);
    await startMatch(page, SWORD_FOREST);
    await advance(page, 7);
    const before = await tableHash(page);
    await advance(page, 1, 7);
    const after = await tableHash(page);

    await button(page, "Undo").click();
    expect(await tableHash(page)).toBe(before);
    await button(page, "Redo").click();
    expect(await tableHash(page)).toBe(after);
    await page.keyboard.press("Control+z");
    expect(await tableHash(page)).toBe(before);
    await page.keyboard.press("Control+Shift+z");
    expect(await tableHash(page)).toBe(after);

    // Nothing to return to until there is a mark.
    await expect(button(page, "Return")).toHaveCount(0);
    await button(page, "Mark").click();
    const passTurns = () =>
      page.evaluate(() => {
        const { act, legal, botAction, full } = window.__arena2!;
        for (let n = 0; n < 6; n++) act(legal().find((a) => "end_turn" in a) ?? botAction("first-legal", String(n)));
        return JSON.stringify(full()!.players.a.hand.concat(full()!.players.b.hand).map((c) => c.card));
      });
    const drawn = await passTurns();
    await button(page, "Return").click();
    expect(await tableHash(page)).toBe(after);
    expect(await passTurns()).toBe(drawn);
    await button(page, "Reroll").click();
    expect(await tableHash(page)).toBe(after);
    expect(await passTurns()).not.toBe(drawn);
  });

  test("against the bot, undo goes back to a decision of yours or is not offered", async ({ page }) => {
    await openTable(page);
    await startMatch(page, { ...SWORD_FOREST, mode: "vs-bot", first: "b" });
    // Before your opening hand there is only the bot's.
    await expect(page.locator(".dialog--hand .dialog-actions button")).toHaveText(["Keep this hand"]);
    await button(page, "Keep this hand").click();
    await page.waitForFunction(() => window.__arena2!.match.humanMayAct && window.__arena2!.full()!.turn === 1);
    await button(page, "Undo").click();
    await expect(page.locator(".opening-card")).toHaveCount(4);
  });
});

test.describe("reading on a touch screen", () => {
  test.use({ viewport: { width: 1280, height: 800 }, hasTouch: true });

  test("holding a card reads it, and the next tap only puts the text away", async ({ page }) => {
    await openTable(page);
    const hand = await finger(page);
    await startMatch(page, SWORD_FOREST);
    const card = page.locator(".opening-card").first();
    const box = (await card.boundingBox())!;
    const at = { x: box.x + box.width / 2, y: box.y + box.height / 2 };
    const cdp = await page.context().newCDPSession(page);
    await cdp.send("Input.dispatchTouchEvent", { type: "touchStart", touchPoints: [{ ...at, id: 1 }] });
    await expect(page.locator(".reader")).toBeVisible();
    await cdp.send("Input.dispatchTouchEvent", { type: "touchEnd", touchPoints: [] });
    await expect(card).toHaveAttribute("aria-pressed", "false");
    await hand.tap(at);
    await expect(page.locator(".reader")).toHaveCount(0);
    await expect(card).toHaveAttribute("aria-pressed", "false");
    await hand.tap(at);
    await expect(card).toHaveAttribute("aria-pressed", "true");
  });

  test("End turn answers right after a dragged card", async ({ page }) => {
    await openTable(page, "normal");
    const hand = await finger(page);
    // Several times, because the browser only sometimes takes the drag for a fling.
    for (const seed of ["500", "501", "502", "503", "504"]) {
      await startMatch(page, { ...SWORD_FOREST, seed });
      // On to a turn with a card that is played without a question.
      const ref = await page.evaluate(() => {
        const { act, botAction, match } = window.__arena2!;
        for (let n = 0; n < 60; n++) {
          const { snap, touch } = match.state.get();
          for (const [ref, action] of snap!.phase === "play" ? touch!.play : []) {
            const probe = match.session!.game.clone();
            probe.apply(JSON.stringify(action));
            const asks = probe.phase() !== "main";
            probe.free();
            if (!asks) return ref;
          }
          act(botAction("h0", String(n)));
        }
        throw new Error("no such card came up");
      });
      await page.waitForTimeout(200);
      const table = (await page.locator(".seam").boundingBox())!;
      const dial = (await page.locator(".dial-button").boundingBox())!;
      await hand.drag(await pointOn(page, ref), { x: table.x + table.width / 2, y: table.y + table.height / 2 });
      await page.waitForTimeout(120);
      await hand.tap({ x: dial.x + dial.width / 2, y: dial.y + dial.height / 2 });
      await expect
        .poll(() => page.evaluate(() => window.__arena2!.actions().slice(-2).map((a) => Object.keys(a)[0])), { message: `seed ${seed}` })
        .toEqual(["play", "end_turn"]);
    }
  });
});

test("the click after a tap never presses what the tap has opened", async ({ page }) => {
  await openTable(page);
  await startMatch(page, { deckA: "wgp-forest-combo", deckB: "wgp-sword-pirate", seed: "13" });
  await advance(page, 14);
  // This card asks for one of its effects. Safari names the mouse, not the finger, in the click that follows.
  await page.locator('.hand [data-ref="hand:a:2"]').evaluate((card) => {
    for (const type of ["pointerdown", "pointerup"]) {
      card.dispatchEvent(new PointerEvent(type, { bubbles: true, pointerId: 7, pointerType: "touch" }));
    }
  });
  const option = page.locator(".choice-option").first();
  await option.evaluate((el) =>
    el.dispatchEvent(new PointerEvent("click", { bubbles: true, cancelable: true, detail: 1, pointerId: 1, pointerType: "mouse" })),
  );
  const played = () => page.evaluate(() => window.__arena2!.actions().slice(14).map((a) => Object.keys(a)[0]));
  expect(await played()).toEqual(["play"]);
  await option.click();
  expect(await played()).toEqual(["play", "choose"]);
});

test.describe("against the bot", () => {
  test("from the start screen to the result, with the bot's hand never on the page", async ({ page }) => {
    test.setTimeout(180_000);
    const errors = await openTable(page);
    await page.evaluate(() => window.__arena2!.settings.change({ mode: "vs-bot", first: "a", bot: "h0" }));
    await button(page, "Start match").click();
    await expect(page.getByRole("dialog", { name: "Opening hand" })).toBeVisible();
    await button(page, "Keep this hand").click();
    let spotlights = 0;
    for (let n = 0; n < 2000; n++) {
      const now = await page.evaluate((n) => {
        const { match, act, botAction, full } = window.__arena2!;
        if (full()!.phase === "terminal") return "over";
        if (match.humanMayAct) act(botAction("h0", String(n)));
        return document.querySelector(".spotlight") ? "spotlight" : "";
      }, n);
      if (now === "over") break;
      if (now === "spotlight") spotlights++;
      if (n % 10 === 0) {
        const leak = await page.evaluate(() => {
          const shown = document.querySelectorAll('.hand[data-side="top"] .card-back').length;
          const named = document.querySelectorAll('.hand[data-side="top"] :is([data-card], [data-ref], img)').length;
          return { missing: window.__arena2!.full()!.players.b.hand.length - shown, named };
        });
        expect(leak).toEqual({ missing: 0, named: 0 });
      }
      await page.waitForTimeout(50);
    }
    expect(spotlights).toBeGreaterThan(0);
    await expect(page.locator(".dialog--result h1")).toHaveText(/You win|The bot wins|Draw/);
    await button(page, "See the table").click();
    await expect(page.locator(".dialog--result")).toHaveCount(0);
    await page.locator(".result-tab").click();
    const seed = await page.evaluate(() => window.__arena2!.match.session!.cfg.seed.toString());
    await button(page, "Same seed again").click();
    await expect(page.getByRole("dialog", { name: "Opening hand" })).toBeVisible();
    expect(await page.evaluate(() => window.__arena2!.match.session!.cfg.seed.toString())).toBe(seed);
    expect(errors).toEqual([]);
  });

  test("the bot makes the same moves in both clients", async ({ page }) => {
    test.setTimeout(180_000);
    await openTable(page);
    await startMatch(page, SWORD_FOREST);
    const log = await page.evaluate(() => {
      const { act, botAction, full, match, exportLog } = window.__arena2!;
      for (let n = 0; full()!.turn < 4 || match.state.get().snap!.phase !== "play" || full()!.active !== "a"; n++) {
        act(botAction("h0", String(n)));
      }
      return exportLog();
    });
    /** You pass up to three turns, or until the bot has won; returns everything played by then. */
    const passThreeTurns = async (client: "__arena" | "__arena2", endTurn: string) => {
      const over = () => page.evaluate((c) => (window[c]!.full() as { phase: unknown }).phase === "terminal", client);
      const botIsDone = () =>
        page.waitForFunction(
          (c) => {
            const legal = window[c]!.legal() as Array<{ end_turn?: { player: string } }>;
            return legal.length === 0 || legal.some((a) => a.end_turn?.player === "a");
          },
          client,
          { timeout: 60_000 },
        );
      await botIsDone();
      for (let turn = 0; turn < 3 && !(await over()); turn++) {
        await page.locator(endTurn).click();
        await botIsDone();
      }
      return page.evaluate((c) => window[c]!.actions(), client);
    };
    await page.evaluate(() => window.__arena2!.armBot("a", "h0:nodes=6000"));
    const second = await passThreeTurns("__arena2", ".dial-button");
    expect(second.length).toBeGreaterThan(log.actions.length + 12);

    await page.goto("/old/?localbot=0");
    await expect(page.locator("#bundleMeta")).toContainText("cards", { timeout: 30_000 });
    await page.evaluate((l) => window.__arena!.loadLog(l), log);
    await page.evaluate(() => window.__arena!.armVsBot({ humanSide: "a", botPolicy: "h0:nodes=6000" }));
    expect(await passThreeTurns("__arena", "#endTurnRed:visible, #endTurnBlue:visible")).toEqual(second);
  });

  test("worker failonce retries one decision", async ({ page }) => {
    test.setTimeout(120_000);
    await page.goto("/?localbot=0&botworker=failonce&botcores=4");
    await page.waitForFunction(() => window.__arena2 != null, null, { timeout: 30_000 });
    await expect(page.locator(".boot")).toHaveCount(0);
    await page.evaluate(() => {
      window.__arena2!.settings.change({ animations: "off" });
      window.__arena2!.playback.rate = 1;
      localStorage.setItem("svwb.botCores", "4");
    });
    const spec = cheapServedStrong(readServeSpecs().strong);
    await startMatch(page, { ...SWORD_FOREST, mode: "vs-bot", first: "b", policy: spec });
    await expect(page.getByRole("dialog", { name: "Opening hand" })).toBeVisible();
    await button(page, "Keep this hand").click();
    const before = await page.waitForFunction(
      () => {
        const actions = window.__arena2!.actions() as Array<Record<string, unknown>>;
        if (actions.filter((a) => "mulligan" in a).length < 2) return null;
        if (actions.some((a) => !("mulligan" in a))) return null;
        return { botSeq: window.__arena2!.match.session!.botSeq };
      },
      null,
      { timeout: 30_000 },
    );
    const after = await page.waitForFunction(
      () => {
        const actions = window.__arena2!.actions() as Array<Record<string, unknown>>;
        if (actions.filter((a) => !("mulligan" in a)).length !== 1) return null;
        return {
          botSeq: window.__arena2!.match.session!.botSeq,
          backend: window.__arena2!.lastBotWorkerStep().backend,
        };
      },
      null,
      { timeout: 90_000 },
    );
    const seq0 = (await before.jsonValue()).botSeq;
    const got = await after.jsonValue();
    expect(got.backend, `backend after the first bot action: ${got.backend}`).toBe("worker-retry");
    // Bot mulligan used one seed. The retried search must use exactly one more, not two.
    expect(got.botSeq, `botSeq ${seq0} → ${got.botSeq}`).toBe(2);
    expect(got.botSeq - seq0).toBeLessThanOrEqual(1);
  });
});

test("watching two bots: pause, step, play to the end", async ({ page }) => {
  test.setTimeout(180_000);
  await openTable(page, "normal");
  await page.evaluate(() => window.__arena2!.settings.change({ watchSpeed: 5 }));
  await startMatch(page, { ...SWORD_FOREST, mode: "watch" });
  const played = () => page.evaluate(() => window.__arena2!.actions().length);
  await expect.poll(played).toBeGreaterThan(1);
  await button(page, "Pause").click();
  const paused = await played();
  await page.waitForTimeout(1200);
  expect(await played()).toBe(paused);
  await button(page, "Step").click();
  await expect.poll(played).toBe(paused + 1);
  await button(page, "Undo").click();
  expect(await played()).toBe(paused);
  await page.evaluate(() => window.__arena2!.settings.change({ watchSpeed: 20 }));
  await button(page, "Play").click();
  await expect(page.locator(".dialog--result h1")).toHaveText(/Bot [AB] wins|Draw/, { timeout: 120_000 });
});

test("watching two bots: Full strength does not take the extra play point on B's first turn", async ({
  page,
}) => {
  test.setTimeout(180_000);
  const spec = cheapServedStrong(readServeSpecs().strong);
  expect(spec).toContain("vardraw=1");
  expect(spec).toContain("drawfirst=1");
  expect(spec).toContain("plans=");
  await openTable(page);
  await page.evaluate(() => window.__arena2!.settings.change({ watchSpeed: 20 }));
  await startMatch(page, {
    deckA: "s11-rune-spell",
    deckB: "s11-dragon-fennie",
    seed: "5151",
    first: "a",
    mode: "watch",
    policy: spec,
  });
  await expect
    .poll(
      async () => {
        const actions = await page.evaluate(
          () => window.__arena2!.actions() as Array<Record<string, { player?: string }>>,
        );
        return firstTurnOfB(actions).some((a) => "end_turn" in a && a.end_turn?.player === "b");
      },
      { timeout: 120_000 },
    )
    .toBe(true);
  const actions = await page.evaluate(
    () => window.__arena2!.actions() as Array<Record<string, { player?: string }>>,
  );
  const bTurn = firstTurnOfB(actions).map((a) => Object.keys(a)[0]);
  expect(bTurn, `B's first turn: ${bTurn.join(",")}`).not.toContain("bonus_pp");
});

test("watching two bots: each side is asked with its own strength", async ({ page }) => {
  test.setTimeout(180_000);
  await page.addInitScript(() => {
    const policies: string[] = [];
    (window as unknown as { __watchPolicies: string[] }).__watchPolicies = policies;
    const orig = Worker.prototype.postMessage;
    Worker.prototype.postMessage = function (msg: unknown, ...rest: unknown[]) {
      if (msg && typeof msg === "object" && "policy" in msg && typeof (msg as { policy: unknown }).policy === "string") {
        policies.push((msg as { policy: string }).policy);
      }
      return orig.apply(this, [msg, ...rest] as never);
    };
  });
  const plans = cheapServedStrong(readServeSpecs().strong);
  await openTable(page);
  await page.evaluate(() => window.__arena2!.settings.change({ watchSpeed: 20 }));
  await startMatch(page, {
    deckA: "s11-rune-spell",
    deckB: "s11-dragon-fennie",
    seed: "5151",
    first: "a",
    mode: "watch",
    policyA: "h0",
    policyB: plans,
  });
  await expect
    .poll(
      async () => {
        const seen = await page.evaluate(
          () => (window as unknown as { __watchPolicies: string[] }).__watchPolicies ?? [],
        );
        return (
          seen.some((p) => p === "h0" || (p.startsWith("h0:") && !p.includes("plans="))) &&
          seen.some((p) => p.includes("plans=") && p.includes("drawfirst=1"))
        );
      },
      { timeout: 120_000 },
    )
    .toBe(true);
});

test("watching two bots: pause drops a thinking decision; Step twice is one action", async ({
  page,
}) => {
  test.setTimeout(180_000);
  await openTable(page);
  await page.evaluate(() => window.__arena2!.settings.change({ watchSpeed: 20 }));
  await startMatch(page, {
    ...SWORD_FOREST,
    mode: "watch",
    policy: "h0:nodes=128000,horizon=3,k=4",
  });
  const actions = () => page.evaluate(() => window.__arena2!.actions().length);
  // Paused in the very moment in which a bot thinks: nothing can finish in between.
  const paused = await page.waitForFunction(
    () => {
      const { match, actions } = window.__arena2!;
      if (match.state.get().thinkingSince == null) return null;
      const n = actions().length;
      match.pauseWatch();
      return { n };
    },
    null,
    { timeout: 60_000 },
  );
  const { n } = (await paused.jsonValue())!;
  await page.waitForTimeout(3000);
  expect(await actions()).toBe(n);
  // The second press comes while the first decision is on its way.
  await page.evaluate(() => {
    const { match } = window.__arena2!;
    match.stepWatch();
    match.stepWatch();
  });
  await expect.poll(actions, { timeout: 120_000 }).toBe(n + 1);
  await page.waitForTimeout(1500);
  expect(await actions()).toBe(n + 1);
});

const SLOW_WATCH = "h0:nodes=128000,horizon=3,k=4";

test("watching two bots: Pause and Play in one task keeps using the workers", async ({ page }) => {
  test.setTimeout(180_000);
  await openTable(page);
  await page.evaluate(() => window.__arena2!.settings.change({ watchSpeed: 20 }));
  await startMatch(page, { ...SWORD_FOREST, mode: "watch", policy: SLOW_WATCH });
  await page.waitForFunction(() => window.__arena2!.match.state.get().thinkingSince != null, null, {
    timeout: 60_000,
  });
  const n = await page.evaluate(() => window.__arena2!.actions().length);
  await page.evaluate(() => {
    window.__arena2!.match.pauseWatch();
    window.__arena2!.match.playWatch();
  });
  await expect
    .poll(() => page.evaluate(() => window.__arena2!.actions().length), { timeout: 120_000 })
    .toBeGreaterThan(n);
  const backend = await page.evaluate(() => window.__arena2!.lastBotWorkerStep().backend);
  expect(backend, `backend after Pause+Play: ${backend}`).not.toBe("main");
});

test("watching two bots: a new watched match while a bot thinks goes on on the workers", async ({
  page,
}) => {
  test.setTimeout(180_000);
  await openTable(page);
  await page.evaluate(() => window.__arena2!.settings.change({ watchSpeed: 20 }));
  await startMatch(page, { ...SWORD_FOREST, mode: "watch", policy: SLOW_WATCH });
  await page.waitForFunction(() => window.__arena2!.match.state.get().thinkingSince != null, null, {
    timeout: 60_000,
  });
  await page.evaluate(() => {
    const s = window.__arena2!.match.session!;
    window.__arena2!.start({
      seed: "99",
      deckA: s.cfg.deckA,
      deckB: s.cfg.deckB,
      deckAId: s.cfg.deckAId,
      deckBId: s.cfg.deckBId,
      first: "a",
      mode: "watch",
      humanSide: "a",
      hideBotHand: true,
      policyA: s.cfg.policyA,
      policyB: s.cfg.policyB,
    });
  });
  await expect
    .poll(
      async () => {
        const actions = await page.evaluate(
          () => window.__arena2!.actions() as Array<Record<string, unknown>>,
        );
        return actions.filter((a) => !("mulligan" in a)).length;
      },
      { timeout: 120_000 },
    )
    .toBeGreaterThan(0);
  const backend = await page.evaluate(() => window.__arena2!.lastBotWorkerStep().backend);
  expect(backend, `backend of the new match: ${backend}`).not.toBe("main");
  expect(await page.evaluate(() => window.__arena2!.match.session!.cfg.seed.toString())).toBe("99");
});

test("watching two bots: a new match started while a bot thinks has only its own actions", async ({
  page,
}) => {
  test.setTimeout(180_000);
  await openTable(page);
  await page.evaluate(() => window.__arena2!.settings.change({ watchSpeed: 20 }));
  await startMatch(page, {
    ...SWORD_FOREST,
    mode: "watch",
    policy: "h0:nodes=128000,horizon=3,k=4",
  });
  await page.waitForFunction(() => window.__arena2!.match.state.get().thinkingSince != null, null, {
    timeout: 60_000,
  });
  await startMatch(page, { ...SWORD_FOREST, seed: "99", mode: "hotseat", policy: "first-legal" });
  await page.waitForTimeout(3000);
  expect(await page.evaluate(() => window.__arena2!.actions().length)).toBe(0);
  expect(await page.evaluate(() => window.__arena2!.match.session!.cfg.mode)).toBe("hotseat");
});

for (const mode of ["hotseat", "vs-bot"] as const) {
  test(`the address of a match opens the same match, ${mode}`, async ({ page }) => {
    await openTable(page);
    await startMatch(page, { ...SWORD_FOREST, mode });
    const address = page.url();
    expect(address).toContain("seed=4242");
    await page.goto("about:blank");
    await page.goto(address);
    await expect(page.locator(".opening-card")).toHaveCount(4, { timeout: 30_000 });
    const cfg = await page.evaluate(() => {
      const { seed, deckAId, deckBId, mode } = window.__arena2!.match.session!.cfg;
      return [seed.toString(), deckAId, deckBId, mode];
    });
    expect(cfg).toEqual(["4242", SWORD_FOREST.deckA, SWORD_FOREST.deckB, mode]);
  });
}

test("a saved position survives a reload and opens in the old client too", async ({ page }) => {
  await openTable(page);
  await startMatch(page, SWORD_FOREST);
  await advance(page, 20);
  const hash = await tableHash(page);
  const log = await page.evaluate(() => window.__arena2!.exportLog());
  page.on("dialog", (d) => void d.accept("Before the push"));
  await button(page, "Settings").click();
  await button(page, "Save this position").click();
  await page.reload();
  await page.waitForFunction(() => window.__arena2 != null);
  // The match starts again with its opening hand, and the settings are in reach beside it.
  await expect(page.locator(".opening-card")).toHaveCount(4);
  await button(page, "Settings").click();
  await page.locator(".position-name", { hasText: "Before the push" }).click();
  await expect.poll(() => tableHash(page)).toBe(hash);

  await page.goto("/old/?localbot=0");
  await expect(page.locator("#bundleMeta")).toContainText("cards", { timeout: 30_000 });
  await page.evaluate((l) => window.__arena!.loadLog(l), log);
  expect(await page.evaluate(() => window.__arena!.hash())).toBe(hash);
});

test("hovering explains a card, and the start screen's own buttons stay reachable", async ({ page }) => {
  const errors = await openTable(page);
  await button(page, "Settings").click();
  await expect(page.getByRole("dialog", { name: "Settings" })).toBeVisible();
  await page.keyboard.press("Escape");
  await page.locator(".setup-deck").first().click();
  await expect(page.locator(".deck-tile").first()).toBeVisible();
  await page.keyboard.press("Escape");
  await startMatch(page, SWORD_FOREST);
  await advance(page, 12);
  const at = await pointOn(page, "hand:a:0");
  await mouse(page).tap({ x: 5, y: 450 });
  await page.mouse.move(at.x, at.y);
  const name = await page.evaluate(() => window.__arena2!.full()!.players.a.hand[0]!.name);
  await expect(page.locator(".reader")).toContainText(name);
  expect(errors).toEqual([]);
});

test("the start screen fits on every screen", async ({ page }) => {
  await openTable(page);
  for (const [width, height] of SCREENS) {
    await page.setViewportSize({ width, height });
    expect(await page.evaluate(layoutFaults), `${width} × ${height}`).toEqual([]);
  }
});

for (const hidden of [false, true]) {
  const mode = hidden ? "the bot's hand hidden" : "both hands open";
  test(`${mode}: on every screen all is in view, nothing covers anything, and no line is cut`, async ({ page }) => {
    await openTable(page);
    await startMatch(page, { deckA: "wgp-rune-test-subject", deckB: "meta-haven-evo", seed: "1002", first: "b" });
    // A late turn with full boards and nine cards in one hand.
    await advance(page, 115);
    if (hidden) await page.evaluate(() => window.__arena2!.armBot("a", "first-legal"));
    // A replayed turn adds the way back to its review.
    else await page.evaluate(() => window.__arena2!.match.state.set({ behind: "review" }));
    await expect(page.locator(".piece")).toHaveCount(10);
    await fillCorners(page);
    await expect(page.locator(".crest--empty")).toHaveCount(0);
    for (const [width, height] of SCREENS) {
      await page.setViewportSize({ width, height });
      expect(await page.evaluate(layoutFaults), `${width} × ${height}`).toEqual([]);
    }
  });
}

/** Driving the client the way a person does: with a mouse or with a finger. */
import { expect, type Page } from "@playwright/test";
import type { Hooks } from "../v2/src/app/debug.ts";
import type { Animations } from "../v2/src/app/settings.ts";
import type { NeutralAction, PlayerId, SessionConfig } from "../src/types.ts";

declare global {
  interface Window {
    __arena2?: Hooks;
  }
}

/**
 * Opens the client and returns the list that collects its uncaught errors. Moves happen at once unless
 * a test wants to see them; `rate` 10 shows them ten times as fast. No match is reviewed by itself, which would
 * take the processor from the rest of the test, unless the test has switched that on before.
 */
export async function openTable(page: Page, animations: Animations = "off", rate = 1): Promise<string[]> {
  const errors: string[] = [];
  page.on("pageerror", (e) => errors.push(e.message));
  page.on("console", (m) => m.type() === "error" && !m.location().url.startsWith("http") && errors.push(m.text()));
  await page.addInitScript(() => {
    if (localStorage.getItem("arena2.autoReview") === null) localStorage.setItem("arena2.autoReview", "0");
  });
  await page.goto("/?localbot=0");
  await page.waitForFunction(() => window.__arena2 != null, null, { timeout: 30_000 });
  await expect(page.locator(".boot")).toHaveCount(0);
  await page.evaluate(
    ([animations, rate]) => {
      window.__arena2!.settings.change({ animations });
      window.__arena2!.playback.rate = rate;
    },
    [animations, rate] as const,
  );
  return errors;
}

/** Until every move made so far has been shown. */
export const allShown = (page: Page) =>
  page.waitForFunction(() => !window.__arena2!.playback.state.get().busy, null, { timeout: 60_000 });

type MatchOptions = {
  deckA: string;
  deckB: string;
  seed: string;
  mode?: SessionConfig["mode"];
  first?: SessionConfig["first"];
  policy?: string;
  policyA?: string;
  policyB?: string;
};

export async function startMatch(page: Page, options: MatchOptions): Promise<void> {
  await page.evaluate(async (o) => {
    const deck = async (id: string) => (await fetch(`/decks/${id}.json`)).json();
    const policyA = o.policyA ?? o.policy ?? "h0";
    const policyB = o.policyB ?? o.policy ?? "h0";
    window.__arena2!.start({
      seed: o.seed,
      deckA: await deck(o.deckA),
      deckB: await deck(o.deckB),
      deckAId: o.deckA,
      deckBId: o.deckB,
      first: o.first ?? "a",
      mode: o.mode ?? "hotseat",
      humanSide: "a",
      hideBotHand: true,
      policyA,
      policyB,
    });
  }, options);
}

export const tableHash = (page: Page) => page.evaluate(() => window.__arena2!.hash());

/** Lets the quick bot choose `count` moves for whoever is to act (both-sides matches). */
export async function advance(page: Page, count: number, from = 0): Promise<void> {
  await page.evaluate(
    ([count, from]) => {
      const { act, botAction, full } = window.__arena2!;
      for (let n = from; n < from + count && full()!.phase !== "terminal"; n++) act(botAction("h0", String(n)));
    },
    [count, from] as const,
  );
}

/** A match against the bot to its end, with this policy on your side. */
export const playOut = (page: Page, policy = "h0") =>
  page.evaluate(async (policy) => {
    const { match, act, botAction, full, actions } = window.__arena2!;
    while (full()!.phase !== "terminal") {
      if (match.humanMayAct) act(botAction(policy, String(actions().length)));
      else await new Promise((go) => setTimeout(go, 5));
    }
  }, policy);

/** With Undo to the beginning of your turn with this number, in a match that you began. Returns how many steps that are. */
export const takeBack = (page: Page, turn: number) =>
  page.evaluate((turn) => {
    const { match, actions } = window.__arena2!;
    const ended = () => actions().filter((step) => "end_turn" in step).length;
    while (ended() > 2 * (turn - 1) || !("end_turn" in actions().at(-1)!)) {
      if (!match.state.get().canUndo) throw new Error("no way back");
      match.undo();
    }
    return actions().length;
  }, turn);

type Point = { x: number; y: number };

export type Hand = {
  touch: boolean;
  /** `ms`: how long it stays down. A real finger takes 60 or more; without it, as short as it goes. */
  tap(at: Point, ms?: number): Promise<void>;
  /** As fast as it goes. */
  doubleTap(at: Point): Promise<void>;
  /** Right click; a finger has none. */
  rightClick(at: Point): Promise<void>;
  drag(from: Point, to: Point): Promise<void>;
};

export function mouse(page: Page): Hand {
  return {
    touch: false,
    tap: ({ x, y }) => page.mouse.click(x, y),
    doubleTap: ({ x, y }) => page.mouse.dblclick(x, y),
    rightClick: ({ x, y }) => page.mouse.click(x, y, { button: "right" }),
    drag: async (from, to) => {
      await page.mouse.move(from.x, from.y);
      await page.mouse.down();
      await page.mouse.move(from.x + 6, from.y - 12);
      await page.mouse.move((from.x + to.x) / 2, (from.y + to.y) / 2);
      await page.mouse.move(to.x, to.y);
      await page.mouse.up();
    },
  };
}

/** Real touch input, so the browser's own tap and fling recognition is part of the test. */
export async function finger(page: Page): Promise<Hand> {
  const cdp = await page.context().newCDPSession(page);
  const send = (type: "touchStart" | "touchMove" | "touchEnd", at?: Point) =>
    cdp.send("Input.dispatchTouchEvent", { type, touchPoints: at ? [{ ...at, id: 1 }] : [] });
  return {
    touch: true,
    // Sent together: a slow machine must not make a long press of it.
    tap: async (at, ms) => {
      const down = send("touchStart", at);
      if (ms) await new Promise((lifted) => setTimeout(lifted, ms));
      await Promise.all([down, send("touchEnd")]);
    },
    doubleTap: async (at) => {
      await Promise.all([send("touchStart", at), send("touchEnd"), send("touchStart", at), send("touchEnd")]);
    },
    rightClick: () => Promise.reject(new Error("a finger has no right button")),
    drag: async (from, to) => {
      await send("touchStart", from);
      for (const t of [0.05, 0.3, 0.6, 0.9, 1]) {
        await send("touchMove", { x: from.x + (to.x - from.x) * t, y: from.y + (to.y - from.y) * t });
      }
      await send("touchEnd");
    },
  };
}

/** Where a person would put the finger on something that carries this `data-ref`. */
export async function pointOn(page: Page, ref: string): Promise<Point> {
  const box = await page.locator(`#app [data-ref="${ref}"]`).first().boundingBox();
  if (!box) throw new Error(`${ref} is not on screen`);
  // The left edge of a hand card is never covered by its neighbour.
  return ref.startsWith("hand:")
    ? { x: box.x + Math.min(26, box.width * 0.3), y: box.y + box.height * 0.45 }
    : { x: box.x + box.width / 2, y: box.y + box.height / 2 };
}

async function middleOf(page: Page, selector: string, nth = 0): Promise<Point> {
  const box = await page.locator(selector).nth(nth).boundingBox();
  if (!box) throw new Error(`${selector} is not on screen`);
  return { x: box.x + box.width / 2, y: box.y + box.height / 2 };
}

const other = (p: PlayerId): PlayerId => (p === "a" ? "b" : "a");

/**
 * Makes `action` by hand and says how. `turn` rotates through the ways a move can be made:
 * click, right click, tap or drag.
 */
export async function makeMove(page: Page, hand: Hand, action: NeutralAction, turn: number): Promise<string> {
  if ("mulligan" in action) {
    for (const [i, swap] of action.mulligan.swap.entries()) {
      if (swap) await hand.tap(await middleOf(page, ".opening-card", i));
    }
    await hand.tap(await middleOf(page, ".dialog--hand .button--go"));
    return "opening hand";
  }
  if ("play" in action) {
    const { player, hand_pos } = action.play;
    const card = `hand:${player}:${hand_pos}`;
    const canFuse = (await page.locator(`#app .hand [data-ref="${card}"][data-fuse]`).count()) > 0;
    const from = await pointOn(page, card);
    // A tap on a card that can fuse fuses it, so those are dragged or right-clicked.
    const way = hand.touch ? (canFuse || turn % 2 ? "drag" : "tap") : (["drag", "right", "tap"] as const)[turn % 3]!;
    if (way === "drag") await hand.drag(from, await middleOf(page, ".seam"));
    else if (way === "right" || canFuse) await hand.rightClick(from);
    else await hand.tap(from);
    return `play, ${way}`;
  }
  if ("fuse" in action) {
    const from = await pointOn(page, `hand:${action.fuse.player}:${action.fuse.host_pos}`);
    if (turn % 2) await hand.drag(from, { x: from.x + 34, y: from.y + 14 });
    else await hand.tap(from);
    return turn % 2 ? "fuse, dropped back in hand" : "fuse, tap";
  }
  if ("attack" in action || "evolve" in action) {
    let from: string;
    let to: string;
    if ("attack" in action) {
      const { player, attacker_slot, target } = action.attack;
      from = `field:${player}:${attacker_slot}`;
      to = target === "leader" ? `leader:${other(player)}` : `field:${other(player)}:${target.slot}`;
    } else {
      const { player, slot } = action.evolve;
      from = `${action.evolve.super ? "super" : "evolve"}:${player}`;
      to = `field:${player}:${slot}`;
    }
    // A tap on a follower that can engage engages it.
    const engages = await page.evaluate((ref) => window.__arena2!.match.state.get().touch!.engage.has(ref), from);
    if (turn % 2 || engages) {
      await hand.drag(await pointOn(page, from), await pointOn(page, to));
      return "aim, drag";
    }
    await hand.tap(await pointOn(page, from));
    await page.waitForFunction((ref) => window.__arena2!.match.state.get().aiming === ref, from);
    await hand.tap(await pointOn(page, to));
    return "aim, two taps";
  }
  if ("engage" in action) {
    await hand.tap(await pointOn(page, `field:${action.engage.player}:${action.engage.slot}`));
    return "engage";
  }
  if ("choose" in action) {
    const place = await page.evaluate((wanted) => {
      const { options } = window.__arena2!.match.state.get().snap!.choice!;
      const same = (o: (typeof options)[number]) => JSON.stringify(o.action) === wanted;
      const hit = options.find(same);
      if (hit && "ref" in hit.at) return hit.at.ref;
      return options.filter((o) => !("ref" in o.at)).findIndex(same);
    }, JSON.stringify(action));
    await hand.tap(
      typeof place === "string" ? await pointOn(page, place) : await middleOf(page, ".choice-option, .choice-card", place),
    );
    return typeof place === "string" ? "choose on the table" : "choose in a list";
  }
  if ("confirm" in action) {
    await hand.tap(await middleOf(page, ".ribbon .button--go, .dialog .button--go"));
    return "confirm";
  }
  if ("bonus_pp" in action) {
    await hand.tap(await middleOf(page, ".bonus:not(:disabled)"));
    return "extra play point";
  }
  await hand.tap(await middleOf(page, ".dial-button"));
  return "end turn";
}

/** Phones on their side and upright (the smallest and a tall one), tablets both ways round, desktops. */
export const SCREENS = [
  [667, 375], [740, 360], [360, 640], [412, 915], [768, 1024], [1024, 768], [1180, 820], [1280, 800], [1920, 950],
] as const;

/** The most a corner can hold: five crests with a number, and a craft with its own count. */
export const fillCorners = (page: Page) =>
  page.evaluate(() => {
    const { state } = window.__arena2!.match;
    const { decks, snap } = structuredClone(state.get());
    const crest = Object.values(snap!.full.players).flatMap((p) => p.crests)[0]!;
    for (const seat of ["a", "b"] as const) {
      snap!.full.players[seat].crests = Array.from({ length: 5 }, () => ({ ...crest, countdown: 10 }));
      snap!.full.players[seat].rally = 27;
      decks![seat].craft = "swordcraft";
    }
    state.set({ snap, decks });
  });

/** Runs in the page: names what leaves the screen, covers something else, or sticks out of its line. */
export async function layoutFaults(): Promise<string[]> {
  // Cards slide in from outside; measure where they end up.
  const passing = document.getAnimations().filter((a) => a.effect?.getTiming().iterations !== Infinity);
  await Promise.allSettled(passing.map((a) => a.finished));

  type Box = { left: number; top: number; right: number; bottom: number };
  const shown = (selector: string) =>
    [...document.querySelectorAll<HTMLElement>(selector)].filter((el) => el.checkVisibility({ visibilityProperty: true }));
  const inside = (a: Box, b: Box) =>
    a.left >= b.left - 1 && a.top >= b.top - 1 && a.right <= b.right + 1 && a.bottom <= b.bottom + 1;
  const name = (el: Element) => el.closest("[data-ref]")?.getAttribute("data-ref") ?? (el.className || el.textContent!);

  const parts = [
    ".menu button", ".menu-matchups", ".tools .icon-button", ".crest, .counts", ".orb, .leader", ".seat-name:not(:empty)",
    ".piece", ".turn", ".hand .card, .card-back", ".dial-button, .pp-value, .bonus", ".feed",
    ".segmented button", ".setup-portrait", ".setup-deck, .setup-bot select", ".setup-cards", ".setup-start", ".setup-seed input",
  ].flatMap((selector) =>
    shown(selector).map((el) => {
      const { left, top, right, bottom, width } = el.getBoundingClientRect();
      // A card picture has clear margins around the printed frame.
      const clear = el.matches(".card") ? width * 0.08 : 0;
      return { el, selector, box: { left: left + clear, top, right: right - clear, bottom } };
    }),
  );
  const screen = { left: 0, top: 0, right: innerWidth, bottom: innerHeight };
  const out = parts.filter((p) => !inside(p.box, screen)).map((p) => `${name(p.el)} leaves the screen`);
  const covers = parts.flatMap((p, i) =>
    parts
      .slice(i + 1)
      .filter(
        (q) =>
          q.selector !== p.selector &&
          !p.el.contains(q.el) &&
          Math.min(p.box.right, q.box.right) - Math.max(p.box.left, q.box.left) > 2 &&
          Math.min(p.box.bottom, q.box.bottom) - Math.max(p.box.top, q.box.top) > 2,
      )
      .map((q) => `${name(p.el)} covers ${name(q.el)}`),
  );
  const cut = shown(".feed :is(.move b, .move-what)")
    .filter((el) => !inside(el.getBoundingClientRect(), el.parentElement!.getBoundingClientRect()))
    .map((el) => `${name(el)} is cut`);
  return [...out, ...covers, ...cut];
}

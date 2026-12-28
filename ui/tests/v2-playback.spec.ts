/** Moves as they are shown: each of them, in order, leaving nothing behind, and never in your way. */
import { expect, test, type Page } from "@playwright/test";
import type { FullState } from "../src/types.ts";
import { playMatch, type Step } from "./v2-engine.ts";
import { advance, allShown, finger, openTable, pointOn, startMatch, tableHash } from "./v2-helpers.ts";

const SWORD_FOREST = { deckA: "wgp-sword-pirate", deckB: "wgp-forest-combo", seed: "4242" };

const button = (page: Page, name: string) => page.getByRole("button", { name, exact: true });
const played = (page: Page) => page.evaluate(() => window.__arena2!.actions().map((a) => Object.keys(a)[0]));
const busy = (page: Page) => page.evaluate(() => window.__arena2!.playback.state.get().busy);
/** From here on. At a tenth of the speed there is time to do something meanwhile, on any machine. */
const animate = (page: Page, rate = 0.1) =>
  page.evaluate((rate) => {
    window.__arena2!.settings.change({ animations: "normal" });
    window.__arena2!.playback.rate = rate;
  }, rate);

/** What a move that is over must not leave: things on the stage, marks, hidden cards, or anything out of its place. */
const leftBehind = (page: Page) =>
  page.evaluate(() => {
    const names = (selector: string) => [...document.querySelectorAll(selector)].map((el) => el.getAttribute("class")!);
    const moved = [...document.querySelectorAll<HTMLElement>(".field > *, .hand > *")].filter(
      (el) => el.style.visibility !== "" || getComputedStyle(el).transform !== "none" || getComputedStyle(el).translate !== "none",
    );
    return [...names(".stage > :not(.number, .banner)"), ...names("[data-acting], [data-struck]"), ...moved.map((el) => el.className)];
  });

test("against the bot every move is shown, one after the other, and nothing of it stays behind", async ({ page }) => {
  test.setTimeout(120_000);
  const errors = await openTable(page, "normal", 25);
  await startMatch(page, { ...SWORD_FOREST, mode: "vs-bot" });
  const { faults, told, actions, seen } = await page.evaluate(async () => {
    const { match, playback, act, botAction, full, actions } = window.__arena2!;
    const told: string[] = [];
    type Performer = { play(step: { to: { played: readonly unknown[] } }, ...rest: unknown[]): Promise<void> };
    const { performer } = playback as unknown as { performer: Performer };
    const play = performer.play.bind(performer);
    performer.play = (step, ...rest) => {
      told.push(JSON.stringify(step.to.played.at(-1)));
      return play(step, ...rest);
    };
    const seen = new Set<string>();
    new MutationObserver((changes) => {
      for (const el of changes.flatMap((c) => [...c.addedNodes]) as HTMLElement[]) {
        seen.add([el.getAttribute("class"), el.dataset.kind].filter(Boolean).join(" "));
      }
    }).observe(document.querySelector(".stage")!, { childList: true });

    const faults: string[] = [];
    const over = () => full()!.phase === "terminal";
    for (let n = 0; n < 400; n++) {
      while (playback.state.get().busy || !(match.humanMayAct || over())) await new Promise((go) => setTimeout(go, 5));
      for (const seat of ["a", "b"] as const) {
        const row = [...document.querySelectorAll<HTMLElement>(`.field[data-field-of="${seat}"] > *`)].map((el) => Number(el.dataset.uid));
        const real = full()!.players[seat].field.flatMap((c) => (c ? [c.id] : []));
        if (String(row) !== String(real)) faults.push(`after ${actions().length} moves: ${row} on the table, not ${real}`);
      }
      if (over()) break;
      act(botAction("h0", String(n)));
    }
    return { faults, told, actions: actions().map((a) => JSON.stringify(a)), seen: [...seen] };
  });
  expect(faults).toEqual([]);
  // The bot's opening hand may be swapped before the stage was watched.
  expect(told.length).toBeGreaterThan(40);
  expect(actions.slice(-told.length)).toEqual(told);
  expect(actions.length - told.length).toBeLessThan(2);
  expect(seen).toEqual(
    expect.arrayContaining(["spotlight", "arrow attack", "arrow effect", "burst damage", "number damage", "banner", "spark evolve", "flare evolve"]),
  );
  await expect(page.locator(".dialog--result h1")).toBeVisible();
  await expect.poll(() => leftBehind(page)).toEqual([]);
  expect(errors).toEqual([]);
});

test.describe("with a finger", () => {
  test.use({ viewport: { width: 1180, height: 820 }, hasTouch: true });

  test("the next card can be played while the last one is still on its way", async ({ page }) => {
    const errors = await openTable(page);
    const hand = await finger(page);
    await startMatch(page, SWORD_FOREST);
    // Two cards that ask nothing, and play points for both.
    const cards = await page.evaluate(() => {
      const { act, botAction, match, full } = window.__arena2!;
      for (let n = 0; n < 200 && full()!.phase !== "terminal"; n++) {
        const { snap, touch } = match.state.get();
        const { active, players } = full()!;
        const plain = [...(snap!.phase === "play" ? touch!.play : [])].flatMap(([ref, action]) => {
          const probe = match.session!.game.clone();
          probe.apply(JSON.stringify(action));
          const spent = players[active].pp - (JSON.parse(probe.full()) as typeof snap.full).players[active].pp;
          const asks = probe.phase() !== "main";
          probe.free();
          return asks ? [] : [{ ref, spent, uid: players[active].hand[Number(ref.split(":")[2])]!.id }];
        });
        const pair = plain.flatMap((p) => plain.filter((q) => q !== p && p.spent + q.spent <= players[active].pp).map((q) => [p, q]))[0];
        if (pair) return pair.map(({ uid }) => uid);
        act(botAction("h0", String(n)));
      }
      throw new Error("no such pair came up");
    });
    await page.waitForTimeout(200);
    await animate(page, 0.02);
    const before = (await played(page)).length;
    const place = async (uid: number) => {
      const box = (await page.locator(`.hand > [data-uid="${uid}"]`).boundingBox())!;
      return { x: box.x + Math.min(26, box.width * 0.3), y: box.y + box.height * 0.45 };
    };
    await hand.tap(await place(cards[0]!));
    const second = await place(cards[1]!);
    expect(await busy(page)).toBe(true);
    await hand.tap(second);
    expect((await played(page)).slice(before)).toEqual(["play", "play"]);
    await page.evaluate(() => window.__arena2!.playback.finish());
    await expect.poll(() => leftBehind(page)).toEqual([]);
    expect(errors).toEqual([]);
  });

  test("during the bot's turn a tap only reads; Skip leads to your turn and does not end it", async ({ page }) => {
    const errors = await openTable(page);
    const hand = await finger(page);
    await startMatch(page, SWORD_FOREST);
    // On to a turn of yours after which the bot has somebody to attack with.
    await page.evaluate(() => {
      const { act, botAction, full, armBot } = window.__arena2!;
      const ready = () => {
        const { active, phase, turn, players } = full()!;
        return turn > 5 && active === "a" && phase === "main" && players.b.field.some((c) => c && (c.attack ?? 0) > 0);
      };
      for (let n = 0; !ready(); n++) act(botAction("h0", String(n)));
      armBot("a", "h0");
    });
    await animate(page);
    const dial = page.locator(".dial-button");
    const box = (await dial.boundingBox())!;
    const middle = { x: box.x + box.width / 2, y: box.y + box.height / 2 };
    await hand.tap(middle);
    await expect(dial).toHaveText("Skipto your turn", { timeout: 40_000 });
    const done = await played(page);
    expect(done.at(-1)).toBe("end_turn");

    await hand.tap(await pointOn(page, "hand:a:0"));
    await expect(page.locator(".reader")).toBeVisible();
    // Not even on what the bot could still use: the table shows its turn.
    const able = await page.waitForFunction(() => [...(window.__arena2!.playback.shown.get().touch?.aim.keys() ?? [])][0]);
    const at = await pointOn(page, (await able.jsonValue()) as string);
    const seam = (await page.locator(".seam").boundingBox())!;
    await hand.tap({ x: seam.x + seam.width - 5, y: seam.y + seam.height / 2 }); // puts the text away
    await expect(page.locator(".reader")).toHaveCount(0);
    await hand.tap(at);
    expect(await page.evaluate(() => window.__arena2!.match.state.get().aiming)).toBeNull();
    expect(await busy(page)).toBe(true);

    await hand.doubleTap(middle);
    expect(await busy(page)).toBe(false);
    await expect(dial).toContainText("End turn");
    await expect.poll(() => leftBehind(page)).toEqual([]);
    await page.waitForTimeout(450);
    expect(await played(page)).toEqual(done);
    expect(await page.evaluate(() => window.__arena2!.full()!.active)).toBe("a");
    await hand.tap(middle);
    await expect.poll(async () => (await played(page))[done.length]).toBe("end_turn");
    expect(errors).toEqual([]);
  });
});

test("a step back ends whatever is being shown", async ({ page }) => {
  const errors = await openTable(page);
  await startMatch(page, SWORD_FOREST);
  // On to an attack on a follower.
  await page.evaluate(() => {
    const { act, botAction, full } = window.__arena2!;
    for (let n = 0; n < 200; n++) {
      const next = botAction("h0", String(n));
      if ("attack" in next && next.attack.target !== "leader" && full()!.active === "a") return Object.assign(window, { next });
      act(next);
    }
    throw new Error("no such attack came up");
  });
  const before = await tableHash(page);
  await animate(page);
  const attack = () => page.evaluate(() => window.__arena2!.act((window as never as { next: never }).next));
  await attack();
  await expect(page.locator(".piece[data-acting]")).toHaveCount(1);
  await button(page, "Undo").click();
  expect(await tableHash(page)).toBe(before);
  expect(await busy(page)).toBe(false);
  await expect.poll(() => leftBehind(page)).toEqual([]);

  // The card you take back while it flies is in your hand again.
  const cards = await page.locator('.hand[data-hand-of="a"] > *').count();
  await page.evaluate(() => window.__arena2!.act(window.__arena2!.legal().find((a) => "play" in a)!));
  await expect(page.locator(".spotlight")).toHaveCount(1);
  await page.keyboard.press("Control+z");
  await expect(page.locator('.hand[data-hand-of="a"] > *')).toHaveCount(cards);
  await expect.poll(() => leftBehind(page)).toEqual([]);

  // Turning to another tab ends it too: nobody is there to watch.
  await attack();
  expect(await busy(page)).toBe(true);
  await page.evaluate(() => {
    Object.defineProperty(document, "hidden", { value: true, configurable: true });
    document.dispatchEvent(new Event("visibilitychange"));
  });
  expect(await busy(page)).toBe(false);
  await page.evaluate(() => delete (document as { hidden?: boolean }).hidden);

  // And taking back the end of your turn, while the bot is still playing.
  await button(page, "Undo").click();
  await page.evaluate(() => window.__arena2!.armBot("a", "h0"));
  await page.locator(".dial-button").click();
  await expect(page.locator(".dial-button")).toBeDisabled();
  await page.waitForFunction(() => window.__arena2!.actions().length > window.__arena2!.playback.shown.get().played.length);
  await page.keyboard.press("Control+z");
  expect(await tableHash(page)).toBe(before);
  await expect.poll(() => leftBehind(page)).toEqual([]);
  await expect(page.locator(".dial-button")).toContainText("End turn");
  expect(errors).toEqual([]);
});

test("a step on shows the moves again, and the log keeps pace with the table", async ({ page }) => {
  const errors = await openTable(page);
  await startMatch(page, SWORD_FOREST);
  await advance(page, 52);
  await page.evaluate(() => window.__arena2!.armBot("a", "h0"));
  await page.locator(".dial-button").click();
  await page.waitForFunction(() => window.__arena2!.match.humanMayAct && window.__arena2!.full()!.active === "a", null, { timeout: 30_000 });
  const lines = page.locator(".feed .move");
  const all = await lines.count();
  const end = await tableHash(page);
  // Back to your last decision: the end of your turn and all the bot did go at once.
  await button(page, "Undo").click();
  const before = await lines.count();
  expect(all - before).toBeGreaterThan(2);

  await page.evaluate(() => {
    const counts = new Set<number>();
    const count = () => counts.add(document.querySelectorAll(".feed .move").length);
    new MutationObserver(count).observe(document.querySelector(".feed ol")!, { childList: true });
    Object.assign(window, { counts });
  });
  await animate(page, 6);
  await button(page, "Redo").click();
  expect(await tableHash(page)).toBe(end);
  await allShown(page);
  await expect(lines).toHaveCount(all);
  // One line after the other, not all at once. The first to come is only the bot's new turn.
  const counts = await page.evaluate(() => [...(window as never as { counts: Set<number> }).counts]);
  expect(counts).toEqual(Array.from({ length: all - before + 1 }, (_, i) => before + i));
  await expect.poll(() => leftBehind(page)).toEqual([]);
  expect(errors).toEqual([]);
});

test("a follower appears where its card has flown to", async ({ page }) => {
  await openTable(page);
  await startMatch(page, SWORD_FOREST);
  await advance(page, 2);
  await page.waitForTimeout(200);
  await animate(page, 0.05);
  const apart = await page.evaluate(async () => {
    const { act, legal, full, playback } = window.__arena2!;
    const { hand } = full()!.players.a;
    const play = legal().find((a) => "play" in a && hand[a.play.hand_pos]!.name === "Flashstep Quickblader")!;
    const { id } = hand[(play as { play: { hand_pos: number } }).play.hand_pos]!;
    act(play);
    const middle = (el: Element) => {
      const { x, y, width, height } = el.getBoundingClientRect();
      return { x: x + width / 2, y: y + height / 2 };
    };
    while (playback.state.get().busy) {
      const [card, follower] = [".spotlight", `.field > [data-uid="${id}"]`].map((s) => document.querySelector(s));
      if (card && follower) return Math.hypot(middle(card).x - middle(follower).x, middle(card).y - middle(follower).y);
      await new Promise(requestAnimationFrame);
    }
    return null;
  });
  expect(apart).not.toBeNull();
  // On a slow machine the two may be a little apart, but the hand is some 300 pixels away.
  expect(apart!).toBeLessThan(60);
});

test("the result waits until the last blow has landed", async ({ page }) => {
  const errors = await openTable(page);
  await startMatch(page, SWORD_FOREST);
  await advance(page, 400);
  const moves = (await played(page)).length;
  await startMatch(page, SWORD_FOREST);
  await advance(page, moves - 1);
  await animate(page, 0.3);
  await page.evaluate(() => {
    const seen = { struck: false, early: false };
    Object.assign(window, { seen });
    const { playback } = window.__arena2!;
    const look = () => {
      const { phase } = playback.shown.get().snap!;
      if (playback.state.get().busy && phase === "terminal") seen.struck = true;
      if (playback.state.get().busy && document.querySelector(".dialog--result")) seen.early = true;
      requestAnimationFrame(look);
    };
    look();
  });
  await advance(page, 1, moves - 1);
  expect(await page.evaluate(() => window.__arena2!.full()!.phase)).toBe("terminal");
  await allShown(page);
  await expect(page.locator(".dialog--result h1")).toBeVisible();
  // For a while the last blow could be seen on the table, and nothing lay over it.
  expect(await page.evaluate(() => (window as never as { seen: object }).seen)).toEqual({ struck: true, early: false });
  expect(errors).toEqual([]);
});

test("a spell stays in view while its target is being chosen, clear of every target", async ({ page }) => {
  await openTable(page, "normal", 10);
  await startMatch(page, { deckA: "meta-haven-amulet", deckB: "meta-abyss-midrange", seed: "2" });
  // A spell that can go to any of ten cards but two.
  await advance(page, 87);
  await allShown(page);
  await page.evaluate(() => window.__arena2!.armBot("a", "h0"));
  await advance(page, 1, 87);
  await allShown(page);
  const spell = page.locator(".spotlight");
  for (const [width, height] of [[1180, 820], [1280, 720], [820, 1180], [844, 390], [412, 915]] as const) {
    await page.setViewportSize({ width, height });
    const held = (await spell.boundingBox())!;
    const targets = await page.locator(".piece, .leader").all();
    expect(targets.length).toBeGreaterThan(8);
    for (const target of targets) {
      const box = (await target.boundingBox())!;
      const apart =
        box.x >= held.x + held.width - 3 || box.x + box.width <= held.x + 3 || box.y >= held.y + held.height - 3 || box.y + box.height <= held.y + 3;
      expect(apart, `${width} × ${height}: ${JSON.stringify([held, box])}`).toBe(true);
    }
  }
  // Taken back and made again, it is there too.
  await page.keyboard.press("Control+z");
  await expect(spell).toHaveCount(0);
  await page.keyboard.press("Control+y");
  await allShown(page);
  await expect(spell).toBeVisible();
  // Once the target is chosen it goes.
  await advance(page, 1, 88);
  await allShown(page);
  await expect(spell).toHaveCount(0);
});

/** The first match, by seed, in which this comes up, and after how many moves. */
function comesUp(deckA: string, deckB: string, what: (step: Step) => string | null) {
  for (let seed = 1; seed <= 40; seed++) {
    let n = 0;
    for (const step of playMatch(deckA, deckB, seed)) {
      n += 1;
      const card = what(step);
      if (card) return { deckA, deckB, seed: String(seed), n, card };
    }
  }
  throw new Error("it never came up");
}

/** An attack of a Snowman under Crest: Bergent, which gives it +1/+0, and whether it lives to tell. */
const underTheCrest = (lives: boolean) => (step: Step) => {
  const { action, before, after } = step;
  if (!("attack" in action)) return null;
  const { player, attacker_slot } = action.attack;
  const { id, card, tribes } = before.players[player].field[attacker_slot]!;
  const crest = before.players[player].crests.some((c) => c.id === "crest:11134110");
  const alive = after.players[player].field.some((c) => c?.id === id);
  return crest && tribes.includes("snowman") && alive === lives ? card : null;
};

for (const lives of [false, true]) {
  test(`an attacker shows what a crest gives it before it hits, and ${lives ? "keeps it" : "still when it dies"}`, async ({ page }) => {
    const { n, card, ...match } = comesUp("s11-rune-spell", "s11-forest-tempo", underTheCrest(lives));
    const errors = await openTable(page);
    await startMatch(page, match);
    await advance(page, n - 1);
    await page.waitForTimeout(300);
    await animate(page, 0.5);
    const { told, waited, strayed } = await page.evaluate(async ([n, card]) => {
      const { act, botAction, full, playback } = window.__arena2!;
      const next = botAction("h0", String(n));
      const { player, attacker_slot } = (next as { attack: { player: "a" | "b"; attacker_slot: number } }).attack;
      const { id, attack } = full()!.players[player].field[attacker_slot]!;
      const told: string[] = [];
      const height = () => document.querySelector(`[data-uid="${id}"]`)!.getBoundingClientRect().y;
      let [given, hit, stood, strayed] = [0, 0, 0, 0];
      new MutationObserver((changes) => {
        for (const el of changes.flatMap((c) => [...c.addedNodes]) as HTMLElement[]) {
          const stat = el.closest?.<HTMLElement>(`[data-uid="${id}"] .stat--attack`);
          if (stat) told.push(`attack ${Number(stat.textContent) - attack} more, ${stat.dataset.tone}`);
          if (el.matches?.(".light")) {
            told.push(`light, ${el.dataset.kind}`);
            given = performance.now();
            stood = height();
          }
          if (el.matches?.(".number") && !hit) {
            told.push("hits");
            hit = performance.now();
          }
          // It breaks in two halves.
          if (el.matches?.(`.stage > .piece[data-card="${card}"]`)) {
            told.push(`half of it, attack ${Number(el.querySelector(".stat--attack")!.textContent) - attack} more`);
          }
        }
      }).observe(document.querySelector(".table")!, { childList: true, subtree: true });
      act(next);
      while (playback.state.get().busy) {
        if (given && !hit && performance.now() < given + 300 / 0.5) strayed = Math.max(strayed, Math.abs(height() - stood));
        await new Promise((go) => setTimeout(go, 5));
      }
      return { told, waited: hit - given, strayed };
    }, [n - 1, card] as const);
    const half = "half of it, attack 1 more";
    expect(told).toEqual(["attack 1 more, up", "light, gain", "hits", ...(lives ? [] : [half, half])]);
    // In a match at normal speed a good third of a second from the new number to the hit. It waits until then.
    expect(waited).toBeGreaterThan(350 / 0.5);
    expect(strayed).toBeLessThan(1);
    await expect.poll(() => leftBehind(page)).toEqual([]);
    expect(errors).toEqual([]);
  });
}

const choosing = ({ phase }: FullState) => typeof phase === "object" && "choice" in phase;

test("an amulet that is the price of its own effect is held up while the target is chosen", async ({ page }) => {
  const { n, card, ...match } = comesUp("meta-haven-evo", "meta-sword-rally", ({ action, before, after }) => {
    if (!("engage" in action) || !choosing(after)) return null;
    const { player, slot } = action.engage;
    const { id, card } = before.players[player].field[slot]!;
    return after.players[player].field.some((c) => c?.id === id) ? null : card;
  });
  await openTable(page, "normal", 10);
  await startMatch(page, match);
  await advance(page, n);
  await allShown(page);
  await expect(page.locator(".spotlight")).toHaveAttribute("data-card", card);
  await advance(page, 1, n);
  await allShown(page);
  await expect(page.locator(".spotlight")).toHaveCount(0);
});

test("a card in the bot's hand that asks for a choice is not held up", async ({ page }) => {
  // It fuses, and the cards to fuse are still to be picked.
  const { n, card, ...match } = comesUp("wgp-sword-pirate", "wgp-portal-fusion", ({ action, before, after }) =>
    "fuse" in action && action.fuse.player === "b" && choosing(after) ? before.players.b.hand[action.fuse.host_pos]!.card : null,
  );
  await openTable(page);
  await startMatch(page, match);
  await advance(page, n);
  const asking = await page.evaluate(() => {
    const { match } = window.__arena2!;
    Object.assign(match.session!.cfg, { mode: "vs-bot", humanSide: "a", hideBotHand: true });
    match.refresh(); // as after another tab, or a step back
    return match.state.get().asking!.card;
  });
  expect(asking).toBe(card);
  await expect(page.locator('.hand[data-side="top"] .card-back').first()).toBeVisible();
  await expect(page.locator(".spotlight")).toHaveCount(0);
});

test("without animations a move is there at once, and the bot's card is shown for a moment", async ({ page }) => {
  const errors = await openTable(page);
  await startMatch(page, SWORD_FOREST);
  await advance(page, 52);
  await page.evaluate(() => window.__arena2!.armBot("a", "h0"));
  await expect(page.locator(".spotlight")).toHaveCount(0);
  await page.locator(".dial-button").click();
  await expect(page.locator(".spotlight")).toBeVisible({ timeout: 15_000 });
  const [held, theirs] = await page.evaluate(() => [
    document.querySelector<HTMLElement>(".spotlight")!.dataset.card,
    window.__arena2!.match.session!.played.b,
  ]);
  expect(theirs).toContain(held);
  const moving = await page.evaluate(() => {
    const scripted = document.getAnimations().filter((a) => !(a instanceof CSSAnimation) && !(a instanceof CSSTransition));
    return { scripted: scripted.length, busy: window.__arena2!.playback.state.get().busy };
  });
  expect(moving).toEqual({ scripted: 0, busy: false });
  await expect(page.locator(".spotlight")).toHaveCount(0);

  // A spell of yours is held up for as long as it asks, also after a step back.
  await page.keyboard.press("Control+z");
  await page.keyboard.press("Control+z");
  expect(await page.evaluate(() => window.__arena2!.match.state.get().asking)).not.toBeNull();
  await expect(page.locator(".spotlight")).toBeVisible();
  await page.keyboard.press("Control+y");
  await expect(page.locator(".spotlight")).toHaveCount(0);
  expect(errors).toEqual([]);
});

test("animations start out as the device asks for them", async ({ page }) => {
  const setting = async () => {
    await page.goto("/?localbot=0");
    await page.waitForFunction(() => window.__arena2 != null);
    return page.evaluate(() => window.__arena2!.settings.get().animations);
  };
  expect(await setting()).toBe("normal");
  await page.emulateMedia({ reducedMotion: "reduce" });
  expect(await setting()).toBe("off");
  // Your own choice counts for more.
  await button(page, "Settings").click();
  await page.getByLabel("Animations").selectOption("fast");
  expect(await setting()).toBe("fast");
});

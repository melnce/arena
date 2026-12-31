/** The matchup table: a branch of the repository holds it, the PC with the bots' training writes it (docs/matchups.md). */
import { expect, test, type Page, type Route } from "@playwright/test";
import { matchupsOf, readTable, type MatchupTable } from "../v2/src/model/matchups.ts";
import { finger, layoutFaults, openTable, SCREENS } from "./v2-helpers.ts";

const NEWEST = "https://raw.githubusercontent.com/melnce/arena/matchups/table.json";

/** The pictures of the leaders are of no use here, and nothing may ask for the real table. */
test.beforeEach(async ({ page }) => {
  await page.route("https://shadowverse-wb.com/**", (route) => route.abort());
  await page.route("https://raw.githubusercontent.com/**", (route) => route.abort());
});

const button = (page: Page, name: string) => page.getByRole("button", { name, exact: true });
const dialog = (page: Page) => page.getByRole("dialog", { name: "Matchups" });
const row = (page: Page, name: string) => page.locator(".matchups-scroll tbody tr").filter({ has: page.getByRole("button", { name, exact: true }) });

const send = (table: unknown) => (route: Route) =>
  route.fulfill({ json: table, headers: { "access-control-allow-origin": "*" } });
const publish = (page: Page, table: unknown) => page.route(NEWEST, send(table));

/** The archetypes of the first two decks that are offered, whatever leaves Rotation, and others beside them. */
async function decksOf(page: Page): Promise<{ mine: string; theirs: string }> {
  const [mine, theirs] = await page.evaluate(async () => {
    const { entries } = (await (await fetch("/decks/manifest.json")).json()) as { entries: Array<{ id: string; label: string }> };
    const plain = (label: string) => label.replace(/ \([^)]*\)$/, "");
    const first = entries[0]!;
    const second = entries.find(({ label }) => plain(label) !== plain(first.label))!;
    window.__arena2!.settings.change({ deckA: first.id, deckB: second.id });
    return [plain(first.label), plain(second.label)];
  });
  return { mine: mine!, theirs: theirs! };
}

const OTHERS = ["Harbour Sword", "Lantern Rune", "Old Oak Forest", "Thunder Dragon", "Quiet Abyss", "Candle Haven", "Extraordinarily Long Portal"];
const CRAFTS = ["swordcraft", "runecraft", "forestcraft", "dragoncraft", "abysscraft", "havencraft", "portalcraft"];

/** `strong[i] - strong[j]` points over 50 for the deck of row i. */
function made(names: string[], strong = names.map((_, i) => 12 - 3 * i), updated = new Date().toISOString()): MatchupTable {
  const win = names.map((_, i) => names.map((_, j) => (i === j ? null : 50 + strong[i]! - strong[j]!)));
  const all = win.map((row) => row.reduce<number>((sum, n) => sum + (n ?? 0), 0) / (names.length - 1));
  return {
    updated,
    games: 11_681,
    off: 7.6,
    decks: names.map((name, i) => ({ name, craft: CRAFTS[i % CRAFTS.length]!, all: all[i]! })),
    win,
  };
}

test("every deck against every other, and the match that waits on the start screen among them", async ({ page }) => {
  const errors = await openTable(page);
  const { mine, theirs } = await decksOf(page);
  const decks = ["Harbour Sword", theirs, "Lantern Rune", mine, "Thunder Dragon"];
  await publish(page, made(decks));
  await button(page, "Matchups").click();
  await expect(dialog(page).locator("p")).toHaveText(/^How often the deck on the left wins, in %\. From 11,681 games between strong bots, updated today, \d\d:\d\d\. A number can be off by 8 or so\.$/);
  await expect(page.locator(".matchups-scroll tbody th")).toHaveText(decks);
  await expect(page.locator(".matchups-scroll thead th")).toHaveCount(1 + decks.length);
  // 50 + 9 - 12, then what it has against all others, against itself, and on.
  await expect(row(page, theirs).locator("td")).toHaveText(["54", "47", "", "53", "56", "59"]);
  await expect(row(page, mine).locator("td")).toHaveText(["46", "41", "44", "47", "", "53"]);
  const sides = await row(page, mine).locator("td").evaluateAll((cells) => cells.map((el) => (el as HTMLElement).dataset.side ?? null));
  expect(sides).toEqual([null, "bad", "bad", "bad", null, "good"]);

  await expect(page.locator("tbody th[data-chosen]")).toHaveText(mine);
  await expect(page.locator("thead th[data-chosen] button")).toHaveAccessibleName(`Against ${theirs}`);
  await expect(page.locator("td[data-chosen]")).toHaveCount(1);
  await expect(page.locator("td[data-chosen]")).toHaveAttribute("title", `${mine} against ${theirs}: 44 %`);
  await button(page, "Close").click();
  await expect(dialog(page)).toHaveCount(0);
  expect(errors).toEqual([]);
});

test("one deck against all the others: what it beats, and what beats it", async ({ page }) => {
  await openTable(page);
  await publish(page, made(OTHERS, [15, 9, 3, 2, 1, -8, -22]));
  await button(page, "Matchups").click();
  // Anywhere in its row.
  await row(page, "Old Oak Forest").locator("td").nth(1).click();
  const group = (title: string) => dialog(page).getByRole("region", { name: title }).locator("li");
  await expect(dialog(page).locator("h2")).toHaveText("Old Oak Forest");
  await expect(dialog(page).locator("header p")).toHaveText("54 % against all decks together");
  await expect(group("Good against")).toHaveText(["Extraordinarily Long Portal75", "Candle Haven61"]);
  await expect(group("Even")).toHaveText(["Quiet Abyss52", "Thunder Dragon51"]);
  // The worst one first.
  await expect(group("Bad against")).toHaveText(["Harbour Sword38", "Lantern Rune44"]);

  // From one to the next, and back to all of them.
  await group("Good against").first().getByRole("button").click();
  await expect(dialog(page).locator("h2")).toHaveText("Extraordinarily Long Portal");
  await expect(group("Good against")).toHaveText("No deck");
  await expect(group("Bad against")).toHaveCount(6);
  await button(page, "All decks").click();
  await button(page, "Against Quiet Abyss").click();
  await expect(dialog(page).locator("h2")).toHaveText("Quiet Abyss");
  await page.keyboard.press("Escape");
  await expect(dialog(page)).toHaveCount(0);
});

test("without a network the last table is still there", async ({ page }) => {
  await openTable(page);
  await publish(page, made(OTHERS.slice(0, 3)));
  await button(page, "Matchups").click();
  await expect(page.locator(".matchups-scroll tbody tr")).toHaveCount(3);

  await page.route(NEWEST, (route) => route.abort());
  await openTable(page);
  const failed = page.waitForEvent("requestfailed", (request) => request.url() === NEWEST);
  await button(page, "Matchups").click();
  await failed;
  await page.waitForTimeout(200);
  await expect(page.locator(".matchups-scroll tbody tr")).toHaveCount(3);
  await button(page, "Close").click();

  // Back again, and it is another one by now.
  await publish(page, made(OTHERS.slice(0, 4)));
  await button(page, "Matchups").click();
  await expect(page.locator(".matchups-scroll tbody tr")).toHaveCount(4);
  expect(await page.evaluate(() => (JSON.parse(localStorage.getItem("arena2.matchups")!) as { decks: unknown[] }).decks.length)).toBe(4);
});

test("the last table is read while a newer one is on its way", async ({ page }) => {
  await openTable(page);
  await publish(page, made(OTHERS.slice(0, 3)));
  await button(page, "Matchups").click();
  await expect(page.locator(".matchups-scroll tbody tr")).toHaveCount(3);

  let answer = () => {};
  const asked = new Promise<void>((seen) =>
    page.route(NEWEST, async (route) => {
      seen();
      await new Promise<void>((go) => (answer = go));
      await send(made(OTHERS.slice(0, 5)))(route);
    }),
  );
  await openTable(page);
  await button(page, "Matchups").click();
  await asked;
  await expect(page.locator(".matchups-scroll tbody tr")).toHaveCount(3);
  answer();
  await expect(page.locator(".matchups-scroll tbody tr")).toHaveCount(5);
});

test("when there is none it says so, and tries again", async ({ page }) => {
  const errors = await openTable(page);
  await button(page, "Matchups").click();
  await expect(dialog(page)).toContainText("The table could not be loaded.");
  await page.route(NEWEST, (route) => route.fulfill({ status: 404, body: "404: Not Found", headers: { "access-control-allow-origin": "*" } }));
  await button(page, "Try again").click();
  await expect(dialog(page)).toContainText("The table could not be loaded.");
  // An answer, but no table.
  await publish(page, { ...made(OTHERS), decks: [], win: [] });
  await button(page, "Try again").click();
  await expect(dialog(page)).toContainText("The table could not be loaded.");
  await publish(page, made(OTHERS));
  await button(page, "Try again").click();
  await expect(page.locator(".matchups-scroll tbody th")).toHaveText(OTHERS);
  expect(errors).toEqual([]);
});

test("only a whole table is one", () => {
  const good = made(OTHERS);
  expect(readTable(JSON.parse(JSON.stringify(good)))).toEqual(good);
  const without = (spoil: (table: MatchupTable) => unknown) => {
    const copy = structuredClone(good);
    return readTable(spoil(copy) ?? copy);
  };
  expect(readTable(null)).toBeNull();
  expect(readTable("<html>")).toBeNull();
  expect(readTable({})).toBeNull();
  expect(without((t) => ({ ...t, updated: "yesterday" }))).toBeNull();
  expect(without((t) => ({ ...t, decks: t.decks.slice(1) }))).toBeNull();
  expect(without((t) => void t.win[2]!.pop())).toBeNull();
  expect(without((t) => void (t.win[2]![3] = null))).toBeNull();
  expect(without((t) => void (t.win[2]![2] = 50))).toBeNull();
  expect(without((t) => void t.win.pop())).toBeNull();
  expect(without((t) => void delete (t as { games?: number }).games)).toBeNull();
  expect(without((t) => ({ ...t, off: "8" }))).toBeNull();
  expect(without((t) => void delete (t.decks[1] as { all?: number }).all)).toBeNull();
  expect(matchupsOf(good, "Nobody Haven")).toBeNull();
});

test("as many decks as there may be on every screen, and the names stay in sight", async ({ page }) => {
  await openTable(page);
  const many = Array.from({ length: 4 }, (_, i) => OTHERS.map((name) => `${["", "Late ", "Second ", "Wide "][i]}${name}`)).flat();
  await publish(page, made(many));
  for (const [width, height] of SCREENS) {
    const where = `${width} × ${height}`;
    await page.setViewportSize({ width, height });
    expect(await page.evaluate(layoutFaults), where).toEqual([]);
    await button(page, "Matchups").click();
    await expect(page.locator(".matchups-scroll tbody tr"), where).toHaveCount(28);
    expect(await page.evaluate(tableFaults), where).toEqual([]);
    await page.locator(".matchups-scroll").evaluate((el) => el.scrollTo(el.scrollWidth, el.scrollHeight));
    expect(await page.evaluate(tableFaults), `${where}, at its end`).toEqual([]);
    await row(page, many.at(-1)!).getByRole("button").click();
    expect(await page.evaluate(tableFaults), `${where}, one deck`).toEqual([]);
    await page.keyboard.press("Escape");
  }
});

/** Runs in the page: what sticks out, is cut, or hides the names. */
function tableFaults(): string[] {
  const faults: string[] = [];
  const body = document.querySelector(".matchups")!.getBoundingClientRect();
  if (body.left < 0 || body.top < 0 || body.right > innerWidth || body.bottom > innerHeight) faults.push("the dialog leaves the screen");
  const all = (selector: string) => [...document.querySelectorAll<HTMLElement>(selector)];
  for (const el of all(".matchups-head :is(h2, p, button), .matchups-groups :is(button, h3)")) {
    const { left, right } = el.getBoundingClientRect();
    if (left < body.left || right > body.right + 0.5) faults.push(`${el.textContent} sticks out`);
  }
  for (const el of all(".matchups-scroll :is(td, th button), .matchups-groups button")) {
    if (el.scrollWidth > el.clientWidth + 1) faults.push(`${el.textContent} is cut`);
  }
  const scroller = document.querySelector(".matchups-scroll")?.getBoundingClientRect();
  if (scroller) {
    /** What is on top there: the names, wherever the table has been moved to. */
    const at = (x: number, y: number) => document.elementFromPoint(x, y)?.closest("th, td");
    if (!at(scroller.left + 40, scroller.bottom - 20)?.matches("tbody th")) faults.push("the decks on the left are out of sight");
    if (!at(scroller.right - 40, all(".matchups-scroll thead th .craft-glyph")[0]!.getBoundingClientRect().top + 4)?.matches("thead th")) faults.push("the decks on top are out of sight");
    if (scroller.height < 120) faults.push("there is no room for the table");
  }
  return faults;
}

test("under a finger it moves both ways, and a tap opens a deck", async ({ browser }) => {
  const context = await browser.newContext({ viewport: { width: 412, height: 915 }, hasTouch: true });
  const page = await context.newPage();
  await page.route("https://shadowverse-wb.com/**", (route) => route.abort());
  await openTable(page);
  const many = [...OTHERS, ...OTHERS.map((name) => `Late ${name}`), ...OTHERS.map((name) => `Second ${name}`)];
  await publish(page, made(many));
  await button(page, "Matchups").click();
  await expect(page.locator(".matchups-scroll tbody tr")).toHaveCount(21);
  const hand = await finger(page);
  const moved = () => page.locator(".matchups-scroll").evaluate((el) => [el.scrollLeft, el.scrollTop]);
  await hand.drag({ x: 330, y: 700 }, { x: 180, y: 705 });
  await expect.poll(async () => (await moved())[0]).toBeGreaterThan(60);
  await hand.drag({ x: 300, y: 800 }, { x: 305, y: 640 });
  await expect.poll(async () => (await moved())[1]).toBeGreaterThan(60);
  // Neither opened anything. Now it lies still, and a tap does.
  await expect(dialog(page).locator("h2")).toHaveText("Matchups");
  let before: number[] = [];
  await expect.poll(async () => {
    const same = JSON.stringify(before) === JSON.stringify((before = await moved()));
    return same;
  }, { intervals: [150] }).toBe(true);
  await page.waitForTimeout(500);
  const cell = (await row(page, "Late Lantern Rune").boundingBox())!;
  await hand.tap({ x: 250, y: cell.y + cell.height / 2 }, 60);
  await expect(dialog(page).locator("h2")).toHaveText("Late Lantern Rune");
  await context.close();
});

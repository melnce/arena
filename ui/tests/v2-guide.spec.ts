/** The guides in the deck viewer (docs/guides.md): what their files hold, and how they are read. */
import { readdirSync, readFileSync } from "node:fs";
import { expect, test, type Page, type Route } from "@playwright/test";
import { clockOf, movedTo, openingHand, pace, readGuide, readNumbers, type Numbers } from "../v2/src/model/guide.ts";
import { finger, openTable, SCREENS, startMatch } from "./v2-helpers.ts";

const FILES = new URL("../public/guides/", import.meta.url);
const file = (name: string) => readFileSync(new URL(name, FILES), "utf8");
const slugs = readdirSync(FILES).filter((name) => name.endsWith(".md")).map((name) => name.slice(0, -3));
const slugOf = (archetype: string) => archetype.toLowerCase().replaceAll(" ", "-");

type Official = { name: string; related_card_ids: Array<string | number> };
const OFFICIAL = JSON.parse(readFileSync(new URL("../../cards/official/catalog.json", import.meta.url), "utf8")) as Record<string, Official>;

/** The decks of the menu, as `tools/gen-ui-catalog.mjs` wrote them for this page. */
type Entry = { id: string; label: string };
const MENU = (JSON.parse(readFileSync(new URL("../public/decks/manifest.json", import.meta.url), "utf8")) as { entries: Entry[] }).entries;
const archetypeOf = ({ label }: Entry) => label.replace(/ \([^)]*\)$/, "");
const listOf = (id: string) => JSON.parse(readFileSync(new URL(`../public/decks/${id}.json`, import.meta.url), "utf8")) as Record<string, number>;

/** The cards of an archetype: those of its lists, those that these bring, and so on. */
function poolOf(slug: string): Set<string> {
  const pool = new Set(MENU.filter((entry) => slugOf(archetypeOf(entry)) === slug).flatMap(({ id }) => Object.keys(listOf(id))));
  for (const card of pool) for (const other of OFFICIAL[card]?.related_card_ids ?? []) if (OFFICIAL[other]) pool.add(String(other));
  return pool;
}

test.describe("the files", () => {
  const PARTS = ["Opening hand", "Plan", "Watch out", "Against it"];

  for (const slug of slugs) {
    test(slug, () => {
      const text = file(`${slug}.md`);
      expect(slugOf(text.split("\n")[0]!.slice(2))).toBe(slug);
      const guide = readGuide(text)!;
      expect(guide.about.length).toBeGreaterThan(0);
      const [own, single] = [Object.keys(guide.parts).slice(0, 4), Object.keys(guide.parts).slice(4)];
      expect(own).toEqual(PARTS);
      for (const [part, passages] of [["", guide.about] as const, ...Object.entries(guide.parts)]) {
        expect(passages.length, part).toBeGreaterThan(0);
        // What a part against one archetype names may be a card of that one.
        const pool = new Set([...poolOf(slug), ...(single.includes(part) ? poolOf(slugOf(part.replace("Against ", ""))) : [])]);
        for (const { spans } of passages) {
          for (const { text, card } of spans) {
            // Nothing of the notation is left over.
            expect(text, part).not.toMatch(/\*\*|\]\(|^\s*[-#] /);
            if (!card) continue;
            expect(pool.has(card), `${text} (${card}) is no card of this deck, nor does one bring it`).toBe(true);
            const stems = (words: string) => words.toLowerCase().split(/[^a-z']+/).filter((word) => word.length > 2).map((word) => word.slice(0, 3));
            expect(stems(text).some((stem) => stems(OFFICIAL[card]!.name).includes(stem)), `${text} is ${OFFICIAL[card]!.name}`).toBe(true);
          }
        }
      }
      for (const part of single) expect(slugs, part).toContain(slugOf(part.replace(/^Against /, "")));
    });
  }

  test("the numbers are about these decks and their cards", () => {
    const { decks, hands, pairs, evolved, damage } = readNumbers(JSON.parse(file("numbers.json")))!;
    expect(decks.map(slugOf).sort()).toEqual([...slugs].sort());
    const place = (against: object) => Object.keys(against).every((k) => decks[Number(k)]);
    for (const [id, cards] of Object.entries(hands)) {
      expect(Object.keys(cards).filter((card) => !OFFICIAL[card]), id).toEqual([]);
      expect(Object.values(cards).every(([, , against]) => place(against)), id).toBe(true);
      // Never always, and never never.
      const counts = Object.values(cards).flatMap(([first, second, against]) => [first, second, ...Object.values(against).flat()]);
      expect(counts.filter((n) => n < 1 || n > 99), id).toEqual([]);
    }
    expect(Object.keys(pairs).sort()).toEqual(Object.keys(hands).sort());
    for (const [id, both] of Object.entries(pairs)) {
      for (const [one, other] of both.flat()) expect([one, other].filter((card) => !(card in hands[id]!) || one === other), id).toEqual([]);
    }
    for (const cards of [...evolved, ...damage]) {
      expect(Object.keys(cards).filter((card) => !OFFICIAL[card])).toEqual([]);
      expect(Object.values(cards).every(([, against]) => place(against))).toBe(true);
    }
  });

  test("only whole numbers are taken", () => {
    const text = file("numbers.json");
    expect(readNumbers(JSON.parse(text))).toEqual(JSON.parse(text));
    const spoiled = (spoil: (numbers: any) => unknown) => {
      const copy = JSON.parse(text);
      spoil(copy);
      return readNumbers(copy);
    };
    for (const none of [null, "<html>", [], {}, { decks: [] }]) expect(readNumbers(none)).toBeNull();
    const [[id, cards]] = Object.entries(JSON.parse(text).hands) as [[string, object]];
    const [card] = Object.keys(cards);
    expect(spoiled((n) => n.decks.pop())).toBeNull();
    expect(spoiled((n) => n.hands[id][card!].pop())).toBeNull();
    expect(spoiled((n) => (n.hands[id][card!][0] = "4"))).toBeNull();
    expect(spoiled((n) => (n.hands[id][card!][2] = { 0: 40 }))).toBeNull();
    expect(spoiled((n) => delete n.pairs)).toBeNull();
    expect(spoiled((n) => n.pairs[id].pop())).toBeNull();
    expect(spoiled((n) => n.pairs[id][0].push([card]))).toBeNull();
    expect(spoiled((n) => n.clocks[0].pop())).toBeNull();
    expect(spoiled((n) => n.clocks[0][1][1].pop())).toBeNull();
    expect(spoiled((n) => delete n.leader)).toBeNull();
    expect(spoiled((n) => (n.evolved[0] = { 1: [null, {}] }))).toBeNull();
    expect(spoiled((n) => (n.damage[0] = { 1: [2, { 3: "much" }] }))).toBeNull();
    expect(readGuide("<!doctype html>\n# Not a guide")).toBeNull();
  });
});

test("the words of a guide: headings, points, names and what is bold", () => {
  const guide = readGuide("# Old Oak Forest\n\nIt grows.\n\n## Plan\n- **Turn 5.** [Alice](11104110) comes, [Bat](90051120) goes.\r\n- Wait.\n\n## Against it\nCut it down.\n")!;
  expect(guide.about).toEqual([{ point: false, spans: [{ text: "It grows." }] }]);
  expect(guide.parts).toEqual({
    Plan: [
      { point: true, spans: [{ text: "Turn 5.", bold: true }, { text: " " }, { text: "Alice", card: "11104110" }, { text: " comes, " }, { text: "Bat", card: "90051120" }, { text: " goes." }] },
      { point: true, spans: [{ text: "Wait." }] },
    ],
    "Against it": [{ point: false, spans: [{ text: "Cut it down." }] }],
  });
});

test("the short games and the long ones: about as many of each", () => {
  // 20 + 30 of 100 games end by turn 7.
  expect(pace({ ends: [20, 30, 20, 10, 10, 10], wins: [80, 50, 50, 40, 30, 20] })).toEqual({ turn: 7, soon: 62, later: 38 });
  // Of two decks one has the numbers, the other one reads them the other way round.
  expect([clockOf(NUMBERS, { name: foe, foe: me }), clockOf(NUMBERS, { name: me, foe })].map((clock) => clock!.wins[0])).toEqual([10, 90]);
  // All but one in a hundred end on turn 11 or later: there is still a rest.
  expect(pace({ ends: [0, 0, 0, 0, 1, 99], wins: [0, 0, 0, 0, 100, 40] })).toEqual({ turn: 10, soon: 100, later: 40 });
});

test("who wins when is moved until all games together give what the matchup table says", () => {
  for (const win of [20, 62, 90]) {
    const { ends, wins } = movedTo({ ends: [10, 20, 20, 20, 27, 3], wins: [100, 80, 60, 40, 20, 0] }, win);
    expect(wins.reduce((sum, n, i) => sum + (n * ends[i]!) / 100, 0)).toBeCloseTo(win, 1);
    expect(wins).toEqual([...wins].sort((a, b) => b - a));
    expect([wins[0], wins[5]]).toEqual([100, 0]);
  }
});

/** Two decks of the menu that have a guide, of different archetypes, whatever is in Rotation by now. */
const guided = MENU.filter((entry) => slugs.includes(slugOf(archetypeOf(entry))));
const MINE = guided[0]!;
const THEIRS = guided.find((entry) => archetypeOf(entry) !== archetypeOf(MINE))!;
const [me, foe] = [MINE, THEIRS].map(archetypeOf) as [string, string];
const CARDS = Object.keys(listOf(MINE.id)).sort();
/** A card that comes only through another one of this deck, and one that has nothing to do with it. */
const BROUGHT = CARDS.flatMap((card) => OFFICIAL[card]!.related_card_ids).map(String).find((card) => OFFICIAL[card] && !CARDS.includes(card))!;
const STRANGER = Object.keys(OFFICIAL).find((card) => !poolOf(slugOf(me)).has(card))!;
const nameOf = (card: string) => OFFICIAL[card]!.name;

const flat: [number[], number[]] = [[10, 20, 20, 20, 20, 10], Array.from({ length: 6 }, () => 50)];
/** What their cards do to mine. */
const THEIR_CARDS = Object.keys(listOf(THEIRS.id)).sort();
/** How often each card is kept: the first ones are to be kept, and going second everything is the other way round. */
const KEPT = CARDS.map((_, i) => [95, 90, 85, 80, 70, 55, 35, 20, 10, 5][i] ?? 1);
/** The enemy is 0, I am 1. */
const NUMBERS: Numbers = {
  decks: [foe, me],
  hands: {
    [MINE.id]: Object.fromEntries(
      CARDS.map((card, i) => [card, [KEPT[i]!, KEPT.at(-1 - i)!, i === 0 ? { 0: [25, 1] } : i === 6 ? { 0: [80, 99] } : {}]]),
    ),
  },
  pairs: { [MINE.id]: [[[CARDS[0]!, CARDS[4]!], [CARDS[1]!, CARDS[5]!]], [[CARDS[2]!, CARDS[3]!]]] },
  clocks: [[flat, [[10, 20, 20, 20, 27, 3], [10, 20, 40, 60, 80, 90]]], [flat]],
  leader: [[40, {}], [40, { 0: 24 }]],
  evolved: [{}, { [CARDS[0]!]: [50, {}], [CARDS[1]!]: [30, { 0: 61 }], [BROUGHT]: [20, {}], [STRANGER]: [90, {}] }],
  damage: [
    { [THEIR_CARDS[0]!]: [9, { 1: 0.4 }], [THEIR_CARDS[1]!]: [1.2, {}], [THEIR_CARDS[2]!]: [1, { 1: 3 }] },
    { [CARDS[3]!]: [4, {}], [CARDS[4]!]: [2.5, { 0: 6 }] },
  ],
};
const WORDS = `# ${me}

What kind of deck it is.

## Opening hand
- Keep [the first card](${CARDS[0]}).

## Plan
- **Turn 5.** What to do.

## Watch out
- What to avoid.

## Against it
- How to beat mine.

## Against ${foe}
- What is different in this match.
`;
const THEIR_WORDS = `# ${foe}

Another one.

## Opening hand
- Their hand.

## Plan
- Their plan.

## Watch out
- Their care.

## Against it
- How to beat theirs.
`;
/** My list wins 57 and 67 % against the two of the other deck. Another list of mine would do much worse. */
const TABLE = {
  updated: new Date().toISOString(),
  games: 900,
  off: 7,
  decks: [
    { id: MINE.id, name: MINE.label, craft: "swordcraft", all: 62 },
    { id: "s11-sister", name: `${me} (sister)`, craft: "swordcraft", all: 20 },
    { id: THEIRS.id, name: THEIRS.label, craft: "runecraft", all: 60 },
    { id: "s11-brother", name: `${foe} (brother)`, craft: "runecraft", all: 50 },
  ],
  win: [[null, 80, 57, 67], [20, null, 15, 25], [43, 85, null, 55], [33, 75, 45, null]],
};

const send = (body: string) => (route: Route) => route.fulfill({ body, contentType: "text/plain", headers: { "access-control-allow-origin": "*" } });

/** Both guides are made up here, so that no change of the real ones changes a test. */
async function publish(page: Page): Promise<void> {
  await page.route(`**/guides/${slugOf(me)}.md`, send(WORDS));
  await page.route(`**/guides/${slugOf(foe)}.md`, send(THEIR_WORDS));
  await page.route("**/guides/numbers.json", send(JSON.stringify(NUMBERS)));
  await page.route("https://raw.githubusercontent.com/**", send(JSON.stringify(TABLE)));
}

/** The pictures of the cards are of no use here, and nothing may ask for the real matchup table. */
test.beforeEach(async ({ page }) => {
  await page.route("https://shadowverse-wb.com/**", (route) => route.abort());
  await page.route("https://raw.githubusercontent.com/**", (route) => route.abort());
});

const radio = (page: Page, name: string) => page.locator(".deck").getByRole("radio", { name, exact: true });
const against = (page: Page) => page.locator(".versus select");
const group = (page: Page, name: string) => page.getByRole("group", { name }).locator("li");
const section = (page: Page, heading: string | RegExp) => page.locator(".guide section").filter({ has: page.getByRole("heading", { name: heading }) });
const [EVOLVED, HURTS] = ["Evolved, in % of the games", "What hurts you, damage a game"] as const;
const labels = (page: Page, name: string) => group(page, name).evaluateAll((all) => all.map((el) => el.getAttribute("aria-label")));

/** The start screen with these two decks, and the guide to yours. */
async function openGuide(page: Page): Promise<string[]> {
  const errors = await openTable(page);
  await page.evaluate(([deckA, deckB]) => window.__arena2!.settings.change({ deckA, deckB, first: "coin" }), [MINE.id, THEIRS.id] as const);
  await page.getByRole("button", { name: "You: see the cards" }).click();
  await radio(page, "Guide").click();
  await expect(section(page, "Plan")).toBeVisible();
  return errors;
}

test("what to keep: how often the bot does, the best card first, by turn order", async ({ page }) => {
  await publish(page);
  const errors = await openGuide(page);
  await against(page).selectOption({ label: "any deck" });
  const kept = (from: number, to: number) => CARDS.slice(from, to).map((card, i) => `${nameOf(card)}: ${KEPT[from + i]}`);
  expect(await labels(page, "Keep")).toEqual(kept(0, 4));
  expect(await labels(page, "Depends on the other three")).toEqual(kept(4, 7));
  expect((await labels(page, "Send back")).slice(0, 3)).toEqual(kept(7, 10));
  // Which cards go together, and which do the same.
  const names = (...cards: number[]) => cards.map((i) => nameOf(CARDS[i]!));
  expect(await labels(page, "Better together")).toEqual([names(0, 4).join(" + "), names(1, 5).join(" + ")]);
  expect(await labels(page, "One of the two is enough")).toEqual([names(2, 3).join(" or ")]);
  await expect(page.locator(".guide-hand small")).toHaveCount(0);
  await expect(section(page, "Opening hand").getByRole("button", { name: "Practise these hands" })).toBeVisible();
  await expect(page.locator(".guide-usual")).toHaveCount(0);
  // Who is evolved, and what this deck deals.
  expect(await labels(page, EVOLVED)).toEqual([`${nameOf(CARDS[0]!)}: 50`, `${nameOf(CARDS[1]!)}: 30`, `${nameOf(BROUGHT)}: 20`]);
  expect(await labels(page, HURTS)).toEqual([`${nameOf(CARDS[3]!)}: 4.0`, `${nameOf(CARDS[4]!)}: 2.5`]);
  await expect(section(page, "Playing against it").getByRole("group")).toHaveCount(1);

  await radio(page, "second").click();
  await expect(group(page, "Keep")).toHaveCount(4);
  expect((await labels(page, "Keep"))[0]).toBe(`${nameOf(CARDS.at(-1)!)}: 95`);
  expect(errors).toEqual([]);
});

test("against one deck: other cards, who wins, whom time helps, and how that deck is beaten", async ({ page }) => {
  await publish(page);
  await openGuide(page);
  // The deck on the other side of the start screen.
  await expect(against(page)).toHaveValue(foe);
  expect(await labels(page, "Keep")).toEqual([
    `${nameOf(CARDS[1]!)}: 90`,
    `${nameOf(CARDS[2]!)}: 85`,
    `${nameOf(CARDS[3]!)}: 80`,
    `${nameOf(CARDS[6]!)}: 80, usually 35`,
  ]);
  await expect(page.locator(`.guide-hand li[data-read="${CARDS[0]}"]`)).toHaveText(/25usually 95$/);
  await expect(page.locator(".guide-hand small")).toHaveCount(2);
  // The words about the cards are the same for every enemy, and say so.
  await expect(section(page, "Opening hand").locator("h4.guide-usual + ul")).toHaveText("Keep the first card.");
  await expect(page.locator(".guide-usual")).toHaveText("Against most decks");
  const match = section(page, new RegExp(`^Against ${foe}`));
  await expect(match.getByRole("heading", { level: 3 })).toHaveText(`Against ${foe}62 %`);
  await expect(match.locator("p")).toHaveText([
    "Be quick. You win 84 % of the games that end by turn 8, and 40 % of the longer ones.",
    "Trade. Where there is a choice, the bot attacks the leader 24 times in 100, usually 40.",
  ]);
  await expect(match.locator("tr").last().locator("td")).toHaveText(["94", "88", "74", "55", "32", "17"]);
  // Of such games there are hardly any.
  await expect(match.locator("td[data-rare]")).toHaveText(["17"]);
  await expect(match.locator(".guide-points li")).toHaveText(["What is different in this match.", "How to beat theirs."]);
  // What theirs do to mine, and mine to theirs.
  await expect(match.getByRole("group", { name: HURTS }).locator("li")).toHaveText([/3\.0$/, /1\.2$/, /0\.4$/]);
  await expect(section(page, "Playing against it").getByRole("group", { name: HURTS }).locator("li")).toHaveText([/4\.0$/, /2\.5$/]);
  expect(await labels(page, EVOLVED)).toEqual([`${nameOf(CARDS[1]!)}: 61, usually 30`, `${nameOf(CARDS[0]!)}: 50`, `${nameOf(BROUGHT)}: 20`]);
  await expect(section(page, "Playing against it")).toHaveText(/How to beat mine\./);

  // Against all of them together nobody is in a hurry, and nothing is said of one of them.
  await against(page).selectOption({ label: "any deck" });
  await expect(match).toHaveCount(0);
  await expect(section(page, "Plan").locator("p").last()).toHaveText("You win 50 % of the games that end by turn 8, and 50 % of the longer ones.");
  // Its own archetype is the same deck.
  await against(page).selectOption({ label: me });
  await expect(section(page, "Against the same deck")).toHaveText(/How to beat mine\./);
  await expect(section(page, "Playing against it")).toHaveCount(0);
});

test("in a match it is about that match, from either side", async ({ page }) => {
  await publish(page);
  await openTable(page);
  await startMatch(page, { deckA: MINE.id, deckB: THEIRS.id, seed: "4242", mode: "vs-bot", first: "b", policy: "first-legal" });
  await expect(page.locator(".opening-card")).toHaveCount(4);
  await page.locator(".opening-card").first().click();
  const about = async (seat: string, other: string) => {
    await expect(radio(page, "Guide")).toBeChecked();
    await expect(radio(page, seat)).toBeChecked();
    await expect(against(page)).toHaveValue(other);
    await page.keyboard.press("Escape");
    await expect(page.locator(".deck")).toHaveCount(0);
  };
  // From the question what to keep straight to the answer. What was marked by then still is.
  await page.getByRole("button", { name: "Guide", exact: true }).click();
  await about("second", foe);
  await expect(page.locator('.opening-card[aria-pressed="true"]')).toHaveCount(1);
  // Once chosen, the guide comes first for every deck.
  await page.locator('.corner[data-side="top"] .count-deck').click();
  await about("first", me);
  await page.locator('.corner[data-side="bottom"] .count-deck').click();
  await radio(page, "Cards").click();
  await expect(page.locator(".deck-card").first()).toBeVisible();
  await page.keyboard.press("Escape");
  await expect(page.locator(".opening-card")).toHaveCount(4);
});

test("a deck without a guide has its cards and no more", async ({ page }) => {
  const without = MENU.find((entry) => !slugs.includes(slugOf(archetypeOf(entry))))!;
  await openGuide(page);
  await page.keyboard.press("Escape");
  await page.evaluate(([deckA, deckB]) => window.__arena2!.settings.change({ deckA, deckB }), [without.id, MINE.id] as const);
  await page.getByRole("button", { name: "You: see the cards" }).click();
  await expect(page.locator(".deck-card").first()).toBeVisible();
  await expect(page.locator(".deck-views")).toHaveCount(0);
  await page.keyboard.press("Escape");
  // Nor is it one that another is played against.
  await page.getByRole("button", { name: "Bot: see the cards" }).click();
  await expect(section(page, "Plan")).toBeVisible();
  await expect(against(page)).toHaveValue("");
  await expect(against(page).locator("option")).toHaveCount(1 + new Set(guided.map(archetypeOf)).size);
  await page.keyboard.press("Escape");
  await startMatch(page, { deckA: without.id, deckB: MINE.id, seed: "4242", mode: "vs-bot", first: "a", policy: "first-legal" });
  await expect(page.locator(".opening-card")).toHaveCount(4);
  await expect(page.getByRole("button", { name: "Guide", exact: true })).toHaveCount(0);
});

test("what cannot be loaded says so, and is tried again", async ({ page }) => {
  await publish(page);
  const [words, numbers] = [`**/guides/${slugOf(me)}.md`, "**/guides/numbers.json"];
  await page.route(words, (route) => route.abort());
  await page.route(numbers, (route) => route.fulfill({ status: 404, body: "Not Found" }));
  await openTable(page);
  await page.evaluate(([deckA, deckB]) => window.__arena2!.settings.change({ deckA, deckB, deckView: "guide" }), [MINE.id, THEIRS.id] as const);
  await page.getByRole("button", { name: "You: see the cards" }).click();
  await expect(page.locator(".guide")).toContainText("The guide could not be loaded.");
  // Words are something to read even without numbers.
  await page.unroute(words);
  await page.route(words, send(WORDS));
  await page.getByRole("button", { name: "Try again" }).click();
  await expect(section(page, "Opening hand").locator("li")).toHaveText(["Keep the first card."]);
  await expect(section(page, "Opening hand").getByRole("heading", { level: 3 })).toHaveText("Opening hand");
  await expect(page.locator(".guide").getByRole("group")).toHaveCount(0);
  await expect(section(page, new RegExp(`^Against ${foe}`)).locator("li")).toHaveText(["What is different in this match.", "How to beat theirs."]);
  // They are tried again with the next guide.
  await page.unroute(numbers);
  await page.route(numbers, send(JSON.stringify(NUMBERS)));
  await against(page).selectOption({ label: guided.map(archetypeOf).find((name) => name !== me && name !== foe)! });
  await expect(group(page, "Keep")).toHaveCount(4);
});

test("a list of the archetype that has no numbers of its own takes those of the next one, if it is nearly the same", () => {
  const cards = listOf(MINE.id);
  const without = (n: number) => Object.fromEntries(Object.entries(cards).slice(n));
  const hand = (list: Record<string, number>) => openingHand(NUMBERS, { id: "import-mine", cards: list }, true, null);
  expect(hand(cards)).toEqual(openingHand(NUMBERS, { id: MINE.id, cards }, true, null));
  const fewer = hand({ ...without(2), "90001210": 3 })!;
  const shown = [...fewer.keep, ...fewer.depends, ...fewer.back].map(({ card }) => card).sort();
  expect(shown).toEqual(Object.keys(without(2)).sort());
  const { pairs } = NUMBERS;
  const left = pairs[MINE.id]!.map((some) => some.filter((pair) => pair.every((card) => card in without(2))));
  expect([fewer.together, fewer.apart]).toEqual(left);
  expect(hand(Object.fromEntries(CARDS.slice(0, 3).concat(Object.keys(OFFICIAL).slice(0, 9)).map((card) => [card, 3])))).toBeNull();
});

test("a card that is named is read beside its name", async ({ page, browser }) => {
  await publish(page);
  await openGuide(page);
  const reader = (page: Page) => page.locator(".reader");
  const title = nameOf(CARDS[0]!);
  await page.locator(".guide-points .card-name").hover();
  await expect(reader(page)).toContainText(title);
  await page.locator(".deck-title").hover();
  await expect(reader(page)).toHaveCount(0);
  await page.locator(".guide-hand li").first().hover();
  await expect(reader(page)).toContainText(nameOf(CARDS[1]!));

  // With a finger, on the start screen as in a match. The next tap puts it away.
  const context = await browser.newContext({ viewport: { width: 412, height: 915 }, hasTouch: true });
  const phone = await context.newPage();
  await phone.route("https://shadowverse-wb.com/**", (route) => route.abort());
  await publish(phone);
  await openGuide(phone);
  const hand = await finger(phone);
  const tap = async (what: string) => {
    const box = (await phone.locator(what).first().boundingBox())!;
    await hand.tap({ x: box.x + box.width / 2, y: box.y + box.height / 2 }, 60);
  };
  await tap(".guide-points .card-name");
  await expect(reader(phone)).toContainText(title);
  await tap(".deck-title");
  await expect(reader(phone)).toHaveCount(0);
  await expect(phone.locator(".guide")).toBeVisible();
  await context.close();
});

/** Runs in the page: names what leaves its place or cannot be read. */
async function guideFaults(): Promise<string[]> {
  await Promise.allSettled(document.getAnimations().map((a) => a.finished));
  const all = (selector: string) => [...document.querySelectorAll<HTMLElement>(`.deck :is(${selector})`)].filter((el) => el.checkVisibility());
  const deck = document.querySelector(".deck")!.getBoundingClientRect();
  const out: string[] = [];
  if (deck.left < 0 || deck.top < 0 || deck.right > innerWidth || deck.bottom > innerHeight) out.push("it leaves the screen");
  const head = all(".deck-title, .versus > *, .deck-views, .button--go, .icon-button").map((el) => ({ el, box: el.getBoundingClientRect() }));
  for (const [i, { el, box }] of head.entries()) {
    if (box.left < deck.left || box.right > deck.right + 0.5) out.push(`${el.className || el.textContent} leaves the box`);
    for (const { el: other, box: b } of head.slice(i + 1)) {
      if (Math.min(box.right, b.right) - Math.max(box.left, b.left) > 1 && Math.min(box.bottom, b.bottom) - Math.max(box.top, b.top) > 1) {
        out.push(`${el.className} covers ${other.className}`);
      }
    }
  }
  const [title] = all(".deck-title");
  if (title!.scrollWidth > title!.clientWidth + 1) out.push("the name is cut");
  const [select] = all(".versus select");
  if (select && select.clientWidth < 110) out.push(`only ${select.clientWidth} px for the other deck`);
  const [guide] = all(".guide");
  if (!guide) return out;
  if (guide.scrollWidth > guide.clientWidth + 1) out.push("the guide is wider than its place");
  if (guide.clientHeight < 0.6 * deck.height) out.push(`only ${guide.clientHeight} px of ${deck.height} for the guide`);
  const place = guide.getBoundingClientRect();
  for (const el of all(".guide :is(p, li, h3, h4, table, td, small)")) {
    const { left, right } = el.getBoundingClientRect();
    if (left < place.left - 1 || right > place.right + 1 || el.scrollWidth > el.clientWidth + 1) out.push(`${el.textContent} sticks out`);
  }
  // Two numbers side by side stay two.
  const cards = all(".guide-cards li").map((el) => [...el.querySelectorAll<HTMLElement>("b, small")].map((some) => {
    const range = document.createRange();
    range.selectNodeContents(some);
    return range.getBoundingClientRect();
  }));
  for (const [i, boxes] of cards.entries()) {
    for (const a of boxes) for (const b of cards[i + 1] ?? []) if (a.right > b.left && a.left < b.right && a.top < b.bottom && b.top < a.bottom) out.push(`the numbers of card ${i} and the next one touch`);
  }
  return out;
}

test("every guide on every screen, with the longest name on the other side", async ({ page }) => {
  test.setTimeout(240_000);
  const names = [...new Set(guided.map(archetypeOf))].sort((a, b) => b.length - a.length);
  await openTable(page);
  await page.locator('[data-seat="a"] .setup-deck').click();
  const seen = new Set<string>();
  for (const entry of guided) {
    if (seen.has(archetypeOf(entry))) continue;
    seen.add(archetypeOf(entry));
    await page.locator(`.deck-choice:has([data-deck="${entry.id}"]) .deck-look`).click();
    if (seen.size === 1) {
      for (const [width, height] of SCREENS) {
        await page.setViewportSize({ width, height });
        expect(await page.evaluate(guideFaults), `the cards, ${width} × ${height}`).toEqual([]);
      }
      await radio(page, "Guide").click();
    }
    await against(page).selectOption({ label: names.find((name) => name !== archetypeOf(entry))! });
    await expect(section(page, /^Against /).locator("ul li").first()).toBeVisible();
    for (const [width, height] of SCREENS) {
      await page.setViewportSize({ width, height });
      expect(await page.evaluate(guideFaults), `${archetypeOf(entry)}, ${width} × ${height}`).toEqual([]);
    }
    await page.keyboard.press("Escape");
  }
});

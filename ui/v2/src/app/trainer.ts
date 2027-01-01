/** The mulligan trainer: one opening hand after the other, each of them solved. The next one is at work while you look at this one. */
import { configuredBotCores, terminateReviewWorkers } from "../../../src/bot-client.ts";
import { readKey, writeKey } from "../lib/storage.ts";
import { createStore } from "../lib/store.ts";
import { firstFour, laidOut } from "../model/deal.ts";
import type { Practised } from "../model/habits.ts";
import { archetypeOf } from "../model/matchups.ts";
import type { Swap } from "../model/review.ts";
import { ratedAs, solutionOf, toPlay, waysOf, type Deals, type Solution, type Way } from "../model/ways.ts";
import { NOTHING_READ, type App } from "../view/context.ts";
import { allDecks, deckById, type Deck } from "./decks.ts";
import { guided } from "./guides.ts";
import { randomSeed } from "./match.ts";
import { cardsOf, DealtHand, type Dealt } from "./opening-hand.ts";

/** What is practised. `foe`: an archetype, or null for another one each time. `first`: null for either. */
export type Drill = { deck: Deck; foe: string | null; first: boolean | null };

export type DrillHand = {
  dealt: Dealt;
  cards: string[];
  foe: Deck;
  /** Put together by hand. There is nothing to choose, and it does not count. */
  lookedUp: boolean;
  yours: Swap | null;
  solution: Solution | null;
  /** Nothing more is to come. */
  solved: boolean;
  failed: boolean;
};

/** With what the start screen says, or with a deck and a match that somebody is reading about. */
export function practise(app: App, wanted?: Drill): void {
  const { trainer, settings, screen, toast } = app;
  const { deckA, deckB, first, anyFoe } = settings.get();
  const [deck, foe] = [deckById(deckA), deckById(deckB)];
  if (wanted) setUp(app, wanted);
  else if (!deck || !foe) return toast("Pick a deck for each side first.");
  screen.set({ panel: null, ...NOTHING_READ });
  trainer.start(wanted ?? { deck: deck!, foe: anyFoe ? null : archetypeOf(foe!.name), first: first === "coin" ? null : first === "a" });
}

/** The start screen says the same from now on. */
export function setUp({ settings }: App, { deck, foe, first }: Drill): void {
  const isFoe = ({ name }: Deck) => archetypeOf(name) === foe;
  const now = deckById(settings.get().deckB);
  const other = now && isFoe(now) ? now : allDecks().find(isFoe);
  settings.change({ deckA: deck.id, first: first === null ? "coin" : first ? "a" : "b", anyFoe: foe === null, ...(other && { deckB: other.id }) });
}

const KEY = "arena2.mulligans";
/** So many hands are remembered. */
const MOST = 2000;
/** So many deals at a time: what comes in between has to wait for them. */
const BATCH = 16;
/** A slow device stops here, and the best ways are then not told apart as well. */
const LONG_MS = 20_000;

const NOTHING = { drill: null, hands: [], at: 0, seeking: false };

export class Trainer {
  /** `hands`: those of this sitting. `at`: the one on the screen. `seeking`: a match in which a certain hand is dealt. */
  readonly state = createStore<{ drill: Drill | null; hands: DrillHand[]; at: number; seeking: boolean }>(NOTHING);

  /** How closely each hand is looked at. The tests take less. */
  effort: { deals: Deals; spec?: string; cores?: number } = {
    deals: { few: 64, enough: 256, sure: 512, many: 1024 },
  };

  /** The one after the last. */
  private ahead: DrillHand | null = null;
  private readonly ways = new Map<Dealt, { ways: Way[]; ms: number }>();
  /** The hand that the workers hold. */
  private held: { dealt: Dealt; hand: DealtHand } | null = null;
  /** Changes when the work in progress is no longer wanted. */
  private run = 0;
  /** The run that is at work. */
  private busy: number | null = null;

  start(drill: Drill): void {
    this.stop();
    this.state.set({ ...NOTHING, drill });
    this.next();
  }

  leave(): void {
    this.stop();
    this.state.set(NOTHING);
  }

  /** Another enemy, or the other turn order. A hand that is not chosen yet makes room for one of those. */
  change(drill: Drill): void {
    this.state.set({ drill, hands: this.chosen() });
    this.ahead = null;
    this.next();
  }

  next(): void {
    const drill = this.state.get().drill!;
    this.add(this.ahead ?? deal(drill));
    this.ahead = deal(drill);
    void this.work(this.run);
  }

  private add(hand: DrillHand): void {
    const hands = [...this.state.get().hands, hand];
    this.state.set({ hands, at: hands.length - 1 });
  }

  /** Without the one that waits for a choice. Only the last one can. */
  private chosen(): DrillHand[] {
    return this.state.get().hands.filter(({ yours, lookedUp }) => yours || lookedUp);
  }

  show(at: number): void {
    this.state.set({ at });
  }

  choose(yours: Swap): void {
    const { hands, at } = this.state.get();
    const hand = hands[at]!;
    // Perhaps it was solved before, but not yet what this choice costs.
    this.put(hand.dealt, { yours, solved: false });
    void this.work(this.run);
  }

  /** The same match, but with these four cards. */
  async lookUp(cards: string[]): Promise<void> {
    const { run } = this;
    const { drill, hands } = this.state.get();
    const last = hands.at(-1)!;
    this.state.set({ seeking: true });
    const seed = await seedFor(drill!.deck, cards);
    if (run !== this.run) return;
    // One that waits for a choice comes again afterwards.
    if (!last.yours && !last.lookedUp) this.ahead = last;
    this.state.set({ hands: this.chosen(), seeking: false });
    this.add({ ...deal(drill!, { seed, foe: last.foe, first: last.dealt.first === "a" }), lookedUp: true });
    void this.work(run);
  }

  /** Every hand of this deck so far, on this device. */
  practised(deck: string): Practised[] {
    return remembered().filter((hand) => hand.deck === deck);
  }

  private stop(): void {
    this.run += 1;
    this.held?.hand.free();
    this.held = null;
    this.ahead = null;
    this.ways.clear();
    terminateReviewWorkers();
  }

  /** Everything is solved, and so is the hand that comes next. */
  get atRest(): boolean {
    return this.todo() === null;
  }

  /** First the hand on the screen, then what was left unfinished, then the next one. */
  private todo(): DrillHand | null {
    const { hands, at } = this.state.get();
    const open = (hand: DrillHand | null | undefined) => (hand && !hand.solved && !hand.failed ? hand : null);
    return open(hands[at]) ?? hands.find((hand) => hand.yours && open(hand)) ?? open(this.ahead);
  }

  private async work(run: number): Promise<void> {
    if (this.busy === run) return;
    this.busy = run;
    for (let hand = this.todo(); hand && run === this.run; hand = this.todo()) {
      try {
        await this.goOn(hand, run);
      } catch (err) {
        if (run !== this.run) return;
        console.debug("an opening hand could not be solved:", err);
        this.held?.hand.free();
        this.held = null;
        terminateReviewWorkers();
        this.put(hand.dealt, { failed: true });
      }
    }
    if (run === this.run) this.busy = null;
  }

  /** A few deals more. */
  private async goOn({ dealt, cards, yours }: DrillHand, run: number): Promise<void> {
    if (!this.ways.has(dealt)) this.ways.set(dealt, { ways: waysOf(cards), ms: 0 });
    const known = this.ways.get(dealt)!;
    const { deals, spec, cores = configuredBotCores() } = this.effort;
    const most = Math.max(...known.ways.map(({ said }) => said.length));
    const limit = known.ms < LONG_MS ? deals.many : Math.max(deals.few, most);
    const [enough, sure, many] = [deals.enough, deals.sure, deals.many].map((n) => Math.min(n, limit)) as [number, number, number];
    const next = toPlay(cards, known.ways, yours, { few: deals.few, enough, sure, many });
    if (next) {
      const start = performance.now();
      if (this.held?.dealt !== dealt) {
        this.held?.hand.free();
        this.held = null;
        const hand = await DealtHand.open(dealt, { cores, spec }, () => false);
        if (run !== this.run) return hand.free();
        this.held = { dealt, hand };
      }
      const from = next.ways[0]!.said.length;
      const batch = Array.from({ length: Math.min(BATCH, next.upTo - from) }, (_, i) => from + i);
      const values = await this.held.hand.say(next.ways.map(({ swap }) => swap), batch);
      if (run !== this.run) return;
      for (const deal of values) deal.forEach((value, i) => next.ways[i]!.said.push(value));
      known.ms += performance.now() - start;
    }
    // It may have been chosen in the meantime.
    const now = this.find(dealt);
    this.put(dealt, { solution: solutionOf(cards, known.ways, now?.yours ?? null), solved: !next && now?.yours === yours });
  }

  private find(dealt: Dealt): DrillHand | undefined {
    return [...this.state.get().hands, ...(this.ahead ? [this.ahead] : [])].find((hand) => hand.dealt === dealt);
  }

  private put(dealt: Dealt, some: Partial<DrillHand>): void {
    if (this.ahead?.dealt === dealt) this.ahead = { ...this.ahead, ...some };
    const hands = this.state.get().hands.map((hand) => (hand.dealt === dealt ? { ...hand, ...some } : hand));
    this.state.set({ hands });
    const hand = hands.find((one) => one.dealt === dealt);
    if (!some.solved || !hand?.yours) return;
    this.ways.delete(dealt);
    this.remember(hand);
  }

  private remember({ cards, yours, solution }: DrillHand): void {
    const best = solution!.ways[0]!;
    const { loss } = ratedAs(cards, solution!, yours!);
    const all = [...remembered(), { deck: this.state.get().drill!.deck.id, cards, yours: yours!, best: best.swap, loss }];
    writeKey(KEY, JSON.stringify(all.slice(-MOST)));
  }
}

function remembered(): Practised[] {
  try {
    return JSON.parse(readKey(KEY) ?? "[]") as Practised[];
  } catch {
    return [];
  }
}

const anyOf = <T>(some: T[]): T | undefined => some[Math.floor(Math.random() * some.length)];

/** The lists of an archetype, or of any that has a guide. Each has the same chance, however many lists it has. */
function listsOf(foe: string | null): Deck[] {
  const name = foe ?? anyOf(guided())?.name;
  const lists = allDecks().filter((deck) => !name || archetypeOf(deck.name) === name);
  const offered = lists.filter(({ imported }) => !imported);
  return offered.length > 0 ? offered : lists;
}

function deal({ deck, foe, first }: Drill, wanted?: { seed: bigint; foe: Deck; first: boolean }): DrillHand {
  const other = wanted?.foe ?? anyOf(listsOf(foe)) ?? deck;
  const goesFirst = wanted?.first ?? first ?? Math.random() < 0.5;
  const dealt: Dealt = {
    seed: wanted?.seed ?? randomSeed(),
    deckA: deck.cards,
    deckB: other.cards,
    first: goesFirst ? "a" : "b",
    seat: "a",
  };
  return { dealt, cards: cardsOf(dealt), foe: other, lookedUp: false, yours: null, solution: null, solved: false, failed: false };
}

/** A few thousand tries for most hands, and up to half a million for four cards of which there is only one each. */
async function seedFor({ cards }: Deck, hand: string[]): Promise<bigint> {
  const deck = laidOut(cards);
  const wanted = [...hand].sort().join();
  for (let seed = randomSeed(); ; ) {
    const end = performance.now() + 12;
    while (performance.now() < end) {
      for (let i = 0; i < 100; i++, seed = BigInt.asUintN(64, seed + 1n)) {
        if (firstFour(seed, deck).sort().join() === wanted) return seed;
      }
    }
    await new Promise((painted) => setTimeout(painted));
  }
}

/** Where the guides come from: a file of the site for each archetype, and one with the numbers of all. */
import { publicUrl } from "../../../src/base.ts";
import { guides as files } from "../../../src/catalog.ts";
import { createStore } from "../lib/store.ts";
import { readGuide, readNumbers, type Guide, type Numbers } from "../model/guide.ts";
import { archetypeOf } from "../model/matchups.ts";
import { allDecks } from "./decks.ts";

/** The guide to "Vania Abyss" is `vania-abyss.md`. */
const fileOf = (archetype: string): string => archetype.toLowerCase().replaceAll(" ", "-");

export const hasGuide = (archetype: string): boolean => files().includes(fileOf(archetype));

/** The archetypes of the menu that have one, each once. */
export function guided(): Array<{ name: string; craft: string }> {
  const crafts = new Map(allDecks().flatMap(({ name, craft, imported }) => (imported ? [] : [[archetypeOf(name), craft]])));
  return [...crafts].flatMap(([name, craft]) => (hasGuide(name) ? { name, craft } : []));
}

export class Guides {
  /** `pages`, by archetype. `undefined`: on its way. `null`: it could not be had. Without numbers there is still something to read. */
  readonly state = createStore<{ pages: Record<string, Guide | null | undefined>; numbers: Numbers | null }>({ pages: {}, numbers: null });
  private counted: Promise<void> | undefined;

  async load(archetype: string): Promise<void> {
    const { pages } = this.state.get();
    if (archetype in pages && pages[archetype] !== null) return;
    this.put(archetype, undefined);
    // The numbers come with the first one: put in later, they would push the words away.
    const [page] = await Promise.all([fetchWords(fileOf(archetype)).catch(() => null), this.count()]);
    this.put(archetype, page);
  }

  private put(archetype: string, page: Guide | null | undefined): void {
    this.state.set({ pages: { ...this.state.get().pages, [archetype]: page } });
  }

  /** Fetched once for all decks. After a failure the next guide that is opened tries again. */
  private count(): Promise<void> {
    return (this.counted ??= fetchNumbers().then(
      (numbers) => this.state.set({ numbers }),
      () => void (this.counted = undefined),
    ));
  }
}

async function fetchWords(file: string): Promise<Guide | null> {
  const answer = await fetch(publicUrl(`guides/${file}.md`));
  return answer.ok ? readGuide(await answer.text()) : null;
}

async function fetchNumbers(): Promise<Numbers> {
  const all = readNumbers(await (await fetch(publicUrl("guides/numbers.json"))).json());
  if (!all) throw new Error("the numbers of the guides are not whole");
  return all;
}

/** What two lines of play come down to: a few cards, for whoever looks for a turn and not for every move of it. */
import type { Name } from "./log.ts";
import type { Act } from "./moves.ts";
import type { Compared, TwoLines, Whose } from "./review.ts";

/** What only one of the two lines does with a card. */
export type Deed = {
  who: Name;
  acts: Act[];
  /** Enhance, Accelerate or Crystallize. */
  form: string | null;
  times: number;
};

export type Gist = {
  deeds: Deed[];
  /** Null: as many as in the other line. */
  attacks: number | null;
  /** The extra play point is used, and in the other line it is not. */
  extra: boolean;
};

const WITH_A_CARD: Act[] = ["play", "evolve", "super", "engage", "fuse"];

/** Null: the same cards and as many attacks, only in another order, at other targets or with another effect. */
export function gistOf({ you, better }: TwoLines): Record<Whose, Gist> | null {
  const [mine, its] = [you, better].map((line) => line.filter(({ later }) => !later)) as [Compared[], Compared[]];
  const gist = { you: against(mine, its), better: against(its, mine) };
  const nothing = Object.values(gist).every(({ deeds, attacks, extra }) => deeds.length === 0 && attacks == null && !extra);
  return nothing ? null : gist;
}

function against(line: Compared[], other: Compared[]): Gist {
  const count = (moves: Compared[], act: Act) => moves.filter((move) => move.act === act).length;
  // Pressed again it is taken back.
  const extra = (moves: Compared[]) => count(moves, "bonus") % 2 === 1;
  const attacks = count(line, "attack");
  return {
    deeds: deedsOf(without(line, other)),
    attacks: attacks === count(other, "attack") ? null : attacks,
    extra: extra(line) && !extra(other),
  };
}

/** What a line does with its cards more often than the other. */
function without(line: Compared[], other: Compared[]): Compared[] {
  const said = ({ act, form, who }: Compared) => JSON.stringify([act, form, who.name]);
  const left = other.map(said);
  return line.filter((move) => {
    const i = left.indexOf(said(move));
    if (i >= 0) left.splice(i, 1);
    return i < 0 && WITH_A_CARD.includes(move.act);
  });
}

/** Played and evolved is one deed. */
function deedsOf(moves: Compared[]): Deed[] {
  const deeds = new Map<string, Deed>();
  for (const { act, form, who } of moves) {
    const deed = deeds.get(who.name) ?? { who, acts: [], form: null, times: 0 };
    deed.acts.push(act);
    deed.form ??= form;
    deed.times = Math.max(...deed.acts.map((act) => deed.acts.filter((other) => other === act).length));
    deeds.set(who.name, deed);
  }
  return [...deeds.values()];
}

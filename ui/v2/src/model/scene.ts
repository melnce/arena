/**
 * A move as it is shown: what it hits and when, and what becomes of the cards that leave the field. The
 * engine's events name places, and the places change while a move unfolds; this follows who stands where.
 */
import type { EngineEvent, FullState, PlayerId } from "../../../src/types.ts";
import type { Move } from "./moves.ts";

/** A card by its instance number, or a leader. */
export type Spot = number | PlayerId;

export type Hit = { on: Spot; amount: number; heal: boolean };

/** A card that found its hand full and went to the cemetery instead. `drawn`: it came from the deck. */
export type Burned = { seat: PlayerId; card: string; drawn: boolean };

/** What a follower has got between the start of an attack and its blow: +1/+0 from a crest, +2/+2 from its Strike. */
export type Given = { uid: number; attack: number; defense: number };

export type Scene = {
  move: Move | null;
  /** Played for its Enhance, Accelerate or Crystallize cost. */
  form: string | null;
  /** What the end of a turn still does. Hits in one group land together. */
  closing: Hit[][];
  /** To the two who fight, before the blow lands. */
  given: Given[];
  hits: Hit[][];
  destroyed: Set<number>;
  /** One card turned into another where it stood. */
  turned: Array<{ was: number; is: number }>;
  /** Came and left within the move, so neither position knows it. */
  passing: Array<{ seat: PlayerId; card: string }>;
  /** Cards that came to a hand from its deck. */
  drawn: Set<number>;
  burned: Burned[];
  crests: Array<{ seat: PlayerId; id: string }>;
  turn: { seat: PlayerId; turn: number } | null;
};

const SEATS = ["a", "b"] as const;

type Target = { leader: PlayerId } | { player: PlayerId; slot: number };

export function readScene(move: Move | null, events: EngineEvent[], before: FullState, after: FullState): Scene {
  const fields = new Fields(move, before, after);
  const scene: Scene = {
    move,
    form: null,
    closing: [],
    given: [],
    hits: [],
    destroyed: new Set(),
    turned: [],
    passing: [],
    drawn: new Set(),
    burned: [],
    crests: [],
    turn: null,
  };
  const fight = move?.act === "attack" ? [move.by?.uid, move.at && spotOf(move.at)] : [];
  let last: Hit | null = null;
  for (const [i, event] of events.entries()) {
    const [kind, about] = Object.entries(event)[0] as [string, never];
    const hit = readHit(kind, about, fields);
    if (hit) {
      const together =
        last != null &&
        last.heal === hit.heal &&
        (last.amount === hit.amount || (fight.includes(last.on) && fight.includes(hit.on)));
      const groups = scene.hits;
      const group = groups.at(-1);
      if (together && group && group.every((h) => h.on !== hit.on)) group.push(hit);
      else groups.push([hit]);
      last = hit;
      continue;
    }
    if (!QUIET.has(kind)) last = null;
    if (kind === "play") scene.form = formOf((about as { form?: unknown }).form);
    else if (kind === "combat" && move?.act === "attack") scene.given = readGiven(about, move, before, scene.hits.flat());
    else if (kind === "summon") fields.enter(about);
    else if (kind === "destroy") {
      const uid = fields.leave(about);
      if (uid != null) scene.destroyed.add(uid);
    } else if (kind === "banish") fields.banish(about);
    else if (kind === "transform") {
      const turned = fields.transform(about);
      if (turned) scene.turned.push(turned);
    } else if (kind === "draw") {
      const uid = fields.draw(about);
      if (uid != null) scene.drawn.add(uid);
    } else if (kind === "burn") {
      const { player, card } = about as { player: PlayerId; card: string };
      const { draw } = (events[i - 1] ?? {}) as { draw?: { player: PlayerId; card: string } };
      scene.burned.push({ seat: player, card, drawn: draw?.player === player && draw.card === card });
    } else if (kind === "crest_gain") {
      const { player, id } = about as { player: PlayerId; id: string };
      scene.crests.push({ seat: player, id });
    } else if (kind === "turn_start") {
      const { player, turn } = about as { player: PlayerId; turn: number };
      scene.turn = { seat: player, turn };
      scene.closing = scene.hits;
      scene.hits = [];
      for (const uid of fields.expire(player)) scene.destroyed.add(uid);
    }
  }
  scene.passing = fields.passed();
  return scene;
}

/** The position with that in it. */
export function withGiven(full: FullState, given: Given[]): FullState {
  const field = (seat: PlayerId) =>
    full.players[seat].field.map((c) => {
      const got = c && given.find(({ uid }) => uid === c.id);
      if (!got) return c;
      const { attack, defense } = got;
      return { ...c, attack: c.attack + attack, defense: c.defense + defense, max_defense: c.max_defense + defense };
    });
  const { a, b } = full.players;
  return { ...full, players: { a: { ...a, field: field("a") }, b: { ...b, field: field("b") } } };
}

/** These say nothing about the table, so hits on both sides of them may still land together. */
const QUIET = new Set(["counter", "trigger_fired"]);

export function spotOf(thing: NonNullable<Move["at"]>): Spot | null {
  if ("leader" in thing) return thing.leader;
  return "uid" in thing ? thing.uid : null;
}

function readHit(kind: string, about: { target: Target; amount: number }, fields: Fields): Hit | null {
  if (kind !== "damage" && kind !== "restore") return null;
  const { target, amount } = about;
  const heal = kind === "restore";
  if (heal && amount === 0) return null;
  const on = "leader" in target ? target.leader : fields.at(target.player, target.slot);
  return on == null ? null : { on, amount, heal };
}

/** The numbers a follower fights with. */
type Fighter = { player: PlayerId; attack: number; defense: number };

/** What the two were hit for meanwhile is not taken from them: those hits are shown for themselves. */
function readGiven(
  { attacker, defender }: { attacker: Fighter; defender: Fighter | null },
  { by, at }: Move,
  before: FullState,
  hits: Hit[],
): Given[] {
  const fighters = [
    { who: by, now: attacker },
    { who: at, now: defender },
  ];
  return fighters.flatMap(({ who, now }) => {
    if (!who || !now || !("uid" in who)) return [];
    const { uid } = who;
    const was = before.players[now.player].field.find((c) => c?.id === uid)!;
    const lost = hits.reduce((sum, h) => sum + (h.on !== uid ? 0 : h.heal ? -h.amount : h.amount), 0);
    const [attack, defense] = [now.attack - was.attack, now.defense + lost - was.defense];
    return attack || defense ? [{ uid, attack, defense }] : [];
  });
}

function formOf(form: unknown): string | null {
  return form && typeof form === "object" ? (Object.keys(form)[0] ?? null) : null;
}

/** Both fields while the events go by. A field closes up as soon as a card leaves it. */
class Fields {
  readonly rows: Record<PlayerId, number[]>;
  private readonly cards = new Map<number, string>();
  private readonly end: Record<PlayerId, number[]>;
  private readonly newInHand: Record<PlayerId, Array<{ uid: number; card: string }>>;
  private readonly played: Move["by"];
  /** Amulets whose countdown ends when their owner's next turn starts. */
  private readonly ending = new Set<number>();
  /** The number of the last card that came and went within the move. They count down from 0. */
  private stranger = 0;

  constructor(move: Move | null, before: FullState, after: FullState) {
    this.played = move?.act === "play" ? move.by : null;
    const ids = (full: FullState, seat: PlayerId, zone: "field" | "hand") =>
      full.players[seat][zone].flatMap((c) => {
        if (!c) return [];
        this.cards.set(c.id, c.card);
        if (zone === "field" && full === before && c.countdown === 1) this.ending.add(c.id);
        return [c.id];
      });
    const known = new Set(SEATS.flatMap((s) => [...ids(before, s, "field"), ...ids(before, s, "hand")]));
    const both = <T>(of: (seat: PlayerId) => T): Record<PlayerId, T> => ({ a: of("a"), b: of("b") });
    this.end = both((s) => ids(after, s, "field"));
    const hands = both((s) => ids(after, s, "hand"));
    this.newInHand = both((s) =>
      hands[s].filter((uid) => !known.has(uid)).map((uid) => ({ uid, card: this.cards.get(uid)! })),
    );
    // Going back to the hand is the one way off the field without an event. It opens the effects that use it.
    const back = new Set([...hands.a, ...hands.b]);
    this.rows = both((s) => ids(before, s, "field").filter((uid) => !back.has(uid)));
  }

  at(seat: PlayerId, slot: number): number | null {
    return this.rows[seat][slot] ?? null;
  }

  private stays(uid: number): boolean {
    return this.end.a.includes(uid) || this.end.b.includes(uid);
  }

  private onField(uid: number): boolean {
    return this.rows.a.includes(uid) || this.rows.b.includes(uid);
  }

  private newcomer(seat: PlayerId, card: string): number {
    const played = this.played?.uid ?? NaN;
    if (this.played?.card === card && !this.onField(played) && this.stays(played)) return played;
    const uid = this.end[seat].find((id) => this.cards.get(id) === card && !this.onField(id)) ?? --this.stranger;
    this.cards.set(uid, card);
    return uid;
  }

  enter({ player, card, slot }: { player: PlayerId; card: string; slot: number }): void {
    this.rows[player].splice(slot, 0, this.newcomer(player, card));
  }

  /** The event does not say whose card it was. */
  leave({ slot, card }: { slot: number; card: string }): number | null {
    const could = SEATS.filter((s) => this.cards.get(this.rows[s][slot] ?? NaN) === card);
    const seat = could.find((s) => !this.stays(this.rows[s][slot]!)) ?? could[0];
    return seat ? this.rows[seat].splice(slot, 1)[0]! : null;
  }

  /** No event tells of this either. */
  expire(seat: PlayerId): number[] {
    const over = this.rows[seat].filter((uid) => this.ending.has(uid) && !this.stays(uid));
    this.rows[seat] = this.rows[seat].filter((uid) => !over.includes(uid));
    return over;
  }

  banish({ card, from }: { card: string; from: string }): void {
    if (from !== "field") return;
    for (const s of SEATS) {
      const slot = this.rows[s].findIndex((uid) => this.cards.get(uid) === card && !this.stays(uid));
      if (slot >= 0) {
        this.rows[s].splice(slot, 1);
        return;
      }
    }
  }

  transform({ slot, into }: { slot: number; into: string }): { was: number; is: number } | null {
    const seat = SEATS.find((s) => {
      const uid = this.rows[s][slot];
      return uid != null && !this.stays(uid) && this.cards.get(this.end[s][slot] ?? NaN) === into;
    });
    if (!seat) return null;
    const was = this.rows[seat][slot]!;
    const is = this.newcomer(seat, into);
    this.rows[seat][slot] = is;
    return { was, is };
  }

  /** Still standing here at the end, but not in the position after the move. */
  passed(): Scene["passing"] {
    return SEATS.flatMap((seat) =>
      this.rows[seat].filter((uid) => uid < 0).map((uid) => ({ seat, card: this.cards.get(uid)! })),
    );
  }

  draw({ player, card }: { player: PlayerId; card: string }): number | null {
    const from = this.newInHand[player];
    const i = from.findIndex((c) => c.card === card);
    return i < 0 ? null : from.splice(i, 1)[0]!.uid;
  }
}

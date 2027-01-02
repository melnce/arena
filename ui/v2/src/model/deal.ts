/**
 * What the engine deals for a seed: `new_game` in `engine/src/apply.rs`, `engine/src/rng.rs`. A hand that somebody wants
 * to look up needs a seed that deals it, and to ask the engine for each of thousands would take too long.
 */

const u64 = (n: bigint): bigint => BigInt.asUintN(64, n);
const turned = (n: bigint, by: bigint): bigint => u64(n << by) | (n >> (64n - by));

/** xoshiro256**, its state filled by splitmix64. */
function numbers(seed: bigint): () => bigint {
  let state = seed;
  const word = () => {
    state = u64(state + 0x9e3779b97f4a7c15n);
    let n = u64((state ^ (state >> 30n)) * 0xbf58476d1ce4e5b9n);
    n = u64((n ^ (n >> 27n)) * 0x94d049bb133111ebn);
    return n ^ (n >> 31n);
  };
  let [a, b, c, d] = [word(), word(), word(), word()] as [bigint, bigint, bigint, bigint];
  return () => {
    const out = u64(turned(u64(b * 5n), 7n) * 9n);
    const shifted = u64(b << 17n);
    c ^= a;
    d ^= b;
    b ^= c;
    a ^= d;
    c ^= shifted;
    d = turned(d, 45n);
    return out;
  };
}

/** One of `n`, each with the same chance. */
function oneOf(n: number, next: () => bigint): number {
  if (Number.isInteger(Math.log2(n))) return Number(next() & BigInt(n - 1));
  const limit = Math.floor(0xffffffff / n) * n;
  for (;;) {
    const drawn = Number(next() >> 32n);
    if (drawn < limit) return drawn % n;
  }
}

/** Every copy, in the order in which the engine lays them out. */
export const laidOut = (deck: Record<string, number>): string[] =>
  Object.keys(deck)
    .sort()
    .flatMap((card) => Array.from({ length: deck[card]! }, () => card));

/** The opening hand of side a, which draws first, whoever has the first turn. */
export function firstFour(seed: bigint, cards: string[]): string[] {
  const next = numbers(seed);
  const deck = [...cards];
  return Array.from({ length: 4 }, () => deck.splice(oneOf(deck.length, next), 1)[0]!);
}

const LAST_DIGITS = 0xffffffn;
const ORDERED = 0xdea1edn;

/**
 * Such a seed shuffles both decks once, and the cards come in that order whatever is played (`is_ordered_seed` in
 * `engine/src/rng.rs`). With any other seed, such as 7, two matches are the same only until one of them has rolled once
 * more than the other. So it was in every match before 2 January 2027.
 */
export const keepsOrder = (seed: bigint): boolean => (seed & LAST_DIGITS) === ORDERED;

/** The seed of that kind with the same first ten hex digits. */
export const inOrder = (seed: bigint): bigint => (seed & ~LAST_DIGITS) | ORDERED;

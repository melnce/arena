# The matchup table

"Matchups" on the start screen of the client shows how often each deck of the menu beats each other one. The numbers come
from the games that the bots play against each other all day while they are trained and tested on the owner's PC. Nobody has
to keep the table up to date: once an hour the PC writes a new one, if there are new games.

## Which games count

- **Whole games of strong bots on both sides:** Full strength or more, and the race bot, a small version of it that needs
  about 16 seconds a game (`nodes=500, plans=8, rounds=2, roundw=16`). Weaker bots do not count: the careless one is off
  by 11 to 12 points a matchup.
- **Two lists that are or were in the deck menu**, of the newest card set (ids like `s11-…` and `s11bot-…` in
  `tools/deck-menu.mjs`), compared card by card.
- **Since the last patch** in `cards/official/patches.json`, and since the bots know card set 11 (27 December 2026).

**Every list of the menu has a line of its own.** "Clue Sword" and "Clue Sword (bot)" are one archetype, the name without
what stands in brackets, but 20 points apart. **A new list needs nothing but its place in the menu.** It comes into the table
with its first hundred deals. A list that has left the menu has no line any more, but its games still tell of its archetype.

## How the numbers come about

They say how often a deck wins **with Full strength on both sides.** Full strength needs five minutes for a game, so most
games are those of the race bot, and two lists have seldom met more than a few dozen times. So no number comes from the
games of its two lists alone. It is the sum of parts, for the one deck and against the other, and every game that has to do
with a part helps to tell how large it is:

| Part | Usual size in points |
|---|---|
| how good the archetype is | 9.1 |
| what it does against one other archetype beyond that | 9.6 |
| what this list does better or worse than its archetype | 4.2 |
| the same against one other archetype | 4.0 |
| what Full strength makes of the archetype, beside the race bot | 2.5 |
| what it makes of this list beyond that | 2.5 |

So a new list stands where its archetype does until its own games say something else. Every part is as small as the games
allow (a ridge regression), and the sizes are those that make the 30,773 games of 2 January 2027 the likeliest. Games that
were left out are foretold best this way: the squared error of a deal is .2213, with one line for each archetype .2221, and
.2226 if every two lists count for themselves (standard error of both differences .0002).

The same deal played again, with the seats changed or by another version of the bot, mostly ends the same way. So a deal
counts once, however often it was played.

"All" says how a deck does if it meets every other archetype equally often, whether that has one list or two. It is not a
win rate on the ladder, where some decks are met more often, and people are no bots. The page says how far a usual number
may be off (one standard error).

## Where it is

On the branch `matchups`, which holds nothing else: `table.json`, a `README.md`, and a `vercel.json` so that Vercel builds
nothing from it. No update of the site is needed for a new table.

`table.json`:

| Field | Holds |
|---|---|
| `updated` | when it was made |
| `games` | how many games it is made from |
| `off` | by how many points a usual number is off |
| `decks` | the lists, the best one first: `id` and `name` as in the menu, `craft`, `all` |
| `win` | row against column in %, both in the order of `decks`; `null` against itself |

The page fetches it when the table is opened and keeps it on the device, so without a network the last one is there
(`ui/v2/src/app/matchups.ts`). Anything that is not a whole table is not shown. One without `id` is from before 2 January
2027 and has a line for each archetype.

The tool that makes it belongs to the training and not to this repository: `results/matchups/matchups.py` on the PC. While
nothing is trained, the last table stays.

Tests: `ui/tests/v2-matchups.spec.ts`.

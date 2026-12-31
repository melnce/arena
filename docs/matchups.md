# The matchup table

"Matchups" on the start screen of the client shows how often each archetype beats each other one. The numbers come from
the games that the bots play against each other all day while they are trained and tested on the owner's PC. Nobody has to
keep the table up to date: once an hour the PC writes a new one, if there are new games.

## Which games count

- **Whole games of strong bots on both sides:** Full strength or more, and the race bot, a small version of it that needs
  about 16 seconds a game (`nodes=500, plans=8, rounds=2, roundw=16`). Weaker bots do not count: the careless one is off
  by 11 to 12 points a matchup.
- **Two lists that are or were in the deck menu**, of the newest card set (ids like `s11-…` and `s11bot-…` in
  `tools/deck-menu.mjs`), compared card by card. Other lists of the same archetype would move a matchup by some 14 points.
- **Since the last patch** in `cards/official/patches.json`, and since the bots know card set 11 (27 December 2026).

The archetype is the name in the menu without what stands in brackets, so "Vania Abyss" and "Vania Abyss (bot)" are one.
**A new list needs nothing but its place in the menu.** Its archetype comes into the table with its first hundred deals.

## How the numbers come about

They say how often a deck wins **with Full strength on both sides.** Full strength needs five minutes for a game, so most
games are those of the race bot, and the two are put together in steps:

1. From the games of the race bot, how strong each deck is in general, and how far each matchup is from that. With few
   games a matchup leans on the general strength, as if that were 20 games more.
2. Every deck is moved as a whole by what it does better or worse at Full strength. On 31 December that was much for
   Combo Forest (+12 points) and Clue Sword (−7) and little for most.
3. Then the games of Full strength count for the matchup itself.

The same deal played again, with the seats changed or by another version of the bot, mostly ends the same way. So a deal
counts once, however often it was played.

"All" is the mean of a row: how a deck does if it meets every archetype equally often. It is not a win rate on the
ladder, where some decks are met more often, and people are no bots. The page says how far a usual number may be off (one
standard error).

## Where it is

On the branch `matchups`, which holds nothing else: `table.json`, a `README.md`, and a `vercel.json` so that Vercel builds
nothing from it. No update of the site is needed for a new table.

`table.json`:

| Field | Holds |
|---|---|
| `updated` | when it was made |
| `games` | how many games it is made from |
| `off` | by how many points a usual number is off |
| `decks` | the archetypes, the best one first: `name`, `craft`, `all` |
| `win` | row against column in %, both in the order of `decks`; `null` against itself |

The page fetches it when the table is opened and keeps it on the device, so without a network the last one is there
(`ui/v2/src/app/matchups.ts`). Anything that is not a whole table is not shown.

The tool that makes it belongs to the training and not to this repository: `results/matchups/matchups.py` on the PC. While
nothing is trained, the last table stays.

Tests: `ui/tests/v2-matchups.spec.ts`.

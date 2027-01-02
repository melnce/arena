# The guides to the decks

In the deck viewer "Guide" stands beside "Cards": what to keep, how the deck wins, what to watch out for, how to play
against it, and what is different against one other archetype. The opening hand has a button that leads there. An
archetype is the name in the menu without what stands in brackets, so "Spell Rune" and "Spell Rune (bot)" share a guide.

The numbers come from the games of the bots. The words were written by hand after reading those games: which cards are
played on which turn and evolved, what deals the last damage, on which turn the wins come. They are no copy of what some
player wrote.

## The files

In `ui/public/guides`: one with the words for each archetype, and `numbers.json` with the numbers of all. Which guides
there are goes into `decks/manifest.json` when the site is built (`tools/gen-ui-catalog.mjs`). A deck without a guide shows
its cards and nothing more.

**`vania-abyss.md`** has the words:

```
# Vania Abyss

What kind of deck it is.

## Opening hand
- [Cerberus](11154120) and [Lilith, Devilish Cutie](10851120) stay in every hand.

## Plan
- **Turn 5.** [Vania](11154110) with the evolution: …

## Watch out
## Against it
## Against Tempo Forest
```

- These four parts in this order. Then as many as there are of the last kind, each for one matchup.
- "Against it" is for whoever plays against the deck. The page also shows it in the other guide, when this deck is chosen
  there as the enemy. So it says "it" of the deck and "you" of the reader. All other parts say "you" to who plays the deck.
- A paragraph or a point is one line. `**bold**` and `[name](card id)` are all there is besides.
- "Opening hand" is about most decks, and the page says so above it when one is chosen: the counts beside it are about that
  match by then.
- The first mention of a card in each part leads to its text, and only that one. In the plural and by a short name too:
  `[Lieutenant](10913110)`. The card has to be in a list of the archetype or be brought by one of its cards. In the last kind
  of part it may also be one of the other deck.

**`numbers.json`** is not written by hand. An archetype is its place in the row `decks`, everywhere:

| Field | Holds |
|---|---|
| `hands` | By the id of a list and by card: `[first, second, against]`. In how many of 100 opening hands the bot keeps the card, going first and going second, the mean over all archetypes. `against` has the same two numbers for single archetypes. |
| `pairs` | By the id of a list: `[together, apart]`, two cards each. Of the first ones the weaker card is kept clearly more often beside the other one, of the second ones clearly less often, because both do the same. |
| `clocks` | `clocks[a][b - a]` is `[ends, wins]` for archetype a against b. `ends`: how many of 100 games end on turn 6 or earlier, on turn 7, 8, 9, 10, and on turn 11 or later. `wins`: how many of 100 such games a wins. Each pair is there once. In the place of a against itself stands a against all others. |
| `leader` | `[usual, against]`: how many of 100 attacks go at the enemy leader while there is a follower to attack too. |
| `evolved` | By card `[usual, against]`: in how many of 100 games it gets an evolution point. |
| `damage` | By card `[usual, against]`: what it deals to the enemy leader in a game. |

`against` names only the archetypes that make a clear difference: "65, usually 80" is on the page where there is such an
entry. "Trade" and "Go for the leader" also come from there. "Be quick" and "Take your time" are said where the
short games and the long ones are 10 % apart (`Pace` in `ui/v2/src/view/Guide.tsx`).

"Keep" starts at 80 of 100 hands and "Send back" at 20 (`openingHand` in `ui/v2/src/model/guide.ts`). All in between stands
under "Depends on the other three". A count is no advice for a single hand: the bot looks at all four cards together. "Practise
these hands" leads to the mulligan trainer, which does the same hand by hand (`docs/ui-v2.md`).

A list without numbers of its own takes the opening hand of the list that is most like it, if they share three cards of
four.

## Where the numbers come from

**What the bot keeps.** Full strength chooses its opening hand by playing its eight best swaps on, in the same deals
(`mulldeals` in `docs/engine-api.md`). For the guides it did so with 99,000 random hands, every list against every
archetype. Over all these hands a regression says what each card adds if it is kept: by list and turn order, by enemy, for a
second copy, and for each pair of cards. From there a curve leads to the count: it was laid through 710 cards in hands of
all lists that the regression did not know, in which the bot chose with all the deals it has in a match. The counts are
given to the nearest 5, and never as 0 or 100.

What the regression says of one enemy is too much: on 5,300 cards in new hands 0.74 (0.03) of it was there again. So the
worth moves by three quarters of it, and the enemy gets a count of its own where that is 15 or more away from the usual one.
Then it is right, for large differences too: cards with 80 on the page where 46 is usual were kept in 76 of 100 hands, cards
with 25 where 59 is usual in 27.

**It is what the bot does, and nothing else.** Until the end of 2026 the numbers were a mean worth in % win chance, moved
towards the results of the recorded games: how much more often a deck won when it saw a card by turn 4. The review knows
nothing of that, so the two could disagree, and they did: the guide sent a card back that the review wanted to keep. On hands
that neither had seen, the bot's own judgement alone tells better what it keeps, for each of six decks. What the results say
of a card still stands in the words where it says something: "With her early the deck wins 14 games in 100 more."

**What it is worth to follow it.** On 429 new hands of Vania Abyss, played on in deals of their own, keeping every card that
stands at 50 or more costs 0.5 % win chance against what the bot does with the hand. The numbers until the end of 2026 cost
0.9 %. With the pairs it is 0.1 %, give or take 0.2, but nobody adds that up in the time for a mulligan. It takes practice.

**The pairs** come from the same regression. A pair counts for every list that has both cards. Only those are shown that are
worth 1.2 % win chance or more and two standard errors, and that change what happens to the weaker card. The 300 pairs or so
that one half of the hands shows were there in the other half, too, if smaller: 1.2 % on average, 1.7 % where they were
found.

**Strong players are the check.** Over 1,000 cards were read from opening hands in recordings of the ladder and of a
professional league. Of the cards that the bot keeps in 80 of 100 hands or more they kept 79 %, of those that it keeps in 20
or less 13 %. Where they clearly do something else with a card (Combo Forest, Fennie Dragon, Elana Haven, Aggro
Dragon), the guide says so and gives the count.

**Everything else** is counted in some 18,000 recorded games between strong bots, the same that make the matchup table
(`docs/matchups.md`). A matchup with few games leans on what is usual for its deck. In `clocks` it leans on the curves of
both decks over the turns. The matchup table goes on when these numbers are made, so the page moves the curve of a matchup
until its mean is the number of the table (`movedTo` in `ui/v2/src/model/guide.ts`): that of this list, against all lists of
the other archetype (`winRate` in `ui/v2/src/model/matchups.ts`).

The tools belong to the training and not to this repository: `claude/probe-code/guide-hands.txt` (the hands) and
`claude/probe-code/guide-numbers.txt` (from there to the files) in the project of the arena.

## When something changes

- **A list changes a little:** nothing has to be done. A card that is new has no number until the next time they are made.
  If a guide names a card that no list has any more, `ui/tests/v2-guide.spec.ts` says so.
- **A new archetype:** it has no guide until somebody writes one. All other guides go on without it.
- **A new card set or a big patch:** the hands and the games again, then the words. The parts that name turns, damage and
  cards to keep are the ones that go wrong first.

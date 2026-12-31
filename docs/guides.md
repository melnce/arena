# The guides to the decks

In the deck viewer "Guide" stands beside "Cards": what to keep, how the deck wins, what to watch out for, how to play
against it, and what is different against one other archetype. The opening hand has a button that leads there. An
archetype is the name in the menu without what stands in brackets, so "Vania Abyss" and "Vania Abyss (bot)" share a guide.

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
- The first mention of a card in each part leads to its text, and only that one. In the plural and by a short name too:
  `[Lieutenant](10913110)`. The card has to be in a list of the archetype or be brought by one of its cards. In the last kind
  of part it may also be one of the other deck.

**`numbers.json`** is not written by hand. An archetype is its place in the row `decks`, everywhere:

| Field | Holds |
|---|---|
| `hands` | By the id of a list and by card: `[first, second, more]`. What it is worth to keep the card in the opening hand and not to send it back, in % win chance, for going first and for going second, and how much more that is against single archetypes. |
| `clocks` | `clocks[a][b - a]` is `[ends, wins]` for archetype a against b. `ends`: how many of 100 games end on turn 6 or earlier, on turn 7, 8, 9, 10, and on turn 11 or later. `wins`: how many of 100 such games a wins. Each pair is there once. In the place of a against itself stands a against all others. |
| `leader` | `[usual, against]`: how many of 100 attacks go at the enemy leader while there is a follower to attack too. |
| `evolved` | By card `[usual, against]`: in how many of 100 games it gets an evolution point. |
| `damage` | By card `[usual, against]`: what it deals to the enemy leader in a game. |

`more` and `against` name only the archetypes that make a clear difference: "+4, usually 0" is on the page where there is
such an entry. "Trade" and "Go for the leader" also come from there. "Be quick" and "Take your time" are said where the
short games and the long ones are 10 % apart (`Pace` in `ui/v2/src/view/Guide.tsx`).

"Keep" starts at +2 and "Send back" at -2 (`openingHand` in `ui/v2/src/model/guide.ts`). There the bot's best choice keeps
or sends back the card in about three of four hands:

| Number on the page | -5 | -4 | -3 | -2 | -1 | 0 | +1 | +2 | +3 | +4 | +5 |
|---|---|---|---|---|---|---|---|---|---|---|---|
| Kept in so many of 100 hands | 7 | 11 | 17 | 26 | 35 | 49 | 60 | 71 | 79 | 85 | 92 |

All in between stands under "Depends on your hand". **The numbers are means over all hands, and a single hand is easily 4 %
away from them:** what a card is worth depends on the three beside it. The review plays on the four cards that were there, so
where the two do not agree, the review is right.

A list without numbers of its own takes the opening hand of the list that is most like it, if they share three cards of
four.

## Where the numbers come from

**What a card is worth.** Full strength chooses its opening hand by playing its eight best swaps on, in the same deals
(`mulldeals` in `docs/engine-api.md`). For the guides it did so with random hands of every list against every archetype.
Over all these hands a regression says what each card adds if it is kept: by list and turn order, by enemy, for a second
copy, and for cards that go together. The number is the mean over the hands that hold the card, with the rest of the hand
chosen right both times. An enemy is named only where it changes the number by 1 % or more, and by two standard errors of the
regression. Tried on hands that the numbers did not come from, 86 of 100 such changes had the right sign.

The bot's own judgement of a hand can be wrong, so results have a word too: how much more often a deck won when it saw the
card by turn 4, in the recorded games. The number moves towards that, the further the more games there are.

**Strong players are the check.** Over 1,000 cards were read from opening hands in recordings of the ladder and of a
professional league. Of the cards that stand at +2.5 or more here they kept 78 %, of those at -1.5 or less 14 %. Where
they clearly do something else with a card (Combo Forest, Fennie Dragon, Elana Haven, Aggro Dragon), the guide says so and
gives the count. The number stays what the bots' games say.

**Everything else** is counted in some 18,000 recorded games between strong bots, the same that make the matchup table
(`docs/matchups.md`). A matchup with few games leans on what is usual for its deck. In `clocks` it leans on the curves of
both decks over the turns. The matchup table goes on when these numbers are made, so the page moves the curve of a matchup
until its mean is the number of the table (`movedTo` in `ui/v2/src/model/guide.ts`).

The tools belong to the training and not to this repository: `claude/probe-code/guide-hands.txt` (the hands) and
`claude/probe-code/guide-numbers.txt` (from there to the files) in the project of the arena.

## When something changes

- **A list changes a little:** nothing has to be done. A card that is new has no number until the next time they are made.
  If a guide names a card that no list has any more, `ui/tests/v2-guide.spec.ts` says so.
- **A new archetype:** it has no guide until somebody writes one. All other guides go on without it.
- **A new card set or a big patch:** the hands and the games again, then the words. The parts that name turns, damage and
  cards to keep are the ones that go wrong first.

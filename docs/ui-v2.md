# The client (`ui/v2`)

The browser client at `/` since 25 December 2026. The one before it stays at `/old/` as a fallback: same
engine, same bots, same settings and game record. Both are entries of one Vite build (`ui/index.html`,
`ui/old/index.html`), and `ui/v2` takes nothing from the old client's view. Links to `/v2/`, the first
address of this client, lead to `/` (`vercel.json`).

"Add to home screen" works on both (`ui/public/manifest.webmanifest`, `ui/public/old.webmanifest`).

The screen stays on for as long as the arena is in front (`lib/screen-on.ts`); otherwise a tablet goes dark while
the bot thinks or a review runs. A browser may refuse, for example when the battery is low. Then the next touch
asks again.

**An open page outlives an update of the site.** Every build gives its scripts and the engine new names, and an update
takes the old ones off the site. So a page has all it needs once it has started: the code of the bot workers is part
of it, and they run on the engine it has loaded (`ui/src/engine.ts`, `newWorker` in `ui/src/bot-client.ts`). Nothing
may be fetched from `assets/` later on.

**Between two matches it becomes the new version** (`app/update.ts`), so nobody has to close and open it for that:

- On the start screen it looks for another version when it gets there, when somebody or the network comes back, and
  every ten minutes. If there is one the page opens itself anew and says so. It does not while something is open or
  typed, when it is touched meanwhile, or with an imported deck, which only this page has.
- Most matches are rematches and never come by the start screen. The result of a match looks out in the same way. If
  there is a new version, "Rematch" goes there first and the match begins in it, the way a link opens one. Whoever has
  no network, or presses again, plays on in the old one. "Same seed again" always does.
- The page goes only when the match and its review are in the record (`matchesStored` in `ui/src/captures.ts`). If the
  new version does not come, it is not tried a second time. A review that was not finished goes on in the new version.

## Why it was written from scratch

The old client cannot be restyled without breaking it: its two main files read 76 element ids across
modules, and 62 of its 560 selectors are defined in two or more stylesheets, held together by 98
`!important`. This one is built so that the look can change without touching the logic.

## Layers

Each layer knows only the ones above it in this list.

| Folder (`ui/v2/src`) | Holds | Rule |
|---|---|---|
| `lib/` | a small store, safe `localStorage`, memo, `take.ts` (a stretch of animation that can be ended at any moment), `screen-on.ts` | no game words |
| `model/` | `snapshot.ts` reads the engine once per action, `table.ts` turns that into what is on the table, `actions.ts` indexes the legal actions by the thing you touch, `moves.ts`, `scene.ts` and `log.ts` say what a move was, `review.ts`, `history.ts`, `turns.ts` and `gist.ts` what there is to say of matches that are over, `deck.ts` what a list of cards adds up to, `matchups.ts` how the matchup table is read, `guide.ts` how a guide is, `opening.ts`, `ways.ts`, `deal.ts` and `habits.ts` what there is to say of opening hands, `practice.ts` of your costly turns when they are played again | pure functions, no page access |
| `app/` | `match.ts` (session, history, bot loop, watching), `playback.ts` (what the table shows of it, and when), `replay.ts` (the ways into a match that is over, and back), settings, decks, positions, review, `backlog.ts` (every match is reviewed by itself), `opening-hand.ts` (an opening hand in the workers of a review), `trainer.ts` (the mulligan trainer), `turn-trainer.ts` and `turn-judge.ts` (the turn trainer), the PC bot server, `matchups.ts` and `guides.ts` (where the matchup table and the guides come from), `update.ts` (how the page becomes a new version) | no drawing |
| `view/` | Preact components, one per part of the table, and `stage.tsx`, which moves them | gets a view model, shows it, puts state on `data-*` attributes |
| `input/` | `pointer.ts`: one recogniser for mouse and touch; `hotkeys.ts` | turns gestures into `match.act`, `match.aim` or reading |
| `styles/` | one file per component, sizes and colours in `tokens.css`, small and upright screens in `responsive.css` | styles only `class` and `data-*` |

Shared with the old client: `ui/src` modules that draw nothing of it (session, legal, info, catalog,
tooltip texts, bot workers, captures, review, sound). `ui/tests/v2-structure.spec.ts` holds the list and
the rules in this section; it fails when one is broken.

## How the table works

- Everything you can touch has a name in `data-ref`: `hand:a:3`, `field:b:1`, `leader:a`, `evolve:a`,
  `super:a`, `crest:a:0` (`model/refs.ts`). `actions.ts` maps those names to the engine's legal actions,
  so nothing in the view decides what is legal.
- A choice is never interpreted. Option `i` of the open choice is named by the engine itself
  (`engineActionToNeutral({t: "Choose", i})`) and offered only if it is in `legal()`. An option that sits
  on the table is marked there; anything else is listed in a dialog.
- Sizes hang on `--u`, one hundred-and-sixtieth of the window's width or one ninetieth of its height,
  whichever is smaller. Change `--piece-h`, `--card-h` and `--dial` to change proportions.
- The floor takes its colours from the two decks' crafts (`data-craft`), its middle line from `--split`.
- **Watch two bots** plays each side at the strength chosen for it, the same way as Play the bot: one action at a time, on the workers.

## How a move is shown

The match never waits for the screen. `match.state` is where the match is; `playback.shown` is what the table
shows of it, and everything on screen reads that. A bot may have ended its turn while its second move is still
being shown.

1. `Match` announces each change together with the moves that led there (`via`), or without any when it jumps:
   a new match, a step back, a loaded position.
2. `Playback` lines the bot's moves up and shows one at a time. Your own moves are cut short by your next press.
   Anything without a move behind it (Undo, another tab) ends what is being shown and jumps.
3. `readMove` and `readScene` turn the engine's action and events into cards: who acts, who is hit and when, who
   dies. The events name places, and a field closes up as soon as a card leaves it, so `scene.ts` follows who
   stands where. Going back to the hand and an amulet that runs out have no event of their own.
4. `Stage` makes the move on the table as it was, lets the table change, and then moves everything from where it
   was to where it is now. The table itself is always the real one: an animation only bends it for a moment, and
   a `Take` undoes whatever is left of it when it ends, however it ends.

A Strike, or a crest with "whenever an allied Snowman follower attacks", changes numbers before the attack lands. As in
the game the attacker draws back, its number changes while light streams up through it (it sinks if something is
taken away), and then it hits. Without that a follower that dies in the fight would never be seen with what it was
given. The numbers are the engine's: its `combat` event holds what both sides fight with, `scene.given` is what has
come to them since the attack began, and `Step.blow` is the table with it.

Moves of others are told: the card is held up in the left column (over the dial on an upright screen), an arrow
goes to the target, red for an attack and blue for an effect. Your own moves are only done. "Animations" in the
settings: slow, normal, fast, or off; off is where a device that asks for less motion starts. When the bot has
finished its turn before you have seen all of it, the dial says "Skip". For 0.4 s after that End turn takes no
press, so a late one does not end your turn.

**A card that finds the hand full** is held up over the right end of that hand and then breaks, as in the game, only for
long enough to be read (`view/burning.tsx`). Nothing waits for it but the bot's next move, and Skip does not take it
away. The log names it as well, and so does the battle log, the only record on a phone held sideways. A hidden hand
gives nothing away: there it is a card back, "A card" in the log and a number in the battle log. Which card it was is
in the engine's `burn` event; no position tells.

`readMove` is also what the log and the review are written from, so all three name the same cards.

## The log

Every move of the match, one strip each, in the left column. A burned card has one of its own, below the move or the
turn that burned it. The log stays at the latest move until it is scrolled back, by wheel or finger; then it keeps its
place and an arrow button leads to the latest move. What the bot picks, fuses or burns in its hand is told without
names. A card named in a list (here, in the review, in the battle log) has `data-read`; inside `data-reads-aside` its
text opens beside the name.

## What a card shows

**What protects, hides or holds a follower** is a shape around it (`view/states.tsx`, `styles/states.css`),
one per state and all drawn in the units of the piece: shield (Ward), bubble (Barrier), cloak (Ambush),
halo (Aura), horns (Intimidate), riveted plate ("Can't be destroyed by abilities"), chains (can't attack).
"Can't take more than N damage at a time" is a small shield with `≤N` on the defense, of a follower or a
leader.

**What it does** is a mark at its foot (`view/abilities.tsx`, `styles/abilities.css`), as in the game. Several
take turns in one place, a second each; without motion they stand side by side. The pictures are in
`ui/public/images`: four are the old client's, the three `.svg` ones follow their style.

| Mark | Shown for |
|---|---|
| Scythe, swirl, skull | Bane, Drain, Last Words (also when another card gave it) |
| Flag | an ability that waits on the field: "when", the start or end of a turn, Strike, Follower Strike, Clash. "Activates in hand" and "Activates in deck" do not count. |
| Star | Engage |
| Stone | Earth Sigil. The count beside it is brown. |
| Crossed swords, ×N | N attacks per turn |

N and the damage limit come from the engine (`attacks_per_turn` and `damage_cap` in `wasm/src/ser.rs`, sent
only for a card that has them).

## The cards of a deck

One view for every deck (`view/DeckViewer.tsx`, `model/deck.ts`): each card once, the cheapest first, with its number of
copies, and beside them what the card does that is pointed at, tapped or held. Three ways lead to it:

- **"Cards"** beside the name of a deck on the start screen.
- **The stack** at the end of each deck while one is being chosen. "Choose" takes the deck that is looked at.
- **The deck count** in the corner of each player, in a match and in a replay. It has the list the match is played with
  (`cfg.deckA`, `cfg.deckB`), whatever the menu holds under that name by now, and says nothing of what has been drawn. The
  corners stay in reach of the opening hand.

**Related cards** are those on the official page of a card: what it adds, summons or names. `tools/gen-ui-catalog.mjs`
takes them over (`related`). A tap leads to one of them, further on to its own, and back.

A text read here or in a list has no "Rally: 7 / 20" below it: only the table knows how far a match has come.

**"Guide"** (`view/Guide.tsx`, `docs/guides.md`) stands beside "Cards" where there is one: how often the bot keeps each card
of an opening hand, who wins the short games and who the long ones, the plan, and how the deck is beaten. "Going first
against Tempo Forest" in the head says which match it is about. From a corner of the table that is the match on it, from
the start screen the one that waits there. The next deck opens with the view that was chosen last.

## The opening hands

Both sides choose at the same time, although the engine takes the two swaps one after the other. Full strength and Max
play their best swaps on before they choose (`mulldeals` in `docs/engine-api.md`), and that takes some seconds:

- **You go first:** the bot begins with the match, on a copy in which you keep all four (`thinkSwapAhead` in
  `bot-client.ts`). It does not see what you send back, so its swap is the one it would find afterwards
  (`engine/tests/h0_mull_deals.rs`). It is played after yours.
- **The bot goes first:** your dialog is there from the start. If you are quicker, your swap waits for the bot's
  (`handChosen` in `app/match.ts`).

"Guide" below the four cards opens the guide to that deck, for this turn order and against the deck on the other side. The
cards that were marked stay marked.

What the bot thinks of your hand is not said in a match. The review says it afterwards.

## The mulligan trainer

"Practise mulligans" on the start screen (`view/Trainer.tsx`, `app/trainer.ts`) deals one opening hand after the other, for
the deck, the enemy and the turn order that are chosen there. "Practise these hands" in a guide does it for the match that
the guide is about. Both can be changed in the head of the trainer; "any deck" is another archetype each time, "either" a
coin flip. You choose, and then **all ways to choose** stand beside the hand, the best one on top, with what the others cost
in win chance. Below each card stands what it is worth to keep it, or to send it back. 1 to 4 mark a card, Enter goes on.

**How a hand is solved** (`model/ways.ts`). There are 16 ways to choose, and fewer with two copies of a card. Every way is
played on in the same deals, just as the review does it with yours and the bot's (`app/opening-hand.ts`), so the luck is the
same for all of them. All get 64 deals. Whatever may still be the best then gets twice as many, and twice as many again, up
to 1,024. The way that was chosen gets 512 at least. What a card is worth is the best way that keeps it against the best
one that does not, and these get 256. Of two copies, the second is the one that you send back first.

Eleven hands were played on 768 times for each way, one half for the solver and the other one as the truth: the way that it
found to be the best lay 0.1 to 0.2 % below the one that was. "As good as the best choice" is said up to 0.5 %, or up to the
standard error if that is larger, but never beyond 1 %. From 2 % on it is a mistake, as in the review, and from 5 % on a big
one. After 20 seconds a hand stops where it is, so a slow device has a larger "±" on top of the list.

**The next hand is solved while you look at this one** (`Trainer.work`), by the workers of the reviews. The reviews wait
until you leave the trainer (`Backlog.next`).

**"Look up a hand"** takes any four cards of the deck and solves them at once, for the enemy and the turn order of the hand
on the screen. The engine deals from a seed, so a seed is looked for that deals these four (`model/deal.ts` deals like the
engine). That takes about 1,000 tries for cards with three copies and 90,000 for four of which there is one each, and
100,000 tries take a quarter of a second.

**Your habits** (`model/habits.ts`) stand beside the hand while you choose, from the eighth hand with a deck on: the cards
that you keep too often or too rarely, and what each of them costs you per hand. What was as good as the best choice counts
as right. The last 2,000 hands are remembered on the
device (`arena2.mulligans`). They are no matches: nothing of this goes into the game record.

## The matchups

"Matchups" on the start screen (`view/Matchups.tsx`): every deck of the menu against every other, the best one on top. The
numbers are the wins of the deck on the left in %, greener or redder the further they are from even. The names stay in
sight, whichever way the table is moved. The two decks chosen on the start screen are marked, and so is the matchup
between them. A tap on a deck, in its row or on top, shows it alone against all the others: what it is good against, even
with (less than 5 points from 50) and bad against, the best and the worst first.

The numbers come from the games of the bots' training, and the page fetches the newest table when it is opened:
`docs/matchups.md`.

## The review

"Review my turns" compares every decision of yours with the bot's: the opening hand first, then the turns.
"Open" puts one of them on the table to be played again, against the bot of the settings (`Match.playAgain`): it is
"Take over" from there, in a match that is just over as in one from the match history. Redo shows how it went in the
match. The match waits behind it (`Match.backToMatch`), so "Back to review" returns to the same list, from the menu
at any time or from the result if this line is played to the end. When your opening hand is played again, the bot
swaps what it swapped in the match. "Watch" stands at each of the two lines and has it played on the table ("One turn,
watched" below), yours also where the bot has the same. A line without a move has nothing to show, and no button.

Each turn is told move by move with the strips of the log, yours beside the bot's. A gold bar marks what only
one of the two lines has at that place (`compareLines`).

**What a turn cost, however luck fell** (`ui/src/review-driver.ts`, for both clients):

- A turn is one decision until luck speaks in it: a card is drawn, a random follower is hit. A step is luck when
  it ends differently with another seed. What follows is decided knowing how it went, so it is a decision of its
  own, against what the bot would do from there. In the list a die marks the step, what comes after it is faded,
  and the later decision has a row of its own ("Turn 7 after Mysterian Missile") if there was something in it.
- Both lines are played on from where they part to the end of the match, in the same new deals (64 to 2,048 of
  them). Each deal has its own luck, also for what the lines themselves draw and hit. So the luck of the match
  itself counts for nobody, and the same play costs nothing even if it hit something else.
- The judge is the served bot with `planadapt=2` (`judgeSpec` in `ui/src/review-spec.ts`): after luck the better of
  the line's own rest and what the quick bot would do is played. Without it a line that shoots first and then
  decides is played on as a fixed list: of eleven decisions with luck, four came out 11 to 19 % off.
- If the line that looks worse has luck in it, a bot that thinks has the last word (`thinkingJudgeSpec`, since 31
  December 2026). The quick finish makes such a line look up to 25 % worse than it is: "better than the bot, +23 %"
  was even in a turn that the bot began with two random followers. The other one thinks again after every drawn card
  and random hit, some seconds each time, and plays 16 games to the end after the turn, because nearly all of the
  noise comes from there. It is asked in about two of three matches, for 8 to 128 deals of its own, and does not
  begin with more after a minute.
- The cost puts together what the networks say after four half-turns and who won in the end, each for as much as
  it is sure (`lead` in `ui/src/review-values.ts`), as the bot does when it chooses between two lines. Under 2 %, or
  under two standard errors, it is "even", and what is left is said with one standard error less (`careful`): the
  deals go on until the cost is clear, which comes sooner when they happen to make it look large. In 643 decisions
  judged again with fresh deals, 4.0, 7.1 and 24.1 % had been shown for 2.5, 4.8 and 20.6. Checked on 26 December
  2026 with 47 decisions: the estimate from 64, 128 and 256 deals differs from the results of the others by 0.8, 0.9
  and 1.1 of its own error.

Until then the ends of both turns were compared as they had come out. In ten matches luck had a part in 37 of 89
turns, and those held 393 of the 539 percent that were counted against the player.

**Reviews from before 31 December 2026 say what the present judge found.** They had been made by the quick one alone,
and what they said was too large. Their 85 decisions with luck in the line that looked worse have been judged again by
the bot that thinks, the others are said with one standard error less. `ui/public/rejudged.json` has the new numbers, by
match and by where the decision begins, each beside the cost it takes the place of, and `History.load` puts them in
(`judgedAgain` in `model/rejudged.ts`). What was sent up to the branch `captures` stays as it was.

**A missed lethal is marked whatever it cost** (since 30 December 2026). Whoever wins two turns later has lost nothing by
it, and the cost says "even". But the match could have been over, and nobody knows what the other side still holds.

- It is one when the bot's line wins before the bot of the match is to move, the end of the turn included, and yours did
  not (`missesLethal`). The win has to be certain: it is played with 32 other kinds of luck as well. A line that needed a
  good draw is none.
- The row has a red mark beside its cost, also when it is the second or third decision of a turn, the heading and the
  line under the result begin with it, and the turn is marked in the match history, on the line of a replay and in
  "Costly turns".
- No search of its own is made for it. In 101 stored reviews the bot's line won at once in 48 decisions. A solver with
  100,000 nodes, which tries every move, found 45 of these wins and no other one.
- Reviews from before do not say it. Their lines can still tell, so it is looked up when such a match is opened, and for
  all of them, one by one, when the match history is (`History.amend`). The record of the device keeps what is found.

The opening hand is valued by `app/opening-hand.ts`: up to 600 deals, each played on to your eighth turn with
your swap and with the bot's, and valued by the networks at your turns 5 and 8. The bot does the same before it swaps
(`mulldeals` in `docs/engine-api.md`), in other deals. What the networks say of the hand alone is no measure of the
cost. Checked on 25 December 2026, then still with the fourth turn, with 48 swaps of 16 opening hands, 120 games each
to the end: the value there agrees with the results (chi-square 40 for 48 swaps), the word on the hand alone does not
(344, about seven times too large).

What the review found goes into the game record beside its match (`Review.record`, `storeReview` in
`ui/src/captures.ts`; `docs/captures.md`), so that whoever improves the bot sees the turns that beat it.

**Every match is reviewed by itself** when it is over, or when the table was left before that (`app/backlog.ts`; "Review
every match when it is over" in the settings). Nobody has to wait for it: under the result a line says how far it has
come and what it has found, and the review can be opened and closed as ever. Many matches are followed by the next one
within seconds, so it goes on beside that one:

- **The bot of the match goes first.** While it is its turn no job of a review is begun (`giveReview` and `Room` in
  `ui/src`). They take some 15 ms each, so its workers are free at once, and nothing is lost by waiting. Only a deal
  of the judge that thinks takes seconds, and the bot may have to begin its turn beside one of them in each worker.
  While you play the review takes half of the cores, and as many workers; each needs about 100 MB. With nobody at the
  table it takes as many as the bot.
- **It never holds up the page.** The review has workers of its own, which neither a new match nor a bot that is
  interrupted takes away. The opening hand is their work too, and what follows the bot's plan on the page's own thread
  does without the networks (`planFollower`). If there are no workers, a review thinks on this thread only while it is
  open on the screen.
- **A match that was lost is played out by bots first** ("How often the bot wins a deal" below). Whoever has just lost
  wants to know that before anything else.
- **There is one review at a time** (`nextReview` in `model/backlog.ts`): first what somebody has opened, then the
  match on the table once it is over, then what has been begun, then the latest. Whatever is interrupted goes on later
  with what had been found by then. There is none while somebody is in one of the trainers.
- **Undo after the end does not stop it.** A retry of the match ("The match history" below) gets a review as well, which
  takes over what has been found in the turns before the two part (`ofBoth` in `model/retry.ts`).
- **What is not finished when the page is closed goes on the next time.** The matches that wait are in `localStorage`
  (`arena2.toReview`). One that was begun three times without anybody closing the page is given up: it may be what
  brings the page down.
- Matches of other devices, and older ones, are only reviewed when somebody asks for it in "Costly turns".

## How often the bot wins a deal

**"Same seed again" deals the same cards in the same order.** Since 2 January 2027 the seed of a new match shuffles both decks
once (`inOrder` in `model/deal.ts`; `docs/engine-api.md`, "A seed that keeps the order of the decks"). Before that two
matches with one seed parted at the first roll that only one of them made: in 65 pairs of matches the player had drawn six
or seven cards by then, and from there on it was another match. So it still is with a seed that somebody types, such as 7.

A deal can be lost in the cards, then, or by how it was played, and whoever has lost one wonders whether to play it again.
The result says how often the bot would win it with your cards, and so does the match history, beside every match of this
deal that was lost ("winnable 60 %", green from 50 % on).

- **Bots play the deal out** (`app/odds.ts`): the same cards, 24 matches to the end. A small bot plays both sides
  (`DEAL_SPEC` in `ui/src/review-spec.ts`). It has the networks of Full strength and needs one or two seconds for a match
  on one core, Full strength four minutes. With your cards it sends back of the opening hand what it would. The other
  side sends back what it did in the match, as it does whenever this deal is played.
- **What it wins is not quite what is said** (`chanceOf` in `model/odds.ts`). Checked on 126 deals with decks in a fixed
  order that Full strength had played on both sides, 212 games: where the small bot wins under 10 % of its tries, Full
  strength wins 9 %, then 37 (up to 30 %), 36 (up to 50), 65 (up to 70), 77 (up to 90) and 89 %. Of two games on one
  deal the second is won less often when the first was lost, so a little is taken off: what is said goes from 10 to 90 %,
  in steps of 10. For a single deal it can be 20 points off.
- **It needs decks that keep their order.** With seeds of the old kind Full strength played 70 lost deals 240 times and won
  46 % of the games, hardly fewer where the small bot had won next to nothing: those were other matches after a few draws.
- **It comes before the review** (`Backlog.take`), in the same workers and by the same rules: the bot of the next match
  goes first, and so does a review that somebody opens. The bots play one turn a message (`playMatches` in
  `ui/src/bot-client.ts`), so they are out of the way at once, and go on later from where they were.
- **It is kept with the match** (`odds` in `docs/captures.md`): what the small bot has won, not what is said, so another
  curve needs no new matches. Lost once more, a deal is known.
- Nobody asks after a match with a seed of the old kind, a ranked one or a retry, nor without "Review every match when it
  is over".

## The match history

"Match history" on the start screen lists every match against the bot in the game record of the device, the latest
first, with a score for the decks you choose. With the upload key it also brings the matches of your other devices
(`docs/captures.md`). A tap puts a match on the table, from the opening hands on. "Watch replay" in the result does
that with the match just over.

The list, the decks to choose from and the score are those of the latest balance patch. The choice beside the heading
has the earlier ones and all of them together. A new patch in `cards/official/patches.json` is all it takes to begin
again (`docs/patches.md`, "Procedure for the next patch"); a check sees to it that none is left out.

- **Ranked matches** that were read from recordings of the game are in the same list (`source: "ranked"`, "Ranked matches"
  in `docs/captures.md`). They say so under their result and have a score of their own, and "Ranked" leaves only them.
  When one is looked through the other side is the opponent, not the bot (`SessionConfig.ranked`), and where somebody gave
  up (`conceded`) the dial says who. Everything else is as in a match against the bot, which plays on when you take over.
- **A match stays as it ended**, also when it is taken back with Undo and played on. What comes then is a retry (`placeOf`
  in `ui/src/captures.ts`, "Retries" in `docs/captures.md`). Once it has come to another turn of yours, or is won, it has a
  line of its own, with "retry" under its result and the turns that are new in it. It is in no score, and only its new
  turns are in "Costly turns" and in the turn trainer. The result says from which turn on it is a retry, and whether it
  was too short to be kept.
- **A replay is a session** (mode `replay`, `replaySession` in `ui/src/session.ts`). Each step is played once when
  the match is opened and then waits on Redo, so the way through it is Undo and Redo, however long it was. Its log
  is read in small bits right after that (`readAhead` in `model/log.ts`), so that the first leap is as quick as the
  next ones. Nobody can act in it, and nothing of it is recorded.
- **It is played by the rules of its time.** `History.open` tries today's and `as_recorded` and takes those under
  which the match ends as it did. If neither does, it is shown as far as it goes, and says so.
- **The line between the fields is the match** (`view/Replay.tsx`, `model/turns.ts`): a piece for each turn, the
  bot's numbers above it and yours below. A tap goes to a turn, a finger drawn along it takes the match with it,
  move by move. The dial plays it back, a move once the one before has been seen.
- **Take over** (`Match.takeOver`) plays on from there against the bot of the settings, on a copy that is not
  recorded (`unrecorded`). The match waits behind it. Until you play otherwise, Redo shows how it went on.
- **"Review my turns" works on any match.** `Review` takes a match as it was played (`Played`), not the table. A
  whole review from the record is there at once, whichever bot made it, and half a one if today's bot made it. The
  turns that cost most are marked on the line and in the list. "Open" goes to the turn and takes over at once. From a
  replay the review opens at the turn that is on the table.
- **Names.** A match knows the cards of its decks. `tools/gen-ui-catalog.mjs` writes what every list in
  `oracle/decks` is called into `decks/lists.json`, also those that have left the menu. Since 28 December 2026 the
  record holds the lists' ids too, for one that is changed or removed.
- **The address** names the match that is on the table (`?match=<game_id>-<session_id>`), so a reload comes back to
  it. A link may add `&at=<steps>` for one position. Once the table is left the address names no match any more.

**"Costly turns"**, the other tab, has your turns that cost you 2 % or more, the most expensive first, out of all the
matches that are looked for (`view/Costly.tsx`). "Watch" and "Open" do what they do in the review. A missed lethal is in it
too, at the end if it cost nothing; "Missed lethal" above the list leaves only those.

- **In short:** each line says what only one of the two did (`gistOf` in `model/gist.ts`): cards that were played,
  evolved, fused or engaged, the extra play point, and how many attacks if the numbers differ. If none of this is
  different, the order or the targets are, and it says so.
- **It is written from the words of the record alone** (`costlyRows`, and `lineInWords`, which reads what `moveText` has
  written). No position is played for it, so it is there at once, however many matches there are. The opening hands are
  left out.
- **Only what has been reviewed is in it.** New matches come by themselves ("Every match is reviewed by itself" above).
  "Review them" has the others reviewed that have no review, or only a part of one: the latest first, and also after
  the list has been closed. What has been found stays when it is stopped.
- **"Practise these turns"** below the list deals one of them to be played again ("The turn trainer" below).

## One turn, watched

"Watch" puts one of your turns on the table and has it played move by move, as the bot would have played it or as you
did (`Match.showLine`).

- **It is a replay of its own**, of the match up to there and then of that line. Nobody can act in it, and nothing of it
  is recorded. The match itself waits behind it (`Match.real`), also while you play on from it in your own way with
  "Take over", and the way back leads to where you came from: the review, the list or the match (`Behind`).
- **It goes by itself** after a look at the table, each move once the one before has been seen, and stops when you read a
  card. The dial pauses it, and has it played once more when it is over.
- **Its moves stand beside it** in the strips of the review (`Script` in `view/Line.tsx`), also those to come. The one on
  the table is framed. "You" and "The bot" above them lead from one line to the other, from the same position.
- **The line between the fields is the turn**, with a piece for each move and a sign for what it is. A tap shows that
  move. The steps that pick its targets belong to a move, and so does new luck right before it (`movesOf` in
  `model/turns.ts`).
- Neither line has the end of the turn in it. What comes after luck is played as well, and faded as in the review.
- A link to a match with `&at=<steps>&watch` has the bot play the costly turn that begins there.

## The turn trainer

"Practise turns" on the start screen (`view/TurnTrainer.tsx`, `app/turn-trainer.ts`) deals one of your costly turns after
the other, as it was in the match. You play it again and end it, and then three ways to play it stand side by side: yours
this time, the bot's, and yours in the match, both of yours with what they cost. "Watch" has any of them played on the
table. Which turns are dealt is chosen as above the list of the costly turns, and it is the same choice: "Practise these
turns" below that list deals one of those in it. Enter goes on.

- **Only this turn is played** (`Match.playTurn`, `oneTurnFrom` in the session). The bot does not answer, and its hand is
  hidden as in a match. Undo goes back to the beginning of the turn, and Redo does not tell how it went. The luck is that
  of the match, so the same play draws the same cards. The end of the turn can be taken back until it has been seen.
  Nothing of this goes into the game record.
- **It is judged as in a review** (`reviewTurn`), against the line of the bot that is in the record, so what it costs
  can be held against what it cost in the match. What follows luck is another decision here too, with both lines of its
  own below the others. What is said on top, and of the match, is the whole turn from there on, all its decisions together.
- **The bot's line is played on while you think** (`TurnJudge.goAhead`), in the 512 deals that yours will be played on in
  first. On two cores the verdict then takes up to eight seconds, and up to three minutes if the bot that thinks has to
  judge, as in a review. Nobody has to wait for it: the turn on the screen goes first, what was interrupted goes on
  afterwards, and no deal is played twice (`TurnTrainer.todo`). The reviews wait until you leave the trainer.
- **Which turn is next** (`nextTurn` in `model/practice.ts`). First those that have not been practised, one that cost twice
  as much twice as often. Every third one is one that went wrong the last time, the one that waits the longest, and at
  least five others come between two times. What went right comes again when there is nothing else. Right is what costs
  less than 2 %, unless a lethal was missed.
- What came of each turn the last time is remembered on the device (`arena2.turns`). "Play it again" comes right after the
  bot's line has been seen, which says nothing about you, so it does not count.
- A match is played by the rules of its time, as in the match history. On 1 January 2027 every one of the 354 costly
  turns in the record could be dealt. One that its match does not reach any more is passed over.

## Mouse and touch

| | Mouse | Finger |
|---|---|---|
| Play a card | click, right click, or drag to the table | tap, or drag to the table |
| Play a card that can also fuse | right click, or drag to the table | drag to the table |
| Fuse | click, or drop it back in the hand | tap, or drop it back in the hand |
| Attack, evolve | drag to the target, or click both | drag, or tap both |
| Engage | click or right click | tap |
| Read | point at it | hold it, or tap something that has no action |
| Read a card named in the log, the review or the costly turns | point at its name | tap or hold its name |
| Read a card of a deck | point at it; click it to keep it | tap or hold it |
| Read a card in a guide | point at its name or picture | tap or hold it |
| Go through a replay | click a turn or drag along the line; arrow keys, with Shift for a turn; space bar | tap a turn, or draw along the line |
| Go through one turn | click a move or drag along the line; arrow keys, with Shift to its beginning or end; space bar | tap a move, or draw along the line |

Three browser habits are handled in `pointer.ts` and covered by tests: Chrome swallows the tap that follows a quick
drag unless `touchmove` is cancelled; the click that follows a tap would land on whatever the tap has just opened;
and a finger that comes down while a list still glides stops it, but gets no click. On that list this is all it
does. A button beside the list, such as End turn, is then pressed by `pointer.ts` itself.

## Tests

`ui/tests/v2-*.spec.ts`. `v2-marks` checks the shapes and marks of a card, `v2-review` the review and the way to one
of its decisions and back, `v2-record` what goes up into the game record, `v2-history` the match history and its
replays against the engine alone, `v2-line` one turn that is watched, also against the engine alone, and every way
into it and out, `v2-deck` the cards of a deck and every way to them, `v2-guide` the files of the guides and how they are read,
`v2-trainer` how a hand is solved, also against the engine alone, and the whole mulligan trainer, `v2-turn-trainer` the
same for a turn and the turn trainer, `v2-matchups` the matchup table, `v2-costly` the list of the costly turns and how it
is filled, `v2-backlog` that every match is reviewed by itself, what goes first, and that the bot of a match does not
notice, `v2-odds` how often the bot wins a deal, also against the engine alone, when that is found out and where it
stands, `v2-retry` what becomes of a match that is taken back after its end, `v2-screen-on` that the screen stays on,
`v2-update` that a page goes on when the site is updated behind it, and when it becomes the new version.
`v2-scene` holds what is read from the events against the engine over whole matches, `v2-log` the names in the log,
its scrolling and reading. `v2-playback` watches a whole match move by move and checks that nothing stays behind, then
what you can do meanwhile. `v2-burned` holds that a burned card of yours can be read and one of the bot's cannot.
`v2-play` plays whole matches with real mouse and touch input at four screen sizes, animations on, and compares the
position with the engine after every move. The others run without animations and without reviews that begin by
themselves (`openTable`). `v2-match`, `v2-history`, `v2-line`, `v2-costly` and `v2-turn-trainer` also lay out the fullest
table the rules allow, a replay, a turn, the lists and the turn trainer on nine screens, from a small upright phone to a
wide desktop, and name anything that leaves the screen or covers something else. `window.__arena2` (`app/debug.ts`) is
the hook they use.
`v2-records.ts` makes matches for the game record, with a review if one is wanted (`reviewed`).

## Not carried over

- The seat choice. You are always at the bottom, and "First turn" decides who starts.
- The switch that starts a watched match paused. The dial pauses it.
- Costs and spellboost counts on cards that already lie on the field.
- Shadows for every craft. The fourth count is the one the craft's own cards ask about: Combo for
  Forestcraft, Rally for Swordcraft, Shadows for Abysscraft.

Every other function of the old client is here, some under a plainer name: Checkpoint is Mark, Restore
is Return, Import Position is Open a file.

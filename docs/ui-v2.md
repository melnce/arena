# The client (`ui/v2`)

The browser client at `/` since 25 December 2026. The one before it stays at `/old/` as a fallback: same
engine, same bots, same settings and game record. Both are entries of one Vite build (`ui/index.html`,
`ui/old/index.html`), and `ui/v2` takes nothing from the old client's view. Links to `/v2/`, the first
address of this client, lead to `/` (`vercel.json`).

"Add to home screen" works on both (`ui/public/manifest.webmanifest`, `ui/public/old.webmanifest`).

The screen stays on for as long as the arena is in front (`lib/screen-on.ts`); otherwise a tablet goes dark while
the bot thinks or a review runs. A browser may refuse, for example when the battery is low. Then the next touch
asks again.

## Why it was written from scratch

The old client cannot be restyled without breaking it: its two main files read 76 element ids across
modules, and 62 of its 560 selectors are defined in two or more stylesheets, held together by 98
`!important`. This one is built so that the look can change without touching the logic.

## Layers

Each layer knows only the ones above it in this list.

| Folder (`ui/v2/src`) | Holds | Rule |
|---|---|---|
| `lib/` | a 30-line store, safe `localStorage`, memo, `take.ts` (a stretch of animation that can be ended at any moment), `screen-on.ts` | no game words |
| `model/` | `snapshot.ts` reads the engine once per action, `table.ts` turns that into what is on the table, `actions.ts` indexes the legal actions by the thing you touch, `moves.ts`, `scene.ts` and `log.ts` say what a move was | pure functions, no page access |
| `app/` | `match.ts` (session, history, bot loop, watching), `playback.ts` (what the table shows of it, and when), settings, decks, positions, review, the PC bot server | no drawing |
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

`readMove` is also what the log and the review are written from, so all three name the same cards.

## The log

Every move of the match, one strip each, in the left column. It stays at the latest move until it is scrolled
back, by wheel or finger; then it keeps its place and an arrow button leads to the latest move. What the bot
picks or fuses in its hand is told without names. A card named in a list (here, in the review, in the battle
log) has `data-read`; inside `data-reads-aside` its text opens beside the name.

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

## The review

"Review my turns" compares every decision of yours with the bot's: the opening hand first, then the turns.
"Open" puts one of them on the table. The finished match then waits behind it (`Match.replayTurn`,
`Match.backToMatch`), so "Back to review" returns to the same list and the same final table, from the menu
at any time or from the result if the replayed turn is played to the end. When your opening hand is played
again, the bot swaps what it swapped in the match.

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
  decides is played on as a fixed list: of eleven decisions with luck, four came out 11 to 19 % off. A strong bot
  would finish such a turn 4 % better than the quick one (25 positions); that is left out for both lines alike.
- The cost puts together what the networks say after three half-turns and who won in the end, each for as much as
  it is sure (`lead` in `ui/src/review-values.ts`), as the bot does when it chooses between two lines. Under 2 %, or
  under two standard errors, it is "even". Checked on 26 December 2026 with 47 decisions: the estimate from 64, 128
  and 256 deals differs from the results of the others by 0.8, 0.9 and 1.1 of its own error.

Until then the ends of both turns were compared as they had come out. In ten matches luck had a part in 37 of 89
turns, and those held 393 of the 539 percent that were counted against the player.

The opening hand is valued by `app/mulligan-review.ts`: up to 400 deals, each played on to your fourth turn with
your swap and with the bot's. The points the bot itself chooses its swap by are no measure of the cost. Checked
on 25 December 2026 with 48 swaps of 16 opening hands, 120 games each to the end: the value at the fourth turn
agrees with the results (chi-square 40 for 48 swaps), those points do not (344, about seven times too large).

What the review found goes into the game record beside its match (`Review.record`, `storeReview` in
`ui/src/captures.ts`; `docs/captures.md`), so that whoever improves the bot sees the turns that beat it.

## Mouse and touch

| | Mouse | Finger |
|---|---|---|
| Play a card | click, right click, or drag to the table | tap, or drag to the table |
| Play a card that can also fuse | right click, or drag to the table | drag to the table |
| Fuse | click, or drop it back in the hand | tap, or drop it back in the hand |
| Attack, evolve | drag to the target, or click both | drag, or tap both |
| Engage | click or right click | tap |
| Read | point at it | hold it, or tap something that has no action |
| Read a card named in the log or the review | point at its name | tap or hold its name |

Three browser habits are handled in `pointer.ts` and covered by tests: Chrome swallows the tap that follows a quick
drag unless `touchmove` is cancelled; the click that follows a tap would land on whatever the tap has just opened;
and a finger that comes down while a list still glides stops it, but gets no click. On that list this is all it
does. A button beside the list, such as End turn, is then pressed by `pointer.ts` itself.

## Tests

`ui/tests/v2-*.spec.ts`. `v2-marks` checks the shapes and marks of a card, `v2-review` the review and the way to
one of its decisions and back, `v2-record` what goes up into the game record, `v2-screen-on` that the screen
stays on. `v2-scene` holds what is read from the events against the engine over whole matches, `v2-log` the
names in the log, its scrolling and reading. `v2-playback` watches a whole match move by move and checks that
nothing stays behind, then what you can do meanwhile. `v2-play` plays whole matches with real mouse and touch
input at four screen sizes, animations on, and compares the position with the engine after every move. The
others run without animations (`openTable`). `v2-match` also lays out the fullest table the rules allow on eight
screens, from a small upright phone to a wide desktop, and names anything that leaves the screen or covers
something else. `window.__arena2` (`app/debug.ts`) is the hook they use.

## Not carried over

- The seat choice. You are always at the bottom, and "First turn" decides who starts.
- The switch that starts a watched match paused. The dial pauses it.
- Costs and spellboost counts on cards that already lie on the field.
- Shadows for every craft. The fourth count is the one the craft's own cards ask about: Combo for
  Forestcraft, Rally for Swordcraft, Shadows for Abysscraft.

Every other function of the old client is here, some under a plainer name: Checkpoint is Mark, Restore
is Return, Import Position is Open a file.

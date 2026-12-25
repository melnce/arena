# The client (`ui/v2`)

The browser client at `/` since 25 December 2026. The one before it stays at `/old/` as a fallback: same
engine, same bots, same settings and game record. Both are entries of one Vite build (`ui/index.html`,
`ui/old/index.html`), and `ui/v2` takes nothing from the old client's view. Links to `/v2/`, the first
address of this client, lead to `/` (`vercel.json`).

"Add to home screen" works on both (`ui/public/manifest.webmanifest`, `ui/public/old.webmanifest`).

## Why it was written from scratch

The old client cannot be restyled without breaking it: its two main files read 76 element ids across
modules, and 62 of its 560 selectors are defined in two or more stylesheets, held together by 98
`!important`. This one is built so that the look can change without touching the logic.

## Layers

Each layer knows only the ones above it in this list.

| Folder (`ui/v2/src`) | Holds | Rule |
|---|---|---|
| `lib/` | a 30-line store, safe `localStorage`, memo | no game words |
| `model/` | `snapshot.ts` reads the engine once per action, `table.ts` turns that into what is on the table, `actions.ts` indexes the legal actions by the thing you touch | pure functions, no page access |
| `app/` | `match.ts` (session, history, bot loop, watching), settings, decks, positions, review, the PC bot server | no drawing |
| `view/` | Preact components, one per part of the table | gets a view model, shows it, puts state on `data-*` attributes |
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

The turns are valued by the review both clients share (`ui/src/review-session.ts`), the opening hand by
`app/mulligan-review.ts`: up to 400 deals, each played on to your fourth turn with your swap and with the
bot's. The points the bot itself chooses its swap by are no measure of the cost. Checked on 25 December
2026 with 48 swaps of 16 opening hands, 120 games each to the end: the value at the fourth turn agrees with
the results (chi-square 40 for 48 swaps), those points do not (344, about seven times too large).

## Mouse and touch

| | Mouse | Finger |
|---|---|---|
| Play a card | click, right click, or drag to the table | tap, or drag to the table |
| Play a card that can also fuse | right click, or drag to the table | drag to the table |
| Fuse | click, or drop it back in the hand | tap, or drop it back in the hand |
| Attack, evolve | drag to the target, or click both | drag, or tap both |
| Engage | click or right click | tap |
| Read | point at it | hold it, or tap something that has no action |

Two browser habits are handled in `pointer.ts` and covered by tests: Chrome swallows the tap that
follows a quick drag unless `touchmove` is cancelled, and the click that follows a tap would land on
whatever the tap has just opened.

## Tests

`ui/tests/v2-*.spec.ts`. `v2-marks` checks the shapes and marks of a card, `v2-review` the review and the
way to one of its decisions and back. `v2-play` plays whole matches with real mouse and touch input at
four screen sizes and compares the position with the engine after every move. `v2-match` also lays out the
fullest table the rules allow on eight screens, from a small upright phone to a wide desktop, and names
anything that leaves the screen or covers something else.
`window.__arena2` (`app/debug.ts`) is the hook they use.

## Not carried over

- The seat choice. You are always at the bottom, and "First turn" decides who starts.
- The switch that starts a watched match paused. The dial pauses it.
- Costs and spellboost counts on cards that already lie on the field, and the flash of a cast spell.
- Shadows for every craft. The fourth count is the one the craft's own cards ask about: Combo for
  Forestcraft, Rally for Swordcraft, Shadows for Abysscraft.

Every other function of the old client is here, some under a plainer name: Checkpoint is Mark, Restore
is Return, Import Position is Open a file.

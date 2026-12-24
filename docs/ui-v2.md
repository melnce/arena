# The second client (`/v2/`)

A second browser client next to the first one. Same engine, same bots, same settings and game record,
new table and new code. The first client at `/` is not touched by it: both are entries of one Vite
build (`ui/index.html`, `ui/v2/index.html`), and `ui/v2` takes nothing from the first client's view.

Install it separately with "Add to home screen" on `/v2/` (own manifest, `ui/public/v2.webmanifest`).

## Why it exists

The first client cannot be restyled without breaking it: its two main files read 76 element ids across
modules, and 62 of its 560 selectors are defined in two or more stylesheets, held together by 98
`!important`. The second client is built so that the look can change without touching the logic.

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

Shared with the first client: `ui/src` modules that draw nothing of it (session, legal, info, catalog,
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

`ui/tests/v2-*.spec.ts`. `v2-play` plays whole matches with real mouse and touch input at four screen
sizes and compares the position with the engine after every move. `v2-match` also lays out the fullest
table the rules allow on eight screens, from a small upright phone to a wide desktop, and names anything
that leaves the screen or covers something else. `window.__arena2` (`app/debug.ts`) is the hook they use.

## Not carried over

- The seat choice. You are always at the bottom, and "First turn" decides who starts.
- The switch that starts a watched match paused. The dial pauses it.
- Costs and spellboost counts on cards that already lie on the field, and the flash of a cast spell.
- Shadows for every craft. The fourth count is the one the craft's own cards ask about: Combo for
  Forestcraft, Rally for Swordcraft, Shadows for Abysscraft.

Every other function of the first client is here, some under a plainer name: Checkpoint is Mark, Restore
is Return, Import Position is Open a file.

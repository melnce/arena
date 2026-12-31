# Balance patch log

## 2026-12-24 (UTC) — card set 11 release

- **Source:** live Cygames card list (`https://shadowverse-wb.com/web/CardList/cardList`), read 2026-12-26; set **Winterfest Wonders** (`10011`) released 2026-12-24; set `10005` left Rotation the same day.
- **Arena commit:** _(filled at merge)_

| group | change |
|---|---|
| set `10011` (78 collectibles) | new records in `cards/official/catalog.json` |
| tokens `90001120` Frosty Snowman, `90001130` Snow Knight, `90001140` Wild Snowman, `90064220` Elana's Prayer | new token records (Snowmen carry tribe `snowman` / official int 22) |
| set `10005` (76 collectibles) | `rotation` `true → false` |
| `10361120` Knight of the Holy Order | text `Whenever this follower is given + attack or defense on the field` → `Once on each of your turns, when this follower is given + attack or defense on the field` (not authored here) |

No authored card-file edits for the Knight. Deck files and `oracle/decks/POOLS.json` stay; the site menu keeps only Rotation-legal lists (`wgp-haven-bunny`, `meta-dragon-aggro`, `basic-*`). Pool recount from the refreshed catalog: **518** rotation + **65** reachable tokens = **583**; **38** Crest + **5** Faith (= **43**).

## 2026-11-26 (UTC)

- **Source:** live Cygames card list (`https://shadowverse-wb.com/web/CardList/cardList`), read 2026-12-24; World Grand Prix (10 and 12 December 2026) was played on this patch.
- **Arena commit:** _(filled at merge)_

| id | card | change |
|---|---|---|
| `10514110` | Wolfraud, Skybound Hanged Man | Evolve adds copies of **6** cards (was 5); new line `Super-Evolve: Reduce their costs by 1.` |
| `10533110` | Emperor of Elements | new `Super-Evolve: Select an allied Golem follower on the field and give it Storm.` |
| `10544120` | Yube, Crestpetal | Evolve: `Select a card in your hand and discard it. Gain 1 max play point. Gain Crest: Yube, Crestpetal.` |
| `10554120` | Shakdoh, Nightblossom | cost 10 → 9 |
| `10734110` | Lilanthim, Anathema of Predation | cost 7 → 6 |
| `11043110` | Obliviationist Mugger | 3/3 → 4/4; Evolve deals **4** damage (was 3) |

Rewordings only (same damage / same ops): `10953110` Rampaging Commander (`Fanfare: Deal 3 damage to all enemy followers and both leaders.`); `10842310` Art of Decay (`Deal 4 damage to a random enemy follower and the enemy leader.`); `10654110` Armes and `11073110` Extinctionist Dandy (line breaks / order of lines).

## 2026-10-28 (UTC) — card set 10 release

- **Source:** live Cygames card list (`https://shadowverse-wb.com/web/CardList/cardList`); set **Deicide in Nacreheim** (`10010`) released 2026-10-28; set `10004` left Rotation the same day.
- **Arena commit:** _(filled at merge)_

| group | change |
|---|---|
| set `10010` (76 collectibles) | new records in `cards/official/catalog.json` |
| tokens `90001210` Divine Evidence, `90061140` Bunnies of Desolation | new token records (Evidence carries tribe `clue` / official int 21) |
| set `10004` (76 collectibles) | `rotation` `true → false` |
| `90071210` Gear of Ambition | `related_card_ids` `[90072110, 90073110, 90073120, 90073130, 90074110]` → `[90072110]` (official metadata; printed text/stats unchanged; transitive related closure of every prior catalog record unchanged — 0 of 904 differ) |
| `90071220` Gear of Remembrance | `related_card_ids` `[90072120, 90073110, 90073120, 90073130, 90074110]` → `[90072120]` (same as Ambition; closure unchanged) |

No authored card-file edits for the Gears; no `oracle/cards-as-recorded/` entry (nothing played changes). Pool recount from the refreshed catalog: **516** rotation + **57** reachable tokens = **573**; **37** Crest + **5** Faith (= **42**).

## 2026-09-29 (UTC)

- **Source:** [Cygames maintenance notice](https://shadowverse-wb.com/en/news/detail/?id=01M1GEHYM6FH0137A65FTXFWBQ)
- **Arena commit:** _(filled at merge)_

| id | card | change |
|---|---|---|
| `10423110` | Golden Knight, True King's Blade | cost 7 → 6; `Enhance (9)` → `Enhance (8)` |
| `10633310` | Bewitching Eld Crystals | cost 3 → 4; `Enhance (5)` → `Enhance (6)` |
| `10921110` | Open-Sea Scout | defense 1 → 2 |
| `10922110` | Whirlpool Gunner | attack 3 → 4, defense 1 → 2 |
| `10973310` | Soulforge | cost 4 → 3 |
| `10974110` | Cutthroat, Fluxblade Convict | cost 2 → 1, 2/2 → 1/1; Evolve text new; `related_card_ids` `[10974110]` → `[]` |
| `10972310` | Disgraceful Banishment | text new (search draw + draw 2) |

## Procedure for the next patch

1. `node tools/fetch-official.mjs` — diff committed `cards/official/catalog.json`; stop if more than expected cards changed.
2. Put the patch on top of this file and of `cards/official/patches.json`: the `day` the game got it, `set` and
   `name` if it brought a card set, and as `catalog` the word `node tools/validate.mjs` asks for. That check fails
   until the patch is there. From then on the match history counts from this patch and every match is recorded with it.
3. `node tools/apply-official-catalog.mjs` — only touched card files should change.
4. Hand-author changed printed text / modes the catalog tool cannot infer.
5. Update tests (grep card ids in `engine/tests/` and `ui/tests/`).
6. Add or extend `oracle/cards-as-recorded/` for any card present in committed traces.
   Never overwrite an existing file there — it holds the version from when traces and
   fixtures were recorded. A card patched twice keeps its first, recording-time version.
7. Recorded fixtures (tkill / tkroll / hbcheck and any future replay fixture) load
   `load_recorded_db`. A fixture recorded after a patch must not.
8. Re-pin only where a game or fixture containing a patched card changes outcome; document each row in the PR.

# Deck lists (`oracle/decks/`)

Named pools live in `POOLS.json`. Sidecars: `POOLS.json`, `meta-pool.json` (meta refresh provenance).

## `pro` pool (tournament lists)

Three public lists from **RAGE Shadowverse Japan Championship 2026 Season 3** grand finals (**2026-10-25**), same card set as the current `meta` lists:

| Stem | Player |
|------|--------|
| `pro-forest-lind` | Lind (Forest) |
| `pro-portal-lind` | Lind (Portalcraft) |
| `pro-sword-maya` | Maya (Swordcraft) |

These decks are **not** in the `all` pool (that set is frozen for engine identity goldens). The site deck menu only offers Rotation-legal lists, so these `pro` lists (set 4 cards) are no longer in the menu; the files stay for tests, tools, and recorded games.

**Mulligan:** there is no fitted `h0-mullcards-v1` table for these fingerprints — lookup returns `None` and the bot uses search alone during mulligan. That is intentional.

Refresh `meta` with `py/meta_decks.py` without removing `pro-*` or `wgp-*` files; the script preserves the `pro` and `wgp` pools in `POOLS.json`.

## `wgp` pool (World Grand Prix 2026)

Fourteen public lists from the **World Grand Prix 2026** (10 and 12 December 2026), one typical list for each of the 14 deck types among the 92 lists of the tournament. With set 10, set 4 left Rotation. These decks are **not** in the `all` pool.

Stormy Blast is printed twice (`10131320` and `10831310`, same card); the arena's decks use `10831310`.

| file | list of | lists of this type at the tournament |
|------|---------|--------------------------------------|
| `wgp-forest-combo` | Akisu (Grand Finals) | 28 |
| `wgp-rune-test-subject` | jinokko (Day 1) | 16 |
| `wgp-haven-bunny` | SHO (Day 1) | 11 |
| `wgp-dragon-ramp` | RyoRyo (Grand Finals) | 8 |
| `wgp-portal-fusion` | MRG glory (Day 1) | 6 |
| `wgp-rune-dawnblossom` | lichking (Grand Finals) | 4 |
| `wgp-abyss-midrange` | Akisu (Grand Finals) | 4 |
| `wgp-sword-pirate` | TK Rag (Day 1) | 4 |
| `wgp-rune-earth` | Beita (Grand Finals) | 4 |
| `wgp-forest-tempo` | Beita (Grand Finals) | 3 |
| `wgp-portal-artifact` | BeCuz (Day 1) | 1 |
| `wgp-rune-chimera` | TK Rag (Day 1) | 1 |
| `wgp-portal-highlander` | VL Mattsu (Day 1) | 1 |
| `wgp-rune-spell` | REV vsai (Day 1) | 1 |
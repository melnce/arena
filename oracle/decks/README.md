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

Refresh `meta` with `py/meta_decks.py` without removing `pro-*`, `wgp-*`, or `s11-*` files; the script preserves the `pro`, `wgp`, and `s11` pools in `POOLS.json`.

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

The site deck menu only offers Rotation-legal lists. After set 5 left Rotation, these `wgp` lists with set-5 cards left the menu; the files stay for tests, tools, and recorded games.

## `s11` pool (Winterfest Wonders, set 11)

Twenty-four public lists from the official deck portal after the 2026-12-24 release (collected 2026-12-24 to 2026-12-26), one typical list for each deck type that is played now. These decks are **not** in the `all` pool.

The site menu is pool `s11` first (labels below, no suffix), then remaining Rotation-legal `wgp` lists, then the rest as today. The default deck for both players is the first menu entry (`s11-sword-enhance`).

| file | label | share of the published lists |
|------|-------|------------------------------|
| `s11-sword-enhance` | Enhance Sword | 16.1 % |
| `s11-rune-spell` | Spell Rune | 10.0 % |
| `s11-haven-elana` | Elana Haven | 9.7 % |
| `s11-abyss-vania` | Vania Abyss | 9.6 % |
| `s11-dragon-fennie` | Fennie Dragon | 8.2 % |
| `s11-portal-puppet-artifact` | Puppet Artifact Portal | 7.5 % |
| `s11-forest-tempo` | Tempo Forest | 5.2 % |
| `s11-portal-puppet` | Puppet Portal | 4.1 % |
| `s11-portal-fusion` | Fusion Portal | 4.0 % |
| `s11-portal-cutthroat` | Cutthroat Portal | 3.2 % |
| `s11-haven-bunny` | Bunny Haven | 2.3 % |
| `s11-forest-alice` | Alice Forest | 1.8 % |
| `s11-abyss-midrange` | Midrange Abyss | 1.7 % |
| `s11-haven-amulet` | Amulet Haven | 1.7 % |
| `s11-forest-combo` | Combo Forest | 1.5 % |
| `s11-abyss-snow` | Snow Abyss | 1.5 % |
| `s11-dragon-aggro` | Aggro Dragon | 1.2 % |
| `s11-forest-evolve` | Evolve Forest | 1.1 % |
| `s11-sword-clue` | Clue Sword | 1.0 % |
| `s11-sword-pirate` | Pirate Sword | 1.0 % |
| `s11-rune-test-subject` | Test Subject Rune | 0.9 % |
| `s11-sword-rally` | Rally Sword | 0.8 % |
| `s11-rune-earth` | Earth Rune | 0.8 % |
| `s11-dragon-discard` | Discard Dragon | 0.6 % |
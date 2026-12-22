# Deck lists (`oracle/decks/`)

Named pools live in `POOLS.json`. Sidecars: `POOLS.json`, `meta-pool.json` (meta refresh provenance).

## `pro` pool (tournament lists)

Three public lists from **RAGE Shadowverse Japan Championship 2026 Season 3** grand finals (**2026-10-25**), same card set as the current `meta` lists:

| Stem | Player |
|------|--------|
| `pro-forest-lind` | Lind (Forest) |
| `pro-portal-lind` | Lind (Portalcraft) |
| `pro-sword-maya` | Maya (Swordcraft) |

These decks are **not** in the `all` pool (that set is frozen for engine identity goldens). They appear in the site deck menus like any other `*.json` list.

**Mulligan:** there is no fitted `h0-mullcards-v1` table for these fingerprints — lookup returns `None` and the bot uses search alone during mulligan. That is intentional.

Refresh `meta` with `py/meta_decks.py` without removing `pro-*` files; the script preserves the `pro` pool in `POOLS.json`.
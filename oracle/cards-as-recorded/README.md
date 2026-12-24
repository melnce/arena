# Oracle card overlay — balance patches

Traces under `oracle/traces/` were recorded against pre-patch card data. When Cygames changes cost, stats, or printed text, replay would diverge for a **data** reason even if rules are unchanged.

Never overwrite a file that is already here — it holds the version from when traces and fixtures were recorded. A card patched twice keeps its first, recording-time version.

## 2026-09-29 (UTC)

These seven files are byte-identical to `git show 0276688:<path>` for the cards changed on 2026-09-29 (UTC):

| id | card |
|---|---|
| `10423110` | Golden Knight, True King's Blade |
| `10633310` | Bewitching Eld Crystals |
| `10921110` | Open-Sea Scout |
| `10922110` | Whirlpool Gunner |
| `10972310` | Disgraceful Banishment |
| `10973310` | Soulforge |
| `10974110` | Cutthroat, Fluxblade Convict |

## 2026-11-26 (UTC)

Byte-identical copies of the committed card files immediately before the 2026-11-26 patch:

| id | card |
|---|---|
| `10514110` | Wolfraud, Skybound Hanged Man |
| `10533110` | Emperor of Elements |
| `10544120` | Yube, Crestpetal |
| `10554120` | Shakdoh, Nightblossom |
| `10654110` | Armes, Depletive Demon |
| `10734110` | Lilanthim, Anathema of Predation |
| `10842310` | Art of Decay |
| `10953110` | Rampaging Commander |
| `11043110` | Obliviationist Mugger |
| `11073110` | Extinctionist Dandy |

`load_recorded_db()` (oracle traces, h0 pins, and other pre-patch fixture replays) loads this overlay after `cards/**`, replacing those ids. `set10_identity` overlays only the 2026-11-26 files — that golden was recorded after 09-29 and already plays those seven cards at post-09-29 values.

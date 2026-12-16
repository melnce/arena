# Crystal Rune: how M′ pilots it (2026-12)

Research-only. Tools: `tools/research/crystal_probe/`. **No engine / serve / spec change.**

M′ self-play archives `data127` and `data143` (4 096 games each, 16×16 lists × 16 games). Every game where `meta-rune-crystal` is in either seat was replayed; 1 archive game failed (`IndexError` on `legal_engine`) and was skipped. Sweep 153 on `origin/results` has summaries, not recorded games, so it is not in the replay.

Seat-games (Crystal vs Crystal counts both seats): **1 026**, win rate **0.366**. Unique matchup games: **496 + 496 = 992**, win rate **0.375** (`data127`) and **0.347** (`data143`). That matches the owner's 0.33–0.35.

Three owner tablet captures (2026-12-07, human seat `a`, Crystal vs Crystal, pair hash `f76a1a12`): 2–1. Too few to settle anything; they are a contrast, not a baseline.

Raw JSON: `tools/research/crystal_probe/out/summary.json`.

## Card facts (engine / `cards/`)

Quoted from the card files and the code that implements them.

**Calge-Danthla, Eld Crystals** (`cards/10006/10634120.json`, cost 10):

> Activates in hand. Whenever an allied Crystalspawn enters the field, reduce the cost of this card by 1.
>
> Fanfare: Summon 2 copies of Crystalspawn and give them Storm.
>
> Evolve: Add a Depths of the Eld Crystals to your hand.

The in-hand trigger is `event: ally_follower_enter`, `zone: hand`, `filter.card: 10631110`, `op: cost` `delta: -1`. Fanfare summons two `10631110` and grants Storm. Evolve `addToHand` `90034330`. Super-evolving Calge still fires the Evolve ability (`apply_evolve_action` runs `Ability::Evolve` unless a `replaces_evolve` SuperEvolve is present; Calge has none).

**Faith: Calge-Danthla, Eld Crystals** (`cards/crests/faith-10634120.json`): starts at 0. `Whenever an allied Crystalspawn enters the field, increase this faith's value by 1.` Granted at match start by `grant_starting_faiths` in `engine/src/apply.rs` to every player whose starting deck or opening hand contains a card in the crest's `grantedBy` list. Depths reads the player counter `p.faith` (`op: randomSplit`, `times: { counter: faith }`).

**Depths of the Eld Crystals** (`cards/tokens/90034330.json`, cost 6): summon a Crystalspawn with +X/+X, restore Y, deal Z; X+Y+Z = faith.

**Shymm, Love Bewitched** (`cards/10006/10634110.json`, cost 3): Fanfare summon 2 Crystalspawn. Drain. Super-Evolve: Gain Crest: Shymm. The crest (`cards/crests/crest-10634110.json`): `Whenever an allied Crystalspawn attacks, give it +1/+0.` A **normal** evolve of Shymm does **not** grant the crest (`Ability::Evolve` is absent; only `Ability::SuperEvolve` is present) and, because `inst.evolved` is then true, blocks a later Super-Evolve.

**Makers:** Advent (`10631310`, 2: two Crystalspawn), Bewitching (`10633310`, 4, Enhance 6: 1 / 2 / 3), Crystalspawn (`10631110`, 1, Rush), Reaved Order (`10632310`, 1: destroy an allied Crystalspawn, draw 2). Bewitching **auto-enhances** when usable PP ≥ 6 (`play_form` in `engine/src/apply.rs`); there is no 4-cost play once you have 6 PP.

**Board limit.** `FIELD_SIZE = 5` (`engine/src/state.rs`). `summon_from_opt` returns `Ok(None)` when `first_empty_slot()` is `None` — extra summoned copies never enter, no `Event::Summon`. Followers and amulets are illegal when `field_free() == 0` (`playable`). World of Games is a 1-cost **amulet** and occupies a slot.

**Evolve points.** Each player starts with `ep: 2`, `sep: 2` (`PlayerState::new`). Manual evolve unlocks on the player's turn 5 (first) / 4 (second); super-evolve on 7 / 6 (`can_evolve`). One manual evolution per turn (`evolved_this_turn`). Points are not replenished.

## Faith and Calge cost in the leaf (v3)

The served leaf is encoding v3 (`engine/src/encode.rs`). Both signals are in the observation:

| Signal | Where |
|---|---|
| Faith value `p.faith` | `me_scalars[11]` (feature offset **52**) |
| Per-crest “this is a faith crest” flag | `me_scalars[23+i]` |
| Faith crest id `10634120` | v3 id vector `IDS_OWN_CRESTS` (offset 220) |
| Calge's **current** cost in hand | `own_hand_cost[slot]` (offset 99) next to `ids[slot] = 10634120` |
| Sum of printed−current over the hand | `own_hand_cost_reduction` (offset **562**, v2 extra) |

A constructed Calge+Advent position in `encode_notes` had `faith_feature == 4`, Calge cost 6 in both state and `own_hand_cost`, and crest id 10634120 in the v3 ids. The net **can** see the package. If it mishandles it, that is policy / search, not a missing feature.

## 1. Depths and faith — bot already stacks

| | Archive M′ | Owner (n=3) |
|---|---:|---:|
| Calge played / game | 1.15 | 1.67 |
| Calge evolved / game | 0.64 | 1.00 |
| Games that evolved Calge | 547 / 1026 (53%) | 3 / 3 |
| Depths played / game | 0.40 | 1.00 |
| Games that played Depths | 367 / 1026 (36%) | 3 / 3 |
| Mean faith when Depths is played | **14.2** | 16.0 |

Faith when M′ plays Depths (413 plays):

| faith | 6 | 7 | 8 | 9 | 10 | 11 | 12 | 13 | 14 | 15 | 16 | 17 | 18 | 19 | 20+ |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| n | 1 | 7 | 11 | 10 | 18 | 30 | 41 | 50 | 58 | 55 | 41 | 32 | 28 | 14 | 17 |

Turn: mostly **T8–T10** (106 + 162 + 83). Two plays at faith &lt; 8 in a game that then lasted 2+ turns (`meta-rune-crystal-vs-meta-sword-loot-g12` T7 faith 7, then +7 spawns; `…-vs-meta-portal-af-g15` T7 faith 6, then +11). Depths is added by Calge's evolve (`addToHand`), not a draw event.

**Verdict:** suspicion 1 is **not real**. When M′ plays Depths it has already stacked. A `depths` rule that drops Depths at faith &lt; T, for T=8 or even T=10, would fire on a handful of plays. The gap versus the owner is **getting Calge evolved at all** (53% of bot games vs 3/3 owner), which is suspicion 2.

## 2. Evolve use — real, and the main miss

Regular evolve by card (archive):

| Card | n |
|---|---:|
| Crystalspawn | **519** |
| Tico, Mysterian Spellcrafter | 409 |
| Calge-Danthla | 319 |
| Ara, Dawnblossom | 265 |
| Shymm (normal evolve) | **256** |
| Sammy & Marie | 49 |
| Tetra & Ladica | 35 |

Super-evolve by card:

| Card | n |
|---|---:|
| Shymm | **637** |
| Calge | 333 |
| Tico | 266 |
| Ara | 204 |
| Crystalspawn | **148** |
| Tetra / Sammy | 53 |

Points spent on **someone else while Calge was in hand**: 1 271 times (1.24 / game), in **782 / 1026 games (76%)**. Example: `meta-abyss-aggro-vs-meta-rune-crystal-g1` seat b, T5 ply 33, evolve Crystalspawn; T7 ply 58, super-evolve Tico.

After that waste, **412 games** later had Calge on the field, evolve unlocked, and **ep = 0**. Shymm later on the field with **sep = 0**: 39 games.

Shymm **normal**-evolved 256 times (16% of 1 610 Shymm plays). That spends EP, grants no crest, and makes Super-Evolve illegal. Owner did this once in three games (`1024753525296293191-f76a1a12` T10 ply 106). M′ does it constantly, often on **second-player T4** (`…-g0` T4 ply 27, vs Abyss Aggro) — the first moment evolve is legal, pointed at Shymm instead of holding for Calge / Super-Evolve.

**Verdict:** suspicion 2 is **real and frequent**. Worth a rule. The bot is not “saving evolves for Calge and the drain guy”; it is spending them on Crystalspawn and Tico, and it is ordinary-evolving Shymm.

## 3. Calge's cost in hand — mostly doing this right

Cost paid when Calge is played (1 181 plays, mean **2.54**):

| paid | 0 | 1 | 2 | 3 | 4 | 5 | 6 | 7 | 8 | 9 | 10 |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| n | 281 | 177 | 175 | 153 | 157 | 131 | 58 | 25 | 17 | 4 | 3 |

80% of Calges cost **≤ 4**. 2% cost ≥ 8. Turn-start snapshots with Calge in hand (5 478 turns, often several copies) still show a lot of 10s (2 424) — he sits in hand early, then the spawns land. Mean Crystalspawns since draw at those snapshots: 2.5. Owner paid 0, 1, 3, 3, 5 in five Calge plays.

**Verdict:** suspicion 3 is **not a frequent miss**. Cost reduction over the game works. The remaining 10-drops are the same-turn sequencing question (4), not a failure to reduce across turns.

## 4. Reduce, then play — real, moderate

Same-turn “makers then Calge is affordable” (Advent / Shymm / Bewitching / Crystalspawn, board-capped, Bewitching auto-enhance at 6 PP). Advent and Crystalspawn are net-zero PP for reduction (2 PP for −2 cost, 1 for −1), so a 10-cost Calge with 10 PP is **already** payable; makers-first does not *unlock* him, it only plays him cheaper after the spawns (and leaves the same leftover PP for net-zero makers). Every one of the 1 261 such turns was already affordable without makers.

| Outcome on those turns | n | share |
|---|---:|---:|
| Makers first, then Calge | 536 | 43% |
| **Calge first** (no spawn had entered yet) | **214** | 17% |
| Calge never played | 510 | 40% |

201 games had at least one Calge-first turn. Example: owner game `1024753525296293191-f76a1a12` T8 ply 73, paid 3 with Advent still in hand (`best` seq `[10631310]`, final cost 1). Archive example pattern is the same class (see `calge_first` in the JSON).

Skipped-Calge (510) is mixed: lethal, full board, or holding a second copy. Not automatically a miss.

**Verdict:** suspicion 4 is **real but not the main leak**. Worth a narrow rule (drop Calge while a reducing maker is legal and his cost is still &gt; 0), not a blanket “never play Calge first”.

## 5. Board space — real, uncommon

`FIELD_SIZE = 5`. Extra summons are dropped.

| | Archive | Owner |
|---|---:|---:|
| Maker plays (Advent / Bewitching / Shymm / Calge fanfare / Depths) | 6 140 | 25 |
| Plays that lost ≥ 1 body | 130 (2.1%) | 0 |
| Bodies lost | 144 | 0 |
| Games with any overflow | 118 (11%) | 0 |
| Filled the board this turn, then Calge | 89 | 0 |
| Filled, then Shymm | 8 | 0 |

Lost bodies by source: Calge fanfare 70, Shymm 35, Bewitching 21, Advent 13, Depths 5. Typical: Calge played onto 3 bodies (`…-g3` vs Abyss Aggro, T6 ply 55, expected 2 actual 1). Bewitching enhance onto 4 (`…-g9` vs Dragon Aggro, T9 ply 101, expected 3 actual 1).

World of Games (amulet, 1.53 plays / game) is a quiet slot-taker in front of Calge.

**Verdict:** suspicion 5 is **real and rare**. 0.14 lost bodies / game. A rule that stops Calge / Shymm / enhance-Bewitching on a 4- or 5-wide board is cheap insurance, not a 5-point swing.

## 6. Shymm's crest — mixed

| | Archive | Owner |
|---|---:|---:|
| Shymm played / game | 1.57 | 2.00 |
| Super-evolved / game | 0.62 | 1.00 |
| Games with a Shymm SE | 595 (58%) | 2 / 3 |
| SE legal, ended the turn unused | **7** | 0 |
| Crystalspawn attacks with crest | 4 549 | 24 |
| Crystalspawn attacks without crest | 6 658 | 19 |

When Shymm is **on the field** with SEP up, M′ almost always Super-Evolves (7 unused end-turns in 1 026 games). The unused chances are “never had SEP left / never had Shymm on board for the unlock turn”: 105 Super-Evolves of someone else while Shymm was **in hand**, plus 256 normal evolves of Shymm himself.

**Verdict:** the “ignoring the +1 attack crest” reading is **half right**. M′ does not ignore a live Super-Evolve on Shymm. It burns SEP elsewhere and ordinary-evolves Shymm, so the crest often never exists. Attacks without the crest are mostly the early game before T6/T7.

## Other things that stand out

- **Reaved Order:** 1.32 plays / game (1 359). Same card the December deck search wanted to cut. It destroys a Crystalspawn (undoing a faith / Calge discount that already happened, and a board body) to draw 2. Not a sequencing bug; a list-construction question.
- **World of Games:** 1.53 / game. Occupies a slot. Fine on an empty board; it is in the overflow stories.
- **Amethyst's Naptime:** 1.36 / game. Recover-2-PP line exists at X≥5; not required for Calge (see 4).
- **Tico** is the other evolve sink (409 + 266). His Super-Evolve crest and Mysteria-cost evolve compete with Shymm / Calge.
- **Ara** (265 evolve, 204 SE) is a 10-drop that also wants points.

## Owner contrast (n=3, Crystal mirror, 2026-12-07)

Every owner game evolved Calge and played Depths (faith 12 / 15 / 21 on T9–T11). No overflow. One wasted evolve (Tetra, T9 ply 90, Calge in hand) and one Shymm normal-evolve. Calge paid 0–5. This is the same package the bot has; the owner just **points the two EP and two SEP at Calge and Shymm**.

## Reading of the six points

| # | Owner's words | Frequent? | Rule? |
|---|---|---|---|
| 1 | Not stacking faith before the 6-mana spell | **No** — mean faith 14.2, 8/413 plays below 8 | No. `depths` with T=8 would almost never fire. |
| 2 | Not saving evolves for Calge and Shymm | **Yes** — 76% of games spend a point on someone else while Calge is in hand; 519 Crystalspawn evolves; 256 Shymm normal-evolves | **Yes.** `cevo` + `shymmevo`. |
| 3 | Not reducing Calge's cost in hand | **No** — mean paid 2.54, 80% ≤ 4 | No. |
| 4 | Not reducing then playing him the same turn | **Moderate** — 214 Calge-first turns vs 536 makers-then | Narrow `corder`. |
| 5 | Not planning board space | **Uncommon** — 2.1% of maker plays, 0.14 bodies / game | Optional `cboard`. |
| 6 | Ignoring the +1 attack crest | **Indirect** — live SE is taken; the crest is missing because SEP / Shymm-evolve was spent wrong | Covered by `cevo` / `shymmevo`. |

## Proposed rules (for a later brief; not implemented)

Style: `engine/src/policy/xrules.rs`. Drop at the root, fall back to the original candidate list if it would be empty.

### `cevo` — save EP/SEP for Calge and Shymm

- **When:** acting player, main phase, Calge (`10634120`) or Shymm (`10634110`) is in **hand** (or Shymm on field, not yet evolved), and the matching point is still held (`ep > 0` for Calge, `sep > 0` for Shymm).
- **Drop:** `Action::Evolve` on any other follower. Also drop Super-Evolve of anyone but Shymm while Shymm is in hand or on field unevolved (SEP is the crest).
- **Fallback:** original list if every remaining evolve was dropped and no non-evolve action exists. (There is almost always an attack / play / end turn.)
- **Why:** 1 271 wasted evolves with Calge in hand; 412 games then stuck with Calge and `ep = 0`; 519 Crystalspawn evolves.

### `shymmevo` — never ordinary-evolve Shymm

- **When:** the evolve target is Shymm and `super_evolve == false`.
- **Drop:** that evolve. Super-Evolve of Shymm is kept.
- **Fallback:** original list (so a desperate +2/+2 on Shymm with no SEP still happens if it was the only candidate).
- **Why:** 256 normal evolves, crest never granted, Calge's EP gone. Card text has no `on: evolve`.

### `corder` — makers before Calge when they still reduce him

- **When:** Calge is a legal play, at least one spawn-maker (Advent, Bewitching, Shymm, Crystalspawn) is a legal play, and Calge's current cost is **&gt; 0**.
- **Drop:** `Action::Play` of Calge.
- **Fallback:** original list if no maker remains legal (board full, PP spent).
- **Why:** 214 Calge-first turns. Skip the `cost == 0` case so a fully discounted Calge can still slam.

### `cboard` — don't dump Calge/Shymm/enhance-Bewitching onto a full board

- **When:** `field_count >= 4` and the play is Calge, Shymm, or Bewitching with PP ≥ 6 (enhance wants 3 bodies).
- **Drop:** those plays.
- **Fallback:** original list.
- **Why:** 70 lost Calge fanfare bodies, 89 filled-then-Calge turns. Small.

### `depths` — not recommended

Faith-at-play is already high. If you still want a pin, T=8 matches the two continued low-faith games and leaves 405/413 plays alone. I would not spend a spec slot on it.

## What this does not measure

Outcome (win rate with the rule on vs off). That is the Forest Combo probe's job, for a later brief, after these counts. The leaf already sees faith and Calge's cost; a rule is a root mask, not a feature add.

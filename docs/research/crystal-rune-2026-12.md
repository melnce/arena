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

## 1. Depths and faith — stacks when it plays; dies with it in hand

Owner on when to play Depths (2026-12-16 20:45, verbatim):

> im not an expert, but from my own playing and watching it a bit and playing against it. you wait as long as possible to play it. so you get max value. max healing, max token, max damage. if you manage to get 2 spells going then you can play 1 a bit earlier. but if you only have 1 spell and no evolves left to generate one more. you need to make the most out of it. its difficult to tell. because dying with the spell in hand is absolute what should NEVER happen. its a fine line

That is **hold for value, release when needed** — not a single faith cutoff.

| | Archive M′ | Owner (n=3) |
|---|---:|---:|
| Calge played / game | 1.15 | 1.67 |
| Calge evolved / game | 0.64 | 1.00 |
| Games that evolved Calge | 547 / 1026 (53%) | 3 / 3 |
| Depths gained (Calge evolve `addToHand`) | 652 | 3 |
| Depths played / game | 0.40 | 1.00 |
| Games that played Depths | 367 / 1026 (36%) | 3 / 3 |
| Mean faith when Depths is played | **14.2** | 16.0 |
| Lost with Depths still in hand | **118** | 0 |

Faith when M′ plays Depths (413 plays):

| faith | 6 | 7 | 8 | 9 | 10 | 11 | 12 | 13 | 14 | 15 | 16 | 17 | 18 | 19 | 20+ |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| n | 1 | 7 | 11 | 10 | 18 | 30 | 41 | 50 | 58 | 55 | 41 | 32 | 28 | 14 | 17 |

Turn: mostly **T8–T10** (106 + 162 + 83). Two plays at faith &lt; 8 in a game that then lasted 2+ turns (`meta-rune-crystal-vs-meta-sword-loot-g12` T7 faith 7, then +7 spawns; `…-vs-meta-portal-af-g15` T7 faith 6, then +11). Depths is added by Calge's evolve (`addToHand`), not a draw event.

At each of the 413 Depths plays (snapshot before the play):

| | mean | notes |
|---|---:|---|
| Faith | 14.2 | median 14 |
| Leader defense | 11.8 | |
| Opponent board attack (next turn) | 8.6 | 136 plays were already board-lethal |
| Turn | 8.9 | |
| Cards left in deck | 17.4 | almost never empty (min 4) |

**Spare copy vs lone copy** (owner: play one a bit earlier if you have two):

| | n of 413 |
|---|---:|
| Second Depths already in hand | 52 |
| Another still makeable (Calge in hand or unevolved on field, EP or SEP left) | 86 |
| Union: spare copy | 133 |
| Lone copy (one spell, no evolve left to make another) | **280** |

The owner's three captures all released into board-lethal (hp 3 / 3 / 12 vs board 16 / 12 / 13; faith 15, 12, 21). Two were lone copies; the faith-21 play still had Calge + an evolve point.

**Dying with Depths in hand** — the "NEVER" case. 118 lost seat-games still held Depths at the terminal state (11.5% of 1 026). Snapshot is the **last turn start** (faith and leader defense as asked):

| | mean at last turn start |
|---|---:|
| Faith | 9.2 |
| Leader defense | 8.8 |
| Opponent board attack | 14.5 |
| Opponent defense | 15.8 |
| Turn | 8.0 |
| Deck | 20.4 |

97 / 118 were already board-lethal. 55 / 118 had **zero** Depths at that last turn start and gained it during the turn (almost always Calge evolve) then died with it. 68 / 118 had Depths legal at some point on that last turn (63 already playable at turn start).

Would playing it on that last turn have changed the result, taking max Y heal or max Z damage (X+Y+Z = faith; board damage = sum of enemy follower attack):

| | n of 68 playable |
|---|---:|
| Max Y would survive the next board (and that board was lethal) | 33 |
| Max Z ≥ opponent's defense | 15 |
| Union: Y or Z could flip | **39** |
| Board lethal but Y too small, and Z not lethal | 21 |
| Died with slack vs the board (off-board damage: storm, spells, …) | 10 |

The other 50 / 118 never had a legal Depths play on the last turn — typically generated off Calge after PP was gone. A root drop-rule cannot make an illegal play happen. Examples of the 39: `meta-forest-combo-vs-meta-rune-crystal-g0` T8 faith 8, hp 5, board 10, lone copy, playable (Y puts them to 13); `meta-rune-crystal-vs-meta-portal-cutthroat-g11` T10 faith 15, hp 15, opp 9, board 11, two in hand (Z kills).

**Verdict:** the original "not stacking" suspicion is **not real** when M′ actually plays Depths (mean faith 14.2). The owner's real Depths complaint is the fine line: **118 losses still had the spell in hand**, 39 of them playable with Y or Z that could flip, while 280 / 413 plays were a lone copy. A faith-only `T=8` pin would not touch those deaths. The gap versus the owner is still **getting Calge evolved at all** (53% of bot games vs 3/3 owner) — suspicion 2 — plus **releasing Depths when needed** rather than dying with it. Proposed `depths` below.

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
| 1 | Not stacking faith before the 6-mana spell | **Mixed.** Plays are stacked (mean 14.2), but 118 losses still had Depths in hand (39 playable Y/Z flips) | **Yes.** Hold for value, release when needed — not a faith number alone. |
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

### `depths` — hold for value, release when needed

Not a fixed faith number. Drop playing Depths at the root unless one of (a)–(e) holds. Fallback: original list if that would empty the candidates (so a last remaining legal Depths still happens). A root rule only **removes** actions; when an exception is true, Depths stays in the list and search decides as it does today.

- **(a) danger:** opponent board attack + **margin 3** ≥ our defense. Named from the data: margin 0 is already-lethal (136 plays, 97 of the 118 deaths). Margin 5 releases 243 plays and only picks up one extra Y/Z-flip death versus margin 0. Margin 3 is a small off-board buffer (198 / 413 plays) without dumping every slightly threatened copy.
- **(b) spare copy:** a second Depths is in hand, **or** another can still be made (Calge in hand or unevolved on the field, with an evolve point left). Owner: if you have two spells you can play one earlier. 133 / 413 recorded plays.
- **(c) stacked or late:** faith ≥ **T = 16**, or turn ≥ **N = 10**, or deck ≤ 8. T sits just above the recorded mean (14.2) / at the p75, so a lone copy in the 8–15 band is held unless (a)/(b)/(d)/(e). N = 10 is already late for this match (112 / 413 plays are T≥10; only 29 are T≥11).
- **(d) last chance:** deck empty, or the live board already kills (`opp_board_atk ≥ hp`). 136 / 413 plays; 0 recorded plays had an empty deck.
- **(e) a chance to win now:** the enemy leader's defense is low enough that Depths' damage Z, **alone or with the pilot's attacks this turn**, can finish it. Owner (2026-12-16 20:47, verbatim): *"yeah or obivously if the opponent is at like 5 hp you might just win by playing it even if you could squeeze more value out of it first."* Boolean: `own_face_atk < opp_hp` and `faith + own_face_atk ≥ opp_hp` (attacks do not already kill; max Z = faith could cover the rest). Face attack is the sum of attack on legal attack-to-leader actions (wards / rush / summoning-sick already applied). The Crystalspawn Depths summons is Rush, not Storm, so it does **not** add face this turn.

**How the engine draws X+Y+Z.** `random_split_counts` in `engine/src/apply.rs`: `times` is the faith counter; for each of those `n` draws it picks uniformly among the keys (`gen_range(k)` with `k = 3` for X, Y, Z) and increments that bucket. Each faith point independently lands on Z with probability 1/3, so **Z ~ Binomial(n, 1/3)**. Confirmed by `engine/tests/random_split.rs` (`P(3,0,0) = 1/27`, `P(1,1,1) = 6/27`). Faith is read, not spent; the new Crystalspawn then adds +1.

P(Z ≥ enemy defense) at faith values around the recorded mean (14.2). Owner's "like 5 hp" is a coin-flip at typical faith; needing the whole pile is a rounding error:

| faith \\ need | 1 | 3 | 5 | 8 | 10 | 12 | 14 |
|---:|---:|---:|---:|---:|---:|---:|---:|
| 8 | 0.96 | 0.53 | 0.09 | 0.00 | — | — | — |
| 12 | 0.99 | 0.82 | 0.37 | 0.02 | 0.00 | 0.00 | — |
| **14** | 1.00 | 0.89 | **0.52** | 0.06 | 0.00 | 0.00 | 0.00 |
| 16 | 1.00 | 0.94 | 0.66 | 0.13 | 0.02 | 0.00 | 0.00 |
| 20 | 1.00 | 0.98 | 0.85 | 0.34 | 0.09 | 0.01 | 0.00 |

**(e) in the recorded games** (413 Depths plays):

| | n |
|---|---:|
| (e) true (a chance: max Z + face can finish) | **263** / 413 |
| of those, only (e) (a–d would still hold) | 48 |
| remaining after face ≤ 5 (the owner's example) | 17 |
| P(Z ≥ remaining) ≥ 0.10 | 70 |
| **Z actually killed** (damage event lethal / Z ≥ opp_hp) | **24** |
| Z + face would have covered | 25 |
| expected Z kills (`Σ P(Z ≥ opp_hp)` on the 263) | 25.8 |
| expected turn kills (`Σ P(Z ≥ remaining)`) | 29.2 |
| Lost-with-Depths-in-hand where (e) was true | 18 (16 playable; expected 0.8 extra wins) |

24 actual Z-kills vs 25.8 expected is the binomial showing up in the archive. Most of the 263 are a *theoretical* max-Z (faith 12 into 12 hp is P ≈ 2×10⁻⁶). The 24 wins are the real ones; 8 of them had remaining ≤ 5.

**Named values: T=16, N=10, margin=3** (deck-few = 8). (e) does not take a threshold beyond "can finish."

Exception fire rates on the 413 recorded plays, and how many of the **39** playable Y/Z-flip losses-with-Depths-in-hand each version would have released (the rule cannot force the other 79 deaths: 50 never legal, 29 Y/Z would not flip). (e) is 263 on every row:

| T | N | margin | (a) | (b) | (c) | (d) | (e) | released plays | held plays | of 39 flips released |
|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| **16** | **10** | **3** | **198** | **133** | **173** | **136** | **263** | **387** | **26** | **39** |
| 16 | 10 | 0 | 136 | 133 | 173 | 136 | 263 | 376 | 37 | 39 |
| 16 | 10 | 5 | 243 | 133 | 173 | 136 | 263 | 393 | 20 | 39 |
| 14 | 10 | 3 | 198 | 133 | 261 | 136 | 263 | 392 | 21 | 39 |
| 18 | 10 | 3 | 198 | 133 | 135 | 136 | 263 | 387 | 26 | 39 |
| 10 | 8 | 0 | 136 | 133 | 401 | 136 | 263 | 409 | 4 | 39 |

T and N barely move the 39 deaths — (a) and (d) already catch 37 / 39, and the other two are Z-lethal spare copies (`…-portal-cutthroat-g11`, `…-haven-amulet-g4`). T and N only decide how long a **safe lone copy** is held. With (e) on, the proposed row holds **26** plays (down from 74 without (e)): lone copies, faith &lt; 16, turn &lt; 10, not in danger, and max Z cannot reach the enemy leader even with this-turn face attacks.

The 118 lost-with-hand rows themselves all fire at least one exception under these params (held = 0 on that set): the rule would have *allowed* Depths. Whether search then plays it is a later probe. A faith-only drop at T=8 would still leave those deaths alone.

## What this does not measure

Outcome (win rate with the rule on vs off). That is the Forest Combo probe's job, for a later brief, after these counts. The leaf already sees faith and Calge's cost; a rule is a root mask, not a feature add.

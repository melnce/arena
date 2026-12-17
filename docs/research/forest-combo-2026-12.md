# Forest Combo: where M′ misplays, and a probe that tests fixes by game outcome

2026-12-13. Tools: `tools/research/forest_probe/`. **No engine / serve / spec change.** The rule hook is a post-search mask on H0 explain candidates.

**Caveat (applies to every loss number below):** the reference is M′’s own net family at a higher budget (`k=32`, `nodes=128000`, `oopen=3`, `hres=1600`, `net=results/run112/leaf112rq.json`). Use it to find candidates, not to settle them. On Thestae timing this caveat is load-bearing: the deeper search often *wants* the turn-4 dump the owner hates.

M′ = `h0:nodes=32000,horizon=3,k=8,…,oopen=1,…,net=results/run112/leaf112rq.json,…`. Archive `data143` is the same family with `oopen=2,hres=1200`.

## A. Mistake mining

Population: both self-play archives (`data127` and `data143`, 4 096 games each, 16×16 lists × 16 games). Decisions where that list pilots, own turn, ≥ 3 legal actions, from turn 3. Two archive games failed to replay (`IndexError` on `legal_engine`); they were skipped.

| Pilot | Games (unique `a-vs-b-g*`, both archives) | Decisions | Hold-Thestae plies |
|---|---:|---:|---:|
| Forest Combo | 496 ids / 2 archives | 39 286 | 537 |
| Abyss Midrange | — | 25 946 | 0 |
| Rune Test Subject | — | 36 619 | 0 |
| **Total** | 1 392 ids | **101 851** | **537** |

Hold-Thestae = Thestae (`10714110`) is a legal play, evolve is locked this turn, and the turn-count gate opens next turn with EP still in hand. Almost all such plies are **first-player turn 4** (487), plus 50 second-player turn 3. **249 unique turns** (one probe position per turn). At those turn-starts, the recorded M′ action was:

| Recorded action | n | share |
|---|---:|---:|
| Attack (not a dump) | 93 | 37% |
| **Play Thestae** | **63** | **25%** |
| Fairy / Miroku / Moelle / other develops | 70 | 28% |
| World of Games | 9 | 4% |
| Crimson Incense | 6 | 2% |
| Magachiyo | 4 | 2% |
| End turn / Sathanid / rest | 14 | 6% |

So M′ dumps Thestae on about **one in four** of the turns where the owner’s hold rule would fire. The other three-quarters already play something else — often because combat is legal.

### Mean loss vs the k=32 reference (sample)

95 decisions scored (one search per decision via `bot_action_explain`; loss = `max(0, root_agg_best − root_agg_played)` when both candidates were searched). Hold-Thestae / Moelle-return rows were taken first, then a stratified fill so the controls are not drowned. Mean search time ~4 s at `threads=4`.

| Pilot | n | Mean loss | Total | Same as ref | n with loss > 0.01 |
|---|---:|---:|---:|---:|---:|
| **Forest Combo** | 53 | **0.50** | 26.4 | 38 | 13 |
| Abyss Midrange | 21 | 0.90 | 19.0 | 13 | 8 |
| Rune Test Subject | 21 | 0.98 | 20.6 | 13 | 8 |

Forest is **not** uniquely worse against this reference. The interesting part is *which* Forest decisions leak, and that the reference itself is a Forest player from the same family.

#### Forest, by turn

| Turn | n | Mean | Total |
|---|---:|---:|---:|
| 3 | 10 | 0.18 | 1.78 |
| 4 | 17 | 0.55 | 9.28 |
| 5 | 10 | 0.34 | 3.35 |
| 6 | 7 | **1.37** | **9.60** |
| 7 | 2 | 0.00 | 0.00 |
| 8 | 2 | 1.20 | 2.41 |
| 9–11 | 5 | 0.00 | 0.00 |

Turn 6 carries as much total loss as turn 4 in this sample, on fewer decisions — combo turns, not the Thestae dump.

#### Forest, by kind

| Kind | n | Mean | Total |
|---|---:|---:|---:|
| play | 18 | **1.19** | **21.43** |
| fanfare target | 22 | 0.12 | 2.70 |
| end turn | 1 | 1.30 | 1.30 |
| attack | 10 | 0.10 | 0.99 |
| evolve | 1 | 0.00 | 0.00 |
| bonus PP | 1 | 0.00 | 0.00 |

Almost all of the Forest–reference gap is **which card to play**, then Moelle’s return target.

Abyss control, by kind (for scale): play 2.21 (n=5), attack 0.47 (n=10), evolve 1.21 (n=2). Rune: one 11-point choose outlier (`Tetra & Ladica` vs `confirm`) dominates the mean; without it Rune is quiet.

#### Forest, 15 largest recurring patterns (by total sampled loss)

| # | Pattern | n | Mean | Total | Example |
|---|---|---:|---:|---:|---|
| 1 | play Grace of the Swarmpetal | 1 | 9.31 | 9.31 | vs Rune T6: Grace (combo draw) vs Sathanid |
| 2 | play Moelle | 3 | 1.40 | 4.19 | vs Abyss T4: Moelle vs **Thestae** (loss 3.84) |
| 3 | play Leafshadow Assassin | 2 | 1.80 | 3.60 | vs Sword T5: Assassin vs an attack |
| 4 | play Virewind Fencer | 1 | 2.93 | 2.93 | vs Dragon T4: Fencer vs Fairy |
| 5 | Moelle returns Setus & Maisha | 4 | 0.60 | 2.41 | vs Sword T8: Setus vs Deepwood Bounty |
| 6 | end turn | 1 | 1.30 | 1.30 | vs Rune T3: pass vs trade |
| 7 | play Sathanid | 1 | 1.08 | 1.08 | vs Portal T4: Sathanid vs Fairy |
| 8 | attack a follower | 6 | 0.17 | 0.99 | vs Abyss T4: follower vs face |
| 9 | Moelle returns Great Hart | 3 | 0.10 | 0.30 | vs Haven T6: Hart vs Ewiyar |
| 10 | play Fairy | 1 | 0.23 | 0.23 | vs Portal T3: Fairy vs Moelle |
| 11 | **play Thestae, evolve locked, next-turn unlock** | 1 | **0.10** | 0.10 | vs Dragon T4: Thestae vs attack face |
| 12 | Moelle returns Fairy | 6 | 0.00 | 0.00 | agrees |
| 13 | attack leader | 4 | 0.00 | 0.00 | agrees |
| 14 | Moelle returns Virewind | 4 | 0.00 | 0.00 | agrees |
| 15 | play World of Games | 2 | 0.00 | 0.00 | agrees |

The one scored Thestae dump lost **0.10** against a reference that wanted an attack, not a hold. In the opposite direction, playing Moelle *instead* of Thestae lost **3.84**. Against this net, **holding Thestae is the “mistake.”** That is why A is a candidate generator and B (outcome) is the test.

13 hold-Thestae plies were scored. Mean loss 0.51, driven by the Moelle-instead-of-Thestae row. Six of 13 matched the reference exactly.

Raw JSON: `tools/research/forest_probe/out/mine-summary.json`, `scored.jsonl`, `census-stats.json`.

### Owner Forest (2026-12-11, 13 games vs Max Rune)

Human seat `a`, Forest Combo. At each of his decisions (≥ 3 legal, turn ≥ 3), M′ (`threads=4`) was asked what it would play. **375 decisions, 252 exact-action disagreements (67%).** Many disagreements are `hand_pos` on the same card, or M′ wanting **bonus PP** when the owner spent the point on a develop. Named themes, as hypotheses not losses:

**Thestae timing.** 8 hold-Thestae decisions in the 13 games (all T4, first player):

| Game (suffix) | Human | M′ |
|---|---|---|
| `…686` | World of Games | Fairy |
| `…544` | Magachiyo | Crimson Incense |
| `…394` | World of Games | World of Games |
| `…145` | Ewiyar | Sathanid |
| `…018` | **Thestae** | Fairy |
| `…255` | Fairy | Moelle |
| `…350` | Moelle | **Thestae** |
| `…745` | end turn | Moelle |

The owner dumped Thestae on T4 **once** in this set; M′ dumped it **once** (a different game). On second-player T4 (evolve already on) both sides play Thestae. Once evolve is on, they usually agree to play it (T5–T6). The owner’s systematic difference is **holding the 4-drop for the crest on first-player T4**, then slamming it on T5. M′ is mixed.

**Moelle’s return.** 9 return-targets, 7 disagreements. The owner repeatedly returns **Setus & Maisha** (the 7-drop) to reshuffle it. M′ returns Fairy, Virewind, even Thestae or Moelle herself — cheap cards. This matches G1 of the 12-13 bestof note (return Moelle vs return Magachiyo), with a different preferred expensive piece.

**World of Games.** The owner opens WoG on T3–T4 as a clock; M′ often wants bonus PP or a 1-drop Fairy instead, and later wants Setus/Lyria over a second WoG.

**Crimson Incense.** M′ offers Incense earlier and more often (T4–T8) while the owner spends Magachiyo / Setus / Virid. When the owner does play Incense (T7–T9), M′ sometimes wants Sathanid or Assassin instead.

These are the expert’s forks. The k=32 reference will not settle them — it is the same family as M′.

Raw: `tools/research/forest_probe/out/owner-summary.json`. Captures: `captures/2026-12/*-8a84d78f-*.json` on `origin/captures`.

## Owner principles → rules (card text wins)

The owner’s words, then the probe encoding. Where `cards/` disagrees with the brief’s brackets, **the card text is what the rule uses**.

**Combo 3 is two plays, not three.** Thestae’s printed fanfare is “Increase your Combo by 1.” The engine also increments combo on the play itself (`Condition::Combo { n: 3 }` is `combo >= 3`). So a 1-cost (combo 1) then Thestae (play → 2, fanfare → 3) already reaches Combo 3. The bracket “fanfare + the 1-cost + one more play” overcounts. Confirmed in `test_combo3_is_one_cost_plus_thestae` on first-player turn 5 (5 PP).

**Same-turn crest tick needs 5 PP.** Thestae 4 + a 1-cost is 5. First-player evolve turn is T5 with 5 PP, so the pair fits. Second-player evolve turn is T4 with 4 PP unless they still have the early Bonus PP charge (`Action::BonusPp`, `early_charge` while `turns_taken < 6` in `engine/src/apply.rs`). That is R6: hold the orb until T4 so 4+1 pays Thestae and a 1-cost, Combo 3, crest ticks EOT. Activating and *spending* the orb on T1–T3 burns the charge; cancel of an unspent orb does not.

**Moelle counts as a draw.** Fanfare: return a card, then draw one. Always, not Combo-gated. Virid Lieutenant and Sprouting Initiate draw only on Combo (3) *after* the play increment (combo was already ≥ 2). Grace of the Swarmpetal always draws combo+1.

**World of Games** (`10503210`): Countdown (5). Whenever *you* play another card, if any field card *other than it* (either side) has the same **base** cost, countdown −1. Last Words: draw 2. It cannot Last Words the turn it is played unless five later plays all tick it. “Set it up a bit earlier than Thestae’s turn” is therefore safe on the pre-evolve turn: five ticks will not complete that turn.

**Magachiyo’s Storm is Super-Evolve**, matching the owner. Virewind Fencer is Storm at Combo 3, 2 PP.

### A′. How often M′ breaks each rule

Forest seats in `data127`+`data143`, 992 games, **47 855** decisions (min-turn 1, min-legal 2). `mine.py --rule-audit`. “Applies” = the situation holds. “Broken” = the recorded action is illegal under the rule (for force rules: they did not take a matching action). “Constrain turns” = unique `(game, turn)` where the rule actually drops a legal action — these are the probe positions (`out/positions-all.jsonl`).

| Rule | Mode | Applies (plies) | Broken | Rate | Constrain turns (probe) |
|---|---|---:|---:|---:|---:|
| R1 `hold_thestae` | forbid | 539 | 138 | **26%** | **347** |
| R2 `keep_partner` | forbid | 1 487 | 160 | **11%** | **358** |
| R3 `delay_draw` | forbid | 3 046 | 884 | **29%** | **1 294** |
| R4a `wog_turn1` | force | 388 | 148 | **38%** | **267** |
| R4b `hold_wog` | forbid | 14 707 | 740 | 5% | **938** |
| R5 `dig_outs` | force | 3 707 | 2 726 | **74%** | **1 278** |
| R6 `hold_early_pp` | forbid | 421 | 368 | **87%** | **373** |

R1’s 347 turn-starts is larger than the earlier 249 because this pass uses min-legal 2 (not 3) and keeps every unique turn that constrains, including second-player T3 (50 plies). Dump rate is still **one in four**: 138 Thestae plays, 121 of them first-player T4, 17 second-player T3.

**R2.** M′ spends the last 1-cost on 11% of those plies (160/1 487). The spent cards: Fairy 54, Sprouting 45, Moelle 25, Sathanid 23, World of Games 13. First-player T4 94/844; second-player T3 66/643.

**R3.** With Thestae in hand or on the field and the deck still unbuffed, M′ still draws **29%** of the time it could. Breaks: Moelle 337, Sprouting (at Combo 3) 293, Virid 205, Grace 49. Peak T4–T5 (246/674 and 226/770). Digging when Thestae is missing is allowed and not counted as a break.

**R4a.** Turn 1, no Thestae, WoG playable: M′ skips WoG on **38%** of those plies (148/388), **267** distinct T1s. The leak is almost all **second player** (139/244 vs 9/144 first). 89 of the 148 skips are `bonus_pp`. Owner: drop WoG T1 if you don’t have her; second-player bonus PP is the main disagreement.

**R4b.** Applies on every unbuffed ply with Thestae in hand (14k), but only **938** turns actually have a WoG play or a lethal tick to forbid. Breaks 5% of applies, 241 of them playing WoG itself, 137 Fairy (same-cost ticks that would pop a live WoG into unbuffed draws). Setup on the pre-evolve turn is allowed (Countdown 5).

**R5.** When HP ≤ 8 or the enemy board can kill, *or* we are close to lethal, and a draw is legal with Virewind/Magachiyo still in the deck: M′ does **not** draw first on **74%** of those plies. It attacks (follower 412, leader 354), plays Setus / Magachiyo / Bounty, or super-evolves. That is the force-rule question: draw first vs the bot’s choice. Peak T7–T9.

**R6.** Second player, Thestae in hand, 1-cost in hand or still in the deck, early charge still live, T1–T3: M′ **activates Bonus PP on 87% of those plies** (368/421), **373** distinct turns. T1 214/248, T2 110/120, T3 44/53. Complements R4a: that leak is bonus PP on T1 *without* Thestae (skipping WoG); this one is spending the orb *with* Thestae in hand, which is the charge the owner wants for T4 Thestae + 1-cost.

Raw: `out/rule-audit.json`.

## B. Outcome probe

`tools/research/forest_probe/probe.py` + `analyze.py`. Each rule is a post-search mask (`forbid` or `force` = forbid every non-match). Arms share a determinized world: (a) M′ unrestricted; (b) M′ + rule for the rest of that turn, then M′ to the end. `--rule NAME`. `--collect-all` writes every constrain turn-start.

**Positions** (turn-start, rule constrains, `out/positions-all.jsonl`):

| Rule | n |
|---|---:|
| R1 `hold_thestae` | 347 |
| R2 `keep_partner` | 358 |
| R3 `delay_draw` | 1 294 |
| R4a `wog_turn1` | 267 |
| R4b `hold_wog` | 938 |
| R5 `dig_outs` | 1 278 |
| R6 `hold_early_pp` | 373 |
| **Total** | **4 855** |

R5 rows also record, per seed, whether a draw candidate was in the searched set (`r5_draw_explored_frac`), how many draw candidates, `k`, and hypergeometric `p_out` of hitting Virewind/Magachiyo in one draw from the determinized deck.

**Smoke** (this box): R1–R3, 3 archive positions × 4 seeds, `nodes=400,k=2`. Wiring check, not a finding. 9 positions, 36 pairs, mean_diff **−0.11** (CI includes 0). R1 27 s, R2 21 s, R3 26 s. R6 added the same 3×4 (T1/T2/T3, 40 s): every position rewrote 3 of 4 seeds.

| Rule | rewritten first (of 4 seeds × 3 pos) | mean_diff |
|---|---|---:|
| hold_thestae | 1, 3, 0 | −0.25 |
| keep_partner | 1, 0, 0 | −0.13 |
| delay_draw | 0, 0, 0 | +0.04 |
| hold_early_pp | 3, 3, 3 | +0.04 |

One R5 position × 2 tiny-spec seeds: draw line was among the `k=2` candidates in **both** worlds (`r5_draw_explored_frac=1.0`), chosen as draw in 1/2, mean `p_out=0.17` with 4 outs left. That only shows the JSON fields fill; M′ at `k=8,nodes=32k` is the number that matters.

**Sizing** on the owner PC (28 shards, `threads=1` in the spec, 24 seeds). Timed earlier at M′ `threads=4`: **20.5 s/seed** for both arms. `threads=1` on each shard is likely **×3–4** (~70 s/seed). Wall ≈ `(positions / 28) × 24 × s/seed / 3600`.

| Slice | Positions | Hours at 20.5 s/seed | Hours at 70 s/seed |
|---|---:|---:|---:|
| R1 hold_thestae (all) | 347 | 1.7 | 5.9 |
| R2 keep_partner (all) | 358 | 1.8 | 6.1 |
| R3 delay_draw (all) | 1 294 | 6.3 | 22 |
| R4a wog_turn1 (all) | 267 | 1.3 | 4.6 |
| R4b hold_wog (all) | 938 | 4.6 | 16 |
| R5 dig_outs (all) | 1 278 | 6.3 | 22 |
| R6 hold_early_pp (all) | 373 | 1.8 | 6.2 |
| **All seven, full pop.** | **4 855** | **24** | **83** |
| 100 positions × each of the seven | 700 | **3.4** | **12** |
| 100 × R1–R3 only | 300 | 1.5 | 5.1 |

Practical owner-PC plan: **100 positions × 24 seeds × 7 names ≈ 3–12 h**, not the 4 855-turn census. Cap R3/R5/R4b at 100; R1, R2, R4a, R6 can run in full overnight if wanted (R1+R2+R4a+R6 = 1 345 positions ≈ 7–23 h). R5’s extra `bot_action_explain` on arm (a) adds a bit to that rule only.

Commands: `tools/research/forest_probe/README.md`. Analyze prints pooled and per-position paired diffs, 95% CI, Elo, by-seat, by-rule, split-sample, and R5 search extras.

## C. Reading — two or three levers

Forest Combo’s leaks in this data are **sequencing across a turn and into the next one**, not missing a lethal or a fused combo piece. The k=32 reference does not save you: it dumps Thestae too, and it scored Grace / Moelle / Assassin as the big Forest losses. The owner’s T4 hold is a bet *against* the current leaf.

### 1. A longer plan for evolve-gated and Combo pieces (highest leverage)

Thestae’s crest only exists after evolve (T5 first / T4 second). Combo-3 Magachiyo / Incense / Grace / Virid only exist after two other plays. Horizon 3 with k=8 sees about one own turn. That is exactly where a sequencing deck should look stupid.

**What:** raise horizon on Forest seats; or judge `bestof` on the live state (already the 12-13 bestof note); or keep a tiny **action prior** like `hold_thestae` / “don’t Grace into an empty board” in the probe until one of them wins games.

**Cost:**
- Probe on the owner box: **~2 h wall** for 100 hold-Thestae positions; **~3–12 h** for 100×24 on all seven rule names (R4a+R4b+R6). Full 4 855-turn census is a weekend, not a night.
- Horizon +1 in served H0: **~2× nodes** on every Forest decision, a spec change, then a matchup matrix (hours to a night).
- Live-state bestof judge: an engine/policy change (days) plus a fidelity rerun. Out of scope here.

If hold-Thestae’s paired outcome is ≥ ~1–2% P(win) on 100×24, ship the prior (or teach the leaf). If it is ≤ 0, the owner is still right about the *line* and wrong about the *EV* in this matchup distribution.

### 2. Leaf training with Forest-heavy data that actually sees the crest tick

Encoding 3 already sees the crest and deck +1/+1. The 12-13 leaf probe (G1 post T8 super-evolve) found the **realized** buff worth ~23 leaf points and the **crest-as-promise** ~11. Waiting a turn to *get* the crest, before any tick, is the cheap side of that trade — so T4 dump wins the eval.

**What:** exploration that holds Thestae to T5, evolves, and lets the countdown fire, with Forest oversampled. Labels have to include those delayed ticks or the next net will dump again.

**Cost:** a self-play slice (Forest × meta, hold-Thestae forced or ε-greedy) + one residual training run. **Days of CPU/GPU**, not a spec tweak. Cheaper negative: mix 10–20% forced-hold Forest games into the next leaf dataset and remeasure T4 dump rate. Do not bother if lever 1’s outcome probe is already zero.

### 3. A move-ordering / choose prior (cheap, partial)

k=8 already covers most Forest roots (T4 had 7–8 legal in the smoke). Order will not hide Thestae. It *will* change Moelle’s return (Fairy vs Setus/Magachiyo) and whether WoG or Magachiyo is searched first on a 10-action T6.

**What:** down-rank Thestae plays when `evolve_unlock_in==1`; up-rank returning a 7-drop / Magachiyo on Moelle; up-rank WoG when the field is empty.

**Cost:** a hardcoded prior in the probe (hours, this codebase) or a small `h0-order` refit on Forest traces (**a night**). Will not fix eval. Worth doing for Moelle returns even if Thestae hold dies in the outcome probe — the owner and the 12-13 G1 blunder list agree there, and plain Max already would have returned Magachiyo.

### What not to do first

Do not raise `bestof` or `k` hoping T4 Thestae starts to wait. G1 T4 dump is the leaf; G2 T4 hold was bestof *refusing* Thestae while the deeper reference wanted the dump. More search in the same family will not encode “crest next turn.”

## Files

| Path | What |
|---|---|
| `tools/research/forest_probe/` | mine, probe, analyze, rules, README |
| `py/tests/test_forest_probe.py` | R1–R6 hooks, Combo 3 card-text check, shard split, split-sample |
| `tools/research/forest_probe/out/` | rule-audit.json, positions-all.jsonl, R1–R3 and R6 smoke |
| `results/run112/leaf112rq.json` | M′ leaf used by both archives |

No merge. The engine was not touched.

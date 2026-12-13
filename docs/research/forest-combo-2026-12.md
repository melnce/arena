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

## B. Outcome probe

`tools/research/forest_probe/probe.py` + `analyze.py`.

- **Positions:** 249 hold-Thestae turn-starts from the two archives (`out/positions.jsonl`).
- **Arms, same determinized world:** (a) M′ unrestricted; (b) M′ with `hold_thestae` for the rest of that turn (post-search mask), then M′ on both seats to the end. 24 seeds per position, paired. Shard `--shard i --shards 28`, JSONL resume.
- **New hypotheses:** one `Rule` in `rules.py` (`play_card_rule` or a dedicated applies/forbids pair), then `--rule NAME`.

**Smoke** (this box): 3 positions × 4 seeds, tiny spec `nodes=400,k=2`. 22.8 s total. Paired mean_diff **−0.25** P(win) for arm (a) minus (b) (CI includes 0 at n=12). Two of three positions rewrote the first action. This is a wiring check, not a finding.

**Sizing** (real M′, `threads=4`, 1 position × 2 seeds × 2 arms): **41 s** (~20.5 s/seed for both arms) on a 4-core cloud box, `max-actions=400`.

Estimate for **100 positions × 24 seeds on 28 threads**, one process per shard, `threads=1` in the spec (do not oversubscribe the owner box):

| Assumption | Wall clock |
|---|---|
| Same 20.5 s/seed as this 4-thread timing (optimistic) | ~0.5 h |
| ×3–4 because each shard uses `threads=1` | **~1.5–2.5 h** |

Commands for Linux and Windows: `tools/research/forest_probe/README.md`. Analyze prints pooled and per-position paired diffs, 95% CI, Elo, by-seat, split-sample even/odd mean (robustness; the two arms are named in advance), and seconds.

## C. Reading — two or three levers

Forest Combo’s leaks in this data are **sequencing across a turn and into the next one**, not missing a lethal or a fused combo piece. The k=32 reference does not save you: it dumps Thestae too, and it scored Grace / Moelle / Assassin as the big Forest losses. The owner’s T4 hold is a bet *against* the current leaf.

### 1. A longer plan for evolve-gated and Combo pieces (highest leverage)

Thestae’s crest only exists after evolve (T5 first / T4 second). Combo-3 Magachiyo / Incense / Grace / Virid only exist after two other plays. Horizon 3 with k=8 sees about one own turn. That is exactly where a sequencing deck should look stupid.

**What:** raise horizon on Forest seats; or judge `bestof` on the live state (already the 12-13 bestof note); or keep a tiny **action prior** like `hold_thestae` / “don’t Grace into an empty board” in the probe until one of them wins games.

**Cost:**
- Probe on the owner box: **~2 h wall** for hold-Thestae (this PR). Each extra rule is another ~2 h.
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
| `py/tests/test_forest_probe.py` | hold-Thestae hook, shard split, split-sample |
| `tools/research/forest_probe/out/` | census stats, scored sample, positions, smoke, sizing |
| `results/run112/leaf112rq.json` | M′ leaf used by both archives |

No merge. The engine was not touched.

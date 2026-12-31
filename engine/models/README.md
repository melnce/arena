# `h0-linear-v1`

The `h0-linear-v1` value model — linear on the 545 standardized features plus one per-card weight table per zone over a 243-id vocab; `scale` 60. The format is documented in `docs/engine-api.md` "Learned value".

## Provenance

Data: `py/matchup.py --policy h0 --games 24 --seed 201 --export …` (6 144 games, 523 739 rows, ε = 0) and `--seed 202 --export-epsilon 0.1` (6 144 games, 505 648 rows), engine `main` @ `e866b79` (`h0` there = v0 leaf, `tt=1`, 2 000 nodes). Label balance +1 484 832 / −1 441 631 / 0 800 (train).

Training: `py/train_value.py --data data-e0 data-e10 --model linear` with defaults (holdout 0.1 split by game = 1 229 games / 102 124 rows, 30 epochs, seed 0, l2 1e-4), 39 s CPU.

## Holdout

Sign acc 0.802 / AUC 0.887 / MSE 0.545 (≤ 3: 0.765 / 0.847; 4–6: 0.800 / 0.884; ≥ 7: 0.828 / 0.911) vs `value_v0` 0.649 / 0.738 (0.479 / 0.588; 0.677 / 0.743; 0.725 / 0.800).

## Yardstick

Owner's i7-14700F, 28 threads: `h0:value=net,net=linear.json` vs `h0`: 0.536 [0.521, 0.551] over 4 096 games (16 decks, `first=alternate`, seed 1), reverse seating (net as B) 0.529 [0.507, 0.550] over 2 048 — both intervals above 0.50, the same edge the transposition table gave (+3.6 pt); craft mirrors ×200: basic-forest 0.610, abyss-p8rfn 0.595, rune-mach15 0.560, afnm-minatodao 0.545, elf-neanisu2 0.505, royal-nattui 0.445 (±7 %); vs `random` 100–0; throughput 2.42 vs 2.80 g/s (−14 %; the linear leaf costs ~6 µs against v0's 0.15 µs). The MLP from the same data (0.801 / 0.887 pointwise) was 0.523 [0.508, 0.538] with the reverse run at 0.500 — not shipped.

sha256 `a29910999d5b9529a45406f3ec7259b6c607155596e5f061dcafe8a469cca774`

## Rule

Model files are immutable measured artifacts — a retrained model is a new file with a new name (`h0-linear-v2`, …) and becomes the default only after it beats the current default at ±1.5 % on the 4 096-game yardstick with the reverse seating agreeing; never regenerate a committed file in place. Unknown card ids (cards added after training) map to the net's index 0 — a deck-set change is a reason to retrain, not to edit the file.

# `h0-linear-v2`

The `h0-linear-v2` value model — linear on the 567 standardized features (encoding 2: 18 stat-bonus and cost-reduction features for the bot's own hand and deck, 4 flags for both players' Extra PP charges, and the strict opponent pool) plus one per-card weight table per zone over a 245-id vocab; `scale` 60. The format is documented in `docs/engine-api.md` "Learned value".

## Provenance

Command: `python py/iterate.py --tag net5-v2 --encoding 2 --seed 12 --bot h0 --target outcome --models linear --publish` on engine `1e41763`, results branch `c029fcb`.

Data: 6 144 self-play games at ε = 0 (515 889 samples) + 6 144 at ε = 0.1 (507 559); train 920 762 rows, holdout 102 686 (split by game); `train_value.py --model linear`, 45 s.

## Holdout

Sign acc 0.730 / AUC 0.814 / MSE 0.707 (`h0-linear-v1` on the v1 block of the same rows: 0.655 / 0.699 / 0.967).

## Yardstick

`h0:value=net,net=<net5-v2 linear.json>` vs `h0`: main 0.562 [0.547, 0.578] (4 096 games), reverse 0.573 [0.552, 0.595] (2 048), pooled 0.566 [0.554, 0.578] = +46.2 Elo; sanity vs random 1.000; royal-nattui mirror 0.540; throughput 1.64 vs 1.87 g/s (the candidate's games are longer: 89.2 vs 82.2 actions).

sha256 `3262c437bb628c03edc9e013e0904732ee5d5c4fbac9c5f1a9b50a98e544f216`

This was the default H0 leaf from the `h0-linear-v2` default PR until `h0-linear-v3` shipped. Reach it with `h0:net=engine/models/h0-linear-v2.json`; the previous leaf with `h0:net=engine/models/h0-linear-v1.json`.

# `h0-linear-v3`

The `h0-linear-v3` value model — linear on the 567 standardized features (encoding 2: 18 stat-bonus and cost-reduction features for the bot's own hand and deck, 4 flags for both players' Extra PP charges, and the strict opponent pool) plus one per-card weight table per zone over a 245-id vocab; `scale` 60. The format is documented in `docs/engine-api.md` "Learned value".

## Provenance

Data: `results/net5-v2`, `results/net6`, and `results/net7`, each `data-e0` + `data-e10` (49 152 games, 4 219 106 rows).

Training: `py/train_value.py --model linear --target outcome --holdout 0 --epochs 2 --l2 1e-3 --seed 1` (Adam), 114 s CPU. The file's `trained_on` does not record `--l2`; it was `1e-3`.

## Yardstick

`h0:net=<this file>` vs `h0` (= v2), two independent samples on different deals:

- sweep 28 (seed 1; results `9ecf4bb`): main 0.5181 (2 048), reverse 0.5283 (1 024), pooled 0.5215;
- sweep 28b (seed 3; results `6d3e271`, combination `16ee62c`): main 0.5181 (4 096), reverse 0.5205 (2 048), pooled 0.5189;

**Combined per arm: main 0.5181 [0.5056, 0.5305] (6 144 games), reverse 0.5231 [0.5054, 0.5407] (3 072), pooled 0.5197 [0.5095, 0.5299] = +13.7 Elo [+6.6, +20.8]** — both arms' lower bounds above 0.50, the project's `better` rule. Throughput unchanged (1.71 vs 1.67 games per second in sweep 28b's self-play).

sha256 `926ce6021b27f94a49da965d9b7cd3b1b04283acf92d0c372a76b28b85e117b2`

This was the default H0 leaf from the `h0-linear-v3` default PR until `h0-linear-v4` shipped. Reach it with `h0:net=engine/models/h0-linear-v3.json`; the previous leaf with `h0:net=engine/models/h0-linear-v2.json`.

# `h0-linear-v4`

The `h0-linear-v4` value model — linear on the 961 standardized features (encoding 3: v3's 567 encoding-2 features plus crest identity, amulet countdowns, enter counts, and the cemetery for both players) plus one per-card weight table per zone over a 245-id vocab; `scale` 60. Thirteen zones: v3's five unchanged, eight stacked rows for the new encoding-3 inputs. The format is documented in `docs/engine-api.md` "Learned value".

## Provenance

Data: `py/iterate.py --tag net10 --encoding 3 --seed 22 --bot h0 --games 48 --only data` (24 576 self-play games, 2 096 983 rows).

Training: `py/train_value.py --data results/net10/data-e0 results/net10/data-e10 --model linear --target outcome --stack-on engine/models/h0-linear-v3.json --seed 1` with penalties crests `1e-6`, amulets `0.1`, entered `1`, cemetery `1` (deck controls during the fit only; not in the file). `trained_on.stack_on_sha256` `c2621ef8e0ea2e98663ca0661b44a3fa4ff59b3b93f807d3f48c04043756a451` is v3's file with CRLF line endings (the owner's Windows checkout); the frozen weights equal v3's exactly.

## Yardstick

`h0:net=<this file>` vs `h0` (= v3), all 16 meta decks (sweep 43, engine `3742a1b`, results `193f48a`):

- main 784 / 1 536 = 0.5104, reverse 496 / 1 024 = 0.4844;
- **pooled 1 280 / 2 560 = 0.5000 [0.4806, 0.5194], +0.0 Elo [−13.5, +13.5]**;
- early stop settled "pooled ≥ 0.49";
- throughput 1.03× (games a little shorter; per action 1.00×).

sha256 `76685509ff4aef49e34ae37793385d40b477d0756b52141299300f4cb85d8c95`

Promoted under the owner's "not worse" bar (pooled ≥ 0.49, registered before the leaf existed), not the `better` rule v2 and v3 passed. This is the default H0 leaf since this PR. `net=builtin` and `net=h0-linear-v4` reach it; `py/serve.py`'s defaults and the browser's Full-strength bot score their lines with [`h0-value-v97`](#h0-value-v97) since brief ZD (`h0-value-v64` from brief YC, `h0-value-v65` from brief YE, `h0-value-v66` from brief YF, `h0-value-v69` from brief YJ, `h0-value-v73` from brief YP, `h0-value-v75` from brief YQ, `h0-value-v77` from brief YR, `h0-value-v83` from brief YS, `h0-value-v87` from brief YU, `h0-value-v89` from brief YY, `h0-value-v92` from brief ZC). Reach the previous leaf with `h0:net=engine/models/h0-linear-v3.json`.

# `h0-value-v64`

The `h0-value-v64` value model (the leaf) — `arch: residual` on encoding 3 (`docs/engine-api.md` "Learned value"):
`h0-linear-v4`'s linear part unchanged (same features, standardization, vocab and zones) plus a ReLU MLP residual
with 32 hidden units on the 961 standardized features and an 8-dimensional embedding per card and zone (13 zones),
`scale` 60. Its residual is the trained network's halved — the pre-activation is `h0-linear-v4`'s plus ½ × the network's
residual (`w2`, `b2` scaled by 0.5: `trained_on.shrink` 0.5); sweep 64 screened the full network too (0.549
against this file's 0.578) and sent this one to the final.

## Provenance

Data: every search decision with two or more scored candidates of the box's teach52 / 54 / 56 / 57 / 59 / 60 / 61 /
62 games (32 768 games of the served search, 2.2 M states from both seats), each encoded from the decider's side
with the decider's result (won / lost) as the target, split by game (crc32: training 1 774 682, validation 227 736,
test 222 743 states). Training: the squared error of `60·tanh(pre)` against `60 × result` (`h0-linear-v4`'s own
target), AdamW lr 1e-4, weight decay 1e-3, a moving average of the weights (one epoch), best epoch 3 of 4 by
validation (bots thread probe `rb64`, trainer `train64.py` — the file's `trained_on.probe` reads `train64` — model
`O8-h32`). On the test games (3 279): at turn starts (where the search uses the leaf) this file's Brier
score is 0.1982, the full network's 0.1934, `h0-linear-v4`'s 0.2170.

## Yardstick

Sweep 64 (engine `d49783c`, results `sweep64/` at `19da5cf`), all 16 meta decks: `net=<this file>` vs
the built-in `h0-linear-v4`, both on
`h0:nodes=32000,horizon=3,k=8,tkill=10000,tkroll=8,hbcheck=2000,fuseguard=1,okill=15,hbk=16,alloc=world,threads=1,lostrank=4000,order=h0-order-v59,oorder=h0-order-v53,oopen=1,onext=40`:

- screen 296 / 512 = 0.578 (the full network 281 / 512 = 0.549);
- final main 1 410 / 2 560 = 0.551, reverse 826 / 1 536 = 0.538, **pooled 2 236 / 4 096 = 0.546 [0.531, 0.561], +32.0 Elo** (adopted by the registered rule, ≥ 0.51);
- self-play throughput × 0.816 (longer games: 94.3 actions against 89.2).

sha256 `df4dd3ccdfa582e7cddaa6ee1fd831751661d7b2e61d6f31a1a44a8cc83846bb`

Reach it with `net=h0-value-v64` (embedded like `h0-linear-v4`). `py/serve.py`'s defaults and the browser's
Full-strength bot scored their lines with it from brief YC to brief YE ([`h0-value-v65`](#h0-value-v65) since).

# `h0-value-v65`

The `h0-value-v65` value model (the leaf) — `arch: residual` on encoding 3, the same architecture as
[`h0-value-v64`](#h0-value-v64): `h0-linear-v4`'s linear part unchanged plus a ReLU MLP residual with 32 hidden
units on the 961 standardized features and an 8-dimensional embedding per card and zone (13 zones), `scale` 60.
Its residual is three quarters of the trained network's (`w2`, `b2` scaled by 0.75: `trained_on.shrink` 0.75);
sweep 65 screened the halved form too (269 / 512 against this file's 270 / 512) and sent this one to the final.

## Provenance

Data: every search decision with two or more scored candidates of the box's teach52 / 54 / 56 / 57 / 59 / 60 / 61 /
62 / 63 games (36 864 games of the served search, 2.0 M training states from both seats), each encoded from the
decider's side, split by game (crc32) as for `h0-value-v64`. Targets: TD(λ 0.95) returns instead of the bare
result — four networks of `h0-value-v64`'s recipe, each trained on three quarters of the training games
(cross-fitted folds), score the states of the quarter they never saw, and each state's target mixes those values
of the game's later states with the result at the end. Training: `h0-value-v64`'s recipe (the squared error of
`60·tanh(pre)`, AdamW lr 1e-4, weight decay 1e-3, a moving average of the weights over one epoch) for 10 epochs on
those targets (bots thread probe `rb65`, trainer `train65.py`). On the 3 695 held-out games of those sets, at turn
starts (where the search uses the leaf), Brier score: this file 0.1890, the full network 0.1875, `h0-value-v64`
0.1973, `h0-linear-v4` 0.2162.

## Yardstick

Sweep 65 (engine `d49783c`, results `sweep65/` at `3fa4c97`), all 16 meta decks: `net=<this file>` vs `h0-value-v64`, both on
`h0:nodes=32000,horizon=3,k=8,tkill=10000,tkroll=8,hbcheck=2000,fuseguard=1,okill=15,hbk=16,alloc=world,threads=1,lostrank=4000,order=h0-order-v59,oorder=h0-order-v53,oopen=1,onext=40`:

- screen 270 / 512 = 0.527 (the halved network 269 / 512 = 0.525);
- final main 2 106 / 4 096 = 0.514, reverse 1 047 / 2 048 = 0.511, **pooled 3 153 / 6 144 = 0.513 [0.502, 0.524], +9.2 Elo** (adopted by the registered rule, ≥ 0.51);
- self-play throughput × 0.997.

sha256 `954ca78066262b462aab433ccd09a702958557e92106cd632e416549d27cbaf0`

Reach it with `net=h0-value-v65` (embedded like `h0-linear-v4`). `py/serve.py`'s defaults and the browser's
Full-strength bot scored their lines with it from brief YE to brief YF ([`h0-value-v66`](#h0-value-v66) since).

# `h0-value-v66`

The `h0-value-v66` value model (the leaf) — `arch: residual` on encoding 3, the same architecture as
[`h0-value-v65`](#h0-value-v65): `h0-linear-v4`'s linear part unchanged plus a ReLU MLP residual with 32 hidden
units on the 961 standardized features and an 8-dimensional embedding per card and zone (13 zones), `scale` 60.
Its residual is three quarters of the trained network's (`w2`, `b2` scaled by 0.75: `trained_on.shrink` 0.75);
sweep 66 screened the full form too (266 / 512 against this file's 268 / 512) and sent this one to the final.

## Provenance

Trained on the owner's box inside runbook 66 (`fit66.py`), with `h0-value-v65`'s recipe exactly: every search
decision with two or more scored candidates of the box's teach52 / 54 / 56 / 57 / 59 / 60 / 61 / 62 / 63 / 64 / 65
games (45 056 games of the served search — teach64 / 65 are the first a network leaf played —, 2.48 M states from
both seats), each encoded from the decider's side, split by game (crc32). Targets: TD(λ 0.95) returns from four
cross-fitted networks of `h0-value-v64`'s recipe; then 10 epochs of the squared error of `60·tanh(pre)` (AdamW lr
1e-4, weight decay 1e-3, a moving average of the weights over one epoch; best epoch 8). On the 4 527 held-out games
of those sets, at turn starts (where the search uses the leaf), Brier score: this file 0.1890, the full network
0.1868, `h0-value-v65` 0.1897, `h0-value-v64` 0.1982, `h0-linear-v4` 0.2179.

## Yardstick

Sweeps 66 and 66b (engine `d49783c`, results `sweep66/` at `cc9df7e`, `sweep66b/` at `950a567`), all 16 meta decks:
`net=<this file>` vs `h0-value-v65`, both on
`h0:nodes=32000,horizon=3,k=8,tkill=10000,tkroll=8,hbcheck=2000,fuseguard=1,okill=15,hbk=16,alloc=world,threads=1,lostrank=4000,order=h0-order-v59,oorder=h0-order-v53,oopen=1,onext=40`:

- screens 268 / 512 = 0.523 (sweep 66; the full network 266 / 512) and 282 / 512 = 0.551 (66b);
- finals main 4 121 / 8 192 = 0.503, reverse 2 094 / 4 096 = 0.511, **pooled 6 215 / 12 288 = 0.506 [0.498, 0.514],
  +4.0 Elo** (sweep 66 alone 0.505 → the confirm run; adopted by the registered rule, both runs combined ≥ 0.505);
- self-play throughput × 0.958 / × 1.031.

sha256 `facd1ed275de891b5ef6f683aa4c217d945bd3503a70d16b5ccf84763b0f7975`

Reach it with `net=h0-value-v66` (embedded like `h0-linear-v4`). `py/serve.py`'s defaults and the browser's
Full-strength bot scored their lines with it from brief YF to brief YJ ([`h0-value-v69`](#h0-value-v69) since).

# `h0-value-v69`

The `h0-value-v69` value model (the leaf) — `arch: residual` on encoding 3, the same architecture as
[`h0-value-v66`](#h0-value-v66): `h0-linear-v4`'s linear part unchanged plus a ReLU MLP residual with 32 hidden
units on the 961 standardized features and an 8-dimensional embedding per card and zone (13 zones), `scale` 60.
Its residual is three quarters of the trained network's (`w2`, `b2` scaled by 0.75: `trained_on.shrink` 0.75);
sweep 69 screened the full form too (236 / 512 against this file's 244 / 512) and sent this one to the final.

## Provenance

Trained on the owner's box inside runbook 69 (`fit69.py`, `fit66.py`'s code), with `h0-value-v66`'s recipe
exactly: every search decision with two or more scored candidates of the box's teach52 / 54 / 56 / 57 / 59 / 60 /
61 / 62 / 63 / 64 / 65 / 66 / 67 / 68 games (61 440 games of the served search — teach67 / 68 are the `onext=0`
bot's —, 4.27 M states from both seats, 3.41 M of them for training), each encoded from the decider's side, split
by game (crc32). Targets: TD(λ 0.95) returns from four cross-fitted networks of `h0-value-v64`'s recipe; then 10
epochs of the squared error of `60·tanh(pre)` (AdamW lr 1e-4, weight decay 1e-3, a moving average of the weights
over one epoch; best epoch 8). On the 6 185 held-out games of those sets, at turn starts (where the search uses
the leaf), Brier score: this file 0.1865, the full network 0.1847, `h0-value-v66` 0.1880, `h0-linear-v4` 0.2175.

## Yardstick

Sweeps 69 and 69b (engine `d49783c`, results `sweep69/` at `823f36b`, `sweep69b/` at `50bd78e`), all 16 meta decks:
`net=<this file>` vs `h0-value-v66`, both on `h0:nodes=32000,horizon=3,k=8,tkill=10000,tkroll=8,hbcheck=2000,fuseguard=1,okill=15,hbk=16,alloc=world,threads=1,lostrank=4000,order=h0-order-v59,oorder=h0-order-v53,oopen=1,onext=0`:

- screens 244 / 512 = 0.477 (sweep 69; the full network 236 / 512) and 266 / 512 = 0.520 (69b);
- finals main 3 893 / 7 680 = 0.507, reverse 1 855 / 3 584 = 0.518, **pooled 5 748 / 11 264 = 0.510 [0.502, 0.519], +7.2 Elo** (sweep 69 alone 0.510 → the confirm run; adopted by the registered rule, both runs combined ≥ 0.505);
- self-play throughput × 1.028 / × 1.007.

sha256 `8c30ae8632d9161444fda5b65c637d60977a02d40105a7b7ccf670d8e1f230a3`

Reach it with `net=h0-value-v69` (embedded like `h0-linear-v4`). `py/serve.py`'s defaults and the browser's
Full-strength bot scored their lines with it from brief YJ to brief YP ([`h0-value-v73`](#h0-value-v73) since).

# `h0-value-v73`

The `h0-value-v73` value model (the leaf) — `arch: residual` on encoding 3, the same architecture as
[`h0-value-v69`](#h0-value-v69): `h0-linear-v4`'s linear part unchanged plus a ReLU MLP residual with 32 hidden
units on the 961 standardized features and an 8-dimensional embedding per card and zone (13 zones), `scale` 60.
Its residual is three quarters of the trained network's (`w2`, `b2` scaled by 0.75: `trained_on.shrink` 0.75).

## Provenance

Trained on the owner's box inside runbook 73 (`fit73.py`, `fit66.py`'s code), with `h0-value-v69`'s recipe
exactly: every search decision with two or more scored candidates of the box's eighteen teach archives teach52 …
teach72 (94 208 games of the served search — teach72, 8 192 of them, played on `main`'s play-reaction order of
10-28 and with the leaf's own mulligan —, 6.59 M states from both seats, 5.25 M of them for training), each encoded
from the decider's side, split by game (crc32). Targets: TD(λ 0.95) returns from four cross-fitted networks of
`h0-value-v64`'s recipe; then 10 epochs of the squared error of `60·tanh(pre)` (AdamW lr 1e-4, weight decay 1e-3,
a moving average of the weights over one epoch; best epoch 10). On the 9 489 held-out games of those sets, at turn
starts (where the search uses the leaf), Brier score: this file 0.1853, the full network 0.1832, `h0-value-v69`
0.1873, `h0-linear-v4` 0.2208.

## Yardstick

Sweep 73 (engine `c30242d`, results `sweep73/` at `30f93be`), all 16 meta decks: `net=<this file>` vs
`h0-value-v69`, both on `h0:nodes=32000,horizon=3,k=8,tkill=10000,tkroll=8,hbcheck=2000,fuseguard=1,okill=15,hbk=16,alloc=world,threads=1,lostrank=4000,order=h0-order-v59,oorder=h0-order-v53,oopen=1,onext=0,deal=block,mull=leaf,mulls=256`
(the leaf in both roles: the search's and the mulligan's):

- screen 252 / 512 = 0.492;
- final main 1 873 / 3 584 = 0.523, reverse 1 052 / 2 048 = 0.514, **pooled 2 925 / 5 632 = 0.519 [0.506, 0.532], +13.5 Elo** (adopted directly by the registered rule, ≥ 0.51; the early stop settled at look 11);
- self-play throughput × 1.04.

sha256 `5df505c67336e0c25bb9d8b24b3713e6d215b216ec80d926dc264eb1a9700efd`

Reach it with `net=h0-value-v73` (embedded like `h0-linear-v4`). `py/serve.py`'s defaults and the browser's
Full-strength bot scored their lines with it from brief YP to brief YQ ([`h0-value-v75`](#h0-value-v75) since).

# `h0-value-v75`

The `h0-value-v75` value model (the leaf) — `arch: residual` on encoding 3, the same architecture as
[`h0-value-v73`](#h0-value-v73): `h0-linear-v4`'s linear part unchanged plus a ReLU MLP residual with 32 hidden
units on the 961 standardized features and an 8-dimensional embedding per card and zone (13 zones), `scale` 60.
Its residual is three quarters of the trained network's (`w2`, `b2` scaled by 0.75: `trained_on.shrink` 0.75).

## Provenance

Trained on the owner's box inside runbook 75 (`fit75.py`, `fit66.py`'s code), with `h0-value-v73`'s recipe
exactly, on two kinds of rows: every search decision with two or more scored candidates of the box's twenty teach
archives teach52 … teach74 (110 592 games of the served search), and — new — of sweep 74's 4 864 recorded games
(brief YO: the served stack against its two candidates, both seats; 346 747 states), each encoded from the
decider's side, split by game (crc32). Targets: TD(λ 0.95) returns from four cross-fitted networks of
`h0-value-v64`'s recipe (6.46 M training rows); then 10 epochs of the squared error of `60·tanh(pre)` (AdamW lr
1e-4, weight decay 1e-3, a moving average of the weights over one epoch; best epoch 10). On the 11 635 held-out
games of those sets, at turn starts (where the search uses the leaf), Brier score: this file 0.1835, the full
network 0.1812, `h0-value-v73` 0.1846, `h0-linear-v4` 0.2214; on teach74's held-out games this file 0.1781,
`h0-value-v73` 0.1799.

## Yardstick

Sweep 75 (engine `bcfb6cd`, results `sweep75/` at `fcd84a4`), all 16 meta decks: `net=<this file>` vs
`h0-value-v73`, both on `h0:nodes=32000,horizon=3,k=8,tkill=10000,tkroll=8,hbcheck=2000,fuseguard=1,okill=15,hbk=16,alloc=world,threads=1,lostrank=4000,order=h0-order-v59,oorder=h0-order-v53,oopen=1,onext=0,deal=block,mull=leaf,mulls=256`
(the leaf in both roles: the search's and the mulligan's):

- screen 264 / 512 = 0.516 (the same network without the sweep's games: 241 / 512 = 0.471);
- final 3 113 / 6 144 = 0.5067 (+4.6 Elo); the confirm run 75b (seed 2, results `sweep75b/` at `19a6fda`) 2 607 / 5 120 = 0.5092; both runs combined 5 720 / 11 264 = 0.5078 (+5.4 Elo);
- self-play throughput × 1.08 over both runs.

sha256 `80aa6a58653ecb2f0673f490d0c54ebd2302fec1b28778de1ca266df16ca6bb7`

Reach it with `net=h0-value-v75` (embedded like `h0-linear-v4`). `py/serve.py`'s defaults and the browser's
Full-strength bot scored their lines with it from brief YQ to brief YR ([`h0-value-v77`](#h0-value-v77) since).

# `h0-value-v77`

The `h0-value-v77` value model (the leaf) — `arch: residual` on encoding 3, the same architecture as
[`h0-value-v75`](#h0-value-v75): `h0-linear-v4`'s linear part unchanged plus a ReLU MLP residual with 32 hidden
units on the 961 standardized features and an 8-dimensional embedding per card and zone (13 zones), `scale` 60.
Its residual is three quarters of the trained network's (`w2`, `b2` scaled by 0.75: `trained_on.shrink` 0.75).

## Provenance

Trained on the owner's box inside runbook 77 (`fit77.py`, `fit66.py`'s code), with `h0-value-v75`'s recipe
exactly, on two kinds of rows: every search decision with two or more scored candidates of the box's twenty-two
teach archives teach52 … teach76 (134 144 games of the served search), and of the recorded games of sweeps 74,
75, 75b, 76 and 76b (29 952 games: the served stack against its candidates, both seats; 2 132 500 states), each
encoded from the decider's side, split by game (crc32). Targets: TD(λ 0.95) returns from four cross-fitted
networks of `h0-value-v64`'s recipe (9.22 M training rows); then 10 epochs of the squared error of `60·tanh(pre)`
(AdamW lr 1e-4, weight decay 1e-3, a moving average of the weights over one epoch; best epoch 10). On the 16 484
held-out games of those sets, at turn starts (where the search uses the leaf), Brier score: this file 0.1837, the
full network 0.1808, `h0-value-v75` 0.1848, `h0-value-v73` 0.1859, `h0-linear-v4` 0.2251; on teach76's held-out
games this file 0.1857, `h0-value-v75` 0.1867.

## Yardstick

Sweep 77 (engine `bcfb6cd`, results `sweep77/` at `bff8535`), all 16 meta decks: `net=<this file>` vs
`h0-value-v75`, both on `h0:nodes=32000,horizon=3,k=8,tkill=10000,tkroll=8,hbcheck=2000,fuseguard=1,okill=15,hbk=16,alloc=world,threads=1,lostrank=4000,order=h0-order-v59,oorder=h0-order-v53,oopen=1,onext=0,deal=block,mull=leaf,mulls=256`
(the leaf in both roles: the search's and the mulligan's):

- screen 279 / 512 = 0.545 (the same network trained for 20 epochs: 274 / 512 = 0.535);
- final 3 131 / 6 144 = 0.5096 (+6.7 Elo); the confirm run 77b (seed 4, results `sweep77b/` at `6099572`) 3 102 /
  6 144 = 0.5049; both runs combined 6 233 / 12 288 = 0.5072 (+5.0 Elo);
- self-play throughput × 1.08 over both runs.

sha256 `3a523d5703c278e06d94d9c153bac496ed3cfd6a556dcfbbc02bafe20ffe3388`

Reach it with `net=h0-value-v77` (embedded like `h0-linear-v4`). `py/serve.py`'s defaults and the browser's
Full-strength bot scored their lines with it from brief YR to brief YS ([`h0-value-v83`](#h0-value-v83) since).

# `h0-value-v83`

The `h0-value-v83` value model (the leaf) — `arch: residual` on encoding 3, the same architecture as
[`h0-value-v77`](#h0-value-v77): `h0-linear-v4`'s linear part unchanged plus a ReLU MLP residual with 32 hidden
units on the 961 standardized features and an 8-dimensional embedding per card and zone (13 zones), `scale` 60.
Its residual is three quarters of the trained network's (`w2`, `b2` scaled by 0.75: `trained_on.shrink` 0.75).

## Provenance

Trained on the owner's box inside runbook 83 (`fit83.py`, `fit66.py`'s code), with `h0-value-v77`'s recipe on
newer rows. Targets: TD(λ 0.95) returns from four cross-fitted networks of `h0-value-v64`'s recipe on every
search decision with two or more scored candidates of the box's thirteen teach archives teach70 … teach82
(113 664 games of the served search) and of the recorded games of sixteen sweeps, 74 … 82b (103 680 games: the
served stack against its candidates, both seats; 7 387 993 states), each encoded from the decider's side, split by
game (crc32) (12.35 M training rows); then 10 epochs of the squared error of `60·tanh(pre)` (AdamW lr 1e-4, weight
decay 1e-3, a moving average of the weights over one epoch; best epoch 10) on the rows of teach76 … teach82
(64 512 games) and of all sixteen sweeps. On the 21 817 held-out games of those sets, at turn starts (where the
search uses the leaf), Brier score: this file 0.1827, the full network 0.1794, `h0-value-v77` 0.1844,
`h0-value-v75` 0.1857, `h0-linear-v4` 0.2299; on teach82's held-out games this file 0.1858, `h0-value-v77` 0.1873.

## Yardstick

Sweep 83 (engine `bcfb6cd`, results `sweep83/` at `4d69833`), all 16 meta decks: `net=<this file>` vs
`h0-value-v77`, both on `h0:nodes=32000,horizon=3,k=8,tkill=10000,tkroll=8,hbcheck=2000,fuseguard=1,okill=15,hbk=16,alloc=world,threads=1,lostrank=4000,order=h0-order-v59,oorder=h0-order-v53,oopen=1,onext=0,deal=block,mull=leaf,mulls=256`
(the leaf in both roles: the search's and the mulligan's):

- screen 255 / 512 = 0.498 (the same recipe on every teach archive from teach70 on: 246 / 512 = 0.480);
- final 2 847 / 5 632 = 0.5055 (+3.8 Elo; early stop at look 11 of 12); the confirm run 83b (seed 10, results
  `sweep83b/` at `25c4a88`) 3 109 / 6 144 = 0.5060; both runs combined 5 956 / 11 776 = 0.5058 (+4.0 Elo);
- self-play throughput × 0.99 over both runs.

sha256 `9b9aeb16087cfd17c3c949a5de515cdb8a6a9a3fac7cd208ab4ffb2c80806263`

Reach it with `net=h0-value-v83` (embedded like `h0-linear-v4`). `py/serve.py`'s defaults and the browser's
Full-strength bot scored their lines with it from brief YS to brief YU ([`h0-value-v87`](#h0-value-v87) since).

# `h0-value-v87`

The `h0-value-v87` value model (the leaf) — `arch: residual` on encoding 3, the same architecture as
[`h0-value-v83`](#h0-value-v83): `h0-linear-v4`'s linear part unchanged plus a ReLU MLP residual with 32 hidden
units on the 961 standardized features and an 8-dimensional embedding per card and zone (13 zones), `scale` 60.
Its residual is three quarters of the trained network's (`w2`, `b2` scaled by 0.75: `trained_on.shrink` 0.75).

## Provenance

Trained on the owner's box inside runbook 87 (`fit87.py`, `fit66.py`'s code), with `h0-value-v83`'s recipe on
newer rows and on every rows folder the box kept (`h0-value-v83`: the recent ones). Targets: TD(λ 0.95) returns from
four cross-fitted networks of `h0-value-v64`'s recipe on every search decision with two or more scored candidates
of the box's nine teach archives teach70, teach71 and teach80 … teach86 (73 728 games of the served search) and of
the recorded games of twenty-three sweeps, 74 … 86b (154 368 games: the served stack against its candidates, both
seats; 11 013 236 states), each encoded from the decider's side, split by game (crc32) (12.97 M training rows);
then 10 epochs of the squared error of `60·tanh(pre)` (AdamW lr 1e-4, weight decay 1e-3, a moving average of the
weights over one epoch; best epoch 10) on the rows of all nine teach archives and all twenty-three sweeps. On the
22 921 held-out games of those sets, at turn starts (where the search uses the leaf), Brier score: this file
0.1839, the full network 0.1805, `h0-value-v83` 0.1844, `h0-value-v77` 0.1861, `h0-linear-v4` 0.2309; on teach86's
held-out games this file 0.1794, `h0-value-v83` 0.1813.

## Yardstick

Sweep 87 (engine `bcfb6cd`, results `sweep87/` at `34b6118`), all 16 meta decks: `net=<this file>` vs
`h0-value-v83`, both on `h0:nodes=32000,horizon=3,k=8,tkill=10000,tkroll=8,hbcheck=2000,fuseguard=1,okill=15,hbk=16,alloc=world,threads=1,lostrank=4000,order=h0-order-v59,oorder=h0-order-v53,oopen=1,onext=0,deal=block,mull=leaf,mulls=256`
(the leaf in both roles: the search's and the mulligan's):

- screen 253 / 512 = 0.494 (the same recipe on the rows of teach82 … and of every sweep: 251 / 512 = 0.490);
- final 3 089 / 6 144 = 0.5028 (+1.9 Elo; full length); the confirm run 87b (seed 14, results `sweep87b/` at
  `86e8e46`) 2 142 / 4 096 = 0.5229 (early stop at look 8 of 12); both runs combined 5 231 / 10 240 = 0.5108
  (+7.5 Elo);
- self-play throughput × 0.98 over both runs.

sha256 `f03ee1960e7fd268df168fe282fa1b9d11116612a8330c8ddf473f72d23a5bd0`

Reach it with `net=h0-value-v87` (embedded like `h0-linear-v4`). `py/serve.py`'s defaults and the browser's
Full-strength bot scored their lines with it from brief YU to brief YY ([`h0-value-v89`](#h0-value-v89) since).

# `h0-value-v89`

The `h0-value-v89` value model (the leaf) — `arch: residual` on encoding 3, the same architecture as
[`h0-value-v87`](#h0-value-v87): `h0-linear-v4`'s linear part unchanged plus a ReLU MLP residual with 32 hidden
units on the 961 standardized features and an 8-dimensional embedding per card and zone (13 zones), `scale` 60.
Its residual is three quarters of the trained network's (`w2`, `b2` scaled by 0.75: `trained_on.shrink` 0.75).

## Provenance

Trained on the owner's box inside runbook 89 (`fit89.py`, `fit66.py`'s code), with `h0-value-v87`'s recipe on
newer rows and on every rows folder the box kept. Targets: TD(λ 0.95) returns from four cross-fitted networks of
`h0-value-v64`'s recipe on every search decision with two or more scored candidates of the box's seven teach
archives teach70, teach71 and teach84 … teach88 (56 320 games of the served search) and of the recorded games of
twenty-six sweeps, 74 … 88 (173 824 games: the served stack against its candidates, both seats; 12 409 983
states), each encoded from the decider's side, split by game (crc32) (13.09 M training rows); then 10 epochs of
the squared error of `60·tanh(pre)` (AdamW lr 1e-4, weight decay 1e-3, a moving average of the weights over one
epoch; best epoch 10) on the rows of all seven teach archives and all twenty-six sweeps. On the 23 127 held-out
games of those sets, at turn starts (where the search uses the leaf), Brier score: this file 0.1836, the full
network 0.1802, `h0-value-v87` 0.1837, `h0-value-v83` 0.1842, `h0-linear-v4` 0.2305; on teach88's held-out games
this file 0.1842, `h0-value-v87` 0.1844.

## Yardstick

Sweep 89 (engine `bcfb6cd`, results `sweep89/` at `f70c420`), all 16 meta decks: `net=<this file>` vs
`h0-value-v87`, both on `h0:nodes=32000,horizon=3,k=8,tkill=10000,tkroll=8,hbcheck=2000,fuseguard=1,okill=15,hbk=16,alloc=world,threads=1,lostrank=4000,order=h0-order-v59,oorder=h0-order-v53,oopen=1,onext=0,deal=block,mull=leaf,mulls=256`
(the leaf in both roles: the search's and the mulligan's):

- screen 264 / 512 = 0.516 (the same recipe on the rows of teach84 … and of every sweep: 254 / 512 = 0.496);
- final 3 146 / 6 144 = 0.5120 (+8.4 Elo; full length);
- self-play throughput × 1.07.

sha256 `7f1b0200eb9338c309070d71a36b378bce41eca303876f0d0233fd5a1e6c7227`

Reach it with `net=h0-value-v89` (embedded like `h0-linear-v4`). `py/serve.py`'s defaults and the browser's
Full-strength bot scored their lines with it from brief YY to brief ZC ([`h0-value-v92`](#h0-value-v92) since).

# `h0-value-v92`

The `h0-value-v92` value model (the leaf) — `arch: residual` on encoding 3, the same architecture as
[`h0-value-v89`](#h0-value-v89): `h0-linear-v4`'s linear part unchanged plus a ReLU MLP residual with 32 hidden
units on the 961 standardized features and an 8-dimensional embedding per card and zone (13 zones), `scale` 60.
Its residual is three quarters of the trained network's (`w2`, `b2` scaled by 0.75: `trained_on.shrink` 0.75).

## Provenance

Trained on the owner's box inside runbook 92 (`fit92.py`, `fit66.py`'s code), with `h0-value-v89`'s recipe on
newer rows and on every rows folder the box kept. Targets: TD(λ 0.95) returns from four cross-fitted networks of
`h0-value-v64`'s recipe on every search decision with two or more scored candidates of the box's four teach
archives teach70, teach71, teach90 and teach91 (31 744 games of the served search) and of the recorded games of
thirty sweeps, 74 … 91b (204 800 games: the served stack against its candidates, both seats; 14 625 693 states),
each encoded from the decider's side, split by game (crc32) (13.46 M training rows); then 10 epochs of the squared
error of `60·tanh(pre)` (AdamW lr 1e-4, weight decay 1e-3, a moving average of the weights over one epoch; best
epoch 10) on the rows of all four teach archives and all thirty sweeps. On the 23 763 held-out games of those
sets, at turn starts (where the search uses the leaf), Brier score: this file 0.1834, the full network 0.1801,
`h0-value-v89` 0.1837, `h0-value-v87` 0.1837, `h0-linear-v4` 0.2302; on teach91's held-out games this file 0.1833,
`h0-value-v89` 0.1839.

## Yardstick

Sweep 92 (engine `bcfb6cd`, results `sweep92/` at `7c3e5f9`), all 16 meta decks: `net=<this file>` vs
`h0-value-v89`, both on `h0:nodes=32000,horizon=3,k=8,tkill=10000,tkroll=8,hbcheck=2000,fuseguard=1,okill=15,hbk=16,alloc=world,threads=1,lostrank=4000,order=h0-order-v59,oorder=h0-order-v53,oopen=1,onext=0,deal=block,mull=leaf,mulls=256`
(the leaf in both roles: the search's and the mulligan's):

- screen 250 / 512 = 0.488 (the same recipe on the rows of teach90 … and of every sweep: 239 / 512 = 0.467);
- final 3 096 / 6 144 = 0.5039 (+2.7 Elo; full length); the confirm run 92b (seed 19, results `sweep92b/` at
  `f9930aa`) 3 142 / 6 144 = 0.5114 (full length); both runs combined 6 238 / 12 288 = 0.5076
  (+5.3 Elo);
- self-play throughput × 1.04 over both runs.

sha256 `7f66f7e06001632ba70f7de9197cbf5c4a72a280c05fc65a52daa8ce11ace79f`

Reach it with `net=h0-value-v92` (embedded like `h0-linear-v4`). `py/serve.py`'s defaults and the browser's
Full-strength bot scored their lines with it from brief ZC to brief ZD ([`h0-value-v97`](#h0-value-v97) since).

# `h0-value-v97`

The `h0-value-v97` value model (the leaf) — `arch: residual` on encoding 3, the same architecture as
[`h0-value-v92`](#h0-value-v92): `h0-linear-v4`'s linear part unchanged plus a ReLU MLP residual with 32 hidden
units on the 961 standardized features and an 8-dimensional embedding per card and zone (13 zones), `scale` 60.
Its residual is three quarters of the trained network's (`w2`, `b2` scaled by 0.75: `trained_on.shrink` 0.75).

## Provenance

Trained on the owner's box inside runbook 97 (`fit97.py`, `fit66.py`'s code), with `h0-value-v92`'s recipe on
newer rows, as many as the box's memory holds. Targets: TD(λ 0.95) returns from four cross-fitted networks of
`h0-value-v64`'s recipe on every search decision with two or more scored candidates of six of the box's teach
archives, teach70 and teach92 … teach96 (43 008 games of the served search), and of the recorded games of
twenty-six sweeps, 80b … 96 (181 248 games: the served stack against its candidates, both seats; 12 966 046
states), each encoded from the decider's side, split by game (crc32) (12.79 M training rows); then 10 epochs of
the squared error of `60·tanh(pre)` (AdamW lr 1e-4, weight decay 1e-3, a moving average of the weights over one
epoch; best epoch 10) on the rows of all six teach archives and all twenty-six sweeps. On the 22 501 held-out
games of those sets, at turn starts (where the search uses the leaf), Brier score: this file 0.1833, the full
network 0.1804, `h0-value-v92` 0.1834, `h0-value-v89` 0.1834, `h0-linear-v4` 0.2291; on teach96's held-out games
this file 0.1842, `h0-value-v92` 0.1839.

## Yardstick

Sweep 97 (engine `bcfb6cd`, results `sweep97/` at `451ba6c`), all 16 meta decks: `net=<this file>` vs
`h0-value-v92`, both on `h0:nodes=32000,horizon=3,k=8,tkill=10000,tkroll=8,hbcheck=2000,fuseguard=1,okill=15,hbk=16,alloc=world,threads=1,lostrank=4000,order=h0-order-v59,oorder=h0-order-v53,oopen=1,onext=0,deal=block,mull=leaf,mulls=256`
(the leaf in both roles: the search's and the mulligan's):

- screen 260 / 512 = 0.508 (the same recipe on the rows of teach92 … and of every sweep: 257 / 512 = 0.502);
- final 2 895 / 5 632 = 0.5140 (+9.7 Elo; early stop at look 11 of 12);
- self-play throughput × 1.02.

sha256 `057d9f72580ccee48401c0973238fb5f10bffea5a499ede46932ef26e165cead`

Reach it with `net=h0-value-v97` (embedded like `h0-linear-v4`). `py/serve.py`'s defaults and the browser's
Full-strength bot scored their lines with it from brief ZD to brief ZE ([`h0-value-v106`](#h0-value-v106) since).

# `h0-value-v106`

The `h0-value-v106` value model (the leaf) — `arch: residual` on encoding 3, the architecture of
[`h0-value-v97`](#h0-value-v97) on a wider card list: its linear part is `h0-linear-v4`'s on a card list widened from
245 to 410 ids (every Forestcraft, Portalcraft and Abysscraft card of the rotation and the tokens they make; a new id
starts from the weights of index 0, the slot every unknown card shared), plus a ReLU MLP residual with 32 hidden units
on the 961 standardized features and an 8-dimensional embedding per card and zone (410 ids, 13 zones), `scale` 60.
Its residual is three quarters of the trained network's (`w2`, `b2` scaled by 0.75: `trained_on.shrink` 0.75).

## Provenance

Trained on the owner's box inside runbook 106 (`fit106.py`, `fit66.py`'s code on the widened card list) on the rows of
the teach archives teach92 … teach97, teach99, teach100 and teach105 (teach105: 14 336 games with Forestcraft and
Portalcraft exploring decks) and of the recorded games of seventeen sweeps, 87 … 100 — every rows folder of the run but
teach70's (26 folders). Targets: TD(λ 0.95) returns from four cross-fitted networks of `h0-value-v64`'s recipe (11 740 860
rows); 10 epochs, best epoch 10. Brier score at the turn starts of the held-out games of the 16 meta decks' teach sets
(94 970 turn starts, the run's gate): the full network 0.1828, `leaf100`'s network 0.1827, `h0-linear-v4` 0.2303; at all
333 538 held-out turn starts this file 0.1702, `leaf100q` 0.1722, `h0-value-v97` 0.1789; at the exploration games'
turn starts (teach99, teach100, teach105) this file 0.0990, `leaf100q` 0.1125, `h0-value-v97` 0.1565.

## Yardstick

Sweep 106 (engine `bcfb6cd`, results `sweep106/` at `2229409`), all 16 meta decks: `net=<this file>` vs `leaf100q` (the
box's leaf since sweep 100, never served; +2.9 Elo against `h0-value-v97` in sweep 100, 3 072 games), both on
`h0:nodes=32000,horizon=3,k=8,tkill=10000,tkroll=8,hbcheck=2000,fuseguard=1,okill=15,hbk=16,alloc=world,threads=1,lostrank=4000,order=h0-order-v59,oorder=h0-order-v53,oopen=1,onext=0,deal=block,mull=leaf,mulls=256`
(the leaf in both roles: the search's and the mulligan's):

- screen 260 / 512 = 0.508 (the same recipe on every rows folder: 255 / 512 = 0.498);
- final 2 091 / 4 096 = 0.5105 (+7.3 Elo; main 1 310 / 2 560, reverse 781 / 1 536; early stop at look 8);
- self-play throughput × 1.035.

sha256 `35ec3dcaa81596e804f735eb55cb7ad924582b0e668e5b3d43ade85509235089`

Reach it with `net=h0-value-v106` (embedded like `h0-linear-v4`). `py/serve.py`'s defaults and the browser's
Full-strength bot scored their lines with it from brief ZE to brief X19 ([`h0-value-v107`](#h0-value-v107) since).

# `h0-value-v107`

The `h0-value-v107` value model (the leaf) — `arch: residual` on encoding 3, the same architecture as
[`h0-value-v106`](#h0-value-v106). Copied byte-for-byte from `results/endpts/h0-value-v107.json`.

## Provenance

96 600 quick games of 2026-12-22 with the lists of the RAGE JCS 2026 Season 3 finals. Only the rows of
the cards 10401120, 10474110, 10571110, 10572110, 10702110, 10803110, 10971120 differ from
`h0-value-v106`. Every position without those seven cards keeps its value bit for bit, so the 16
meta lists play against each other exactly as with `h0-value-v106`. `pro-sword-maya` showed no gain
and stays as it is.

## Yardstick

On the owner's PC the trained bot beat today's Full strength 0.521 over 2 640 deals with
`pro-forest-lind` and `pro-portal-lind` (z 3.2).

sha256 `0c048567263fb466840253b88fbc62ede85acf4e9e76f68a636b8b5147adbd4b`

Reach it with `net=h0-value-v107`. `py/serve.py`'s defaults and the browser's Full-strength bot scored
their lines with it from brief X19 to brief X24 ([`h0-value-v108`](#h0-value-v108) since).

# `h0-value-v108`

The `h0-value-v108` value model (the leaf) — `arch: residual` on encoding 3, the same architecture as
[`h0-value-v107`](#h0-value-v107). Copied byte-for-byte from `results/endpts/h0-value-v108.json`.

## Provenance

184 800 quick games of 2026-12-24 between the 60 different lists of the World Grand Prix 2026
(type weights half by tournament share, half equal; 30 % of the sides with one to four other legal
cards). All weights tuned from the "every card" networks (651 names: every card and token of
`main`). Targets = mixture of the networks' judgement of the later turn ends of the same game and
the result (lambda 0.7).

## Yardstick

Against the bot of #251 on the 60 lists (both seats, as of 2026-12-24 noon): full strength 55.7 % of
228 deals (standard error 2.2), with 4 000 steps 59.4 % of 165 (2.6), quick 64.6 % of 1 040 (1.0);
quick with homemade lists 60 % (1.0), with Aggro Dragon 49 % and Crystal Rune 47 % (2.1).

sha256 `e3fe7ff49105b84b3203417a78ed6c8188bcb9f107e1618d46d0f07950b7d37b`

Reach it with `net=h0-value-v108`. `py/serve.py`'s defaults and the browser's Full-strength bot scored
their lines with it from brief X24 until brief X41 ([`h0-value-v110`](#h0-value-v110) since).

# `h0-own-v2`

The `h0-own-v2` own-side endpts leaf (`net=` / `mix.own_net=`). Same residual architecture as
`h0-own-v1`. Copied byte-for-byte from `results/endpts/h0-own-v2.json`.

## Provenance

96 600 quick games of 2026-12-22 with the lists of the RAGE JCS 2026 Season 3 finals. Only the rows of
the cards 10401120, 10474110, 10571110, 10572110, 10702110, 10803110, 10971120 differ from
`h0-own-v1`. Positions without those seven cards keep the own-side value bit for bit.

sha256 `c5bbb9ec2c2e274531ee726b70b39f7df5432a7af356a7024281d664957dba2b`

Reach it with `net=h0-own-v2` (embedded like `h0-own-v1`). `h0-endpts-v3` and `h0-endpts-quick-v2`
named `own_net=h0-own-v2` from brief X19 to brief X24 ([`h0-own-v3`](#h0-own-v3) since).

# `h0-own-v3`

The `h0-own-v3` own-side endpts leaf (`net=` / `mix.own_net=`). Same residual architecture as
`h0-own-v2`. Copied byte-for-byte from `results/endpts/h0-own-v3.json`.

## Provenance

Same 184 800 World Grand Prix games and training recipe as [`h0-value-v108`](#h0-value-v108).

sha256 `d155cdc97818db7983e14f77acd3d00ffd4f7fbedc8a37c3ce16b30e3f9762ce`

Reach it with `net=h0-own-v3` (embedded like `h0-own-v1`). `h0-endpts-v4` and `h0-endpts-quick-v3`
named `own_net=h0-own-v3` from brief X24 until brief X41 ([`h0-own-v4`](#h0-own-v4) since).

# `h0-order-v53`

The `h0-order-v53` move-ordering model — not a value leaf; same `net.json` format as `h0-linear-v4` (linear on 961 encoding-3 features, 245-id vocab, 13 zones). Used only where search ranks one-step values (`order=`); line scores still use the built-in value leaf.

The engine also accepts `arch: residual` on encoding 3 (linear pre-activation plus a small ReLU MLP residual on zone-wise embeddings; see `docs/engine-api.md` "Learned value"). The committed residual order file is [`h0-order-v59`](#h0-order-v59); train others offline and pass `order=<path>` like a linear order net.

## Provenance

Data: teach52 (the served search's per-candidate scores). Training: listwise softmax on each decision's candidates, τ 3, λ 0.001 (results `run53`, commit `1350405`). On teach52's held-out games vs v4 as order net: top-1 0.592 (v4 0.536), recall@4 0.872 (0.804), regret 2.52 (4.18) (`run53/FIT.md`).

## Yardstick

`order=<this file>,oorder=1` on the sweep-53 served spec (`h0:nodes=32000,horizon=3,k=8,tkill=10000,tkroll=8,hbcheck=2000,fuseguard=1,okill=8,hbk=16,alloc=world,threads=1`) vs that spec alone, all 16 meta decks (engine `99e0775`, results `8954a03`):

- main 831 / 1 536 = 0.541, reverse 551 / 1 024 = 0.538;
- **pooled 1 382 / 2 560 = 0.540 [0.520, 0.559], +27.7 Elo**;
- throughput × 0.933 (ordering costs ≈ 7 % per game).

As a value leaf (`net=`) on the same yardstick it screened 0.492 at × 0.74 speed — not shipped for play strength.

sha256 `4b3988c9187ae0d5782ab0600b8e2308760fb530a0fb7012a84a7a1d1ca9328c`

Reach it with `order=builtin` or `order=h0-order-v53` (embedded like `h0-linear-v4`). `py/serve.py` defaults and the browser's Full-strength bot used `oorder=h0-order-v53` for the opponent's replies since brief YA until brief ZL (`oorder=h0-order-v59`, `osteps=12`); the bot's own turn uses [`h0-order-v59`](#h0-order-v59).

# `h0-order-v59`

The `h0-order-v59` move-ordering model — `arch: residual` on encoding 3 (`docs/engine-api.md` "Learned value"):
`h0-order-v53`'s linear part unchanged (same features, standardization, vocab and zones) plus a ReLU MLP residual
with 64 hidden units on the 961 standardized features and an 8-dimensional embedding per card and zone (245-id
vocab, 13 zones), `scale` 60. Used only where search ranks one-step values; line scores still use the built-in
value leaf.

## Provenance

Data: the search's per-candidate scores in teach52 (4 096 games), teach54 (2 048) and teach56 (2 048): 2 693 793
rows, split by game (crc32: training 2 152 770, validation 273 470, test 267 553 rows). Training: listwise softmax on
each decision's candidates, τ 3, from `h0-order-v53`, 20 epochs, seed 2, best epoch 10 by validation regret (bots
thread probe `cap57`, trainer `mlp57b.py` — the file's `trained_on.probe` reads `cap57b` — model `M525456-s2`).
On the test games: regret × 0.797 of `h0-order-v53`'s (teach52 0.809, teach54 0.760, teach56 0.805), top-1 0.624
(v53 0.589), recall@4 0.894 (0.869).

## Yardstick

Sweep 59 (engine `2e529fb`, results `sweep59/` at `cf0b817`), all 16 meta decks: `order=<this file>,oorder=<h0-order-v53>`
vs `order=<h0-order-v53>,oorder=1`, both on
`h0:nodes=32000,horizon=3,k=8,tkill=10000,tkroll=8,hbcheck=2000,fuseguard=1,okill=8,hbk=16,alloc=world,threads=1,lostrank=4000,oopen=1,onext=40`:

- main 1 039 / 2 048 = 0.507, reverse 540 / 1 024 = 0.527;
- **pooled 1 579 / 3 072 = 0.514 [0.496, 0.532], +9.7 Elo** (adopted by the registered rule, ≥ 0.51 on the full
  final);
- self-play throughput × 0.937.

On both sides (`oorder=1`) a sibling network (sweep 57, trained without teach56) measured −7.9 Elo: it orders the
bot's own turn only.

sha256 `fdba85d155738881310d714c24ef987cc253fe21fc6d31ca08066d21600ba346`

Reach it with `order=h0-order-v59` (embedded like `h0-order-v53`). `py/serve.py`'s defaults and the browser's
Full-strength bot used `order=h0-order-v59,oorder=h0-order-v59,osteps=12` from brief ZL until brief X41
([`h0-order-v60`](#h0-order-v60) since; `oorder=h0-order-v53` before that, since brief YA).

# `mulligan-v1`

The `mulligan-v1` opening keep table (engine format version 1). Documented in `docs/engine-api.md` "Learned mulligan".

## Provenance

Data: `mull1`, the random-keep run behind sweep 13 (`py/mulligan.py data` + `fit`); z ≥ 1.5 departures from the cost ≥ 4 rule.

Yardstick: sweep 13 pooled 0.521 [0.509, 0.534] / +14.9 Elo vs `mull=rule` on the 16-deck meta pool (6 144 games per candidate). This was the built-in table until `mulligan-v2` shipped. Reach it with `h0:mull=engine/models/mulligan-v1.json`.

sha256 `a500fb7b44ca41ca3c5c4733dace9bf7c230ffda5aafc9a8eaa95a71d16e4e68`

## Rule

Committed files are immutable measured artifacts — a new table is a new file (`mulligan-v2`, …) and becomes the default only after it beats the current default on the registered sweep rule; never regenerate a committed file in place.

# `mulligan-v2`

The `mulligan-v2` opening keep table (engine format version 1). Documented in `docs/engine-api.md` "Learned mulligan".

## Provenance

Data: `mull1` + `mull2` pooled via the shrinkage learner (`py/mulligan.py shrink`, empirical Bayes by rule group).

Yardstick: sweep 46 pooled 0.5094 [0.4999, 0.5188] / +6.5 Elo vs `mulligan-v1` on the 16-deck meta pool (10 752 final games). This was the built-in table until `mulligan-v3` shipped. Reach it with `h0:mull=engine/models/mulligan-v2.json`.

sha256 `efbb96a0efac5cc9e9298e2e1bdbcb84fd0605cc47f13d29fa1f4f7374c6dde5`

## Rule

Committed files are immutable measured artifacts — a new table is a new file (`mulligan-v3`, …) and becomes the default only after it beats the current default on the registered sweep rule; never regenerate a committed file in place.

# `mulligan-v3`

The `mulligan-v3` opening keep table (engine format version 1). Documented in `docs/engine-api.md` "Learned mulligan".

## Provenance

Data: `mull1` + `mull2` + `mull3` pooled via the shrinkage learner (`py/mulligan.py shrink --tags mull1 mull2 mull3 --fresh-only meta-haven-amulet meta-haven-evo meta-haven-kukishiro`, empirical Bayes by rule group).

Yardstick: sweep 51 pooled 0.5060 [0.4944, 0.5176] / +4.2 Elo vs `mulligan-v2` on the 16-deck meta pool (7 168 final games). This is the built-in table since this PR.

sha256 `6bb27768999e896443672ce6f82098ae2a76947b07be5fc94fb42fd7dbce01e7`

## Rule

Committed files are immutable measured artifacts — a new table is a new file (`mulligan-v4`, …) and becomes the default only after it beats the current default on the registered sweep rule; never regenerate a committed file in place.

# `h0-mullcards-v1`

Card-level opening-mulligan weights (engine format version 1, `kind` `mullcards`). Used with
`mull=leaf,mullcards=h0-mullcards-v1` (default off). Per list: weights on expected copies, a second
copy, going first, the opposing list, and pairs. Units are leaf points, added to each legal mask's
mean leaf value. An unknown opposing list uses the `other` vector; an unknown own list is plain
`mull=leaf`.

## Provenance

191 360 recorded bot games (2026-11 to 2026-12-18), ridge per list. On 8 192 games held out of the
fit, the card model explains the result more clearly than the network's value of the same hand
(R² 0.027 against 0.015). Estimated +1.4 points of win rate per list at no thinking time; a box
test with paired deals is running.

sha256 `73225a19ccec49e3a6b2e2dc3002028add82d92480ba6a959846fe4c778418e1`

Reach it with `mull=leaf,mullcards=h0-mullcards-v1` (embedded like `mulligan-v3`). Served on
`DEFAULT_STRONG` and `DEFAULT_MAX` from brief X6 to brief X19 ([`h0-mullcards-v2`](#h0-mullcards-v2)
since; the box test: +1.3 points of win rate, 2 830 paired deals).

# `h0-mullcards-v2`

Card-level opening-mulligan weights (engine format version 1, `kind` `mullcards`). `h0-mullcards-v1`
plus two lists: `pro-forest-lind` and `pro-portal-lind`. Copied byte-for-byte from
`results/endpts/h0-mullcards-v2.json`. Mulligan scores of the 16 meta lists are identical to v1;
v2 scores `pro-forest-lind` hands while v1 returns `None`.

sha256 `cf47bc8c41086d5cdc47124935ed168a8d9f75f9eea60b6d709a78096b6883da`

Reach it with `mull=leaf,mullcards=h0-mullcards-v2`. Served on `DEFAULT_STRONG` and `DEFAULT_MAX`
from brief X19 to brief X24 ([`h0-mullcards-v3`](#h0-mullcards-v3) since).

# `h0-mullcards-v3`

Card-level opening-mulligan weights (engine format version 1, `kind` `mullcards`). `h0-mullcards-v2`
plus the 60 World Grand Prix lists. Copied byte-for-byte from `results/endpts/h0-mullcards-v3.json`.
Mulligan scores of a `wgp-*` hand are `Some`; v2 returns `None` for those lists.

sha256 `08e8c84372f6e14b73d81386b6deed45efab1dd075beb47dd786cdba9903f8e1`

Reach it with `mull=leaf,mullcards=h0-mullcards-v3`. Served on `DEFAULT_STRONG` and `DEFAULT_MAX`
from brief X24 until brief X41 ([`h0-mullcards-v4`](#h0-mullcards-v4) since).

## Rule

Committed files are immutable measured artifacts — a new table is a new file (`h0-mullcards-v2`, …)
and becomes the default only after it beats the current default on the registered sweep rule; never
regenerate a committed file in place.

# `h0-endpts-v1`

Measured points for the position at the end of the bot's own turn (engine format
version 1, `kind` `endpts`). Used with `endpts=h0-endpts-v1` (only with a
network value). 49 numbers, 78 terms, per list, opposing list and phase, in
leaf points (60 = won). An unknown own list uses `other`; an unknown opposing
list adds nothing.

This file's `mix` weights the searched reply (`value`) with a static
opponent-side leaf (`static`) by phase. There is no `mix.net`: the static leaf
is the bot's own `net=` (the served bot: `h0-value-v106`). Optional `cut`,
`own`, and `own_net` are supported by the engine and not used by this file.

## Provenance

128 640 recorded bot games, fitted 2026-12-19 (`gen/rb172/fit5.py`). On 7 800
coin-flip decisions between two nearly equal lines the terms hold (coefficient
0.9, t above 6). Table `s106n` (points next to a mixture of the searched and
the static value, fitted for the site's network) played with the site's full
settings against the bot that is live: 410 games, score 0.563 (SE 0.025). At
bench strength the same idea scored 0.60 in 632 games.

sha256 `b8f996919a10eb68b46e3849aa52a32826a206eca5d3f358360991f9e77a71d0`

Reach it with `endpts=h0-endpts-v1` (embedded like `h0-mullcards-v1`). Served on
`DEFAULT_STRONG` and `DEFAULT_MAX` until `h0-endpts-v2`.

# `h0-endpts-v3`

Measured points for the position at the end of the bot's own turn (engine format version 1, `kind`
`endpts`). `h0-endpts-v2` plus the points of `meta-forest-combo` for `pro-forest-lind`. Copied
byte-for-byte from `results/endpts/h0-endpts-v3.json`. `mix.own_net` is `h0-own-v2`. Positions of the
16 meta lists keep the v2 points bit for bit.

sha256 `0e468b5e4581178bf88651704cc06040dc3b462cab54d1f544b36390c37e9b11`

Reach it with `endpts=h0-endpts-v3`. Served on `DEFAULT_STRONG` and `DEFAULT_MAX` from brief X19 to
brief X24 ([`h0-endpts-v4`](#h0-endpts-v4) since).

# `h0-endpts-v4`

Measured points for the position at the end of the bot's own turn (engine format version 1, `kind`
`endpts`). Copied byte-for-byte from `results/endpts/h0-endpts-v4.json`. `mix.own_net` is
`h0-own-v3`. There are no `decks`; `other` is zeros. The measured points belonged to the old
networks and are zero now.

sha256 `a2d8b7b30f5d0301e05c8a492ad7b51461fab5463717c6c04ed30ffdfdc9aca0`

Reach it with `endpts=h0-endpts-v4`. Served on `DEFAULT_STRONG` and `DEFAULT_MAX` from brief X24 until
brief X41 ([`h0-endpts-v5`](#h0-endpts-v5) since).

# `h0-endpts-quick-v2`

Quick-bot endpts table (engine format version 1, `kind` `endpts`). The `h0-quick-v2` counterpart of
[`h0-endpts-v3`](#h0-endpts-v3): same own-list extension, `mix.own_net` = `h0-own-v2`. Copied
byte-for-byte from `results/endpts/h0-endpts-quick-v2.json`.

sha256 `ce277b25fce8682ef87cac42abe91d918fbe312026fd70bf0c7807342a28cd7d`

Reach it with `endpts=h0-endpts-quick-v2`. Named by the built-in `h0-quick-v2` bot from brief X19 to
brief X24 ([`h0-endpts-quick-v3`](#h0-endpts-quick-v3) since).

# `h0-endpts-quick-v3`

Quick-bot endpts table (engine format version 1, `kind` `endpts`). The `h0-quick-v3` counterpart of
[`h0-endpts-v4`](#h0-endpts-v4): no `decks`, zeros under `other`, `mix.own_net` = `h0-own-v3`. The
measured points belonged to the old networks and are zero now; the quick table mixes the own-side
network and the value network half and half. Copied byte-for-byte from
`results/endpts/h0-endpts-quick-v3.json`.

sha256 `9cf74426a98cc285da6f72e913c148c666ab67f6f0da6ba2736f95dac56980a0`

Reach it with `endpts=h0-endpts-quick-v3`. Named by the built-in `h0-quick-v3` bot from brief X24 until
brief X41 ([`h0-endpts-quick-v4`](#h0-endpts-quick-v4) since).

## Rule

Committed files are immutable measured artifacts — a new table is a new file
(`h0-endpts-v2`, …) and becomes the default only after it beats the current
default on the registered sweep rule; never regenerate a committed file in
place.

# `h0-hand-v1`

Log-weight table for sampling an unknown opponent hand (`hand=h0-hand-v1`).
`kind` is `hand`. `cards[<card id>]` is 10 numbers (play-point columns 0..9);
`cost[<base cost 0..10>]` is 10 numbers for ids not in `cards`. Column =
`min(10, opponent pp_max + 1) - 1`. Copied byte-for-byte from
`results/endpts/h0-hand-v1.json` (230 cards).

sha256 `302f3106144fccfb24172fce3499defaa82e698267a4b05b2cf1b9a3e2020310`

# `h0-hand-v2`

Log-weight table for sampling an unknown opponent hand (`hand=h0-hand-v2`).
`kind` is `hand`. `cards[<card id>]` is 10 numbers (play-point columns 0..9);
`cost[<base cost 0..10>]` is 10 numbers for ids not in `cards`. Column =
`min(10, opponent pp_max + 1) - 1`. Fitted on 40 400 practice games of
2026-12-24 (played by the networks of v108 and two sisters) between the 60
lists of the World Grand Prix 2026 and the other five menu decks, 546 cards.
Log-loss per hidden card on unused games 0.3785, against 0.4023 with
`h0-hand-v1` (which has no row for a third of the hidden cards of these decks)
and 0.4192 when every unseen card is equally likely. Copied byte-for-byte from
`results/endpts/h0-hand-v2.json`.

sha256 `a8f2cd606f60a09b47e96b7646a34e72d5e5c9a04450e726b6a64461d315bf02`

Reach it with `hand=h0-hand-v2`. Named by the served Full strength and Max
bots since follow-up X25.

## Optional race block

Linear models may include an optional `"race"` block (twelve HP / board-attack
inputs; see `docs/engine-api.md` "Optional race block"). The committed defaults
(`h0-linear-v1` … `h0-linear-v4`) have no race block. Train one with
`py/train_value.py --race` on a linear export; gate in play comes after merge.

# `h0-policy-v1`

The `h0-policy-v1` policy network (`pnet=h0-policy-v1`) — 256 / 128 units on
encoding 3, taught by the choices of our own practice games. Copied
byte-for-byte from `results/endpts/h0-policy-v1.json`. Format `arena-policy-v1`:
vocab, encoding-3 zones, `feat_mean` / `feat_std` (clip 5), `dead_inputs`, and
arrays as base64 little-endian f16. The engine expands `C[card] @ M[zone]` at
load.

sha256 `0d8908b1104aa283f8a3430f1f924110483c6aac810e084a93b2db8876723620`

Reach it with `pnet=h0-policy-v1`. Named by the built-in `h0-quick-v5` bot
(and the served Full strength and Max nested `roundbot` / `planbot`) from
brief X36 until brief X41 ([`h0-policy-v2`](#h0-policy-v2) since).

# `h0-value-v110`

The `h0-value-v110` value model (the leaf) — `arch: residual` on encoding 3, the same architecture as
[`h0-value-v108`](#h0-value-v108), with 739 card names instead of 651. Copied byte-for-byte from
`results/endpts/h0-value-v110.json`.

## Provenance

Date 2026-12-26. Practice games on the engine of set 11: both sides played by the quick bot with
1 500 search steps, decks drawn from 849 lists that players published on the official deck portal
between 2026-12-24 and 2026-12-26 (37 deck types, weights near their shares), 35 % of the sides with
1 to 6 other copies. Three generations: 74 000 games with their 2.6 million turn ends.

`h0-value-v110` (side to move) and [`h0-own-v4`](#h0-own-v4) (own side after the turn) were trained
together from `h0-value-v108` and `h0-own-v3`; the 88 new names started from the printed text of the
cards; target of a position = a mixture (lambda 0.7) of what both networks say about the later turn
ends of the same game and the result; levels per deck type and per card in the list were taken out
during training and are not part of the files. Squared error of the win probability on one game in
six that was held out: .16857 (own side) and .16704 (side to move).

sha256 `2f96991ca0ddc3077fca5732ab65fd140a0a8da7f70646a0b885c7589c3c13b3`

Reach it with `net=h0-value-v110`. `py/serve.py`'s defaults and the browser's Full-strength bot scored
their lines with it from brief X41 until brief X44 ([`h0-value-v111`](#h0-value-v111) since).

# `h0-own-v4`

The `h0-own-v4` own-side endpts leaf (`net=` / `mix.own_net=`). Same residual architecture as
`h0-own-v3`, with 739 card names. Copied byte-for-byte from `results/endpts/h0-own-v4.json`.

## Provenance

Same 74 000 set-11 practice games and training recipe as [`h0-value-v110`](#h0-value-v110).

sha256 `afa084353be3153b6445f87a45bd9ab919be38b999c3bd05b65dbf30233f2a86`

Reach it with `net=h0-own-v4` (embedded like `h0-own-v1`). `h0-endpts-v5` and `h0-endpts-quick-v4`
name `own_net=h0-own-v4`. Succeeded by [`h0-own-v5`](#h0-own-v5) in brief X44.

# `h0-order-v60`

The `h0-order-v60` move-ordering model — `arch: residual` on encoding 3 in the form of
[`h0-order-v59`](#h0-order-v59), with 739 card names (v59 knows 245). Copied byte-for-byte from
`results/endpts/h0-order-v60.json`. Used only where search ranks one-step values; line scores still
use the built-in value leaf.

## Provenance

Started from `h0-order-v59` (converted to the reading frame of 739 names, unknown names from cards of
the same kind and cost), trained on 186 000 decisions of the practice games and 74 000 of the race
bot with a softmax over the different next positions; the move that the race bot chose is among the
first four in 93 % of the held-out decisions. With the beam search as main search, the race bot with
this file wins 52.8 % of the games (721 pairs) against the same bot with v59.

sha256 `3f859d251db8fd9de6dbb0ab827fb8c4ac982da25d66950c88470eb94973e274`

Reach it with `order=h0-order-v60`. `py/serve.py`'s defaults and the browser's Full-strength bot use
`order=h0-order-v60,oorder=h0-order-v60` since brief X41.

# `h0-mullcards-v4`

Card-level opening-mulligan weights (engine format version 1, `kind` `mullcards`). Opening-hand
values for the 24 `s11-*` lists of the menu, and only for them. Copied byte-for-byte from
`results/endpts/h0-mullcards-v4.json`. Mulligan scores of an `s11-*` hand are `Some`; v3 returns
`None` for those lists.

## Provenance

178 400 opening hands of the practice games of 2026-12-26, one ridge per deck type, target = result
minus the word of `h0-value-v110` on the hand (weight 1).

sha256 `255e43a24fed2f08f427d13ca4d94f2a5cc285ac77157f5c888d19ef4359430f`

Reach it with `mull=leaf,mullcards=h0-mullcards-v4`. Served on `DEFAULT_STRONG` and `DEFAULT_MAX`
since brief X41; since `mulldeals=` it is the first word on a hand, not the last.

# `h0-endpts-v5`

Measured points for the position at the end of the bot's own turn (engine format version 1, `kind`
`endpts`). Copied byte-for-byte from `results/endpts/h0-endpts-v5.json`. `mix.own_net` is
`h0-own-v4`.

sha256 `f8cc4801554b48bfd13dbff053fe40f1143a3be824fd7285dfe4561d31dd7aa1`

Reach it with `endpts=h0-endpts-v5`. Served on `DEFAULT_STRONG` and `DEFAULT_MAX` from brief X41
until brief X44 ([`h0-endpts-v6`](#h0-endpts-v6) since).

# `h0-endpts-quick-v4`

Quick-bot endpts table (engine format version 1, `kind` `endpts`). The `h0-quick-v6` counterpart of
[`h0-endpts-v5`](#h0-endpts-v5): `mix.own_net` = `h0-own-v4`. Copied byte-for-byte from
`results/endpts/h0-endpts-quick-v4.json`.

sha256 `e1c2aa6d5e7ac737f5b8b77429c17409ec2c8f4c467384918c180c628b42ba7d`

Reach it with `endpts=h0-endpts-quick-v4`. Named by the built-in `h0-quick-v6` bot from brief X41
until brief X44 ([`h0-endpts-quick-v5`](#h0-endpts-quick-v5) since).

# `h0-policy-v2`

The `h0-policy-v2` policy network (`pnet=h0-policy-v2`) — the same architecture as
[`h0-policy-v1`](#h0-policy-v1), with 739 card names. Copied byte-for-byte from
`results/endpts/h0-policy-v2.json`.

## Provenance

`h0-policy-v1` plus the 88 names, trained on 2.8 million decisions of the practice games and of 920
games of the small race bot; first choice right in 63 % of the held-out decisions.

sha256 `197e09b2a36bbc1d957167aee66431fb0718a3b403a05509aedd6d98fab8ad4f`

Reach it with `pnet=h0-policy-v2`. Named by the built-in `h0-quick-v6` bot (and the served Full
strength and Max nested `roundbot` / `planbot`) from brief X41 until brief X44
([`h0-policy-v3`](#h0-policy-v3) since).

# `h0-value-v111`

The `h0-value-v111` value model (the leaf) — `arch: residual` on encoding 3, the same architecture as
[`h0-value-v110`](#h0-value-v110) plus a 14th zone `own_hand_boosts` (`id_offset` 0, `count` 9,
`hist_offset` 108): Spellboosts of the nine own-hand places, tied to the card. Copied byte-for-byte
from `results/endpts/h0-value-v111.json`.

## Provenance

Date 2026-12-26. Engine of set 11 with the draw rule E55. Decks from 941 lists that players published
on the official deck portal between 2026-12-24 and 2026-12-26 plus four lists of two Spell Rune
players, weights near their shares, Spell Rune 30 to 35 % of the games, 35 % of the sides with 1 to
5 other copies.

`h0-value-v111` (side to move) and [`h0-own-v5`](#h0-own-v5) (own side after the turn) were trained
from v110 / v4 with the new zone in two steps: 44 800 games of the quick bot with Spell Rune (in two
thirds of them Tetra & Ladica or Daria was held back up to a number of Spellboosts; a level per such
trial was taken out in training and is not part of the files) and 21 700 other games; then 41 280
games in which both sides chose among 64 drawn turns. Squared error of the win probability on the
held-out sixth of those games, Spell Rune in free play: .17859 to .17704 (own side) and .18001 to
.17745 (side to move).

sha256 `affe4288d855c188fc58d205333e601ef1e669acb45f665386ea7a38b7dc2e2a`

Reach it with `net=h0-value-v111`. `py/serve.py`'s defaults and the browser's Full-strength bot scored
their lines with it from brief X44 until brief X47.

# `h0-own-v5`

The `h0-own-v5` own-side endpts leaf (`net=` / `mix.own_net=`). Same residual architecture as
`h0-own-v4`, with the 14th zone. Copied byte-for-byte from `results/endpts/h0-own-v5.json`.

## Provenance

Same 2026-12-26 extra-zone training as [`h0-value-v111`](#h0-value-v111).

sha256 `0b6a8d3b6be340c6636df1743c28a5070d946443ef77ecb64dd3df0dc02719d5`

Reach it with `net=h0-own-v5` (embedded like `h0-own-v1`). `h0-endpts-v6` and `h0-endpts-quick-v5`
name `own_net=h0-own-v5`.

# `h0-endpts-v6`

Measured points for the position at the end of the bot's own turn (engine format version 1, `kind`
`endpts`). Copied byte-for-byte from `results/endpts/h0-endpts-v6.json`. `mix.own_net` is
`h0-own-v5`.

sha256 `23b16c1575307c13c049f281c3db6b39acae685a2a60a5dc2bc0483ff710e97f`

Reach it with `endpts=h0-endpts-v6`. Served on `DEFAULT_STRONG` and `DEFAULT_MAX` from brief X44 until
brief X47.

# `h0-endpts-quick-v5`

Quick-bot endpts table (engine format version 1, `kind` `endpts`). The `h0-quick-v7` counterpart of
[`h0-endpts-v6`](#h0-endpts-v6): `mix.own_net` = `h0-own-v5`. Copied byte-for-byte from
`results/endpts/h0-endpts-quick-v5.json`.

sha256 `08178d956cab2ecc0a7b2c307a95c981e4f27e45de6bda0a1b3f9cd49fc04f47`

Reach it with `endpts=h0-endpts-quick-v5`. Named by the built-in `h0-quick-v7` bot from brief X44 until
brief X47.

# `h0-policy-v3`

The `h0-policy-v3` policy network (`pnet=h0-policy-v3`) — the same architecture as
[`h0-policy-v2`](#h0-policy-v2), with the 14th zone. Copied byte-for-byte from
`results/endpts/h0-policy-v3.json`.

## Provenance

Date 2026-12-26. From v2 with the new zone in three steps, always learning the moves of a stronger
player than itself: 26 400 games with 64 drawn turns a side, 14 800 more with the improved network,
7 300 games of the small race bot; 3.4 million decisions. Loss on held-out moves of the race bot:
.943 (v2), .878, .859, .831.

sha256 `fe44ce1459e6f3e35a02750124359424cab080f96e9128ed70748424b5219b41`

Reach it with `pnet=h0-policy-v3`. Named by the built-in `h0-quick-v7` bot from brief X44, and by
`h0-quick-v8` (and the served Full strength and Max nested `roundbot` / `planbot`) since brief X47.

# `h0-value-v112`

The `h0-value-v112` value model (the leaf) — `arch: residual` on encoding 3, 28 zones, 64 hidden
units. Same architecture as [`h0-value-v111`](#h0-value-v111) plus the hidden numbers of pull request
#285: hand cost and fusion, crest countdowns, and board attack, defense, evolved, step, and given,
each tied to its card (some zones with stride 20). Copied byte-for-byte from
`results/endpts/h0-value-v112.json`.

## Provenance

Date 2026-12-27. Engine of set 11 with the draw rule E55 and the hidden numbers of #285 (without the
rule changes of #288). 1 008 000 games of the quick bot (16 drawn turns a side) on 7 040 lists:
1 008 lists that players published on the official deck portal until 2026-12-27 or that the bot had
found, 5 141 further lists of the bot's deck search, 891 lists with rarely played cards; 30 % of the
sides with 1 to 5 other copies, 10 % of the opening hands at random; plus 58 800 older games of the
same kind, 41 600 with 64 drawn turns a side and 12 600 of small race bots.

First round: about 15 % of the finished turns were kept as positions, 3.1 million for each network;
the lesson of a position was 95 % the result of the game and for the rest what older networks said
about the later turns; five passes with constants for deck types and cards beside the network, then
five without them, so that the network itself knows which deck beats which.

Second round: 896 000 of the same games again, now with the words of the networks of the first round
about the later turns (80 % the later turns and the result, 20 % the word about the next turn, back
from the end of the game); six passes for `h0-value-v112`.

Mean squared error of the win probability on 2 328 games of small race bots from which none of the
networks has learned: about .178 (v111) to .1658.

sha256 `f808c86e36745de19d10ab8bcacc6bb20a8d397d5d1d682a6a50421e139aa2cb`

Reach it with `net=h0-value-v112`. `py/serve.py`'s defaults and the browser's Full-strength bot score
their lines with it since brief X47.

# `h0-own-v6`

The `h0-own-v6` own-side endpts leaf (`net=` / `mix.own_net=`). Same residual architecture as
`h0-own-v5`, with the 28-zone hidden-number encoding and 256 hidden units. Copied byte-for-byte from
`results/endpts/h0-own-v6.json`.

## Provenance

Same 2026-12-27 million-game training as [`h0-value-v112`](#h0-value-v112); three second-round
passes. Mean squared error of the win probability on the same 2 328 held-out small-race-bot games:
about .179 (v5) to .1678.

sha256 `15cdaf4bd8deb5c85a53d8c3d775ec6602a74b1054c699e484b75fc0b65a1325`

Reach it with `net=h0-own-v6` (embedded like `h0-own-v1`). `h0-endpts-v7` and `h0-endpts-quick-v6`
name `own_net=h0-own-v6`.

# `h0-endpts-v7`

Measured points for the position at the end of the bot's own turn (engine format version 1, `kind`
`endpts`). Copied byte-for-byte from `results/endpts/h0-endpts-v7.json`. `mix.own_net` is
`h0-own-v6`.

sha256 `f732715c1094ca89425ab3ab25c2cda08dce4538af8746aca6cbe3d562822902`

Reach it with `endpts=h0-endpts-v7`. Served on `DEFAULT_STRONG` and `DEFAULT_MAX` since brief X47.

# `h0-endpts-quick-v6`

Quick-bot endpts table (engine format version 1, `kind` `endpts`). The `h0-quick-v8` counterpart of
[`h0-endpts-v7`](#h0-endpts-v7): `mix.own_net` = `h0-own-v6`. Copied byte-for-byte from
`results/endpts/h0-endpts-quick-v6.json`.

sha256 `a917c053657b1a1ec319fb7de8bdf0ec922233a7a748c3bb0f3bf4f0ba0af123`

Reach it with `endpts=h0-endpts-quick-v6`. Named by the built-in `h0-quick-v8` bot since brief X47.

# `h0-quick-v9`

The built-in `h0-quick-v9` bot is [`h0-quick-v8`](#h0-policy-v3) with `psync=2`: the dice of its drawn turns (`pnet=h0-policy-v3`) are named by the action, one roll a turn, so like positions get like turns. `h0-quick-v8` stays. Served Full strength and Max use `roundbot=h0-quick-v9` since brief X49; `planbot` stays `h0-quick-v8`. Their race takes the word of the networks after four half-turns (`rounds=3,roundavg=4-4`); last-stage games stop after five (`endcap=5`).

# Reply-refit (2026-12)

Fit `oorder` to the moves searching players made, keeping v59's residual architecture
so search cost is unchanged. Gate is reply-fidelity squared error on held-out data127,
not Elo.

**Complete gate failed.** Held-out data127 squared error fell 13.6% (104.40 → 90.25),
short of the 15% bar (need ≤ 88.74). `nodes=200` and long-reply gates passed.
Captures (information) were not worse.

Model: `tools/research/reply_refit/models/oorder-refit1.json` (`warm_v59_both`).

## Reproduction (run128 shard 0)

Command: `probe_reply.py` with run128's `--sample 32000 --sample-seed 128 --seat both -k 8 --shard 0 --shards 24`, spec `mprime (served)` only.

This build replayed **4077 of 4096** data127 games (19 failed: 16 `IndexError: list index out of range`, 2 `final_hash_mismatch`, 1 `winner_mismatch`). Run128 was an older engine, so the sampled work list is not the same object-for-object. Boundary ids still land on 0, 24, …, 31992 (sample-then-shard arithmetic). Only 30 of 1334 shard-0 rows share `(game_id, seat, start_ply)`.

| | n | non-terminal | mprime RMS |
|---|---:|---:|---:|
| run128 `reply128.s0.jsonl` | 1334 | 1332 | **10.791** |
| this build | 1334 | 1333 | **10.789** |

`|ΔRMS| = 0.002` (stop threshold 0.10). Per-boundary values are **not** identical: different games sit at the same sample indices. Shard RMS matches. Do not STOP.

Difference distribution (this build vs reference, matched on `boundary_id`):

| | n | mean abs | p50 | p90 | p99 | max | eq0 |
|---|---:|---:|---:|---:|---:|---:|---:|
| `actual` | 1334 | 36.18 | 32.24 | 73.54 | 103.94 | 117.66 | 0 |
| model mean | 1334 | 35.84 | 31.16 | 72.48 | 101.37 | 116.30 | 1 |

## Engine features

Opponent-reply ordering scores the **afterstate** of each legal from the **mover**
(`val_for`), with the search-root histogram vocab, encoding 3, default `clip=5`,
`bppv=0`:

```463:561:engine/src/policy/h0.rs
    fn pick_value(self, state: &State, val_for: PlayerId, search_me: PlayerId) -> f32 {
        let order_for_pick = if val_for == search_me {
            self.order_net
        } else {
            self.opp_order_net
        };
        // ...
        self.order_value(state, val_for, order_for_pick.expect("checked"))
    }

    fn order_leaf(self, state: &State, me: PlayerId, order_net: &ValueNet) -> f32 {
        let obs = encode_with_vocab(state, me, self.vocab, order_net.encoding, Some(self.db));
        if self.clip > 0.0 {
            order_net.value_clipped(&obs, self.clip)
        } else {
            order_net.value(&obs)
        }
    }
```

Encoding 3 from that perspective does **not** write the opponent's hand as
individual cards. It writes the mover's hand and remaining deck histogram, and
the other player's remaining cards as a strict pool (hand+deck mixed). Opponent
cemetery ids the mover could not see are omitted (`opponent_hidden_cemetery`):

```486:521:engine/src/encode.rs
    let opp_pool = match version {
        EncodingVersion::V1 => pool_hist(state.player(opp), vocab),
        EncodingVersion::V2 | EncodingVersion::V3 => strict_pool_hist(state.player(opp), vocab),
    };
    // ...
        let opp_hidden = opponent_hidden_cemetery(state.player(opp));
        let opp_cem = cemetery_hist(state.player(opp), vocab, &opp_hidden);
```

Rows use `Game.encode(mover, 3, vocab=turn_start_vocab)` — the same
`encode_with_vocab` the reply model uses at the `opponent_value` root.

`Game.evaluate(h0:net=h0-order-v59)` re-encodes with **afterstate** vocab, so it
disagrees with turn-start rows when a new public token appears mid-turn (review
fixture: max abs 0.25). Afterstate-encoded rows match evaluate to ≤ 1e-4
(see tests). Training uses turn-start vocab.

**Parity** (extractor, afterstate encoding, 1 000 decisions / 5 305 candidates):
max abs difference **4.55e-5**, mean abs 8.49e-6, tol 1e-4.

## Split

`sha256(f"{archive}:{game_index}")[:8] % 100`, `game_index` = 0-based archive line.

| archive | train | val | holdout (gate) |
|---|---|---|---|
| data127 | 0–69 | 70–79 | 80–99 |
| data143 | 0–89 | 90–99 | none |

## Training

Rows: every in-turn decision with ≥ 2 legal actions, both seats, no mulligan,
end-turn included. Label = `chosen` index in `legal_engine()`.

| | |
|---|---:|
| games | 8 192 (8 158 ok, 34 replay fail) |
| decisions | 650 393 |
| actions | 3 618 404 |
| mean legal | 5.56 |
| data127 / data143 | 323 576 / 326 817 |
| train / val / holdout | 524 189 / 62 770 / 63 434 |
| extract wall | 5 187 s (~86 min, 4 shards) |

Chosen on **validation log-loss**, never on the gate: one run, warm-start v59,
both archives, τ = 3, lr = 3e-4, seed 7, max 8 epochs, batch 256 decisions.
Val log-loss was still the best at epoch 8 (no 3-epoch stall). No data127-only
or fresh-init variant (time). Key set and shapes equal v59 (`arch: residual`,
encoding 3, 961 features, 13 × 245 vocab, emb 8, hidden 64). Stacked-zone
`zone_w[*][0]` kept at 0 so the older engine loads the file.

| | |
|---|---:|
| train wall | 3 360 s (56 min, CPU) |
| RSS | 3 424 MB |
| best epoch | 8 |
| val log-loss | 1.108 |

### Validation (62 770 decisions)

| | top-1 | log-loss |
|---|---:|---:|
| v59 | 0.536 | 1.229 |
| refit | **0.580** | **1.108** |

### Held-out data127 decisions (63 434; not used to choose)

| | top-1 | log-loss |
|---|---:|---:|
| v59 | 0.533 | 1.227 |
| refit | **0.574** | **1.118** |

Per meta list (validation, then holdout decisions):

| list | n val | v59 top-1 | refit top-1 | v59 ll | refit ll | n hold | v59 top-1 | refit top-1 | v59 ll | refit ll |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| abyss-aggro | 2682 | 0.554 | 0.601 | 1.156 | 1.020 | 2821 | 0.566 | 0.604 | 1.118 | 1.008 |
| abyss-midrange | 3259 | 0.547 | 0.580 | 1.234 | 1.110 | 3521 | 0.540 | 0.571 | 1.228 | 1.120 |
| dragon-aggro | 2710 | 0.582 | 0.616 | 1.074 | 0.947 | 3533 | 0.561 | 0.603 | 1.108 | 0.994 |
| dragon-ramp | 3381 | 0.604 | 0.664 | 1.057 | 0.922 | 2651 | 0.606 | 0.667 | 1.057 | 0.925 |
| forest-combo | 3962 | 0.533 | 0.581 | 1.248 | 1.132 | 4878 | 0.522 | 0.550 | 1.271 | 1.172 |
| haven-amulet | 5582 | 0.506 | 0.516 | 1.302 | 1.223 | 5033 | 0.513 | 0.537 | 1.274 | 1.184 |
| haven-evo | 3448 | 0.605 | 0.661 | 1.078 | 0.931 | 3935 | 0.602 | 0.635 | 1.079 | 0.960 |
| haven-kukishiro | 5219 | 0.526 | 0.570 | 1.262 | 1.151 | 4557 | 0.528 | 0.574 | 1.238 | 1.128 |
| portal-af | 4121 | 0.531 | 0.580 | 1.221 | 1.101 | 3644 | 0.534 | 0.580 | 1.241 | 1.111 |
| portal-cutthroat | 3377 | 0.514 | 0.559 | 1.266 | 1.141 | 4446 | 0.490 | 0.540 | 1.294 | 1.201 |
| portal-evo | 4387 | 0.525 | 0.584 | 1.222 | 1.069 | 4218 | 0.536 | 0.578 | 1.210 | 1.089 |
| rune-crystal | 4232 | 0.513 | 0.538 | 1.358 | 1.254 | 5189 | 0.499 | 0.538 | 1.360 | 1.261 |
| rune-spell | 3755 | 0.510 | 0.563 | 1.292 | 1.183 | 3855 | 0.528 | 0.571 | 1.251 | 1.144 |
| rune-test-subject | 4456 | 0.485 | 0.554 | 1.348 | 1.201 | 3984 | 0.477 | 0.550 | 1.364 | 1.211 |
| sword-loot | 4513 | 0.551 | 0.599 | 1.117 | 1.013 | 3861 | 0.553 | 0.591 | 1.132 | 1.035 |
| sword-rally | 3686 | 0.543 | 0.579 | 1.271 | 1.154 | 3308 | 0.544 | 0.571 | 1.235 | 1.150 |

## Gate

Held-out data127 games: 811 (hash bucket 80–99). Harness: `-k 8 --seat both`,
every non-terminal boundary. 13 465 rows (13 451 non-terminal). Holdout replay:
806 / 811 games (3 `IndexError`, 1 hash, 1 winner). Four shards, ~30 min wall.

Paired difference is refit MSE − v59 MSE (negative = refit better). 95% interval
is a 2 000-resample bootstrap over **games**.

| comparison | n | v59 MSE (RMS) | refit MSE (RMS) | Δ MSE | game Δ 95% | v59 ms | refit ms | gate |
|---|---:|---:|---:|---:|---|---:|---:|---|
| complete | 13451 | 104.40 (10.218) | 90.25 (9.500) | −14.15 | −13.73 [−19.08, −8.60] | 7.20 | 12.47 | **fail** (13.6% < 15%) |
| `nodes=200` | 13451 | 141.01 (11.875) | 138.19 (11.755) | −2.82 | −2.24 [−8.41, +3.90] | 6.95 | 12.22 | pass |
| long replies | 2448 | 262.84 (16.212) | 204.12 (14.287) | −58.72 | −46.98 [−71.80, −21.48] | — | — | pass |
| `oopen=2,hres=1200` (info) | 13451 | 80.99 (8.999) | 77.91 (8.827) | −3.08 | −3.43 [−7.03, +0.04] | 8.54 | 13.79 | info |

Long replies = boundaries where v59 `nodes=200` mean ≠ v59 complete mean.

Need complete MSE ≤ 0.85 × 104.40 = **88.74**; got **90.25**.

### Complete, per list

| list | n | v59 MSE | refit MSE | v59 RMS | refit RMS |
|---|---:|---:|---:|---:|---:|
| abyss-aggro | 756 | 76.55 | 65.66 | 8.75 | 8.10 |
| abyss-midrange | 837 | 107.55 | 94.15 | 10.37 | 9.70 |
| dragon-aggro | 835 | 78.87 | 89.01 | 8.88 | 9.43 |
| dragon-ramp | 746 | 97.76 | 86.22 | 9.89 | 9.29 |
| forest-combo | 922 | 110.11 | 95.45 | 10.49 | 9.77 |
| haven-amulet | 913 | 172.53 | 164.05 | 13.14 | 12.81 |
| haven-evo | 873 | 57.38 | 64.54 | 7.57 | 8.03 |
| haven-kukishiro | 845 | 124.13 | 102.17 | 11.14 | 10.11 |
| portal-af | 862 | 88.66 | 80.71 | 9.42 | 8.98 |
| portal-cutthroat | 942 | 102.76 | 94.12 | 10.14 | 9.70 |
| portal-evo | 994 | 64.67 | 61.90 | 8.04 | 7.87 |
| rune-crystal | 906 | 88.90 | 100.00 | 9.43 | 10.00 |
| rune-spell | 758 | 94.20 | 79.00 | 9.71 | 8.89 |
| rune-test-subject | 729 | 240.23 | 101.35 | 15.50 | 10.07 |
| sword-loot | 756 | 95.14 | 81.20 | 9.75 | 9.01 |
| sword-rally | 777 | 86.31 | 78.37 | 9.29 | 8.85 |

Worse complete MSE on dragon-aggro, haven-evo, rune-crystal.

## Captures (information, not a gate)

Owner captures, README validation command: `--seat bot --value-net-era`,
complete v59 vs refit. 174 files; 170 replayed (3 illegal, 1 winner). 1 043
boundaries. `deck_x` is the capture seat label, not a meta list.

| | n | v59 MSE (RMS) | refit MSE (RMS) | Δ MSE | game Δ 95% | v59 ms | refit ms |
|---|---:|---:|---:|---:|---|---:|---:|
| complete | 1043 | 94.47 (9.720) | 90.00 (9.487) | −4.46 | −1.78 [−19.54, +15.14] | 7.11 | 12.41 |

Refit is **not** worse. Interval includes 0 (few games).

## Cost

Architecture, encoding, zone/vocab shapes, and forward path are v59's.
`assert_v59_shapes` on the committed JSON matches `engine/models/h0-order-v59.json`
key-for-key. `oorder=<path>` is already loaded by `engine/src/policy/mod.rs`.

Harness **ms/boundary is not a search-cost measurement**. `Game.opponent_value`
parses the spec on every call (`py/src/game.rs`). `oorder=h0-order-v59` hits the
builtin `OnceLock`; `oorder=<path>` runs `ValueNet::load` on a 2 MB JSON each
call (~+5 ms). A served process loads the net once. No engine change.

## Open questions

- Complete gate missed 15% by 1.5 MSE (90.25 vs 88.74). Val log-loss was still
  falling at epoch 8. A longer early-stop run, or a data127-only variant chosen
  on val, might clear the bar; neither was selected on the gate.
- 19 data127 games fail replay on this engine (`IndexError` on `legal[chosen]`).
  Worth a one-line replay audit before a box sweep.
- Turn-start vs afterstate histogram vocab: training follows oorder; evaluate-parity
  follows afterstate. A binding that scores an observation without re-encoding
  would make the 1e-4 check independent of vocab choice.
- Three lists (dragon-aggro, haven-evo, rune-crystal) got worse complete MSE.
  A list-conditional temperature, or dropping data143, is untested.

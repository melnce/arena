# Reply-refit (`oorder` fitted to searching players)

Train a residual move-ordering net on the actions searching players actually took,
then gate it with the reply-fidelity harness. Architecture is identical to
`engine/models/h0-order-v59.json` so `oorder=<path>` costs the same as `oorder=h0-order-v59`.

Data lives on the `results` branch (`reply-refit-data/`). Do not commit it to `main`.

## Engine scoring (what the rows are)

When `oorder` ranks an opponent candidate, the engine applies the action and scores
the **afterstate** from the **opponent's** (`val_for`) perspective with the search-root
histogram vocab, encoding 3, default `clip=5`:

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

Encoding 3 from that perspective writes the mover's own hand and remaining deck
histogram, and the opponent's remaining cards as a **strict pool** (hand+deck mixed),
not as an individual hidden hand. Opponent cemetery tokens the mover could not have
seen are dropped (`opponent_hidden_cemetery`). Rows use the same encoder
(`Game.encode(mover, 3, vocab=turn_start_vocab)`).

## Data

```bash
git fetch origin results
git archive origin/results reply-refit-data | tar -x -C /tmp
mkdir -p results/run112
cp /tmp/reply-refit-data/run112/leaf112rq.json results/run112/leaf112rq.json
```

Expected sha256:

| file | sha256 |
|---|---|
| data127/data127.games.jsonl.gz | `166366b6bb13b52266d95f4b7890bf4699730c1258c0ad587dd152381e77fce2` |
| data143/data143.games.jsonl.gz | `2af64940bd768dc15302621d5dba5bbe5b64878b63b5814540f75c0c3478462e` |
| run112/leaf112rq.json | `75ffb6571a1da2223087e6f025a00c7337bfbea713bcf0fb0c12b92dd95dddc7` |
| run128/specs128.json | `8764d032b2d0c06469035392795688b78042c019e6d1bd93c7bdd3b8cd9a3c52` |
| run128/reply128.s0.jsonl | `bbe507a6a554308088e9f1c4d78976a78354db223492ec6c7f7dbb7cd5695599` |

M′ spec (leaf + every gate spec unless noted):

```
h0:nodes=32000,horizon=3,k=8,tkill=10000,tkroll=8,hbcheck=2000,fuseguard=1,okill=15,hbk=16,alloc=world,threads=1,lostrank=4000,order=h0-order-v59,oorder=h0-order-v59,oopen=1,onext=0,deal=block,net=results/run112/leaf112rq.json,mull=leaf,mulls=256,osteps=12
```

Splits (sha256 of `"{archive}:{game_index}"` → bucket 0..99; `game_index` is the 0-based archive line):

| archive | train | val | holdout (gate only) |
|---|---|---|---|
| data127 | 0–69 | 70–79 | 80–99 |
| data143 | 0–89 | 90–99 | — |

## Linux / cloud

```bash
. "$HOME/.venvs/arena/bin/activate"
cd /path/to/arena
maturin develop --release -m py/Cargo.toml

# 1. Reproduce run128 shard 0 (mprime only)
python -c 'import json,pathlib; s=json.loads(pathlib.Path("/tmp/reply-refit-data/run128/specs128.json").read_text()); pathlib.Path("/tmp/specs-mprime.json").write_text(json.dumps({"mprime (served)": s["mprime (served)"]}))'
python tools/research/reply_fidelity/probe_reply.py \
  --cards cards \
  --archive /tmp/reply-refit-data/data127/data127.games.jsonl.gz \
  --decks-dir oracle/decks \
  --specs /tmp/specs-mprime.json \
  --leaf 'h0:nodes=32000,horizon=3,k=8,tkill=10000,tkroll=8,hbcheck=2000,fuseguard=1,okill=15,hbk=16,alloc=world,threads=1,lostrank=4000,order=h0-order-v59,oorder=h0-order-v59,oopen=1,onext=0,deal=block,net=results/run112/leaf112rq.json,mull=leaf,mulls=256,osteps=12' \
  --seat both -k 8 --sample 32000 --sample-seed 128 \
  --shard 0 --shards 24 \
  --out /tmp/reply128.s0.mprime.jsonl
python tools/research/reply_refit/reproduce_run128.py \
  --ref /tmp/reply-refit-data/run128/reply128.s0.jsonl \
  --got /tmp/reply128.s0.mprime.jsonl \
  --out /tmp/reply128.s0.compare.json

# 2. Rows (four workers)
for I in 0 1 2 3; do
  python tools/research/reply_refit/extract_rows.py \
    --data-root /tmp/reply-refit-data \
    --out /tmp/reply-refit-work/rows \
    --shard "$I" --shards 4 &
done
wait

# 3. Train (chooses on validation log-loss; --skip-fresh skips the data127-only variant)
python tools/research/reply_refit/train_oorder.py \
  --rows /tmp/reply-refit-work/rows \
  --out-dir tools/research/reply_refit/models \
  --skip-fresh --max-epochs 8

# 4. Gate on held-out data127 + captures
# probe_reply.py returns 1 when replay failures exceed 1%; gate.py still scores
# the JSONL. Re-score existing shards with --report-only.
python tools/research/reply_refit/gate.py \
  --refit tools/research/reply_refit/models/oorder-refit1.json \
  --data127 /tmp/reply-refit-data/data127/data127.games.jsonl.gz \
  --captures /path/to/captures \
  --shards 4

pytest py/tests/test_reply_refit.py tools/research/reply_refit/tests -q
```

## Owner box (Windows)

```powershell
D:\arena\.venv\Scripts\Activate.ps1
Set-Location D:\arena
maturin develop --release -m py/Cargo.toml

# Unpack reply-refit-data from the results branch next to the repo, then:
python tools\research\reply_fidelity\probe_reply.py `
  --cards D:\arena\cards `
  --archive D:\arena\reply-refit-data\data127\data127.games.jsonl.gz `
  --decks-dir D:\arena\oracle\decks `
  --specs D:\arena\reply-refit-data\run128\specs128.json `
  --leaf "h0:nodes=32000,horizon=3,k=8,tkill=10000,tkroll=8,hbcheck=2000,fuseguard=1,okill=15,hbk=16,alloc=world,threads=1,lostrank=4000,order=h0-order-v59,oorder=h0-order-v59,oopen=1,onext=0,deal=block,net=results/run112/leaf112rq.json,mull=leaf,mulls=256,osteps=12" `
  --seat both -k 8 --sample 32000 --sample-seed 128 `
  --shard 0 --shards 24 `
  --out D:\arena\runs\reply128.s0.jsonl

python tools\research\reply_refit\extract_rows.py `
  --data-root D:\arena\reply-refit-data `
  --out D:\arena\runs\reply-refit-rows

python tools\research\reply_refit\train_oorder.py `
  --rows D:\arena\runs\reply-refit-rows `
  --out-dir D:\arena\tools\research\reply_refit\models `
  --skip-fresh --max-epochs 8

python tools\research\reply_refit\gate.py `
  --refit D:\arena\tools\research\reply_refit\models\oorder-refit1.json `
  --data127 D:\arena\reply-refit-data\data127\data127.games.jsonl.gz `
  --captures D:\captures `
  --work D:\arena\runs\reply-refit-gate
```

Put `leaf112rq.json` at `results\run112\leaf112rq.json` relative to the repo root (the net path in M′).

## Tests

```bash
pytest py/tests/test_reply_refit.py tools/research/reply_refit/tests -q
```

- Parity: v59 numpy forward vs `Game.evaluate(h0:net=h0-order-v59)` on review afterstates.
- Export: write JSON through the trainer exporter, load with `oorder=<path>`, `opponent_value` is finite.
- Committed `models/oorder-refit1.json` key set / shapes equal v59.

Numbers: `docs/research/reply-refit-2026-12.md`. The complete 15% squared-error gate **failed** (13.6%); `nodes=200` and long replies passed.

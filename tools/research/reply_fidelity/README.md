# Reply fidelity harness

Measures how well H0's opponent-reply model (`opponent_value`) matches the value net's leaf
evaluation on the opponent's seat after the bot's real turn (`actual − model`).

## Record sources

**Tablet captures** (`origin/captures`): one JSON file per game with `v`, `game_id`, `seed`,
`deckA`, `deckB`, `first`, `actions` (engine action objects, optional `reseed` steps),
`winner`, `humanSide`, `policy`, etc. Games must replay under `rulebook` or `as_recorded`
crest order with a matching `winner`.

**Matchup archives** (`py/matchup.py --record-games PATH`): gzip JSONL line 1 is header
`{v, policy_a, policy_b, seed, game_offset, games, first, engine, paths}`; each following line
is `{a, b, g, seed, first, winner, end, turns, actions, chosen, paths, values, final_hash,
mull_a, mull_b}`. Replay applies `chosen` indices via `legal_engine()`.

## Specs file

JSON object mapping label → full `h0:` spec string (opponent keys `oorder`, `osteps`, `oopen`, …
are in the same string).

## Commands (Linux / cloud)

```bash
. "$HOME/.venvs/arena/bin/activate"
cd /path/to/arena
maturin develop --release -m py/Cargo.toml

BASE='h0:nodes=64000,horizon=3,k=16,tkill=10000,tkroll=8,hbcheck=2000,fuseguard=1,okill=15,hbk=16,alloc=world,threads=1,lostrank=4000,order=h0-order-v59,deal=block,net=h0-value-v106,mull=leaf,mulls=256'

python tools/research/reply_fidelity/probe_reply.py \
  --cards cards \
  --captures /path/to/captures \
  --specs tools/research/reply_fidelity/specs_validation.json \
  --leaf "$BASE" \
  --seat bot --value-net-era \
  -k 8 \
  --out /tmp/reply_probe.jsonl

python tools/research/reply_fidelity/analyze_reply.py /tmp/reply_probe.jsonl

Parallel shards (merge with analyze on all part files):

```bash
for I in 0 1 2 3; do
  python tools/research/reply_fidelity/probe_reply.py ... \
    --shard "$I" --shards 4 --out "/tmp/reply_probe.$I.jsonl" &
done
wait
python tools/research/reply_fidelity/analyze_reply.py /tmp/reply_probe.*.jsonl
```
```

## Commands (owner box, Windows)

```powershell
D:\arena\.venv\Scripts\Activate.ps1
Set-Location D:\arena
maturin develop --release -m py/Cargo.toml

python tools\research\reply_fidelity\probe_reply.py `
  --cards D:\arena\cards `
  --archive D:\arena\runs\<tag>\matchup.games.jsonl.gz `
  --decks-dir D:\arena\oracle\decks `
  --specs D:\arena\tools\research\reply_fidelity\specs_validation.json `
  --leaf "<same base as served h0>" `
  --seat both -k 8 `
  --sample 500 --sample-seed 1 `
  --out D:\arena\runs\reply_probe.jsonl

python tools\research\reply_fidelity\analyze_reply.py D:\arena\runs\reply_probe.jsonl
```

Set `threads=1` in each spec when timing on the box.
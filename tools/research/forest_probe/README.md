# Forest Combo mistake mining and outcome probe

Research-only. No engine / serve / spec change. The rule hook is a
**post-search mask** on H0 explain candidates (Python cannot drop roots
before search).

The reference is the bot's own net family at a higher budget. Use it to
find candidates, not to settle them.

## Data

From the repo root:

```bash
git fetch origin results captures cursor/mulligan-probe cursor/owner-games-bestof

mkdir -p results/run112
git show origin/results:reply-refit-data/run112/leaf112rq.json \
  > results/run112/leaf112rq.json

mkdir -p /tmp/forest-data
git show origin/results:reply-refit-data/data127/data127.games.jsonl.gz \
  > /tmp/forest-data/data127.games.jsonl.gz
git show origin/results:reply-refit-data/data143/data143.games.jsonl.gz \
  > /tmp/forest-data/data143.games.jsonl.gz
git archive origin/captures captures/2026-12 --output /tmp/forest-data/captures-2026-12.tar
tar -xf /tmp/forest-data/captures-2026-12.tar -C /tmp/forest-data
```

M′ (both archives, `data143` also sets `oopen=2,hres=1200`):

```
h0:nodes=32000,horizon=3,k=8,tkill=10000,tkroll=8,hbcheck=2000,fuseguard=1,okill=15,hbk=16,alloc=world,threads=1,lostrank=4000,order=h0-order-v59,oorder=h0-order-v59,oopen=1,onext=0,deal=block,net=results/run112/leaf112rq.json,mull=leaf,mulls=256,osteps=12
```

Reference used for mining: M′ at `k=32,nodes=128000,oopen=3,hres=1600`.

## Rules (owner principles R1–R6)

`rules.py` — one `Rule` per hypothesis. Mode `forbid` drops matching
actions; mode `force` drops every other action while a match is legal.
The probe applies this as a **post-search mask**. Card text in `cards/`
wins over the brief's bracketed reading (see the research note).

| Name | Mode | Owner idea |
|---|---|---|
| `hold_thestae` | forbid | R1: do not dump Thestae (`10714110`) the turn before evolve |
| `keep_partner` | forbid | R2: that same turn, keep one 1-cost so the evolve turn can Combo 3 |
| `delay_draw` | forbid | R3: no Grace / Virid-Combo / Sprouting-Combo / Moelle draw while the deck is unbuffed, unless Thestae is in neither hand nor field |
| `wog_turn1` | force | R4a: turn 1, no Thestae in hand → play World of Games |
| `hold_wog` | forbid | R4b: with Thestae in hand, hold WoG until the deck is buffed (setup the turn before evolve is allowed; Countdown 5 cannot Last Words the same turn) |
| `dig_outs` | force | R5: near lethal / dying next turn, draw first for Virewind Combo-3 Storm or Magachiyo super-evolve Storm |
| `hold_early_pp` | forbid | R6: second player, keep early Bonus PP (`turns_taken < 6`) for Thestae T4 + a 1-cost |

```bash
# How often M′ breaks each rule (Forest archives, min-turn 1, no search).
python tools/research/forest_probe/mine.py \
  --cards cards \
  --archive /tmp/forest-data/data127.games.jsonl.gz \
  --archive /tmp/forest-data/data143.games.jsonl.gz \
  --rule-audit \
  --out runs/forest_probe/rule-audit.jsonl \
  --json-out runs/forest_probe/rule-audit.json

# Positions for every rule (one turn-start per game-turn that the rule constrains).
python tools/research/forest_probe/probe.py \
  --cards cards \
  --archive /tmp/forest-data/data127.games.jsonl.gz \
  --archive /tmp/forest-data/data143.games.jsonl.gz \
  --collect-all --collect-only \
  --collect-out runs/forest_probe/positions-all.jsonl
```

Probe one rule with `--rule NAME`. Add another hypothesis with
`register_rule`.

## Linux / cloud

```bash
. "$HOME/.venvs/arena/bin/activate"
cd /path/to/arena
maturin develop --release -m py/Cargo.toml

# 1. Census (cheap) then score a stratified sample against the reference.
python tools/research/forest_probe/mine.py \
  --cards cards \
  --archive /tmp/forest-data/data127.games.jsonl.gz \
  --archive /tmp/forest-data/data143.games.jsonl.gz \
  --captures /tmp/forest-data/captures \
  --census-only \
  --out runs/forest_probe/census.jsonl

python tools/research/forest_probe/mine.py \
  --cards cards \
  --archive /tmp/forest-data/data127.games.jsonl.gz \
  --archive /tmp/forest-data/data143.games.jsonl.gz \
  --threads 4 \
  --sample-games 24 \
  --score-limit 240 \
  --out runs/forest_probe/scored.jsonl \
  --analyze --json-out runs/forest_probe/mine-summary.json

# Owner 12-11 Forest vs Max: at his decisions, what would M′ play?
python tools/research/forest_probe/mine.py \
  --cards cards \
  --captures /tmp/forest-data/captures \
  --out runs/forest_probe/owner-placeholder.jsonl \
  --owner --owner-out runs/forest_probe/owner.jsonl \
  --threads 4

python tools/research/forest_probe/mine.py \
  --out runs/forest_probe/scored.jsonl --analyze

# 2. Outcome probe. Collect hold-Thestae positions, then two-arm playouts.
python tools/research/forest_probe/probe.py \
  --cards cards \
  --archive /tmp/forest-data/data127.games.jsonl.gz \
  --archive /tmp/forest-data/data143.games.jsonl.gz \
  --rule hold_thestae \
  --collect-only --collect-out runs/forest_probe/positions.jsonl

# Smoke (this box): R1–R3 and R6, 3 positions × 4 seeds, cheap spec.
SMOKE='h0:nodes=400,horizon=2,k=2,threads=1,net=h0-value-v106,mull=leaf,mulls=4'
for rule in hold_thestae keep_partner delay_draw hold_early_pp; do
  python tools/research/forest_probe/probe.py \
    --cards cards \
    --archive /tmp/forest-data/data127.games.jsonl.gz \
    --archive /tmp/forest-data/data143.games.jsonl.gz \
    --positions runs/forest_probe/positions-all.jsonl \
    --rule "$rule" \
    --policy "$SMOKE" --playout-policy "$SMOKE" \
    --seeds 4 --limit 3 --max-actions 80 \
    --out "runs/forest_probe/smoke-${rule}.jsonl"
done
python tools/research/forest_probe/analyze.py runs/forest_probe/smoke-*.jsonl
```

Sharded full probe (28 processes, resume-safe):

```bash
POLICY='h0:nodes=32000,horizon=3,k=8,tkill=10000,tkroll=8,hbcheck=2000,fuseguard=1,okill=15,hbk=16,alloc=world,threads=1,lostrank=4000,order=h0-order-v59,oorder=h0-order-v59,oopen=1,onext=0,deal=block,net=results/run112/leaf112rq.json,mull=leaf,mulls=256,osteps=12'
mkdir -p runs/forest_probe
for i in $(seq 0 27); do
  PYTHONUNBUFFERED=1 python tools/research/forest_probe/probe.py \
    --cards cards \
    --archive /tmp/forest-data/data127.games.jsonl.gz \
    --archive /tmp/forest-data/data143.games.jsonl.gz \
    --positions runs/forest_probe/positions.jsonl \
    --policy "$POLICY" --seeds 24 \
    --shard "$i" --shards 28 \
    --out "runs/forest_probe/part-$i.jsonl" \
    > "runs/forest_probe/part-$i.log" 2>&1 &
done
wait
python tools/research/forest_probe/analyze.py runs/forest_probe/part-*.jsonl \
  --json-out runs/forest_probe/probe-summary.json
```

`--sizing` times one position × 2 seeds and prints a 100×24 / 28-thread
estimate.

## Owner box (Windows)

```powershell
D:\arena\.venv\Scripts\Activate.ps1
Set-Location D:\arena
maturin develop --release -m py/Cargo.toml

$POLICY = 'h0:nodes=32000,horizon=3,k=8,tkill=10000,tkroll=8,hbcheck=2000,fuseguard=1,okill=15,hbk=16,alloc=world,threads=1,lostrank=4000,order=h0-order-v59,oorder=h0-order-v59,oopen=1,onext=0,deal=block,net=results/run112/leaf112rq.json,mull=leaf,mulls=256,osteps=12'

New-Item -ItemType Directory -Force -Path runs\forest_probe | Out-Null
python tools\research\forest_probe\probe.py `
  --cards D:\arena\cards `
  --archive D:\arena\data\data127.games.jsonl.gz `
  --archive D:\arena\data\data143.games.jsonl.gz `
  --collect-all --collect-only `
  --collect-out runs\forest_probe\positions-all.jsonl

0..27 | ForEach-Object {
  Start-Process -NoNewWindow python -ArgumentList @(
    'tools\research\forest_probe\probe.py',
    '--cards','D:\arena\cards',
    '--archive','D:\arena\data\data127.games.jsonl.gz',
    '--archive','D:\arena\data\data143.games.jsonl.gz',
    '--positions','runs\forest_probe\positions.jsonl',
    '--policy', $POLICY,
    '--seeds','24',
    '--shard', "$_",
    '--shards','28',
    '--out', "runs\forest_probe\part-$_.jsonl"
  ) -RedirectStandardOutput "runs\forest_probe\part-$_.log" `
    -RedirectStandardError "runs\forest_probe\part-$_.err.log"
}

# After all 28 finish:
python tools\research\forest_probe\analyze.py runs\forest_probe\part-*.jsonl `
  --json-out runs\forest_probe\probe-summary.json
```

Same resume rule as the mulligan probe: `--out` is append; keys already
present are skipped.

Set `threads=1` in each spec when running 28 shards on the box.

## Tests

```bash
. "$HOME/.venvs/arena/bin/activate"
python -c "import arena"
python -m pytest py/tests/test_forest_probe.py -q
```

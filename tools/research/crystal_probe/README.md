# Crystal Rune replay counting

Research-only. No engine / serve / spec change. Replays recorded games where
`meta-rune-crystal` pilots either seat and counts the owner's six suspicions
(Depths/faith, evolve spend, Calge cost, makers-then-Calge, board overflow,
Shymm's crest).

The Forest Combo probe on `cursor/forest-combo` is the sibling that *scores*
rules with search. This tool only **counts** what M′ already did.

## Data

From the repo root:

```bash
git fetch origin results captures

mkdir -p results/run112
git show origin/results:reply-refit-data/run112/leaf112rq.json \
  > results/run112/leaf112rq.json

mkdir -p /tmp/crystal-data
git show origin/results:reply-refit-data/data127/data127.games.jsonl.gz \
  > /tmp/crystal-data/data127.games.jsonl.gz
git show origin/results:reply-refit-data/data143/data143.games.jsonl.gz \
  > /tmp/crystal-data/data143.games.jsonl.gz
git archive origin/captures captures --output /tmp/crystal-data/captures.tar
tar -xf /tmp/crystal-data/captures.tar -C /tmp/crystal-data
```

M′ (both archives; `data143` also sets `oopen=2,hres=1200`):

```
h0:nodes=32000,horizon=3,k=8,tkill=10000,tkroll=8,hbcheck=2000,fuseguard=1,okill=15,hbk=16,alloc=world,threads=1,lostrank=4000,order=h0-order-v59,oorder=h0-order-v59,oopen=1,onext=0,deal=block,net=results/run112/leaf112rq.json,mull=leaf,mulls=256,osteps=12
```

Counting does not run search and does not need the leaf file.

Sweep 153 on `origin/results` has summaries, not recorded games, so it is not
replayed here.

## Linux / cloud

```bash
. "$HOME/.venvs/arena/bin/activate"
cd /path/to/arena
maturin develop --release -m py/Cargo.toml

python tools/research/crystal_probe/count.py \
  --cards cards \
  --archive /tmp/crystal-data/data127.games.jsonl.gz \
  --archive /tmp/crystal-data/data143.games.jsonl.gz \
  --captures /tmp/crystal-data/captures \
  --json-out runs/crystal_probe/summary.json
```

`--limit N` (archives) and `--limit-captures N` cap how many Crystal games are
replayed.

## Owner box (Windows)

```powershell
D:\arena\.venv\Scripts\Activate.ps1
Set-Location D:\arena
maturin develop --release -m py/Cargo.toml

python tools\research\crystal_probe\count.py `
  --cards D:\arena\cards `
  --archive D:\arena\data\data127.games.jsonl.gz `
  --archive D:\arena\data\data143.games.jsonl.gz `
  --captures D:\arena\captures `
  --json-out runs\crystal_probe\summary.json
```

## Tests

```bash
. "$HOME/.venvs/arena/bin/activate"
python -c "import arena"
python -m pytest py/tests/test_crystal_probe.py -q
```

```powershell
python -c "import arena"
python -m pytest py\tests\test_crystal_probe.py -q
```

## Output

`summary.json` has one cohort per population:

| cohort | source |
|---|---|
| `archive` | M′ vs M′ Crystal games in the matchup JSONL |
| `owner` | tablet captures where the human seat is Crystal Rune |
| `capture_bot` | tablet captures where the bot seat is Crystal Rune |

Each cohort has counts, per-game rates, distributions, and up to eight
`(game, turn, ply)` examples per finding. `depths.hold` scores the
hold-for-value / release-when-needed exceptions (danger, spare copy,
faith/turn/deck, last chance, chance to win now) on every Depths play and
every loss with Depths still in hand. `encode` records whether v3 leaf
features see faith and Calge's reduced hand cost.

The write-up is `docs/research/crystal-rune-2026-12.md`.

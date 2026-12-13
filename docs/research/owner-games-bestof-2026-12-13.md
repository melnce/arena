# Owner vs browser Max (`bestof=2`), 2026-12-13

Replay of the owner's seven games after Max started serving `bestof=2`
(PRs #212, #217, #219, #220). Engine `35ee881`. Human on side `a` (Abyss
Midrange). Bot Forest Combo in games 1–4 (`4e478c99`) and Rune Test Subject
in games 5–7 (`94eb9852`). Policy in every capture:

```
h0:nodes=64000,horizon=3,k=16,...,threads=8,oopen=3,...,hres=1600,bestof=2
```

**No code changes to `engine/`, `ui/`, `wasm/`, or `py/`.** Scripts and
raw output live under `tools/research/owner_games_bestof/`. Branch
`cursor/owner-games-bestof` only; no PR.

Method: one persistent native `H0` per game, `policy_rng(seed + n)` for bot
decision `n` (mulligan included), same protocol as
`engine/tests/h0_bestof_protocol.rs`. Native fidelity ran with `threads=4`
(capture spec is `threads=8`). The G2 mismatch was re-probed at `threads=1`
and through the wasm `BestofHost` driver (`tools/research/owner_games_bestof/wasm_driver.mjs`,
sequential `H0Job`, node wasm-pack build).

Reference value: Max spec **without** `bestof`, `k=32`, `nodes=128000`,
`threads=4`. Games 1, 2 and 6 were scored in full (the brief allowed that
cut). Games 3–5 and 7 are fidelity-only. Plain Max (no `bestof`, same seed)
was scored on the ten largest losses, not on every position.

The reference is the bot's own net at a higher budget. It is not ground
truth against this human. That caveat is loudest on Moelle / Magachiyo /
World of Games sequencing, where the net is scoring Forest combo lines
against a live Abyss board.

## 1. Fidelity

No `reseed` steps in any capture. `bot_meta` plies equal bot-side actions
in every game. Mulligan was always the first bot decision (`n=0`) and
always matched (bestof is stripped on mulligan). No sign of an undo.

| G | created (UTC) | file | bot deck | winner | bot decisions | match | plans | follows | replans | div | close | 1st≠ | kept≠0 |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| 1 | 13:03 | `4204263428688884658-4e478c99-y8z8bzscqm` | Forest | human | 73 | 73 | 19 | 72 | 7 | 7 | 0 | 5 | 5 |
| 2 | 13:18 | `16531221129505372705-4e478c99-guhpyscavc` | Forest | **bot** | 67 | 64 | 18 | 58 | 6 | 7 | 1 | 5 | 2 |
| 3 | 13:40 | `15554005320409987141-4e478c99-dcjp9ov16n` | Forest | human | 36 | 36 | 10 | 35 | 3 | 3 | 0 | 1 | 2 |
| 4 | 13:45 | `3459090022743813117-4e478c99-qxixwyp2y9` | Forest | human | 52 | 52 | 10 | 51 | 2 | 2 | 0 | 2 | 2 |
| 5 | 13:55 | `3459090022743813117-94eb9852-w629gi3mws` | Rune | human | 44 | 44 | 7 | 43 | 0 | 0 | 0 | 0 | 1 |
| 6 | 13:59 | `10430981417785814311-94eb9852-smxmrwngfn` | Rune | **bot** | 45 | 45 | 9 | 44 | 1 | 1 | 0 | 1 | 2 |
| 7 | 14:05 | `4894859173151167773-94eb9852-ohuwvr4y0e` | Rune | human | 38 | 38 | 10 | 37 | 3 | 3 | 0 | 1 | 2 |

`close` is `close_search` decisions (planning closed mid-turn). Every game
ended with `planning_closed = false`. `1st≠` / `kept≠0` are
`bestof_first_actions_differ` / `bestof_kept_not_zero`.

Six of seven games are a perfect native match. The only independent
mismatch is **G2 ply 70, turn 9, `plan_follow`, seed `16531221129505372740`
(`capture.seed + 35`)**.

### G2 ply 70

Empty Forest board, 9 PP. Human board: Raz, Adahime, Netherworld
Lieutenant, Lilith, Skeleton. Bot hand includes Virid Lieutenant, two
Magachiyo, Setus & Maisha, Moelle, three Leafshadow Assassin, Deepwood
Bounty.

| source | action | notes |
|---|---|---|
| browser (capture) | play **Leafshadow Assassin** (hand 6) | worker pool, 76.0 s |
| native H0 `threads=4` | play **Magachiyo, Aromatic Convict** (hand 1) | 146.0 s, `last_value=29.734`, `first_actions_differ=1`, `kept_not_zero=1` |
| native H0 `threads=1` | Magachiyo (hand 1) | 483 s, same counters |
| wasm `BestofHost` + sequential `H0Job` | Magachiyo (hand 1) | 710 s. Plan 0 judge **14.153**, plan 1 judge **29.734**, kept plan 1 |

Cause: **plan ranking**, not seed numbering, not mulligan, not a follow of
an already-installed plan. Native and sequential wasm agree with each
other. The browser's 8-core worker pool does not.

That is a same-seed browser/native divergence. It is **not** a `BestofHost`
/ engine-protocol bug: the wasm driver that mirrors `ui/src/bestof-driver.ts`
reproduced native. The remaining suspects are the worker-pool `H0Job`
world split versus sequential/native rayon, and `threads=8` in the served
spec versus the sequential job. The 6-minute Max turn guard
(`MAX_TURN_GUARD_MS=360000`) did not fire (76 s).

Later G2 mismatches at ply 73 (follow: Moelle vs Virid) and ply 76 (search:
Sprouting Initiate attacks Adahime vs Skeleton) are **desync** after the
replay applied the captured Assassin while the native host still held the
Magachiyo plan. They are not independent seed bugs.

Live reference at this exact position (`k=32`, `nodes=128000`, no bestof)
prefers **Assassin hand 8** (value 8.76) over captured Assassin hand 6
(7.77, loss 0.99). Bestof's dealt-copy judge (29.73 for the Magachiyo
plan) is a different number on a fake opponent hand. The browser's
Assassin was the **better live play**. The bot won G2. This flip does not
explain the owner's 5–2.

## 2. Where the play loses value

Positions with ≥3 legal actions, from turn 3, scored with Max without
`bestof` at `k=32`, `nodes=128000`. Games **1, 2, 6** only (128 positions;
119 scored; 9 unscored because the search returned no candidate values —
instant lethal, G2 ply 123 Magachiyo-to-face and G6 turn 8 Alchemic Flare
line).

| game | winner | scored | mean loss | max | sum | n with loss > 0.01 |
|---|---|---|---|---|---|---|
| 1 Forest | human | 48 | **0.603** | 4.353 | 28.94 | 16 |
| 2 Forest | bot | 45 | 0.192 | 2.172 | 8.64 | 9 |
| 6 Rune | bot | 26 | 0.034 | 0.770 | 0.88 | 2 |

Per turn (sum of captured-vs-reference loss):

| turn | G1 | G2 | G6 |
|---|---|---|---|
| 3 | 0.03 | 0.00 | 0.00 |
| 4 | 0.00 | **2.17** | 0.00 |
| 5 | 3.41 | 0.00 | 0.11 |
| 6 | **9.76** | 0.09 | **0.77** |
| 7 | 3.03 | 2.28 | 0.00 |
| 8 | 0.36 | 0.06 | (lethal, unscored) |
| 9 | 1.66 | 1.64 | — |
| 10 | **6.96** | 0.54 | — |
| 11 | 0.46 | 1.85 | — |
| 12 | 3.28 | (lethal) | — |

Losses cluster on **followed plan steps**, not live search:

| kind | n | mean | max | n > 0.5 |
|---|---|---|---|---|
| `follow` (committed plan step) | 78 | 0.321 | 4.353 | 12 |
| `plan_follow` (first step of a new plan) | 24 | 0.531 | 3.283 | 6 |
| `replan_follow` | 11 | 0.059 | 0.651 | 1 |
| `search` / `close_search` | 6 | 0.000 | 0.000 | 0 |

The five live-search decisions that qualified (all G2, after planning
closed on turn 9) matched the reference. Value leaks while the bot is
**executing a plan built on a dealt copy of the opponent's hand**, then
following those steps on the real Abyss board.

### Ten largest losses

Plain Max (no `bestof`, same seed, Max `k=16`/`nodes=64000`) was scored at
these ten positions only. `plain_loss = 0` means plain Max would have
picked the reference's best.

| # | G | T | ply | kind | cap loss | plain loss | captured | reference preferred | board |
|---|---|---|---|---|---|---|---|---|---|
| 1 | 1 | 10 | 95 | follow | **4.35** | **0** | Moelle's fanfare: return **Moelle** | return **Magachiyo** | Moelle vs Macmillan + 3 Rotting Zombies |
| 2 | 1 | 12 | 124 | plan_follow | **3.28** | **0** | play **Moelle** | play **Sathanid, Eld Lance** | empty vs Garodeth vs. Zeth |
| 3 | 1 | 6 | 43 | follow | 3.19 | 3.19 | play **World of Games** | play **Magachiyo** | Fairy vs Raz |
| 4 | 1 | 6 | 45 | follow | 2.94 | **0** | Virewind Fencer **attacks Raz** | play **Sprouting Initiate** (Rush) | Fairy + WoG + Fencer vs Raz |
| 5 | 1 | 6 | 42 | plan_follow | 2.85 | 0.84 | play **Fairy** | play **World of Games** (plain: Magachiyo) | empty vs Raz |
| 6 | 1 | 10 | 99 | follow | 2.60 | 2.60 | play **Crimson Incense** | Fairy **attacks Rotting Zombie** | Moelle, Lyria, Magachiyo, Fairy vs 1 Zombie |
| 7 | 1 | 7 | 57 | follow | 2.56 | **0** | **super-evolve** Setus & Maisha | **attack face** with Setus | WoG + Setus, human empty |
| 8 | 2 | 4 | 16 | plan_follow | 2.17 | 1.90 | play **World of Games** | play **Thestae** (plain: Magachiyo) | WoG vs Baal |
| 9 | 2 | 11 | 110 | follow | 1.85 | 1.85 | play **Magachiyo** | play **Virid Lieutenant** (combo draw) | Assassin + Fairy vs Highwire Feline + tokens |
| 10 | 2 | 7 | 49 | follow | 1.84 | 1.84 | play **Deepwood Bounty** (heal 1) | play **Moelle** | Great Hart vs Adahime + Skeleton |

On these ten spots, captured loss sums to **27.6** and plain Max to
**12.2**. Six of the ten would have been free under plain Max. Four would
have been the same mistake (World of Games vs Magachiyo after the Fairy
opener; Crimson Incense vs trading the Fairy; Magachiyo vs Virid;
Deepwood Bounty vs Moelle).

G1 turn 6 is one bad plan, not three independent blunders: the dealt copy
opens **Fairy** instead of Magachiyo / World of Games, then follows World
of Games, then spends the Fencer attacking Raz instead of developing
Sprouting Initiate. G1 turn 10 is the same pattern on Moelle's fanfare:
the plan returns Moelle to deck instead of Magachiyo, with Macmillan and
three Zombies sitting opposite.

G6 (Rune, bot win) is almost flat. The bot's own eval says it played close
to the reference until the unscored lethal on turn 8.

## 3. Reading

Not a native/wasm engine bug, and not seed numbering. Six games replay
bit-identically. The one browser-only plan-ranking flip (G2 T9 Assassin vs
Magachiyo) agrees with live eval and happened in a game the **bot won**.

The owner's 5–2 is mostly **matchup plus variance**, with a real **bestof
weakness** on Forest Combo against a developed Abyss board. Between equal
bots the owner quoted ~55 % Abyss vs Forest and ~61 % vs Rune; expected
human wins in this set are about 4.0, observed 5 (Forest 3–1, Rune 2–1).
P(≥5 wins in 7 at p=0.55) is about 0.32. The earlier 8/30 against
`oopen=2` Max is a different deck and a different bot. Seven games cannot
carry a 70-point swing by themselves.

What *is* visible in the eval: `bestof=2` commits a whole Forest turn on a
determinized opponent hand (`bestofk=16`, `deal=block`). Against Abyss
Midrange that copy is a lie — tokens, wards, and Raz/Macmillan/Adahime
are not what the plan trained on — and the bot then **follows** those
steps for free (`follow` mean loss 0.32, `plan_follow` 0.53, live `search`
0.00). Plain Max, deciding live, would have avoided the two biggest
Moelle mistakes. The +20 Elo of bestof at the test-bot budget with
`oopen=1` does not have to transfer to Max vs this human.

Caveat again: the reference is the same net. If Magachiyo-to-clear-zombies
is overfit relative to Moelle-the-ward, the 4.35 "loss" on G1 T10 is the
net talking to itself.

### What to test next

1. Same G2 ply 70 seed in the **browser worker pool** with `threads=1` /
   sequential jobs, to pin the ranking flip on the pool rather than wasm
   arithmetic.
2. Forest Combo vs Abyss Midrange, Max budget, with and without `bestof=2`,
   a few hundred games — the equal-bot +20 Elo was not this matchup.
3. Rate how often the kept plan's first action disagrees with a live Max
   search at the same seed (`1st≠` is already 5/19 plans in G1).
4. Finish reference scoring on games 3–5 and 7 if the G1 pattern should
   be confirmed on the other Forest losses.
5. If changing the served spec: judge the plan on the **live** state, or
   raise `bestofk`, before touching `bestof=2` itself.

## How to rerun

```bash
. "$HOME/.venvs/arena/bin/activate"
export CARGO_TARGET_DIR=/agent/repos/arena/target
cargo build --release --manifest-path tools/research/owner_games_bestof/Cargo.toml
./target/release/owner-games-bestof fidelity --games 1,2,3,4,5,6,7 --threads 4
# mismatch dump: tools/research/owner_games_bestof/out/mismatch-g2.json
node tools/research/owner_games_bestof/wasm_driver.mjs \
  tools/research/owner_games_bestof/out/mismatch-g2.json
./target/release/owner-games-bestof score --games 1,2,6 --threads 4 --skip-plain
# top-10 plain Max:
SCORE_PLIES=1:95,1:124,1:43,1:45,1:42,1:99,1:57,2:16,2:110,2:49 \
  ./target/release/owner-games-bestof score --games 1,2 --threads 4
```

Wasm driver expects `wasm-pack --target nodejs` output at `wasm/pkg-node`.

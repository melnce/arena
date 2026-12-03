# teach112: Runecraft, Swordcraft, Havencraft and Dragoncraft exploration games against the 16 meta lists (runbook 112, item 6)

- verdict: DATA OK
- teacher: `h0:nodes=32000,horizon=3,k=8,tkill=10000,tkroll=8,hbcheck=2000,fuseguard=1,okill=15,hbk=16,alloc=world,threads=1,lostrank=4000,order=h0-order-v59,oorder=h0-order-v53,oopen=1,onext=0,deal=block,net=results/run112/leaf112rq.json,mull=leaf,mulls=256`
- engine: `6eb75b762615ff5ea2df9fa533f6131b95a8df49`, seed 11201
- games: 4096 of 4096 planned (0 stopped at 1000 decisions, 0 raised errors, 0 unreadable files moved aside); 2.33 h in 1 segment(s), 1754.5 games/h
- replay check (every game replayed from its seed and actions): 4096 of 4096 (100.00 %)
- check: search decisions that played a candidate with the best aggregate: 251199 of 251199 (100.00 %)
- check: candidates whose aggregate is the mean of their worlds: 1345820 of 1345820 (100.00 %)
- decisions: 335678; with two or more candidates: 256324
- paths: {'search': 254901, 'single_legal': 53463, 'take_kill': 16235, 'mulligan': 8192, 'take_kill_roll': 1402, 'holdback_trade': 950, 'holdback_resample': 473, 'consensus_lethal': 62}
- candidates per decision (2+): {'n': 256324, 'mean': 5.25, 'median': 4, 'p90': 9, 'p99': 16, 'max': 40}
- duplicate candidates (same values, line ends and lengths in every world as an earlier candidate): 66762 of 1279688 (5.22 %)
- gap between the best and second-best aggregate: {'n': 256324, 'mean': 3.114, 'median': 0.654, 'p90': 8.001, 'p99': 34.73, 'max': 160.0}
- hbk ran 2413 times, flipped 473; hbcheck ran 1940 times; lostrank ran 3702 times (played another move than the first best-scored one: 2919; left out of the search check)
- world line ends over all candidates (10766560; O = opp_open, N = opp_next, W = own_next, X = next_leaf, ? = unknown): {'o': 3736109, 'O': 3371376, 'C': 1580220, 'L': 825082, 't': 689093, 'D': 526584, 'T': 20204, 'c': 17624, 'd': 268}
- seconds per decision, one core: {'n': 335678, 'mean': 0.698, 'median': 0.164, 'p90': 2.143, 'p99': 5.373, 'max': 17.561}
- seconds per search decision, one core: {'n': 254901, 'mean': 0.905, 'median': 0.358, 'p90': 2.531, 'p99': 5.781, 'max': 17.004}
- seconds per turn (all of one player's decisions in a turn), one core: {'n': 68435, 'mean': 3.4, 'median': 1.011, 'p90': 9.92, 'p99': 26.649, 'max': 88.432}
- decisions per game: {'n': 4096, 'mean': 81.953, 'median': 78, 'p90': 117, 'p99': 162, 'max': 197}; turns: {'n': 4096, 'mean': 8.625, 'median': 8, 'p90': 11, 'p99': 15, 'max': 18}
- first-seat win rate: 0.5303 over 4096 decisive games
- data: 77.9 MB in 4096 files; archive teach112-games.jsonl.gz 75.9 MB

## Exploration

- the exploring seat: win rate 0.1313 over 4096 games; runecraft 0.1055 (1024), swordcraft 0.165 (1024), havencraft 0.126 (1024), dragoncraft 0.1289 (1024); rebuilt decks 0.1978, scratch decks 0.0649; going first 0.1616, second 0.1011
- exploration-pool cards played in a deck: 315 of 315; decks per card: {'n': 315, 'mean': 313.695, 'median': 256, 'p90': 669, 'p99': 1073, 'max': 1331}; fewest: [(113, '10633110'), (118, '10921120'), (119, '10021120'), (119, '10434120'), (122, '10523110')]
- cards in the exploring decks of the games that raised errors (most often first): none

| opponent list | the exploring seat's win rate (games) | runecraft | swordcraft | havencraft | dragoncraft |
|---|---|---|---|---|---|
| meta-abyss-aggro | 0.2734 (256) | 0.1719 | 0.3438 | 0.25 | 0.3281 |
| meta-abyss-midrange | 0.1055 (256) | 0.0781 | 0.1406 | 0.125 | 0.0781 |
| meta-dragon-aggro | 0.2539 (256) | 0.2812 | 0.3281 | 0.25 | 0.1562 |
| meta-dragon-ramp | 0.1055 (256) | 0.125 | 0.125 | 0.0625 | 0.1094 |
| meta-forest-combo | 0.1016 (256) | 0.0938 | 0.1406 | 0.1406 | 0.0312 |
| meta-haven-amulet | 0.1758 (256) | 0.1719 | 0.2344 | 0.125 | 0.1719 |
| meta-haven-evo | 0.0938 (256) | 0.0781 | 0.1094 | 0.0625 | 0.125 |
| meta-haven-kukishiro | 0.1133 (256) | 0.1094 | 0.0938 | 0.125 | 0.125 |
| meta-portal-af | 0.0703 (256) | 0.0312 | 0.1406 | 0.0625 | 0.0469 |
| meta-portal-cutthroat | 0.0977 (256) | 0.1094 | 0.1094 | 0.1094 | 0.0625 |
| meta-portal-evo | 0.0938 (256) | 0.0156 | 0.1094 | 0.125 | 0.125 |
| meta-rune-crystal | 0.168 (256) | 0.1094 | 0.1406 | 0.1875 | 0.2344 |
| meta-rune-spell | 0.1836 (256) | 0.0938 | 0.2344 | 0.2188 | 0.1875 |
| meta-rune-test-subject | 0.0898 (256) | 0.0625 | 0.125 | 0.0312 | 0.1406 |
| meta-sword-loot | 0.1094 (256) | 0.0938 | 0.2031 | 0.0781 | 0.0625 |
| meta-sword-rally | 0.0664 (256) | 0.0625 | 0.0625 | 0.0625 | 0.0781 |

## Win rate by deck (both seats; the exploration decks together as one row)

| deck | win rate |
|---|---|
| meta-sword-rally | 0.934 |
| meta-portal-af | 0.930 |
| meta-rune-test-subject | 0.910 |
| meta-haven-evo | 0.906 |
| meta-portal-evo | 0.906 |
| meta-portal-cutthroat | 0.902 |
| meta-forest-combo | 0.898 |
| meta-abyss-midrange | 0.894 |
| meta-dragon-ramp | 0.894 |
| meta-sword-loot | 0.891 |
| meta-haven-kukishiro | 0.887 |
| meta-rune-crystal | 0.832 |
| meta-haven-amulet | 0.824 |
| meta-rune-spell | 0.816 |
| meta-dragon-aggro | 0.746 |
| meta-abyss-aggro | 0.727 |
| rshd-explore | 0.131 |

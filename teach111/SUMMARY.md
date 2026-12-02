# teach111: Runecraft, Swordcraft, Havencraft and Dragoncraft exploration games against the 16 meta lists (runbook 111)

- verdict: DATA OK
- teacher: `h0:nodes=32000,horizon=3,k=8,tkill=10000,tkroll=8,hbcheck=2000,fuseguard=1,okill=15,hbk=16,alloc=world,threads=1,lostrank=4000,order=h0-order-v59,oorder=h0-order-v53,oopen=1,onext=0,deal=block,net=results/run106/leaf106rq.json,mull=leaf,mulls=256`
- engine: `6eb75b762615ff5ea2df9fa533f6131b95a8df49`, seed 11101
- games: 8192 of 8192 planned (0 stopped at 1000 decisions, 0 raised errors, 0 unreadable files moved aside); 5.06 h in 2 segment(s), 1617.6 games/h
- replay check (every game replayed from its seed and actions): 8192 of 8192 (100.00 %)
- check: search decisions that played a candidate with the best aggregate: 500138 of 500138 (100.00 %)
- check: candidates whose aggregate is the mean of their worlds: 2675054 of 2675054 (100.00 %)
- decisions: 670800; with two or more candidates: 510884
- paths: {'search': 507728, 'single_legal': 107966, 'take_kill': 32520, 'mulligan': 16384, 'take_kill_roll': 2962, 'holdback_trade': 2120, 'holdback_resample': 1036, 'consensus_lethal': 84}
- candidates per decision (2+): {'n': 510884, 'mean': 5.236, 'median': 4, 'p90': 9, 'p99': 16, 'max': 36}
- duplicate candidates (same values, line ends and lengths in every world as an earlier candidate): 133451 of 2540098 (5.25 %)
- gap between the best and second-best aggregate: {'n': 510884, 'mean': 3.669, 'median': 1.005, 'p90': 9.556, 'p99': 36.881, 'max': 160.0}
- hbk ran 5164 times, flipped 1036; hbcheck ran 4128 times; lostrank ran 7590 times (played another move than the first best-scored one: 5829; left out of the search check)
- world line ends over all candidates (21400432; O = opp_open, N = opp_next, W = own_next, X = next_leaf, ? = unknown): {'o': 7427264, 'O': 6717040, 'C': 3039631, 'L': 1664357, 't': 1410892, 'D': 1065588, 'T': 39900, 'c': 35319, 'd': 441}
- seconds per decision, one core: {'n': 670800, 'mean': 0.756, 'median': 0.187, 'p90': 2.307, 'p99': 5.795, 'max': 31.87}
- seconds per search decision, one core: {'n': 507728, 'mean': 0.984, 'median': 0.398, 'p90': 2.724, 'p99': 6.238, 'max': 21.744}
- seconds per turn (all of one player's decisions in a turn), one core: {'n': 135463, 'mean': 3.718, 'median': 1.166, 'p90': 10.824, 'p99': 28.325, 'max': 108.513}
- decisions per game: {'n': 8192, 'mean': 81.885, 'median': 78, 'p90': 117, 'p99': 164, 'max': 219}; turns: {'n': 8192, 'mean': 8.539, 'median': 8, 'p90': 11, 'p99': 15, 'max': 19}
- first-seat win rate: 0.5277 over 8192 decisive games
- data: 157.1 MB in 8192 files; archive teach111-games.jsonl.gz 152.8 MB

## Exploration

- the exploring seat: win rate 0.1385 over 8192 games; runecraft 0.1191 (2048), swordcraft 0.1914 (2048), havencraft 0.1255 (2048), dragoncraft 0.1182 (2048); rebuilt decks 0.2078, scratch decks 0.0693; going first 0.1663, second 0.1108
- exploration-pool cards played in a deck: 315 of 315; decks per card: {'n': 315, 'mean': 628.146, 'median': 492, 'p90': 1339, 'p99': 2153, 'max': 2698}; fewest: [(236, '10532110'), (239, '10432310'), (245, '10731310'), (247, '10921120'), (251, '10061210')]
- cards in the exploring decks of the games that raised errors (most often first): none

| opponent list | the exploring seat's win rate (games) | runecraft | swordcraft | havencraft | dragoncraft |
|---|---|---|---|---|---|
| meta-abyss-aggro | 0.2246 (512) | 0.2188 | 0.2656 | 0.2188 | 0.1953 |
| meta-abyss-midrange | 0.1113 (512) | 0.0859 | 0.1406 | 0.1562 | 0.0625 |
| meta-dragon-aggro | 0.2754 (512) | 0.3281 | 0.3594 | 0.2812 | 0.1328 |
| meta-dragon-ramp | 0.1094 (512) | 0.0938 | 0.2188 | 0.0547 | 0.0703 |
| meta-forest-combo | 0.1348 (512) | 0.1172 | 0.1641 | 0.1484 | 0.1094 |
| meta-haven-amulet | 0.1777 (512) | 0.1406 | 0.2266 | 0.1172 | 0.2266 |
| meta-haven-evo | 0.0859 (512) | 0.0781 | 0.0859 | 0.0312 | 0.1484 |
| meta-haven-kukishiro | 0.1348 (512) | 0.1016 | 0.2031 | 0.0938 | 0.1406 |
| meta-portal-af | 0.0527 (512) | 0.0234 | 0.0859 | 0.0625 | 0.0391 |
| meta-portal-cutthroat | 0.1055 (512) | 0.0781 | 0.1875 | 0.0547 | 0.1016 |
| meta-portal-evo | 0.0879 (512) | 0.0547 | 0.1094 | 0.0938 | 0.0938 |
| meta-rune-crystal | 0.2363 (512) | 0.1953 | 0.3125 | 0.2578 | 0.1797 |
| meta-rune-spell | 0.1816 (512) | 0.1797 | 0.2344 | 0.1797 | 0.1328 |
| meta-rune-test-subject | 0.0801 (512) | 0.0547 | 0.1016 | 0.0781 | 0.0859 |
| meta-sword-loot | 0.1309 (512) | 0.1016 | 0.2109 | 0.0938 | 0.1172 |
| meta-sword-rally | 0.0879 (512) | 0.0547 | 0.1562 | 0.0859 | 0.0547 |

## Win rate by deck (both seats; the exploration decks together as one row)

| deck | win rate |
|---|---|
| meta-portal-af | 0.947 |
| meta-rune-test-subject | 0.920 |
| meta-haven-evo | 0.914 |
| meta-portal-evo | 0.912 |
| meta-sword-rally | 0.912 |
| meta-portal-cutthroat | 0.894 |
| meta-dragon-ramp | 0.891 |
| meta-abyss-midrange | 0.889 |
| meta-sword-loot | 0.869 |
| meta-forest-combo | 0.865 |
| meta-haven-kukishiro | 0.865 |
| meta-haven-amulet | 0.822 |
| meta-rune-spell | 0.818 |
| meta-abyss-aggro | 0.775 |
| meta-rune-crystal | 0.764 |
| meta-dragon-aggro | 0.725 |
| rshd-explore | 0.139 |

# teach116: Runecraft, Swordcraft, Havencraft and Dragoncraft exploration games against the 16 meta lists (runbook 116, step 4)

- verdict: DATA OK
- teacher: `h0:nodes=32000,horizon=3,k=8,tkill=10000,tkroll=8,hbcheck=2000,fuseguard=1,okill=15,hbk=16,alloc=world,threads=1,lostrank=4000,order=h0-order-v59,oorder=h0-order-v53,oopen=1,onext=0,deal=block,net=results/run112/leaf112rq.json,mull=leaf,mulls=256`
- engine: `6eb75b762615ff5ea2df9fa533f6131b95a8df49`, seed 11601
- games: 4096 of 4096 planned (0 stopped at 1000 decisions, 0 raised errors, 0 unreadable files moved aside); 2.35 h in 1 segment(s), 1739.3 games/h
- replay check (every game replayed from its seed and actions): 4096 of 4096 (100.00 %)
- check: search decisions that played a candidate with the best aggregate: 252036 of 252036 (100.00 %)
- check: candidates whose aggregate is the mean of their worlds: 1347101 of 1347101 (100.00 %)
- decisions: 337228; with two or more candidates: 257118
- paths: {'search': 255542, 'single_legal': 53896, 'take_kill': 16420, 'mulligan': 8192, 'take_kill_roll': 1545, 'holdback_trade': 1049, 'holdback_resample': 527, 'consensus_lethal': 57}
- candidates per decision (2+): {'n': 257118, 'mean': 5.239, 'median': 4, 'p90': 9, 'p99': 16, 'max': 34}
- duplicate candidates (same values, line ends and lengths in every world as an earlier candidate): 66318 of 1280718 (5.18 %)
- gap between the best and second-best aggregate: {'n': 257118, 'mean': 3.124, 'median': 0.662, 'p90': 8.06, 'p99': 34.024, 'max': 160.0}
- hbk ran 2580 times, flipped 527; hbcheck ran 2053 times; lostrank ran 3506 times (played another move than the first best-scored one: 2731; left out of the search check)
- world line ends over all candidates (10776808; O = opp_open, N = opp_next, W = own_next, X = next_leaf, ? = unknown): {'o': 3737709, 'O': 3379582, 'C': 1572529, 'L': 834488, 't': 683988, 'D': 531059, 'T': 19156, 'c': 17809, 'd': 488}
- seconds per decision, one core: {'n': 337228, 'mean': 0.7, 'median': 0.165, 'p90': 2.151, 'p99': 5.381, 'max': 23.434}
- seconds per search decision, one core: {'n': 255542, 'mean': 0.91, 'median': 0.364, 'p90': 2.541, 'p99': 5.777, 'max': 23.434}
- seconds per turn (all of one player's decisions in a turn), one core: {'n': 68513, 'mean': 3.425, 'median': 1.03, 'p90': 10.055, 'p99': 26.562, 'max': 97.041}
- decisions per game: {'n': 4096, 'mean': 82.331, 'median': 78, 'p90': 116, 'p99': 165, 'max': 234}; turns: {'n': 4096, 'mean': 8.63, 'median': 8, 'p90': 11, 'p99': 14, 'max': 20}
- first-seat win rate: 0.5205 over 4096 decisive games
- data: 78.2 MB in 4096 files; archive teach116-games.jsonl.gz 76.1 MB

## Exploration

- the exploring seat: win rate 0.126 over 4096 games; runecraft 0.084 (1024), swordcraft 0.1689 (1024), havencraft 0.1191 (1024), dragoncraft 0.1318 (1024); rebuilt decks 0.1802, scratch decks 0.0718; going first 0.1465, second 0.1055
- exploration-pool cards played in a deck: 315 of 315; decks per card: {'n': 315, 'mean': 314.19, 'median': 251, 'p90': 654, 'p99': 1074, 'max': 1304}; fewest: [(122, '10633110'), (123, '10021120'), (124, '10432310'), (124, '10921120'), (125, '10822310')]
- cards in the exploring decks of the games that raised errors (most often first): none

| opponent list | the exploring seat's win rate (games) | runecraft | swordcraft | havencraft | dragoncraft |
|---|---|---|---|---|---|
| meta-abyss-aggro | 0.2188 (256) | 0.1719 | 0.2969 | 0.1875 | 0.2188 |
| meta-abyss-midrange | 0.082 (256) | 0.0469 | 0.0781 | 0.1094 | 0.0938 |
| meta-dragon-aggro | 0.2461 (256) | 0.2344 | 0.3125 | 0.2656 | 0.1719 |
| meta-dragon-ramp | 0.1172 (256) | 0.0469 | 0.1562 | 0.0625 | 0.2031 |
| meta-forest-combo | 0.1094 (256) | 0.0781 | 0.1719 | 0.125 | 0.0625 |
| meta-haven-amulet | 0.1758 (256) | 0.1094 | 0.2188 | 0.2188 | 0.1562 |
| meta-haven-evo | 0.0898 (256) | 0.0625 | 0.0938 | 0.0625 | 0.1406 |
| meta-haven-kukishiro | 0.1406 (256) | 0.1094 | 0.2031 | 0.0781 | 0.1719 |
| meta-portal-af | 0.0703 (256) | 0.0469 | 0.0781 | 0.0781 | 0.0781 |
| meta-portal-cutthroat | 0.0938 (256) | 0.0312 | 0.1094 | 0.1094 | 0.125 |
| meta-portal-evo | 0.1055 (256) | 0.0938 | 0.125 | 0.1094 | 0.0938 |
| meta-rune-crystal | 0.1797 (256) | 0.1875 | 0.2188 | 0.1875 | 0.125 |
| meta-rune-spell | 0.1562 (256) | 0.0156 | 0.25 | 0.1719 | 0.1875 |
| meta-rune-test-subject | 0.0703 (256) | 0.0156 | 0.125 | 0.0312 | 0.1094 |
| meta-sword-loot | 0.0977 (256) | 0.0625 | 0.1719 | 0.0469 | 0.1094 |
| meta-sword-rally | 0.0625 (256) | 0.0312 | 0.0938 | 0.0625 | 0.0625 |

## Win rate by deck (both seats; the exploration decks together as one row)

| deck | win rate |
|---|---|
| meta-sword-rally | 0.938 |
| meta-portal-af | 0.930 |
| meta-rune-test-subject | 0.930 |
| meta-abyss-midrange | 0.918 |
| meta-haven-evo | 0.910 |
| meta-portal-cutthroat | 0.906 |
| meta-sword-loot | 0.902 |
| meta-portal-evo | 0.894 |
| meta-forest-combo | 0.891 |
| meta-dragon-ramp | 0.883 |
| meta-haven-kukishiro | 0.859 |
| meta-rune-spell | 0.844 |
| meta-haven-amulet | 0.824 |
| meta-rune-crystal | 0.820 |
| meta-abyss-aggro | 0.781 |
| meta-dragon-aggro | 0.754 |
| rshd-explore | 0.126 |

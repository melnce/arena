# teach112: Runecraft, Swordcraft, Havencraft and Dragoncraft exploration games against the 16 meta lists (runbook 112, item 6)

- verdict: DATA OK
- teacher: `h0:nodes=32000,horizon=3,k=8,tkill=10000,tkroll=8,hbcheck=2000,fuseguard=1,okill=15,hbk=16,alloc=world,threads=1,lostrank=4000,order=h0-order-v59,oorder=h0-order-v53,oopen=1,onext=0,deal=block,net=results/run112/leaf112rq.json,mull=leaf,mulls=256`
- engine: `6eb75b762615ff5ea2df9fa533f6131b95a8df49`, seed 11201
- games: 6144 of 6144 planned (0 stopped at 1000 decisions, 0 raised errors, 0 unreadable files moved aside); 3.54 h in 3 segment(s), 1736.4 games/h
- replay check (every game replayed from its seed and actions): 6144 of 6144 (100.00 %)
- check: search decisions that played a candidate with the best aggregate: 378313 of 378313 (100.00 %)
- check: candidates whose aggregate is the mean of their worlds: 2025671 of 2025671 (100.00 %)
- decisions: 505654; with two or more candidates: 386001
- paths: {'search': 383769, 'single_legal': 80691, 'take_kill': 24426, 'mulligan': 12288, 'take_kill_roll': 2159, 'holdback_trade': 1479, 'holdback_resample': 753, 'consensus_lethal': 89}
- candidates per decision (2+): {'n': 386001, 'mean': 5.248, 'median': 4, 'p90': 9, 'p99': 16, 'max': 40}
- duplicate candidates (same values, line ends and lengths in every world as an earlier candidate): 101080 of 1926640 (5.25 %)
- gap between the best and second-best aggregate: {'n': 386001, 'mean': 3.114, 'median': 0.657, 'p90': 8.012, 'p99': 34.678, 'max': 160.0}
- hbk ran 3726 times, flipped 753; hbcheck ran 2973 times; lostrank ran 5456 times (played another move than the first best-scored one: 4277; left out of the search check)
- world line ends over all candidates (16205368; O = opp_open, N = opp_next, W = own_next, X = next_leaf, ? = unknown): {'o': 5614092, 'O': 5086050, 'C': 2374326, 'L': 1238160, 't': 1033637, 'D': 799572, 'T': 30415, 'c': 28669, 'd': 447}
- seconds per decision, one core: {'n': 505654, 'mean': 0.697, 'median': 0.164, 'p90': 2.141, 'p99': 5.374, 'max': 33.15}
- seconds per search decision, one core: {'n': 383769, 'mean': 0.906, 'median': 0.359, 'p90': 2.528, 'p99': 5.782, 'max': 17.004}
- seconds per turn (all of one player's decisions in a turn), one core: {'n': 102779, 'mean': 3.41, 'median': 1.015, 'p90': 9.963, 'p99': 26.498, 'max': 93.539}
- decisions per game: {'n': 6144, 'mean': 82.3, 'median': 78, 'p90': 118, 'p99': 160, 'max': 202}; turns: {'n': 6144, 'mean': 8.634, 'median': 8, 'p90': 11, 'p99': 15, 'max': 18}
- first-seat win rate: 0.5282 over 6144 decisive games
- data: 117.3 MB in 6144 files; archive teach112-games.jsonl.gz 114.3 MB

## Exploration

- the exploring seat: win rate 0.1284 over 6144 games; runecraft 0.0964 (1536), swordcraft 0.1693 (1536), havencraft 0.1198 (1536), dragoncraft 0.1283 (1536); rebuilt decks 0.1911, scratch decks 0.0658; going first 0.1566, second 0.1003
- exploration-pool cards played in a deck: 315 of 315; decks per card: {'n': 315, 'mean': 471.184, 'median': 384, 'p90': 1000, 'p99': 1578, 'max': 2010}; fewest: [(179, '10633110'), (182, '10921120'), (186, '10523110'), (186, '10761110'), (188, '10021120')]
- cards in the exploring decks of the games that raised errors (most often first): none

| opponent list | the exploring seat's win rate (games) | runecraft | swordcraft | havencraft | dragoncraft |
|---|---|---|---|---|---|
| meta-abyss-aggro | 0.2552 (384) | 0.1667 | 0.3125 | 0.25 | 0.2917 |
| meta-abyss-midrange | 0.1068 (384) | 0.0729 | 0.125 | 0.125 | 0.1042 |
| meta-dragon-aggro | 0.2578 (384) | 0.25 | 0.3333 | 0.2812 | 0.1667 |
| meta-dragon-ramp | 0.1094 (384) | 0.1146 | 0.1146 | 0.0729 | 0.1354 |
| meta-forest-combo | 0.0964 (384) | 0.0833 | 0.1354 | 0.125 | 0.0417 |
| meta-haven-amulet | 0.1667 (384) | 0.1458 | 0.2396 | 0.1146 | 0.1667 |
| meta-haven-evo | 0.0938 (384) | 0.0521 | 0.1146 | 0.0625 | 0.1458 |
| meta-haven-kukishiro | 0.1276 (384) | 0.125 | 0.125 | 0.1146 | 0.1458 |
| meta-portal-af | 0.0703 (384) | 0.0417 | 0.125 | 0.0625 | 0.0521 |
| meta-portal-cutthroat | 0.0885 (384) | 0.0833 | 0.125 | 0.0729 | 0.0729 |
| meta-portal-evo | 0.0911 (384) | 0.0208 | 0.1354 | 0.1146 | 0.0938 |
| meta-rune-crystal | 0.1771 (384) | 0.125 | 0.2188 | 0.1458 | 0.2188 |
| meta-rune-spell | 0.1849 (384) | 0.0833 | 0.2396 | 0.2396 | 0.1771 |
| meta-rune-test-subject | 0.0729 (384) | 0.0417 | 0.1354 | 0.0208 | 0.0938 |
| meta-sword-loot | 0.1016 (384) | 0.0938 | 0.1771 | 0.0625 | 0.0729 |
| meta-sword-rally | 0.0547 (384) | 0.0417 | 0.0521 | 0.0521 | 0.0729 |

## Win rate by deck (both seats; the exploration decks together as one row)

| deck | win rate |
|---|---|
| meta-sword-rally | 0.945 |
| meta-portal-af | 0.930 |
| meta-rune-test-subject | 0.927 |
| meta-portal-cutthroat | 0.911 |
| meta-portal-evo | 0.909 |
| meta-haven-evo | 0.906 |
| meta-forest-combo | 0.904 |
| meta-sword-loot | 0.898 |
| meta-abyss-midrange | 0.893 |
| meta-dragon-ramp | 0.891 |
| meta-haven-kukishiro | 0.872 |
| meta-haven-amulet | 0.833 |
| meta-rune-crystal | 0.823 |
| meta-rune-spell | 0.815 |
| meta-abyss-aggro | 0.745 |
| meta-dragon-aggro | 0.742 |
| rshd-explore | 0.128 |

# teach111: Runecraft, Swordcraft, Havencraft and Dragoncraft exploration games against the 16 meta lists (runbook 111)

- verdict: DATA OK
- teacher: `h0:nodes=32000,horizon=3,k=8,tkill=10000,tkroll=8,hbcheck=2000,fuseguard=1,okill=15,hbk=16,alloc=world,threads=1,lostrank=4000,order=h0-order-v59,oorder=h0-order-v53,oopen=1,onext=0,deal=block,net=results/run106/leaf106rq.json,mull=leaf,mulls=256`
- engine: `6eb75b762615ff5ea2df9fa533f6131b95a8df49`, seed 11101
- games: 32768 of 32768 planned (0 stopped at 1000 decisions, 0 raised errors, 0 unreadable files moved aside); 19.32 h in 26 segment(s), 1695.9 games/h
- replay check (every game replayed from its seed and actions): 32768 of 32768 (100.00 %)
- check: search decisions that played a candidate with the best aggregate: 2005119 of 2005119 (100.00 %)
- check: candidates whose aggregate is the mean of their worlds: 10722169 of 10722169 (100.00 %)
- decisions: 2687565; with two or more candidates: 2047717
- paths: {'search': 2035036, 'single_legal': 431480, 'take_kill': 130940, 'mulligan': 65536, 'take_kill_roll': 11519, 'holdback_trade': 8478, 'holdback_resample': 4203, 'consensus_lethal': 373}
- candidates per decision (2+): {'n': 2047717, 'mean': 5.236, 'median': 4, 'p90': 9, 'p99': 16, 'max': 39}
- duplicate candidates (same values, line ends and lengths in every world as an earlier candidate): 534484 of 10179659 (5.25 %)
- gap between the best and second-best aggregate: {'n': 2047717, 'mean': 3.696, 'median': 1.01, 'p90': 9.591, 'p99': 37.398, 'max': 160.0}
- hbk ran 20746 times, flipped 4203; hbcheck ran 16543 times; lostrank ran 29917 times (played another move than the first best-scored one: 23154; left out of the search check)
- world line ends over all candidates (85777352; O = opp_open, N = opp_next, W = own_next, X = next_leaf, ? = unknown): {'o': 29774253, 'O': 26867004, 'C': 12178853, 'L': 6749360, 't': 5642824, 'D': 4279661, 'T': 148619, 'c': 134306, 'd': 2472}
- seconds per decision, one core: {'n': 2687565, 'mean': 0.714, 'median': 0.169, 'p90': 2.185, 'p99': 5.522, 'max': 31.87}
- seconds per search decision, one core: {'n': 2035036, 'mean': 0.929, 'median': 0.369, 'p90': 2.582, 'p99': 5.948, 'max': 23.211}
- seconds per turn (all of one player's decisions in a turn), one core: {'n': 542071, 'mean': 3.515, 'median': 1.06, 'p90': 10.289, 'p99': 27.207, 'max': 108.513}
- decisions per game: {'n': 32768, 'mean': 82.018, 'median': 78, 'p90': 117, 'p99': 160, 'max': 260}; turns: {'n': 32768, 'mean': 8.538, 'median': 8, 'p90': 11, 'p99': 14, 'max': 21}
- first-seat win rate: 0.5226 over 32768 decisive games
- data: 629.4 MB in 32768 files; archive teach111-games.jsonl.gz 612.4 MB

## Exploration

- the exploring seat: win rate 0.1327 over 32768 games; runecraft 0.1079 (8192), swordcraft 0.1783 (8192), havencraft 0.1168 (8192), dragoncraft 0.1277 (8192); rebuilt decks 0.1985, scratch decks 0.0668; going first 0.1553, second 0.11
- exploration-pool cards played in a deck: 315 of 315; decks per card: {'n': 315, 'mean': 2513.451, 'median': 2025, 'p90': 5265, 'p99': 8714, 'max': 10465}; fewest: [(1000, '10523110'), (1014, '10021120'), (1014, '10061210'), (1014, '10623110'), (1024, '10532110')]
- cards in the exploring decks of the games that raised errors (most often first): none

| opponent list | the exploring seat's win rate (games) | runecraft | swordcraft | havencraft | dragoncraft |
|---|---|---|---|---|---|
| meta-abyss-aggro | 0.2314 (2048) | 0.2207 | 0.293 | 0.207 | 0.2051 |
| meta-abyss-midrange | 0.1064 (2048) | 0.0723 | 0.1191 | 0.1348 | 0.0996 |
| meta-dragon-aggro | 0.2603 (2048) | 0.2637 | 0.3594 | 0.2344 | 0.1836 |
| meta-dragon-ramp | 0.1279 (2048) | 0.0938 | 0.207 | 0.0605 | 0.1504 |
| meta-forest-combo | 0.1289 (2048) | 0.1016 | 0.1641 | 0.1465 | 0.1035 |
| meta-haven-amulet | 0.1704 (2048) | 0.1426 | 0.2266 | 0.1133 | 0.1992 |
| meta-haven-evo | 0.0933 (2048) | 0.0605 | 0.1191 | 0.0508 | 0.1426 |
| meta-haven-kukishiro | 0.1196 (2048) | 0.0762 | 0.168 | 0.1016 | 0.1328 |
| meta-portal-af | 0.0571 (2048) | 0.0371 | 0.0664 | 0.0742 | 0.0508 |
| meta-portal-cutthroat | 0.103 (2048) | 0.084 | 0.1602 | 0.0742 | 0.0938 |
| meta-portal-evo | 0.0771 (2048) | 0.0566 | 0.0957 | 0.0859 | 0.0703 |
| meta-rune-crystal | 0.2124 (2048) | 0.1797 | 0.3047 | 0.1914 | 0.1738 |
| meta-rune-spell | 0.1763 (2048) | 0.1348 | 0.2168 | 0.1953 | 0.1582 |
| meta-rune-test-subject | 0.0703 (2048) | 0.0566 | 0.0781 | 0.0605 | 0.0859 |
| meta-sword-loot | 0.1064 (2048) | 0.0898 | 0.1582 | 0.0703 | 0.1074 |
| meta-sword-rally | 0.082 (2048) | 0.0566 | 0.1172 | 0.0684 | 0.0859 |

## Win rate by deck (both seats; the exploration decks together as one row)

| deck | win rate |
|---|---|
| meta-portal-af | 0.943 |
| meta-rune-test-subject | 0.930 |
| meta-portal-evo | 0.923 |
| meta-sword-rally | 0.918 |
| meta-haven-evo | 0.907 |
| meta-portal-cutthroat | 0.897 |
| meta-abyss-midrange | 0.894 |
| meta-sword-loot | 0.894 |
| meta-haven-kukishiro | 0.880 |
| meta-dragon-ramp | 0.872 |
| meta-forest-combo | 0.871 |
| meta-haven-amulet | 0.830 |
| meta-rune-spell | 0.824 |
| meta-rune-crystal | 0.788 |
| meta-abyss-aggro | 0.769 |
| meta-dragon-aggro | 0.740 |
| rshd-explore | 0.133 |

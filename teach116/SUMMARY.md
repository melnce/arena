# teach116: Runecraft, Swordcraft, Havencraft and Dragoncraft exploration games against the 16 meta lists (runbook 116, step 4)

- verdict: DATA OK
- teacher: `h0:nodes=32000,horizon=3,k=8,tkill=10000,tkroll=8,hbcheck=2000,fuseguard=1,okill=15,hbk=16,alloc=world,threads=1,lostrank=4000,order=h0-order-v59,oorder=h0-order-v53,oopen=1,onext=0,deal=block,net=results/run112/leaf112rq.json,mull=leaf,mulls=256`
- engine: `6eb75b762615ff5ea2df9fa533f6131b95a8df49`, seed 11601
- games: 7168 of 7168 planned (0 stopped at 1000 decisions, 0 raised errors, 0 unreadable files moved aside); 4.1 h in 4 segment(s), 1750.4 games/h
- replay check (every game replayed from its seed and actions): 7168 of 7168 (100.00 %)
- check: search decisions that played a candidate with the best aggregate: 439019 of 439019 (100.00 %)
- check: candidates whose aggregate is the mean of their worlds: 2345620 of 2345620 (100.00 %)
- decisions: 588006; with two or more candidates: 447908
- paths: {'search': 445237, 'single_legal': 94065, 'take_kill': 28919, 'mulligan': 14336, 'take_kill_roll': 2678, 'holdback_trade': 1784, 'holdback_resample': 887, 'consensus_lethal': 100}
- candidates per decision (2+): {'n': 447908, 'mean': 5.237, 'median': 4, 'p90': 9, 'p99': 16, 'max': 34}
- duplicate candidates (same values, line ends and lengths in every world as an earlier candidate): 116214 of 2229026 (5.21 %)
- gap between the best and second-best aggregate: {'n': 447908, 'mean': 3.101, 'median': 0.653, 'p90': 8.001, 'p99': 33.996, 'max': 160.0}
- hbk ran 4404 times, flipped 887; hbcheck ran 3517 times; lostrank ran 6218 times (played another move than the first best-scored one: 4852; left out of the search check)
- world line ends over all candidates (18764960; O = opp_open, N = opp_next, W = own_next, X = next_leaf, ? = unknown): {'o': 6502813, 'O': 5895962, 'C': 2719443, 'L': 1452972, 't': 1200258, 'D': 928099, 'T': 34622, 'c': 30139, 'd': 652}
- seconds per decision, one core: {'n': 588006, 'mean': 0.696, 'median': 0.163, 'p90': 2.138, 'p99': 5.375, 'max': 23.434}
- seconds per search decision, one core: {'n': 445237, 'mean': 0.905, 'median': 0.36, 'p90': 2.526, 'p99': 5.768, 'max': 23.434}
- seconds per turn (all of one player's decisions in a turn), one core: {'n': 119353, 'mean': 3.406, 'median': 1.014, 'p90': 10.021, 'p99': 26.542, 'max': 97.041}
- decisions per game: {'n': 7168, 'mean': 82.032, 'median': 78, 'p90': 116, 'p99': 159, 'max': 234}; turns: {'n': 7168, 'mean': 8.592, 'median': 8, 'p90': 11, 'p99': 14, 'max': 20}
- first-seat win rate: 0.5211 over 7168 decisive games
- data: 136.0 MB in 7168 files; archive teach116-games.jsonl.gz 132.4 MB

## Exploration

- the exploring seat: win rate 0.126 over 7168 games; runecraft 0.0854 (1792), swordcraft 0.1696 (1792), havencraft 0.125 (1792), dragoncraft 0.1239 (1792); rebuilt decks 0.1881, scratch decks 0.0639; going first 0.147, second 0.1049
- exploration-pool cards played in a deck: 315 of 315; decks per card: {'n': 315, 'mean': 549.543, 'median': 438, 'p90': 1152, 'p99': 1903, 'max': 2333}; fewest: [(211, '10523110'), (212, '10822310'), (217, '10021120'), (217, '10633110'), (219, '10921120')]
- cards in the exploring decks of the games that raised errors (most often first): none

| opponent list | the exploring seat's win rate (games) | runecraft | swordcraft | havencraft | dragoncraft |
|---|---|---|---|---|---|
| meta-abyss-aggro | 0.2054 (448) | 0.1339 | 0.3036 | 0.2054 | 0.1786 |
| meta-abyss-midrange | 0.0848 (448) | 0.0357 | 0.0982 | 0.125 | 0.0804 |
| meta-dragon-aggro | 0.2321 (448) | 0.2232 | 0.3125 | 0.2589 | 0.1339 |
| meta-dragon-ramp | 0.1228 (448) | 0.0804 | 0.1875 | 0.0625 | 0.1607 |
| meta-forest-combo | 0.0982 (448) | 0.0625 | 0.1429 | 0.1161 | 0.0714 |
| meta-haven-amulet | 0.1719 (448) | 0.1339 | 0.1786 | 0.1964 | 0.1786 |
| meta-haven-evo | 0.0893 (448) | 0.0625 | 0.1339 | 0.0446 | 0.1161 |
| meta-haven-kukishiro | 0.1496 (448) | 0.0804 | 0.2054 | 0.1429 | 0.1696 |
| meta-portal-af | 0.0647 (448) | 0.0268 | 0.0625 | 0.0982 | 0.0714 |
| meta-portal-cutthroat | 0.0938 (448) | 0.0536 | 0.1071 | 0.0982 | 0.1161 |
| meta-portal-evo | 0.096 (448) | 0.0982 | 0.1071 | 0.0982 | 0.0804 |
| meta-rune-crystal | 0.1808 (448) | 0.1607 | 0.2143 | 0.1607 | 0.1875 |
| meta-rune-spell | 0.1674 (448) | 0.0536 | 0.2679 | 0.1607 | 0.1875 |
| meta-rune-test-subject | 0.067 (448) | 0.0357 | 0.0714 | 0.0625 | 0.0982 |
| meta-sword-loot | 0.1094 (448) | 0.0625 | 0.2321 | 0.0714 | 0.0714 |
| meta-sword-rally | 0.0826 (448) | 0.0625 | 0.0893 | 0.0982 | 0.0804 |

## Win rate by deck (both seats; the exploration decks together as one row)

| deck | win rate |
|---|---|
| meta-portal-af | 0.935 |
| meta-rune-test-subject | 0.933 |
| meta-sword-rally | 0.917 |
| meta-abyss-midrange | 0.915 |
| meta-haven-evo | 0.911 |
| meta-portal-cutthroat | 0.906 |
| meta-portal-evo | 0.904 |
| meta-forest-combo | 0.902 |
| meta-sword-loot | 0.891 |
| meta-dragon-ramp | 0.877 |
| meta-haven-kukishiro | 0.850 |
| meta-rune-spell | 0.833 |
| meta-haven-amulet | 0.828 |
| meta-rune-crystal | 0.819 |
| meta-abyss-aggro | 0.795 |
| meta-dragon-aggro | 0.768 |
| rshd-explore | 0.126 |

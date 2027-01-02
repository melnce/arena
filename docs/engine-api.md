# Engine API (M1 contract)

Not compiled. M1 implements these signatures. Types are Rust-flavoured documentation.

## Crate layout

- `arena-engine` (this workspace member): headless, no `web-sys` / `js-sys` / `wasm-bindgen`. CI greps `cargo tree -p arena-engine -e normal`.
- `wasm/` (M4): wraps the engine for the thin client.
- `py/` (M5): PyO3 wrapper for the bot.

M1 obligations (not done here):

- Serde types for the card schema with `#[serde(deny_unknown_fields)]`, tagged enums matching the discriminators (`kind`, `on`, `op`, `pick`, …).
- A test that loads every `cards/**/*.json` and accepts it under both the JSON Schema and the Rust types.
- The same test in TypeScript if TS types are hand-mirrored.
- A benchmark harness: games/second for both engines on the same seeded games. **No multiplier is quoted before that measurement.**

## State

State is flat and index-addressed.

```text
struct Slot(u8);          // 0..4, entry order, compacted after leaves
struct HandIndex(u8);     // draw order
struct PlayerId { A, B }

struct CardInstance {
    card: CardId,                 // Cygames id
    cost: i32,                    // effective
    base_cost: i32,
    attack: i32,
    defense: i32,
    max_defense: i32,
    evolved: bool,
    super_evolved: bool,
    traits: Traits,
    granted: Vec<Ability>,        // runtime grants
    flags: InstanceFlags,         // was_fused, fused_kinds (α), ambush remaining, …
    vars: BTreeMap<VarKey, i32>,  // X, Y, Z
    skybound: i32,                // per card in hand; 0 elsewhere
    countdown: Option<i32>,
    attacks_left: i32,
    can_attack: bool,
}

struct PlayerState {
    leader_defense: i32,
    leader_max: i32,
    pp: i32,
    pp_max: i32,
    bonus_pp: i32,
    ep: i32,
    sep: i32,
    evolves_used: i32,
    shadows: i32,
    combo: i32,
    earth: i32,
    faith: i32,
    rally: i32,
    leader_mods: Vec<LeaderMod>,
    crests: Vec<CrestInstance>,   // id + countdown; cap 5 shared with Faith
    hand: Vec<CardInstance>,
    field: [Option<CardInstance>; 5],
    deck: Multiset<CardInstance>, // unordered
    cemetery: Multiset<CardInstance>,
    banished: Multiset<CardInstance>,
}

struct State {
    players: [PlayerState; 2],
    turn: u32,
    active: PlayerId,
    phase: Phase,
    winner: Option<PlayerId>,
    rng: Rng,                     // inside the state
}
```

No object identity is load-bearing. `clone()` is a deep copy of a few `Vec`s. Per-instance data lives on `CardInstance`.

**Deck.** A draw is a uniform random pick from the multiset, never "the top card". Every copy is as likely as any other (E55), including copies that differ (Daria putting back a Spellboosted Tetra & Ladica; Moelle putting back a printed follower while the deck copies carry Crest: Thestae +1/+1). Of copies that are equal in everything that matters for a card in the deck, a draw and `randomFrom` take the first one. A random search takes the rolled copy itself; the log names its place among the copies of that id when an older copy differs. Cards returned to deck keep modifiers (official Q&A, Way of the Maid `10021310`).

## RNG

```text
trait Rng {
    fn gen_range(&mut self, n: u32) -> u32;
}

fn reseed(state: &mut State, seed: u64);
```

**Algorithm (M1):** [xoshiro256**](https://prng.di.unimi.it/) (Blackman & Vigna), stored inside `State`. A `u64` seed is expanded with SplitMix64 into the four 64-bit words:

```text
splitmix64(z):
  z += 0x9E3779B97F4A7C15
  z = (z ^ (z >> 30)) * 0xBF58476D1CE4E5B9
  z = (z ^ (z >> 27)) * 0x94D049BB133111EB
  return z ^ (z >> 31)

seed(s):
  s0,s1,s2,s3 = splitmix64 four times starting from s
  if all-zero, set s0 = 1

next():
  result = rotl(s1 * 5, 7) * 9
  t = s1 << 17
  s2 ^= s0; s3 ^= s1; s1 ^= s2; s0 ^= s3
  s2 ^= t
  s3 = rotl(s3, 45)
  return result
```

`gen_range(n)` (n > 0) uses rejection sampling on the high 32 bits of `next()` so the distribution is uniform. A clone is a complete fork; a replay from a clone is bit-identical.

`ScriptedRng` consumes the trace's `rng` array **by outcome**. Each game-level decision (`draw`, `random_target`, `random_card`, `random_unused`, `random_split`, `coin`, `reanimate`, `multiset_pick`) matches `chose` against the current candidate list; a miss is `OraclePickNotLegal`. For a `draw` or `multiset_pick` among the deck, optional `copy` is the 0-based index among candidates of that id (E55); without `copy` the first matching `chose` is taken, so every older log means what it meant. A `copy` that does not exist is `OraclePickNotLegal`. For `random_target`, candidates are labeled by surviving-board index (E36); a raw field slot is accepted as an alias when that label is not already taken. The live generator is not advanced in scripted mode. Entries with `"what":"raw"` (old-engine shuffles) are ignored before the array is fed to `ScriptedRng`.

Opening-hand draws are **not** `rng` picks. When `GameConfig.opening_hands` is set (replay of a header that carries `opening_hands`), `new_game` removes those card ids from the deck multisets in the listed draw order and does not roll. Live `arena-trace` still rolls the opening four, then writes them onto the header.

The random-legal *policy* (`arena-trace`, soak) uses a **separate** xoshiro256** stream (`policy_rng(seed)` = xoshiro256** seeded with `seed + 0xA5A5_A5A5_A5A5_A5A5`) so the trace's `rng` array contains only the game's rolls.

No global RNG.

**A seed that keeps the order of the decks** (since 2 January 2027; `is_ordered_seed`, `GameRng::Ordered`). With one stream for
everything, two matches with the same seed deal other cards as soon as one of them has rolled once more than the other: in
matches that were played again that was after some four to seven draws. So a seed whose last six hex digits are `dea1ed`
shuffles what is left of both decks after the opening hands, and from then on:

- a draw takes the first card of the deck that may be drawn, and rolls nothing;
- a card that goes into the deck, also out of an opening hand, gets a place by chance. It follows from the seed, the player
  and how many have gone in before, so the other player has no part in it;
- every other roll comes from a stream that begins anew with every turn.

`State.players[..].deck` lies in the order in which it will be drawn. Nothing shows it, and the bots do not see it: they think
in copies with a stream of their own (`determinize_with`, `reseed`), where each draw is rolled. `reseed` also ends it in a match.
The client gives its matches such seeds (`inOrder` in `ui/v2/src/model/deal.ts`). Every other seed means what it always did.

## Construction

```text
struct GameConfig {
    seed: u64,
    deck_a: Multiset<CardId>,   // 40
    deck_b: Multiset<CardId>,
    first: First,               // Coin | A | B
    opening_hands: Option<OpeningHands>,  // pre-mulligan draw-order ids; skip RNG draws
}

fn new_game(db: &CardDb, cfg: GameConfig) -> Result<State, LoadError>;
fn legal_actions(db: &CardDb, state: &State) -> Vec<Action>;
fn apply(db: &CardDb, state: &mut State, action: Action) -> Result<Vec<Event>, Illegal>;
```

M1 takes `&CardDb` on the three verbs so `State` has no lifetime. Missing / unsupported cards fail at `new_game` / `CardDb::require_supported` with a typed error that names the file or `Unsupported { card, construct }`.

**Faith at match start.** A Faith crest is granted to every player whose starting deck (or opening hand) contains a card that carries that Faith — the rulebook's Sham-Nacha rule ("active while … is in your deck"). No card effect ever `crest {gain}`s a `faith:` id. Sathanid / Yidmetra (`10614120`, `10624120`) `grantAbility` onto the player's own Faith (`zone: crests`, `kind: faith`).

**Skybound Art** is per card in hand (turns + evolves while that copy is in hand + Tsubasa boosts), stored on the hand `CardInstance`, not as a player-level gauge.

## Actions

```text
enum Action {
    MulliganConfirm { swap: [bool; 4] },
    Play { hand: u8 },
    Attack { attacker: Slot, target: AttackTarget },  // Slot | Leader
    Evolve { slot: Slot, super_evolve: bool }, // NeutralAction JSON key remains "super"
    Engage { slot: Slot },
    Fuse { host: u8 },            // then Phase::Choice for partners
    BonusPp,                  // toggle: activate / cancel while the bonus orb is unspent (pp_bonus > 0)
    Choose(u8),
    Confirm,
    EndTurn,
}

fn legal_actions(state: &State) -> Vec<Action>;
// deterministic, stable order, never executes effects
// empty iff terminal

fn apply(state: &mut State, action: Action) -> Result<Vec<Event>, Illegal>;
```

Mulligan is an action like any other. Undo/redo is not an engine concept (a client keeps clones).

While an effect waits for a player choice:

```text
enum Phase {
    Mulligan { player: PlayerId },
    Main,
    Combat,
    Choice { player: PlayerId, node: ChoiceNode },
    End,
    Terminal,
}

enum ChoiceNode {
    Targets { options: Vec<TargetOpt> },   // already computed
    Modes { options: Vec<u8> },
    Cards { options: Vec<CardId> },
    FusePartners { host: u8, options: Vec<u8> },
    MultiPick { options: Vec<ChoiceOpt>, picked: Vec<u8> },
}
```

Legal actions in `Choice` are exactly `Choose(i)` over that list, plus `Confirm` on multi-pick nodes.

## Events

`apply` returns the event log for the trace and the UI. Closed list (M1 may add variants that a pool card forces; each addition is a schema/docs change):

```text
enum Event {
    Draw { player: PlayerId, card: CardId },
    Burn { player: PlayerId, card: CardId },
    Mulligan { player: PlayerId, swapped: Vec<CardId> },
    Play { player: PlayerId, card: CardId, form: PlayForm },
    Summon { player: PlayerId, card: CardId, slot: Slot },
    Enter { slot: Slot },
    Combat { attacker: Fighter, defender: Option<Fighter> },
    Damage { target: Target, amount: i32, lethal: bool },
    Restore { target: Target, amount: i32 },
    Destroy { slot: Slot, card: CardId },
    Banish { card: CardId, from: Zone },
    Transform { slot: Slot, into: CardId },
    Evolve { slot: Slot, super: bool, granted: bool },
    TriggerFired { source: Source, on: TriggerTag },
    ChoiceOffered { player: PlayerId, node: ChoiceNode },
    RandomPick { what: PickWhat, chose: PickOut },
    Counter { key: CounterKey, value: i32 },
    CrestGain { player: PlayerId, id: CrestId },
    CrestRemove { player: PlayerId, id: CrestId },
    Fuse { host: CardId, partners: Vec<CardId> },
    TurnStart { player: PlayerId, turn: u32 },
    TurnEnd { player: PlayerId },
    Win { player: PlayerId },
}
```

`Combat` comes right before the damage of an attack, with the attack and defense both followers fight with
(`Fighter { player, slot, attack, defense }`, no defender when the attack is on the leader). What a Strike, a Clash or
a "whenever an allied follower attacks" has given is in these numbers; the positions before and after the attack need
not show it. An attack that a Strike or a Clash has already ended raises none.

`Burn` is a card that found the hand of `player` full and went to their cemetery instead: drawn (its own `Draw` comes
right before), added by an effect, or returned from the field. The position after it does not tell it from anything
else that has gone there. Only its owner sees which card it was; a client that hides a hand must not name it. The bot
keeps to that already: a burned draw is in `hidden_removals`.

## Hash, snapshot, encode

```text
fn hash(state: &State) -> u64;

fn snapshot(state: &State) -> CanonicalState;   // docs/trace-format.md

fn encode(state: &State, perspective: PlayerId) -> Observation;
fn search_key(state: &State) -> u64;
fn lethal_key(state: &State) -> u64;
fn determinize(state: &State, perspective: PlayerId, seed: u64) -> State;
fn determinize_with(state: &State, perspective: PlayerId, seed: u64, info: Info) -> State;
fn determinize_block(
    state: &State, perspective: PlayerId, root_seed: u64, deal_seed: u64, world: u32,
    info: Info, open_stats: Option<&mut OpenStats>, block: bool,
    hread: Option<HreadDeal>,
) -> State;
fn determinize_block_hand(…, hand: Option<HandDeal>) -> State;  // same as block; `None` is bit-identical
```

The engine stays perfect-information. `encode` masks. The bot is given the
opponent's decklist, not the hand (`rules/owner-rulings.md` Hidden information
— 2026-08-13). `snapshot` / `hash` are unchanged (FNV-1a 64 of the canonical
snapshot; they omit hidden state).

## ActionId (M5)

A total, fixed table of every `Action` the engine can return, independent of
the state. `ActionId::COUNT == 114`. `from_action` / `to_action` are inverses
on every legal action. `legal_mask(db, state) -> [bool; 114]` is the bitset of
`legal_actions`; `legal_ids` preserves `legal_actions` order.

| Range | Kind | Count | Encoding |
|---|---|---|---|
| 0–15 | `MulliganConfirm { swap }` | 16 | `swap` as a 4-bit mask (`bit i` = card `i`) |
| 16–24 | `Play { hand }` | 9 | `hand` in `0..HAND_LIMIT` |
| 25–54 | `Attack` | 30 | 5 attackers × 6 targets (enemy slots 0–4, then leader) |
| 55–64 | `Evolve` | 10 | 5 slots × {evolve, super} |
| 65–69 | `Engage` | 5 | slot 0–4 |
| 70–78 | `Fuse { host }` | 9 | `host` in `0..HAND_LIMIT` |
| 79 | `BonusPp` | 1 | |
| 80–111 | `Choose(i)` | 32 | `i < 32` (asserted: no `ChoiceNode` in a 20k-state sample exceeded 32) |
| 112 | `Confirm` | 1 | |
| 113 | `EndTurn` | 1 | |

```text
fn ActionId::from_action(action: &Action) -> ActionId;
fn ActionId::to_action(self) -> Action;
fn legal_mask(db: &CardDb, state: &State) -> [bool; ActionId::COUNT];
fn legal_ids(db: &CardDb, state: &State) -> Vec<ActionId>;
```

## Observation (M5)

`encode(state, perspective) -> Observation` with `features: Vec<f32>` of length
`Observation::LEN` (545) and a parallel `ids: Vec<u32>` of length
`Observation::IDS_LEN` (220). Card ids stay ids (embedding inputs for M5b);
they are never one-hot over the pool.

What `perspective` may see: own hand (ids, current cost, spellboost, fused /
can't-play / once-used flags, skybound), own deck as a multiset of ids (order
is never information), own crests / counters / PP / EP / SEP / leader; the
opponent's board, crests, counters, PP / EP / SEP, leader; the opponent's
**hand size** and **deck size**; the opponent's **known remaining pool** =
starting decklist − public-zone cards + tokens still in hand/deck. The
opponent-hand id region is always `0`.

`PlayerState` stores snapshot-neutral `starting_deck`, `public_removals`, and
`public_hand_additions` (not in `CanonicalState`).

`Observation::LAYOUT` — name, offset, width:

| Name | Offset | Width |
|---|---|---|
| `phase` | 0 | 5 (mulligan, main, choice, end, terminal) |
| `turn` | 5 | 1 |
| `i_am_active` | 6 | 1 |
| `winner` | 7 | 1 (+1 me / −1 opp / 0) |
| `first_is_me` | 8 | 1 |
| `choice_ids` | 9 | 32 (`Choose(i)` offered) |
| `me_scalars` | 41 | 29 |
| `opp_scalars` | 70 | 29 |
| `own_hand_cost` | 99 | 9 |
| `own_hand_spellboost` | 108 | 9 |
| `own_hand_skybound` | 117 | 9 |
| `own_hand_fused` | 126 | 9 |
| `own_hand_cant_play` | 135 | 9 |
| `own_hand_once_used` | 144 | 9 (encodings 1–2; encoding 3 reuses these nine slots, see below) |
| `own_board` | 153 | 100 (5 × 20: atk/def/max/evo/super/traits/cap/attacks/once/seq/bound/kind; encoding 3: place 18 is `granted_count` not `bound`) |
| `opp_board` | 253 | 100 |
| `own_deck_hist` | 353 | 96 |
| `opp_known_pool_hist` | 449 | 96 |

Ids: own hand 9, own-deck vocab 96, opponent board 5, own board 5, opponent
known-pool vocab 96, opponent hand 9 (always 0). Histograms are counts over
the sorted union of both starting decklists plus visible token ids, padded
to `HIST_WIDTH = 96`. `vocab(state)` returns that sorted union (capped at
96). `encode_with_vocab(state, perspective, vocab)` is the same walk with
the vocabulary supplied by the caller and binary-search histogram lookups;
`encode` is `encode_with_vocab(state, p, &vocab(state), EncodingVersion::V1, None)`.

### Encoding versions

`EncodingVersion` selects the leaf feature layout. Version **1** (default) is
the M5 layout above — 545 features, byte-identical to pre-v2 `encode`.
`encode_version(state, perspective, version, db)` and
`encode_with_vocab(..., version, db)` generalise the walk; `db` is required
for version 2 (printed card stats).

Version **2** (567 features) keeps the version-1 block at the same offsets
except `opp_known_pool_hist`, which uses `PlayerState::strict_remaining_pool`
(hidden removals still count as possibly remaining — the same multiset
`info=open` resamples from). Twenty-two features are appended after offset 544
(the last four were added before any v2 model or export data existed):

| Name | Offset |
|---|---|
| `own_deck_atk_bonus_le2` | 545 |
| `own_deck_atk_bonus_cost_3_4` | 546 |
| `own_deck_atk_bonus_cost_ge5` | 547 |
| `own_deck_atk_bonus_storm` | 548 |
| `own_deck_def_bonus_le2` | 549 |
| `own_deck_def_bonus_cost_3_4` | 550 |
| `own_deck_def_bonus_cost_ge5` | 551 |
| `own_deck_def_bonus_storm` | 552 |
| `own_deck_cost_reduction` | 553 |
| `own_hand_atk_bonus_le2` | 554 |
| `own_hand_atk_bonus_cost_3_4` | 555 |
| `own_hand_atk_bonus_cost_ge5` | 556 |
| `own_hand_atk_bonus_storm` | 557 |
| `own_hand_def_bonus_le2` | 558 |
| `own_hand_def_bonus_cost_3_4` | 559 |
| `own_hand_def_bonus_cost_ge5` | 560 |
| `own_hand_def_bonus_storm` | 561 |
| `own_hand_cost_reduction` | 562 |
| `own_bonus_early` | 563 |
| `own_bonus_late` | 564 |
| `opp_bonus_early` | 565 |
| `opp_bonus_late` | 566 |

The four bonus-PP flags are `1.0` / `0.0` from
`PlayerState::can_use_bonus_early` / `can_use_bonus_late` (both players'
charges are public).

Each deck/hand bonus is an order-free sum over that zone: attack or defence
bonus (current − printed from the card db) in cost buckets (≤2, 3–4, ≥5) and
for Storm followers; cost reduction is `Σ max(0, printed cost − current cost)`.
Only the perspective player's own hand and deck — never the opponent's hidden
zones.

Export: `arena.matchup(..., encoding=2)` or `py/matchup.py --encoding 2`;
`meta.json` carries `"encoding"` and `"feature_len"`. Train v2 models with:

```bash
py/matchup.py --encoding 2 --export /path/to/shards ...
python py/train_value.py --data /path/to/shards --model linear --out net-v2.json
```

One-command retrain through iteration:

```bash
python py/iterate.py --tag net-v2 --encoding 2 --seed 401 [options]
```

`train_value.py` reads `feature_len` from the shards, refuses mixed
encodings, and writes `"encoding"` into the model JSON. Model files may omit
`encoding` (means 1). `ValueNet` rejects a `feature_len` that does not match
the declared encoding. `h0-linear-v1.json` has no `encoding` field and is
unchanged.

Version **3** (961 features, 230 id slots) is opt-in. Features `0..566` and
ids `0..219` are byte-identical to version 2 except the nine slots 144..152
and board place 18 of each field slot (encoding 2 still writes `own_hand_once_used`
and `bound` there). Encoding 3 writes public match facts at those indices
instead (`Observation::LAYOUT_V3_AT_144`; board place 18 is `granted_count`):

| Name | Offset | Value |
|---|---:|---|
| `own_crest_abilities` | 144 | sum of `granted.len()` over the perspective player's crests |
| `opp_crest_abilities` | 145 | same for the opponent |
| `own_base_costs_played` | 146 | how many distinct base costs in 1..=8 that side has played this match |
| `opp_base_costs_played` | 147 | opponent |
| `own_crest_steps` | 148 | sum of `sequence_index` over own crests |
| `opp_crest_steps` | 149 | opponent |
| `own_leader_effects` | 150 | `leader_mods.len()` |
| `opp_leader_effects` | 151 | opponent |
| `free_152` | 152 | always 0 |
| board place 18 `granted_count` | 153+18, 173, … / 253+18, … | `granted.len()` of that follower or amulet |

These are public: crest grants, played costs, crest sequence, leader mods, and
abilities given to cards on the board. The opponent's hidden cards stay hidden.
Shipped value nets still count these inputs as 0 (`unseen_zero`); shipped
policy nets list them in `dead_inputs`. Six blocks are appended after the
version-2 prefix:

| Name | Offset | Width | Value |
|---|---:|---:|---|
| `own_amulet_soon` | 567 | 5 | per own field slot: `1 / max(n, 1)` when the card has `countdown: Some(n)`; `clue_count / 2` when it is a Clue amulet with no countdown; else `0` |
| `opp_amulet_soon` | 572 | 5 | same for the opponent's field |
| `own_entered_hist` | 577 | 96 | perspective player's `enter_counts[vocab[i]]` |
| `opp_entered_hist` | 673 | 96 | opponent's `enter_counts` |
| `own_cemetery_hist` | 769 | 96 | copies of `vocab[i]` in the perspective cemetery |
| `opp_cemetery_hist` | 865 | 96 | copies in the opponent cemetery, counting only public instances |

Ids `220..224` and `225..229` hold crest card ids (`crest:<card>` /
`faith:<card>` → `<card>`; `0` when empty or unparseable), in crest-slot
order. Enter and cemetery histograms use the same 96-card game vocabulary as
the deck and pool histograms; cards outside it are omitted. Tokens summoned
straight to the field are not counted in `enter_counts`. The opponent
cemetery excludes instances in `hidden_removals` and, in search worlds, the
snapshot-neutral `hidden_cemetery_restores` list recorded when
`determinize_open_opponent` puts replacement cards back at hidden cemetery
slots.

Export: `arena.matchup(..., encoding=3)`, `py/matchup.py --encoding 3`, or
`py/iterate.py --encoding 3` (`mlp` is dropped from the default `--models` and
refused when given explicitly). Encoding-3 models require `arch: linear` or
`arch: residual` and at least thirteen zones (the five standard zones plus `own_crests`,
`opp_crests`, `own_amulet_soon`, `opp_amulet_soon`, `own_entered`,
`opp_entered`, `own_cemetery`, `opp_cemetery`). Further zones after those 13 are
allowed on encoding 3 only: each extra entry needs `name`, `id_offset`, `count`,
and a non-null `hist_offset`; it is read like a deck zone (slot `k` adds the
zone row for the card at `ids[id_offset + k]`, times the raw feature
`hist_offset + k * stride`). `stride` is an integer ≥ 1 (default 1). The first
13 fixed zones may not set `stride` other than 1. A loader message names
`stride` when the value is 0, negative, or not an integer, and names the hist
range when `hist_offset + (count - 1) * stride` is not a valid feature index.
Two extra zones may share one board block (for example own-board attack at
`hist_offset` 153, `stride` 20, `id_offset` 110 owns features 153, 173, 193,
213, 233); every feature is still a plain linear input as well.
`h0-value-v111` / `h0-own-v5` add `own_hand_boosts`
(`id_offset` 0, `count` 9, `hist_offset` 108) so Spellboosts of the own hand
are tied to the card. The number of zones is the file's (`zone_w`, `emb`,
width of `w1`). Rows `5..` of `zone_w` must have index-0 weight exactly `0`.

## search_key (M5)

`search_key(state) -> u64` is FNV-1a 64 over a hand-rolled little-endian
canonical walk of every `State` field **except the RNG**. It differs when
`choose_used`, `once_used`, hand-zone once-per-turn flags, or the mulligan
actor differ; clones match; RNG-only reseeds match. Not interchangeable with
`hash` (the snapshot hash is pinned by the oracle corpus).

`search_key_id(state) -> u64` is xxh3 64 over that same walk. It is an
identity key only: line-repetition checks and transposition tables. It is
not a seed. `search_key` stays the FNV-1a value used for reroll seeds and
the public export.

`lethal_key(state) -> u64` keys [`forced_lethal`] cycle detection and
transposition on in-flight positions. At a **quiescent** state (Main phase,
empty `pending_work` / `queue`, no play-pick or deferred-play state) it
equals `hash(state)`. Elsewhere it is FNV-1a 64 over the snapshot hash plus
the same canonical walk as `search_key`, omitting `step_counter`,
`next_instance`, `crest_order`, `picks`, and both players (the snapshot hash
covers boards). `FusePartners` and `Modes` choice nodes hash `picked` as a
sorted set; `MultiPick` keeps pick order.

### forced_lethal (within-turn solver)

`forced_lethal`, `forced_lethal_det`, and `forced_lethal_accepting` share one
node budget across **two passes**. Pass 1 is the historical search: cycle
detection and transposition use `(hash(state), rng fingerprint)`. It tracks
whether that pass was **exact** (every prune would also occur under
`(lethal_key(state), fingerprint)`). [`LethalVerdict::Lethal`] and
[`LethalVerdict::Unknown`] from pass 1 are returned unchanged. [`None`] from
an exact pass 1 is final. When pass 1 returns [`None`] but was inexact, pass
2 reruns from the root on `(lethal_key, fingerprint)` with a fresh table
and path; the reported `nodes` count is the sum of both passes. A [`None`]
no longer hides a cut fuse-partner or other in-flight choice.

Python: `arena.forced_lethal(game, budget, det=False)` — `det=True` runs
`forced_lethal_det`; the returned dict is unchanged.

## determinize (M5)

`determinize(state, perspective, seed) -> State` is the default
(`Info::Draws`) path: clone, reseed `rng` from `seed`, and resample the
opponent's hand and deck from their known remaining pool: hand size
preserved, public tokens kept in hand, the rest drawn uniformly,
leftover pool becomes the deck. Own side is untouched.
`encode(determinize(s), p) == encode(s, p)`.

`determinize_with(state, perspective, seed, info)` is the same entry
point with an explicit information regime. `info` governs what the
**search** simulates, not what the **leaf** observes: `encode` is
unchanged and still masks the opponent's hand. That separation is
deliberate.

| `info` | own deck | opponent hand/deck | who has this |
|---|---|---|---|
| `open` *(default)* | resampled (hand untouched) | resampled under open-info rules | a human with open decklists (search) |
| `fair` | resampled (hand untouched) | resampled | a human with open decklists |
| `draws` | exact order known | resampled | pre-flip path — nobody, really |
| `all` | exact order known | not resampled | a hard-mode sparring bot |

`PlayerState.hidden_removals` logs instance ids that left hand or deck
without the opponent learning which card it was (fuse partners, a deck
draw onto a full hand, and discards without an on-discard ability).
Snapshot-neutral like `public_removals` — not in `CanonicalState`,
`hash`, or `search_key`. Under `info=open`, those instances join the
opponent's unknown pool and may be dealt back into hand or deck.

With `deal=block` (opt-in), H0 shuffles the opponent's unknown pool once
per decision (`deal_seed`) and gives world `i` the `i`th consecutive block
of `h` unknown hand cards (or `need` under `info=draws` / `info=fair`).
The remainder is shuffled with the root seed before deck / hidden-slot
split, as in the independent path. Each world's hand is still a uniform
random subset, so the prior is unchanged; the `k` hands are dealt without
replacement across worlds so they spread instead of clustering. `info=all`
is unchanged. [`determinize_block`] implements the deal; `block=false` is
bit-identical to [`determinize_with`].

With `hread=on` (opt-in), `info=open` deals the opponent's unknown hand
slots by sampling-importance-resampling over `hreadm` candidate permutations
(default `256`) of the unknown pool. Each slot's weight is a product over
every turn end the card was held through: cheap playable cards get
`eps_fa` (follower/amulet) or `eps_s` (spell); cards affordable only after
spending PP get `delta`; otherwise `1`. Defaults: `eps_fa=0.15`, `eps_s=0.5`,
`delta=0.8`. `PlayerState.turn_ends` records `{unspent, pp_max, board_full}`
at each turn end; `CardInstance.hand_since` is the owner's `turn_ends.len()`
when the card entered the hand. Both are snapshot-neutral (not in
`CanonicalState`, `hash`, or `search_key`). When `hread` is on it takes
precedence over `deal=block`: no shared `deal_seed`, no block shuffle or
tail reshuffle, and explain omits `deal_seed` even if `deal=block` is set.
When `hread` is on but there are no unknown hand cards (`h = 0`), the
`hread=off` shuffle path runs so deck order still varies per root seed.

With `hand=<name|path>` (opt-in; default off), `info=open`, `info=draws`
and `info=fair` deal the opponent's unknown hand by exact weighted
combination sampling: the probability of a hand is proportional to the
product of per-card weights `w_i = exp(log-weight)`. Built-in name
`h0-hand-v1` (230 cards); a path loads a JSON table of the same shape.
Column = `min(10, opponent pp_max + 1) - 1`. Ids missing from `cards` use
`cost[base_cost]`. Under `info=open` the pool is the unknown hand, the
deck, and the hidden removed cards (canon-sorted); fused hosts and
publicly known cards stay in the hand in every world; `hand_since` is
copied onto the filled slots as today; cards not picked are shuffled
from `root_seed` and fill the deck first, then the hidden slots. Under
`info=draws` / `info=fair` publicly known cards (`stay`) are in the hand
in every world and the remainder is shuffled from `root_seed` as in the
block deal today. Mulligan positions stay uniform. `info=all` accepts the
key and leaves the true hidden state unchanged. `hand=` with `hread=on`
is a parse error. Under `deal=block`, world `r` still draws an exact
sample; each block of 8 worlds covers `[0, 1)` evenly per card. A world's
deal depends only on `(root_seed, deal_seed, r)`, not on `k`, the other
worlds, or the worker. [`determinize_block_hand`] is the entry;
`hand=None` is bit-identical to [`determinize_block`].

## Policy (M5)

```text
trait Policy {
    fn choose(&mut self, db: &CardDb, state: &State, legal: &[Action], rng: &mut Xoshiro256ss) -> usize;
    fn last_value(&self) -> Option<f32> { None }
}

fn policy::by_name(name: &str, seed: u64) -> Option<Box<dyn Policy>>;
fn policy::names() -> &'static [&'static str];   // "random", "first-legal", "h0"

enum End { Lethal, Deckout, TurnCap, ActionCap, NoLegal, Illegal }
struct MulliganRecord { hand: Vec<CardId>, swap: [bool; 4] }
struct Outcome {
    winner: Option<PlayerId>, first: PlayerId, turns: u32, actions: u32, end: End,
    mulligans: [Option<MulliganRecord>; 2],  // indexed by PlayerId (A=0, B=1)
    chosen: Vec<u16>, paths: Vec<u8>, values: Vec<f32>, final_hash: u64,
}
fn play_game(db: &CardDb, state: &mut State, pol_a: &mut dyn Policy, pol_b: &mut dyn Policy, rng: &mut Xoshiro256ss) -> Outcome
fn play_game_record(db: &CardDb, state: &mut State, pol_a: &mut dyn Policy, pol_b: &mut dyn Policy, rng: &mut Xoshiro256ss, record: bool) -> Outcome
```

`play_game` is the shared drive loop (bench, Python matchup, m5a fixtures).
It stops when `winner` is set or the phase is `Terminal`; `state.turn >
MAX_TURNS` → `TurnCap`; `actions >= MAX_ACTIONS` → `ActionCap`; empty
`legal_actions` → `NoLegal`; `apply` error → `Illegal`. The chosen index is
clamped. Both seats draw from the caller rng (typically
`policy_rng(game seed)` — the same stream the bench uses). `Lethal` is the
loser's `leader_defense <= 0`; otherwise a decided game is `Deckout`. No
`Instant`, threads, or `std::fs` in `play/` — it builds for
`wasm32-unknown-unknown` with the rest of `policy/`.

`AnyPolicy::parse_spec` is strict (a typo never silently becomes
`Random`):

```text
"random" | "first-legal" | "h0" | "h0-fast"
| "h0:depth=6,beam=4,k=4,nodes=2000"
```

Any subset of the H0 keys; omitted keys take [`H0::default`].
`k` = `determinizations`, `nodes` = `node_cap`. `"h0"` is
`H0::default()`; `"h0-fast"` is `H0::fast()`. Extra keys: `value=v0|v1|net`
(default `net` = the built-in `h0-linear-v4`; `value=v0` is the
hand-written leaf the bot used before this default), `net=<name|path>`
(override with `net=engine/models/h0-linear-v3.json` for the previous leaf;
`net=engine/models/h0-linear-v2.json` for the v2 leaf;
`net=engine/models/h0-linear-v1.json` for the v1 leaf),
(overrides the built-in; only meaningful with `value=net`;
`h0:net=<name|path>` alone means `h0:value=net,net=<name|path>`; the path
may not contain commas), `odepth=` / `obeam=` / `oopen=` / `onext=` (opponent model; defaults `0` / `3` / `0` / `0`),
`olethal=0|1` (cheap opponent-lethal sweep on the greedy path; default `1`;
`olethal=0` restores the pre-flip greedy path; ignored when `odepth≥1`),
`oevo=0|1` (extend that sweep with one evolve; default `1` is the
sweep-8b flip; `oevo=0` restores the pre-flip glance path; only
meaningful with `olethal=1` and `odepth=0`; no hard error for other
combinations),
`okill=<u32>` (bitmask of extra kill shapes in the opponent-lethal sweep;
bit `1` = Ward-break prefix, `2` = slot-freeing trades, `4` = play-through,
`8` = two relevant plays before the face line; default `0` = off),
`omacro=0|1` (greedy opponent reply credits a `Play` with an evolve on the
just-played slot; the play's own `Choose` / `Confirm` resolve inside the same
greedy step; default `0` = off),
`olsolve=<u32>` (after a sweep miss, run [`forced_lethal`] with this
node budget charged to the pair cap; default `0` = off),
`tkill=<u32>` (on each own-turn decision — Main, Combat, or Choice — run
[`forced_lethal_det`] on the first determinization before search; default
`0` = off),
`tkroll=<u32>` (after a deterministic miss, run [`forced_lethal`] on the
first determinization and confirm under rerolled dice; only when
`tkill>0`; default `0` = off),
`hbk=<u32>` (after search chooses `EndTurn` with a kill attack available,
re-score `EndTurn` and each kill attack on `hbk` fresh determinizations
(dealt like the root worlds; each fresh seed is one `next_u64()` from
`Xoshiro256ss::from_seed(root_world_seed[i mod k] XOR constant XOR i)`,
without consuming the decision rng) and combine those values with the
root search aggregates; per `(world, candidate)` pair the node budget is
the root's average share `node_cap / (k × candidates)` with the same
`MIN_SHARE` floor; applies are outside `node_cap`; runs before `hbcheck`;
play the best kill when its combined aggregate beats `EndTurn`'s;
default `0` = off),
`hbcheck=<u32>` (after search chooses `EndTurn` with a kill attack
available, symmetrically re-score `EndTurn` and each kill attack as
`v(s)=min(plain,removal)` on a fresh clone after the bot's `EndTurn`
(`plain` = the usual leaf; `removal` = opponent's best sure removal of
the held-back attacker set, else `plain`; attack paths also finish the
bot's turn greedily up to `osteps` before `EndTurn`; bounded removal
search up to 3 actions and 4 rerolls; applies are outside `node_cap`;
default `0` = off),
`osteps=<u32>` (greedy forced-`EndTurn` step;
default `6`; hard stop is `osteps+3`),
`wv=<f32>` (saturation bound on every accumulated value; default `80`),
`pess=<f32>` (pessimism weight on the root mean, in `[0, 1]`; default `0`
is today's mean; `1` is the worst determinization),
`spreadpess=<f32>` (default `0` = off: with `>0`, raise effective pessimism on
each root candidate by `spreadpess × (best−worst world value)/wv` before
`root_agg`; capped at `1`),
`wargmax=0|1` (default `0` = mean aggregation; `1` = pick the candidate that
wins the most determinizations, ties broken by aggregated value),
`tt=0|1` (per-decision transposition table; default `1`),
`alloc=root|fair|world` (how the node cap is spent across `(root, candidate)`
pairs; default `fair` = per-pair share; `alloc=root` restores the
pre-#46 root-major spend; `alloc=world` splits leftover budget evenly
across determinizations after consensus lethal, then fair-shares within
each world — results differ from `fair` and are measured before serve),
`threads=<u32>` (native worker threads for `alloc=world` world search and
for overlapping own-turn kill solvers when `tkill>0` and `tkroll>0`;
default `1`; `1..64`; never changes the chosen move, value, explain, or
stats),
`info=open|fair|draws|all` (what the search is allowed to know; default
`open` = deal the opponent only what the bot cannot rule out;
`fair` = own deck shuffled (hand untouched), opponent resampled —
a human with open decklists; `draws` restores the pre-flip path (own
side untouched); `all` is the true hidden state (opponent hand and
deck contents exact; RNG reseeded per root); any other value is a parse error
naming `info` and listing the four),
and `w_shadows=`, `w_earth=`, `w_faith=`, `w_rally=`,
`w_boost=`, `w_need=`, `w_lw=` (f32; only meaningful with `value=v1`;
`0` disables a term),
`bpp1=<1..6>` (do not activate the early Bonus PP charge before this turn;
default `1` = today; `6` = never),
`bpp2=<≥6>` (same for the late charge; default `6` = today),
`bppv=<f32≥0>` (value prior: add `bppv` per usable Bonus PP charge for the
evaluated player, subtract for the opponent; all value versions; default `0` =
today),
`mull=builtin|rule|random|leaf|<path>` (opening keep policy; default `builtin`
is the embedded `mulligan-v3` table; `rule` sends back cost ≥ 4;
`random` draws one `next_u64()` from the rng passed to `choose` and
sends back slot `i` iff bit `i` is set, `i < hand length`, at most 4
— deterministic for a seed; `leaf` scores each legal mulligan mask with
the value leaf over determinized post-mulligan positions (`mulls=` sample
count 1–256, default 32; `mullm=` margin in leaf points, default `0` —
prefer the keep table when the best leaf mean beats the table by less than
`mullm`; `mullcards=<name|path>` adds a fitted per-card score in leaf points to each
mask, default off; built-in name `h0-mullcards-v1`; `mulldeals=` plays the best masks on before one is chosen, default
`0`; all four keys require `mull=leaf`); `<path>` loads a keep table at parse time
like `net=`). `Err` names the offending token. `AnyPolicy::spec` is the
canonical form (`"h0:depth=…,beam=…,k=…,nodes=…"` plus `value=v0` /
`value=v1` or `value=net,net=<name|path>` — the built-in net is not printed,
non-default `odepth` / `obeam`, `olethal=0` / non-default `osteps` when set,
`oevo=0` when the evolve branch is off, non-default `wv`, non-default `pess`, `tt=0` when the table is off, `alloc=root` when the
allocator is the pre-#46 root-major spend, `info=fair` / `info=draws`
/ `info=all` when the information regime is not the default `open`,
`mull=rule` / `mull=random` / `mull=leaf` / `mull=<path>` when the mulligan mode is
not the built-in table, `mullcards=<name|path>` when set (after `mulls` / `mullm`), `endpts=<name|path>` when set, `hand=<name|path>` when set, and any non-default weight, or the short
names). `"h0"` still round-trips to `"h0"`. `by_name` is
`parse_spec(name).ok()`; `names()` stays
`["random", "first-legal", "h0"]` so the WASM client's bot list does not
change. The client's `h0` now plays with the learned leaf.

`Policy` is object-safe. `last_value` is the value the policy computed
for the position at its most recent `choose`, from the acting player's
perspective, on the leaf's scale (`[-wv, wv]`); `None` when it did not
search. The trait default is `None` (`Random` / `FirstLegal`); `H0`
stores it in `H0.last_value` (reset every `choose`; ignored by
`h0_fields_eq` / `spec()`); `AnyPolicy` forwards to the inner policy.
`last_path` is the [`ChoosePath`] branch for the most recent `choose`;
default `None` (`Random` / `FirstLegal`); `H0` stores it in
`H0.last_path` (same reset / ignore rules as `last_value`). Path codes
for archives (declaration order, `255` = none):

| Code | Path |
|---:|---|
| 0 | `single_legal` |
| 1 | `mulligan` |
| 2 | `one_ply` |
| 3 | `consensus_lethal` |
| 4 | `take_kill` |
| 5 | `take_kill_roll` |
| 6 | `holdback_trade` |
| 7 | `holdback_resample` |
| 8 | `search` |
| 9 | `unscored` |

Reading `last_value` / `last_path` never alters the search. `policy/` (and `encode`, `search_key`,
`determinize`, `play`) compile for `wasm32-unknown-unknown`: no `Instant`
/ `SystemTime`, threads, `std::fs`, or `getrandom`. The node cap is the
only search budget. `seed` is accepted at construction; current policies
do not store it — `choose` uses the caller rng (typically
`policy_rng(seed)`).

`Random` and `FirstLegal` are the arena-bench / arena-trace policies (same
streams and output as before). `H0` is a determinized search bot:

| Parameter | Default | Meaning |
|---|---|---|
| `depth` | 6 | own-turn actions before cutoff |
| `beam` | 4 | top-k by value each ply |
| `determinizations` | 4 | opponent-reply samples |
| `node_cap` | 2000 | `apply` calls per decision (budget ≈ 2 ms) |
| `value` | `net` (built-in `h0-linear-v4`) | leaf evaluator; `v0` is the hand-written leaf; `v1` adds economy terms |
| `net` | — | `builtin` (= `h0-linear-v4`), `h0-linear-v4`, `h0-value-v64` (the served bot's leaf from brief YC to brief YE), `h0-value-v65` (the served bot's leaf from brief YE to brief YF), `h0-value-v66` (the served bot's leaf from brief YF to brief YJ), `h0-value-v69` (the served bot's leaf from brief YJ to brief YP), `h0-value-v73` (the served bot's leaf from brief YP to brief YQ), `h0-value-v75` (the served bot's leaf from brief YQ to brief YR), `h0-value-v77` (the served bot's leaf from brief YR to brief YS), `h0-value-v83` (the served bot's leaf from brief YS to brief YU), `h0-value-v87` (the served bot's leaf from brief YU to brief YY), `h0-value-v89` (the served bot's leaf from brief YY to brief ZC), `h0-value-v92` (the served bot's leaf from brief ZC to brief ZD), `h0-value-v97` (the served bot's leaf from brief ZD to brief ZE), `h0-value-v106` (the served bot's leaf since brief ZE), or path to a `net.json` — a **name is matched before a path** |
| `order` | — | `builtin` (= `h0-order-v53`), `h0-order-v53`, `h0-order-v59` (served bot's own turn since brief YA), or path to a second `net.json` — a **name is matched before a path**. Used only where search compares one-step values to pick or rank moves (beam children, fuse completions, greedy turn finish, pending choices). Encoding-3 `residual` order files are supported. Line scores, transposition leaves, and holdback/lethal paths still use the leaf (`net` / built-in). Native path like `net` |
| `oorder` | 0 | `0` (default) or `1`: with `order=`, `1` also orders the opponent model's greedy picks (`val_for ≠ search_me` in move ordering) and `odepth≥1` beam children; ignored without `order`. `oorder=<model>` (`builtin`, `h0-order-v53`, `h0-order-v59`, or a `net.json` path — name before path, same forms as `order=`) sets a **separate** ordering model for the opponent side only: bot picks still use `order=` when set, otherwise the leaf; opponent picks use `<model>` when set, otherwise the leaf. Examples: `order=A,oorder=1` — both sides use `A`; `order=A,oorder=B` — bot uses `A`, opponent uses `B`; `oorder=B` without `order=` — bot uses the leaf, opponent uses `B` |
| `w_shadows` | 0.12 | v1: saturated shadows (cap 10) |
| `w_earth` | 0.35 | v1: saturated earth sigils (cap 6) |
| `w_faith` | 0.15 | v1: saturated faith (cap 10) |
| `w_rally` | 0.05 | v1: saturated rally (cap 15) |
| `w_boost` | 0.10 | v1: spellboost counters on Spellboost cards in hand |
| `w_need` | 0.60 | v1: “is this card live yet” over hand thresholds |
| `w_lw` | 0.80 | v1: Last Words followers on the field |
| `odepth` | 0 | opponent-model action depth; `0` = greedy line |
| `obeam` | 3 | opponent beam (plus `EndTurn` always) |
| `oopen` | 0 | on the greedy reply (`odepth=0`), after the lethal sweep and the greedy line, search up to this many opening actions for the opponent (each finished by the same greedy line); keeps the top `obeam` non-`EndTurn` first actions by one-step value, charged to the pair cap; ignored when `odepth≥1` |
| `onext` | 0 | on the greedy reply (`odepth=0`), at the end of every leaf-scored reply line (the greedy line and each `oopen` completion): finish the bot's next turn greedily (`pick_value` up to `osteps`, then `EndTurn`), then run the opponent-lethal sweep on the following opponent turn; if it finds a kill, cap the line's value at `−onext` (charged to the pair cap); ignored when `odepth≥1` |
| `onextwin` | 0 | with `onext>0`: a reply line whose greedy next bot turn wins scores at least this value (off = `0`). Line end `own_next` in explain |
| `onextleaf` | 0 | with `onext>0`: score the line after the bot's greedy next turn (minus the leaf from the opponent's side at his turn start) instead of at the bot's turn start; a greedy next turn that wins scores `wv`. Line ends `own_next` / `next_leaf` in explain |
| `olethal` | 1 | glance-level opponent-lethal sweep before the greedy line; `0` restores the pre-flip greedy path. Ignored when `odepth≥1` |
| `oevo` | 1 | extend that sweep with at most one `Evolve` / `super_evolve` per leaf. Only meaningful with `olethal=1` and `odepth=0`. Sweep 8b pooled 0.527 [0.515, 0.540] / +19.0 Elo vs `h0:olethal=1,osteps=6` on the seven real decks (6 174 games). Owner flipped the default on 2026-09-19 |
| `okill` | 0 | bitmask of extra kill shapes in the opponent-lethal sweep (`olethal=1`, `odepth=0`): bit 1 = Ward-break prefix before the face line; bit 2 = slot-freeing trades when the attacker's field is full; bit 4 = play-through (keep plays that only open evolve lines, and follower on-attacks after the face line); bit 8 = two relevant plays before the face line (each play must raise face potential or lower the defender's leader defence; `OPP_LETHAL_TWO_APPLY_CAP` applies on top of the existing sweep cap). Default off — play is byte-identical to today |
| `omacro` | 0 | in the greedy opponent reply only, credit a `Play` with the best evolve on the just-played slot when that line scores higher; the play's own `Choose` / `Confirm` resolve inside the same greedy step, and the evolve is applied as part of that step (not counted against `osteps`). Default off |
| `olsolve` | 0 | after a sweep miss on the opponent's turn, run [`forced_lethal`] with this node budget (charged to the pair cap). `0` = off (today). Only when `olethal=1` and `odepth=0` |
| `tkill` | 0 | on each own-turn decision (Main, Combat, or Choice) with more than one useful candidate, run [`forced_lethal_det`] on the first determinization before `consensus_lethal` / search. A deterministic kill confirmed on every root is played; applies are outside `node_cap`. `0` = off (today) |
| `tknear` | 0 | with `pnet=` only (`0..=40`). `0` = `tkill` runs before the draws (today). `n>0`: draw first; if no drawn turn wins and a drawn turn left the opposing leader at `n` life or less, run [`forced_lethal_det`] with budget `tkill` on the same dealt world. A kill whose first action is a candidate is played (`TakeKill`) and kept as `last_line`. `tkroll` is not used. Parse error without `pnet=` |
| `tkroll` | 0 | after a deterministic miss, run [`forced_lethal_accepting`] on the first determinization (every-root × `tkroll` rerolled confirmation inside the search; transposition off). Only when `tkill>0`; uses `tkill`'s budget. `0` = off (today; no effect when `tkill=0`) |
| `hbk` | 0 | after search chooses `EndTurn` with a kill attack available, search `EndTurn` and each kill on `hbk` fresh determinizations (same `info` / `deal` / `hread` as the root; seeds independent of the root worlds and not drawn from the decision rng), merge those values with the root aggregates via `root_agg` / `pess`, and play the best kill when its combined aggregate beats `EndTurn`'s (`holdback_resample`). Per-pair budget is `node_cap / (k × candidates)` with the `MIN_SHARE` floor; all applies are outside `node_cap`. Runs before `hbcheck`. `0` = off (today) |
| `hbcheck` | 0 | after search chooses `EndTurn` with a kill attack available, symmetrically re-score `End′` and each kill attack `A′` as `v(s)=min(plain,removal)` per determinization (bounded opponent removal search up to 3 actions, 4 rerolls per sure line, `hbcheck` applies per root outside `node_cap`; attack paths finish the bot's turn greedily up to `osteps` before `EndTurn`). Play the best kill when its aggregate beats `End′` (`holdback_trade`). `0` = off (the default; the served specs use `2000`) |
| `fuseguard` | 0 | drop no-op fuses from the bot's own root candidates and own-turn search (`search_own` at every horizon). A fuse is no-op when every `fused` trigger only demands unaffordable PP, the host has no latent `wasFused` value, and the hand is not full (`HAND_LIMIT`). Not applied in the opponent reply or lethal searches (`tkill` / `tkroll` / `olsolve`). If dropping would leave no action, the list is unchanged. `1` = on; the served specs use `1` |
| `wseed` | `off` | turn-stable world seeding. `off` = one determinization seed per root from the caller rng (today). `turn` = one base per `(turn, active, me)` cached across decisions in the same turn; root seed `i` is the `i`th `next_u64()` of `Xoshiro256ss::from_seed(base)` |
| `wbase` | — | explicit turn base (`u64`); implies turn-stable worlds and skips the cache (for per-call policies such as `bot_action*`) |
| `lostrank` | 0 | lost-turn tie-break budget. When every scored candidate's aggregate is `≤ −wv + ε` (all lost in every world), re-score each line on the same roots with the opponent reply and lethal stand-in off, spending at most `lostrank` nodes outside `node_cap`, and pick the best aggregate. `0` = off (today) |
| `deal` | `indep` | opponent unknown-hand dealing across roots. `indep` (default) = independent shuffle per root (today). `block` = one shared shuffle per decision; world `i` takes the `i`th consecutive block of unknown hand cards. With `wseed=turn` or `wbase`, `deal_seed` is the `(k+1)`-th `next_u64()` from `Xoshiro256ss::from_seed(base)`; otherwise one extra draw from the caller rng after the world seeds. Free at play time |
| `hand` | off | weighted opponent-hand deal (`info=open` / `draws` / `fair`). `h0-hand-v1` (embedded) or a path to a `hand` JSON table (`cards` then `cost` log-weights, column = `min(10, opp.pp_max+1)-1`). Exact product-of-weights sampling; mulligan stays uniform. Refused with `hread=on`. No effect under `info=all`. Default off — play is byte-identical to today |
| `osteps` | 6 | greedy-line steps before a forced `EndTurn`; hard stop is `osteps+3` (default 9) |
| `wv` | 80 | saturation bound on every accumulated value (`finite` clamps to ±`wv`); a detected opponent lethal returns exactly `-wv` |
| `pess` | 0 | pessimism weight on the root aggregation: `(1-pess)*mean + pess*worst` over the K determinizations. `0` is today's mean (that path is the existing expression, not a blend). No default changed; a flip needs the owner's yardstick |
| `spreadpess` | 0 | with `>0`, per-candidate effective pessimism adds `spreadpess × (best−worst)/wv` before the `pess` blend (capped at `1`); default off |
| `wargmax` | 0 | `1` = majority vote across determinizations for the root move (ties by aggregated value); default off |
| `lcap` | 0.5 | in `(0, 1]`: the consensus-lethal check before the search may spend at most `floor(lcap × node_cap)` nodes; running out counts as "no consensus lethal", and the search gets what is left. Sweep 10 pooled 0.503 [0.491, 0.516] / +2.1 Elo vs the pre-flip default on the 16-deck meta pool (4 096 + 2 048 games per candidate). Default since 2026-09-24 (sweep 10's pre-registered rule) |
| `clip` | 5 | `≥ 0`: clamp each standardised input of the learned leaf to `[−clip, clip]`; `0` is off. Accepted and ignored with `value=v0` / `value=v1`. Sweep 10 pooled 0.531 [0.519, 0.543] / +21.6 Elo vs the pre-flip default. Default since 2026-09-24 (sweep 10's pre-registered rule) |
| `fusemacro` | 1 | on the bot's own turn only: at a Main node each `Fuse` contributes one child — its best completion by immediate value (single partners; pairs too for hosts with fuse recipes) — and inside the bot's own `FusePartners` choice every completion is a child with no leaf ever scored inside that choice. Sweep 10 pooled 0.499 [0.486, 0.511] / −1.0 Elo vs the pre-flip default. Default since 2026-09-24 (sweep 10's pre-registered rule) |
| `mull` | `builtin` (`mulligan-v3`) | opening mulligan: built-in keep table from sweep 51 pooled 0.5060 [0.4944, 0.5176] / +4.2 Elo vs `mulligan-v2` on the 16-deck meta pool (7 168 final games). `engine/models/mulligan-v1.json` and `engine/models/mulligan-v2.json` remain available via `mull=<path>`. `rule` = cost ≥ 4 send back; `random` = uniform random mask; `leaf` = leaf-scored masks (default off; not served — see below); `<path>` = JSON keep table (see below) |
| `mulls` | 32 | with `mull=leaf` only: independent determinized samples per decision (`1`–`256`) |
| `mulldeals` | 0 | with `mull=leaf` and `roundbot=`: before a swap is chosen the quick bots play the eight best ones on, all in the same dealt worlds, up to the bot's own turn 8. `mulldeals` is the number of these worlds; from 32 on only the first choice and the best three others go on after a quarter of them. The mean of what the networks say at the starts of its turns 5 and 8 decides, the first score (leaf and card table) counts as a prior with a spread of 4.5 points. What the cards of a hand do together shows only then: beyond the first score the swaps of one hand differ by about 4 % win chance. On `threads`, or in the browser as tasks for the workers (`roundsLookWorld` with the swap as the plan). `0` = off, at most 4,096 |
| `mullm` | 0 | with `mull=leaf` only: keep-table margin in leaf points (≥ 0); when the best leaf mean beats the table by less than `mullm`, the table mask is kept |
| `mullcards` | off | with `mull=leaf` only: `h0-mullcards-v1` (embedded) or a path to a `mullcards` JSON table; add each mask's card-model score to its leaf mean, then choose as today. An unknown own list is plain `mull=leaf`. Default off — play is byte-identical to today |
| `endpts` | off | with a network value only: `h0-endpts-v1` (served), `h0-endpts-v2` (big search), `h0-endpts-quick-v1` (quick bot), or a path to an `endpts` JSON table; add measured points of the position at the end of the bot's own turn to the opponent-reply value, minus the decision's own points. Optional table `mix` weights that value with a static opponent-side leaf and an optional bot-side `own_net` leaf (`value[p] * v + static[p] * s + own[p] * u + points − base`). `mix.own_net` may be the built-in `h0-own-v1` (replace `engine/models/h0-own-v1.json` to ship new weights under that name) or a path. Optional `cut` (`[c0..c4]`, ≥ 0; a `null` entry or a missing `cut` = no cut): below `s − cut[p]` the searched value counts fully via `(1 − value[p]) * min(v − s + cut[p], 0)`. `u` is `own_net` on the same reply state from the bot's side, not negated. Missing `own` is zeros; a non-zero `own` needs `own_net`. When `mix.value[p] == 0` at `odepth=0` and that phase has no cut, after winner and lethal checks the modelled reply is skipped and the line ends `static`. Default off — play is byte-identical to today |
| `tt` | 1 | per-decision transposition table; `0` restores the pre-#32 search |
| `alloc` | `fair` | budget spend across `(root, candidate)` pairs; `fair` = per-pair share so every candidate is scored on every determinization; `root` = pre-#46 root-major (later pairs skipped when the cap binds); `world` = even split across worlds after consensus lethal, fair within each world (each world has its own node counter and transposition table) |
| `threads` | `1` | native-only parallelism: with `alloc=world`, worlds run on up to `min(threads, k)` workers; with `tkill>0` and `tkroll>0`, the deterministic and roll kill solvers overlap. Does not change the chosen index, `last_value`, explain record, or `SearchStats` |
| `horizon` | 0 | leaf scoring past the bot's own search cutoff. `0` = today (a finished turn at the pair cap, or a mid-turn cutoff at depth 0 / cap, returns the bare masked leaf value). `1` = a turn that is over always gets the opponent reply before the cap check. `2` = a mid-turn cutoff finishes pending bot choices greedily, applies `EndTurn`, then replies. `3` = same as `2` but runs `greedy_until_end` for the bot first. Levels are cumulative. Fallback to the bare value when the turn cannot be ended; counted in `horizon_fallback` |
| `hres` | 200 | reserve node budget (integer ≥ 1) for horizon finish-and-reply work: `max(remaining pair budget, hres)` nodes are available; only applies up to the pair cap are charged to `node_cap`, the rest go to `horizon_nodes` |
| `info` | `open` | what the search is allowed to know. `open` (default) = deal the opponent only what the bot cannot rule out. `fair` = shuffle the perspective player's own deck (hand untouched) and resample the opponent's hand/deck — a human with open decklists. `draws` = own side untouched, opponent resampled (the pre-flip path). `all` = true hidden state (opponent hand and both decks' contents); only the RNG is reseeded per root — future draws and random effects stay random. Under `all`, each root gets its own transposition table (`search_key` excludes the RNG, so a shared table would reuse one root's random outcomes). Draws pick uniformly at random from the deck (no "top card" effects), so `fair` vs `draws` deck shuffling does not change which card is drawn. `info` is a search-time knob; `encode` still masks the opponent's hand at the leaf. Sweep 13 pooled 0.499 [0.486, 0.511] / −0.8 Elo vs `info=fair` on the 16-deck meta pool (6 144 games per candidate). Default since this PR |
| `bpp1` | 1 | do not activate the early Bonus PP charge before this turn (`1`–`6`; `6` = never) |
| `bpp2` | 6 | do not activate the late Bonus PP charge before this turn (`≥ 6`) |
| `bppv` | 0 | value prior on usable Bonus PP charges (all value versions; added after clipping for `value=net`) |
| `plans` | 0 | whole-turn plans after one search. `0` = off (today). `>0` is the number of distinct own-turn lines compared in fresh worlds; requires `alloc=world` and cannot combine with `bestof>1`. One search per own turn; the chosen line is followed until it is illegal, the hand gains a card, or the turn ends |
| `planw` | 24 | worlds in the plan look |
| `planin` | 12 | keep search lines whose root aggregate is within this many points of the search pick; also the carried-plan slack in the look |
| `planoopen` | — | override `oopen` on the look's judge (the modelled reply). Absent = the spec's `oopen` |
| `planhres` | — | override `hres` on the look's judge. Absent = the spec's `hres` |
| `rounds` | 0 | after the plan look, play surviving plans on for this many rounds with a quick bot. `0` = off (today, bit-identical). `>0` needs `plans>0` and `roundbot=` |
| `roundavg` | off | word of the networks after half-turns `A`–`B` (`A-B`). Served Full strength uses `4-4` (after four half-turns). Needs `rounds>0`. Printed only when set |
| `roundw` | 64 | worlds at most for the rounds stage |
| `roundp` | 8 | plans played on at most (plus the carried plan when it is in the look window) |
| `roundin` | 12 | look-mean window behind the best, and extra look-prune slack while `rounds>0` |
| `roundbot` | — | `h0-quick-v1` (embedded, parsed once on first use), a file path (one line of text), or an `h0:…` spec of the quick bot used for both sides |
| `roundshare` | `0.65/0.85/0.45/0.75/0.7` | blend share per `endpts_phase` (five numbers `a/b/c/d/e`) |
| `roundn0` | 8 | blend prior count: `c = share[phase] × n / (n + roundn0)` |
| `roundk` | 1.6 | drop-rule multiplier in the rounds: a plan drops when `score(top)−score(q) > roundk × c × (sd+5)/√n`. Allowed `0.5`–`6`. Needs `rounds>0`. The look still uses `1.5 × (sd+1)/√n`. |
| `okcheck` | 0 | at most this many race worlds of a line searched for a certain kill of the enemy after the plan; four times as many if a kill was found (`0` = off). Allowed `0`–`4096`. Needs `rounds>0`, `roundbot=` with `pnet=` |
| `oknodes` | 10000 | node budget of one such search (`okcheck>0`). Allowed `1`–`1000000` |
| `oknear` | 9 | the search runs only if a drawn enemy turn leaves my leader at most this much life (as `tknear`). Allowed `0`–`40` |
| `endpk` | 0 | turns that a policy quick bot draws after the race's half-turns, in games to the end (`0` = as many as before, its `pk`). Allowed `0`–`256`. Printed only when set. Needs `roundbot=` with `pnet=` |
| `endcap` | 40 | half-turns after which a still-going last-stage game is judged by the networks. Served Full strength uses `5`. Needs `rounds>0` |
| `earlycap` | 0 | `endcap` in the first `endearly` turns of the bot (`0` = as in the others). There the networks' word after five half-turns leans to the line that looks better at once; after seven it agrees with whole games of strong bots. Served Full strength and Max use `7`. Allowed `3`–`60`. Needs `rounds>0`. Printed only when set |
| `endsd` | 50 | prior spread of a difference of two results in one world (`endw>0`). Served Full strength uses `27` |
| `planadapt` | 0 | after a plan draws (`1`), or after any own action whose result is up to chance (`2`), finish the turn with the new cards when that is better. `0` = off. Needs `plans>0` and `roundbot=` |
| `finbot` | — | for the review only: in the games to the end that `rounds_look_world` plays (`END_WORLD`), this bot thinks again after the first draw or random result of a line and finishes the turn, and a world is then the mean word and result of 16 games from there; the bot at the table never asks it. `h0-finish-v1` (embedded: Full strength of 30 December 2026 with 12 lines, 16 worlds and no games to the end, about 4 seconds a turn on one core), a file path, or an `h0:…` spec. Needs `rounds>0` |
| `planfirst` | 0 | extra plans: each legal first action (or each second action after `BonusPp`), then the quick bot finishes the turn in look world 0. At most 48, behind the search plans, not counted against `plans=`. Needs `plans>0`, `rounds>0`, `roundbot=` |
| `planbot` | the `roundbot` | quick bot that finishes `planfirst` lines (`h0-quick-v5`, a path, or an `h0:` spec) |
| `planbonus` | 0 | if `BonusPp` is legal, a second search from the position after it (same worlds and node budget); those plans get `BonusPp` in front. Needs `plans>0`, `rounds>0`, `roundbot=` |
| `planvar` | 0 | after rounds, this many generations (1–4) of one-step-away lines from the best plans. `0` = off. Needs `plans>0`, `rounds>0`, `roundbot=` |
| `planvarof` | 1 | how many top plans seed each `planvar` generation |
| `planvarp` | 24 | how many new lines go on to rounds each generation |
| `planvarin` | 12 | look-mean window behind the parent for a `planvar` line |
| `planopen` | 0 | `1` = beside every line with a draw or another result of chance, and something left to decide after it, the same line that stops right there. In the games of the race and of the last stage the quick bot finishes such a turn with the cards that it then holds; at the table the bot thinks again after the draw, with the rest of the line as one of its candidates. Without it a line is judged by a rest that was planned for other cards. These lines have places of their own, beside those of `planvarp` and `roundp`. Needs `plans>0` and `roundbot=` |

`plans>0`: one search on the live turn (`keep_plans` keeps each world's own-turn PV). Distinct lines whose first action is within `planin` of the search pick are compared in `planw` freshly dealt worlds (root seed `mix_seed(plan_seed, world+1)`, deal seed `mix_seed(plan_seed, 0x2000)`). After every 4 worlds a plan drops when its paired mean lag exceeds `1.5 × (sd+1)/√n`. The look picks the best mean; the carried plan stays if it is within 1 of the best. While `rounds>0` the look instead drops only when the lag exceeds `roundin + 1.5 × (sd+1)/√n`, so the rounds stage can still put a trailing plan in front.

`rounds>0`: the plans still in after the look take part if `L ≥ best L − roundin`, the best `roundp` of them (and the carried plan when it was valued and in that window). Fewer than two plans, or a best mean at or beyond ±70: the look decides as today. Each continuation deals world `w` with root `mix_seed(plan_seed, 0x3000+w)` and deal `mix_seed(plan_seed, 0x3fff)`, applies the plan, then `rounds` times plays the opponent's turn with the quick bot and, except after the last time, the bot's own turn (`rounds=2` is three quick turns; served Full strength uses `rounds=3,roundavg=4-4` so the word of the networks is after four half-turns, and last-stage games stop after five with `endcap=5`, in the bot's first three turns after seven with `earlycap=7`). A finished game scores `±wv` or 0; otherwise the deciding bot's `H0::evaluate` at the start of its own turn, clipped to [−80, 80]. Score `(1−c)×L + c×mean(continuations)` with `c` as above. After 8 worlds and then every 4th (not after the last), a plan drops when `score(top)−score(q) > roundk × c × (sd+5)/√n` of the paired continuation differences (`roundk` default 1.6). The best score wins; the carried plan stays if its score is at least `best − 2`. Within a batch, `(plan, world)` tasks run in parallel over `threads`; dropping is only between batches. Seeds for a quick turn are `mix_seed(mix_seed(plan_seed, 0x4000+w), turn, action)` and do not contain the plan index, so every plan of a world meets the same dice as far as they go. The quick bot is one object per worker, built once per decision; its caches are cleared between continuations.

`okcheck>0`: after every race batch, before drop/stop, the leader is searched for a certain enemy kill the quick bot overlooked (`tkill=oknodes`, `tknear=oknear` at the enemy's first decision). Worlds 8, then 32, then 128, …, at most `okcheck` of a line, four times as many if a kill was found. A found kill scores that world `-wv` and the mean correction of searched worlds is added to the rest. Explain `plans.rounds.kills` is `[lines searched, searches, lines with an unseen kill, unseen kills]`. Job tasks use the same `(stage, plan, world)` tuple; `world & (1<<21)` (`KILL_WORLD`) is that search (checked before `END_WORLD`). If the line the race chose still has an unseen kill, the end stage does not skip: every line plays, the enemy's first answer in those games searches for a kill (`END_DEEP = 1<<22` in the world number), and `endcost` is counted three times. Explain `plans.rounds.end.deep` is true only then.

H0 builds `K = max(1, determinizations)` search roots via
`determinize_with(state, me, seed, info)` (which reseeds the game RNG)
from the policy rng. Under `info=all` every root clones the true hidden
state and only the RNG seed differs, so K roots average over future draws
and random effects; each root also keeps its own transposition table
because `search_key` omits the RNG. Own-turn search, lethal, and the opponent model all
run on those roots — the live game RNG is never read directly, except
under `info=all` where the opponent hand *is* the true hand. `encode` is
unchanged and still masks the opponent's hand; `info` governs the search,
not the leaf. A lethal is taken only when every root agrees (a random lethal is
a bet, not a lethal). Candidate values are the mean over the K
determinizations (`acc[j] / n[j]`). `pess` blends that mean with the
worst `finite` sample: `v = (1-pess)*mean + pess*worst`. At `pess=0`
(the default) the blend is not taken — the expression is still
`acc[j] / n[j]`, bit-identical to today. A detected opponent lethal
is pinned at `-wv` (the clamp floor) and can be averaged away: with
`k=4` and `wv=80`, one dead root and three +60 samples score
`(−80+180)/4 = +25`, which beats a safe +10. `pess` is the knob that
weights the dead sample harder. This PR does not flip the default;
a flip would need the owner's yardstick.
The node cap is global. `H0::fast()` uses `K = 1` and a 1-ply value
on that root (no depth-2 consensus-lethal walk). `h0-fast` keeps `tt=0`,
`value=v0`, `olethal=0`, and `osteps=3` so the cheap test baseline stays
byte-identical to the pre-flip search (the TE precedent: `h0-fast` keeps
`tt=0`; unlike `alloc`, `olethal` / `osteps` are reachable at depth 2).

The opponent model is a switch. `odepth=0` (default) is the historical
greedy line: at most `osteps+3` steps (default nine), and **EndTurn after
`osteps`** (default six) whenever `EndTurn` is legal. `odepth≥1` replaces that with a depth-limited beam
over the opponent's actions, ranked by the opponent's leaf value (the
value is antisymmetric, so maximising theirs minimises mine). Each ply
keeps the `obeam` best actions **and always `EndTurn`**, so "do nothing
more" is a considered line rather than a hard 3-step cutoff. With
`oopen>0` and `odepth=0`, the model still runs the lethal sweep and scores
the greedy line, then explores alternative opening actions (up to `oopen`
steps, bounded by `osteps`) by finishing each with the same greedy
completion and taking the minimum; `obeam` limits branching. Applies are
charged to the pair cap like the greedy line. `odepth≥1` ignores `oopen`. With
`onext>0` and `odepth=0`, at the end of every leaf-scored reply line (the
greedy line and each `oopen` completion, but not lines already scored as
`-wv` by the lethal sweep or `olsolve`), the model finishes the bot's next
turn greedily (same `pick_value` / `osteps` / `EndTurn` rule as the bot's
own horizon finish), then runs the opponent-lethal sweep on the following
opponent turn; if that sweep finds a kill, the line's value is capped at
`−onext` (applies are charged to the pair cap; the sweep's own
`opp_lethal_*` counters are not incremented). `odepth≥1` ignores `onext`. If any
explored opponent line reaches `winner == opponent`, the model returns
`-wv` immediately (the opponent is assumed to find its lethal).
A mid-turn choice handed to me is resolved with a 1-ply greedy pick from
my perspective, then the opponent's line continues. The node cap is
shared with the own-turn search and is not raised by this switch.

When `olethal=1` (the default) and `odepth=0`, `opponent_reply` runs a bounded lethal
sweep from the opponent's side *before* the greedy line. The sweep asks
one question — can the opponent kill my leader this turn with lines a
human would see at a glance — and does it with few applies: (1) a **face
line** — clone the state and, while a legal `Attack { target: Leader }`
exists, apply the first one (attacks to the leader commute, so one fixed
order suffices); if my leader dies, that is lethal; (2) **play-then-face**
— for each legal `Play` from the original determinized opponent hand,
apply it, depth-first branch any pending `Choose` in index order, apply
any required `Confirm`, and if my leader died that is lethal; otherwise
run the face line from there only if the play produced a new legal
leader attack or lowered my leader defense. `Evolve`, `Engage`, `Fuse`,
and `BonusPp` lines are skipped when `oevo=0` (rare lethal sources; the
greedy line still uses them). The whole sweep spends at most 40 `apply`s
per leaf when `oevo=0`, all charged to `nodes` through `try_apply`, and
stops early at the cap (cycle guard as today). If it finds lethal the
leaf is `-wv` and the greedy line is skipped; otherwise the greedy line
runs with the remaining budget. `olethal=0` restores the pre-flip greedy
path. `odepth≥1` ignores `olethal` — the beam search is the opponent
model.

When `oevo=1` (the default) and the sweep is running (`olethal=1`,
`odepth=0`), two extra branches sit after those glance lines. At most
one evolve is legal per turn (`evolved_this_turn` / `ep`), so the
branching is small; `super_evolve` variants are legal actions like any
other and are not special-cased. (1) **play-then-evolve** — after a play
that already passed the new-face-attacker / lowered-defence test, if the
face line missed, try each legal `Evolve` in the post-play state,
starting with the slot of the follower just played, then the other face
attackers, and run the face line after each; (2) **standalone evolve** —
with no play, for each legal `Evolve`, apply and run the face line.
This is the owner's missed line: play a Storm, evolve it (+2 and any
`Evolve:` ability), attack with it and an existing body. The apply cap
is 120 when `oevo=1` and stays 40 when `oevo=0`. Sweep 8b pooled
0.527 [0.515, 0.540] / +19.0 Elo vs `h0:olethal=1,osteps=6` on the
seven real decks (6 174 games). Owner flipped the default on 2026-09-19.

When `olsolve>0` and the sweep misses (`olethal=1`, `odepth=0`, opponent's
turn, budget remaining), `opponent_reply` runs [`forced_lethal`] with
`budget = min(olsolve, cap − nodes)`. Every apply it spends is charged
to `nodes`. A [`LethalVerdict::Lethal`] (including `rng_dependent` lines)
returns `-wv` and skips the greedy line; [`None`] and [`Unknown`] fall
through to the greedy reply. Default `olsolve=0` — byte-identical to
today. `odepth≥1` ignores `olsolve` like `olethal`. `oevo=0` restores the pre-flip glance path.

When `tkill>0` on an own-turn decision (Main, Combat, or Choice) with
more than one useful candidate, `H0::choose` runs [`forced_lethal_det`]
on the first determinization (never the live hidden state). On
[`LethalVerdict::Lethal`], the line is replayed on every other root;
when every root confirms and `line[0]` is legal, that action is taken
and `last_value = wv`. Solver applies are outside `node_cap` and do not
consume the policy rng. Default `tkill=0` — byte-identical to today.
The check re-runs at every decision of the turn (no line cache).

When `tkill>0` and `tkroll>0`, after the deterministic path misses,
`H0::choose` runs [`forced_lethal_accepting`] on the first determinization.
When the search finds a kill, it calls the every-root × `tkroll` rerolled
confirmation (seeds derived from `search_key(root)` and the reroll index)
before accepting the line; rejected lines keep searching within the same
budget (transposition off). When an accepted line’s `line[0]` is legal,
that action is taken and `last_value = wv`. Default `tkroll=0` — no effect
when `tkill=0`; with `tkill>0` and `tkroll=0`, play is byte-identical
to deterministic-only `tkill`.

When `hbk>0`, after the normal search path chooses `EndTurn` and at least
one scored candidate is a kill attack, `H0::choose` deals `hbk` fresh
determinizations, searches `EndTurn` and each kill on those worlds with
the root's average per-pair budget, merges the results with the root
aggregates, and plays the best kill when its combined aggregate beats
`EndTurn`'s (`ChoosePath::HoldbackResample`). This runs before
`hbcheck`. Default `hbk=0` — play is byte-identical when off.

When `hbcheck>0`, after the normal search path chooses `EndTurn` and at
least one candidate is a kill attack, `H0::choose` recomputes both
branches on every root without reusing search numbers. Let `X` be the
held-back attackers' instance ids (`CardInstance.id`, collected from each
root's attacker slot on that root). On attack paths `A′`, use the same
root `X` ids, keeping only those still on the field after the bot's
greedy finish (`find_field`); if none remain, `removal = plain`. For each state `s` after the
bot's `EndTurn`, `plain(s)` is the usual search leaf and `removal(s)` is
the same leaf after the opponent's best sure removal line for `X` (or
`plain(s)` when none exists); `v(s)=min(plain,removal)`. `End′` applies
`v` to `root + EndTurn`. Each kill attack `A′` applies `root + A`, lets
the bot finish its turn greedily up to `osteps`, then `EndTurn`, then
`v`. Play the kill with the highest `A′` aggregate when it beats `End′`
(`ChoosePath::HoldbackTrade`). Explain records `end_prime`, per-world
`plain`/`removal`/`value`/`removable` for `End′` and every `A′`.
`hb_worlds_removable` counts worlds where `removal < plain` on the
`End′` branch. Default `hbcheck=0` — play is byte-identical when off.

### H0 job (`arena_engine::H0Job`)

`H0::choose` is implemented as one in-process decision (`job::choose_sync` →
`run_h0_decision_mode`). The same logic can be split across wasm workers:

- **Prefix** (single legal, mulligan, candidate filter, fuse guard, root
  seeds, block deal, determinizations) runs inside `H0Job::start` only.
- **Kill** (`tkill` / `tkroll` on Main / Combat / Choice): free functions
  `kill_det` / `kill_roll` rebuild roots from `(state, spec, seed)`; the
  coordinator consumes `KillDetOutcome` / `KillRollOutcome` via
  `provide_kill_det` / `provide_kill_roll`. Deterministic kill discards roll
  stats when it takes (same as native parallel kill). Workers may finish roll
  before deterministic kill; the coordinator **buffers** an early
  `provide_kill_roll` and applies it after `provide_kill_det` when neither
  outcome takes lethal (same index, value, and `SearchStats` as native
  `choose`).
- **Consensus lethal** and **one-ply** stay in-process on the coordinator
  (not split).
- **`alloc=world`**: `Worlds { budgets }` after lethal; `world(r, budget)` per
  root on any instance; `finish` merges in world order then runs **suffix**
  (`lostrank`, `hbk`, `hbcheck`) unchanged.
- **`alloc=fair` / `root`**: no `Worlds` step — the coordinator runs the full
  sequential pair loop and returns `Done`.

Contract: for any valid split and world arrival order, the chosen index,
`last_value`, and `SearchStats` match `H0::choose` on a fresh policy with
`policy_rng(seed)` (`threads=1` on the job path). Wire types
`KillDetOutcome`, `KillRollOutcome`, `WorldOutcome` are `serde` JSON-safe
(`f32` aggregates as `u32` bits in world outcomes).

The owner's standing yardstick (`results` branch, `sweep5/SUMMARY.md`,
`b79421a`, engine `f7b0a61`, data seed 6, 16 oracle decks, wall 3 h 38)
flipped the default to the pair:

| candidate | main (4 096) | reverse (2 048) | verdict |
|---|---|---|---|
| **`h0:olethal=1,osteps=6`** | **0.526 [0.511, 0.541]** | **0.538 [0.516, 0.559]** | **better** |
| `h0:olethal=1` | 0.512 [0.497, 0.527] | 0.512 [0.491, 0.534] | coin flip |
| `h0:osteps=6` | 0.517 [0.486, 0.547] screen only | — | not a finalist |
| `h0:odepth=1` / `odepth=1,obeam=5` / `odepth=2,obeam=3` | 0.366 / 0.357 / 0.373 screen | — | skipped |

`olethal=1` alone is noise and `osteps=6` alone is slow and no better;
the pair clears the bar on both seats. Throughput (mirrors, same policy
on both seats): `sweep5/tp-baseline.json` 2.897 g/s vs
`sweep5/tp-c02.json` 2.401 g/s — a clean **1.21× wall-clock per game**,
paid by every future sweep, training round, and yardstick. Scaling from
sweep 4 (`alloc=fair` 0.563 → `alloc=fair,nodes=6000` 0.583, i.e. ≈ +14
Elo for 3× nodes), an equal-wall-clock baseline would recover only
≈ 3 Elo of the flip's ≈ 18–26 Elo — **that is an estimate** across two
sweeps with different seeds and engines. The desktop `h0 (strong)`
option (`ui/src/main.ts` `STRONG_H0 = "h0:nodes=6000"`) and
`py/serve.py --strong` (`h0:nodes=16000`) inherit the new default
automatically; no client edit.

`wv` is the saturation bound on **every** accumulated value, not only a
root-level terminal stand-in: `finite(v, wv)` is `v.clamp(-wv, wv)`,
and both the pair loop and `one_ply` add that clamped number into
`acc[j]`. A detected opponent lethal returns exactly `-wv` and
propagates unchanged, so "dead" is pinned to the floor of the scale.
The in-search terminal stays ±`INF` (`1e9`); only the number that
reaches the root average is clamped. Default `wv=80` is today's clamp
— it sits *inside* the reachable live range of `value_v0` (`4.5 ×`
leader-defense difference is already ±90, plus `board_score` of every
follower). A live position at −95 (behind on life and board, but
alive) therefore clamps to −80, the same score as a lost root, so "I
survive this turn at 3 life" and "I am dead" are indistinguishable,
and a sure next-turn win (+95) equals a lucky lethal (+80).
Candidates: `wv=300` sits just above the live range; `wv=1000` makes
one lethal root out of four outvote three bad live roots. This PR
does not flip the default.

`choose` spends the node cap root by root and candidate by candidate
(`for root in roots { for candidate in subset { … search_own } }`).
With `alloc=root` a single candidate's subtree can consume
thousands of applies at depth 6 / beam 4, so when the cap binds the
later candidates on that root are never evaluated (`n[j] == 0` → they
cannot be chosen) and later determinizations are skipped. `alloc=fair`
(the default) keeps the same pair order but gives each remaining pair a
share of the leftover budget: `share = max(24, remaining / pairs_left)`,
`pair_cap = min(node_cap, nodes + share)`. A pair that finishes under
its share hands the rest to the following pairs; a pair that would
exceed it is cut inside `search_own` exactly as the global cap cuts
today. Only when the global budget is exhausted is a pair skipped.
`alloc=root` restores the pre-#46 root-major spend.

The owner's standing 4 096-game yardstick (`results` branch,
`sweep4/SUMMARY.md`, seed 4, engine `a17c6c0`, 16 oracle decks, wall
2 h 03) flipped the default:

| candidate | main (4 096 games) | reverse (2 048) | throughput vs `h0` |
|---|---|---|---|
| `h0:alloc=fair` | **0.563 [0.548, 0.579]** | **0.538 [0.516, 0.559]** | **2.89 vs 2.53 g/s** |
| `h0:alloc=fair,nodes=6000` | 0.583 [0.568, 0.598] | 0.552 [0.531, 0.574] | 1.31 g/s |
| `h0:alloc=fair,depth=4` (screen) | 0.560 [0.529, 0.590] | — | 3.05 g/s |
| `h0:alloc=fair,k=8` (screen) | 0.560 [0.529, 0.590] | — | 2.46 g/s |

`alloc=fair` is better by the standing rule on both seats (+6.3 pt)
and 14 % faster than `alloc=root`, because per-pair caps cut subtrees
earlier. The desktop `h0 (strong)` option (`h0:nodes=6000`) and
`py/serve.py --strong` (`h0:nodes=16000`) inherit the new default
automatically; no client edit.

Measured on this box (200 mid-game states, `nodes=2000`): `root`
skipped 3 182 pairs, `fair` skipped 0; node totals 270 854 vs 265 257
(within 5 %). 50-game abyss-p8rfn `--stats`:
`pairs_skipped/decision` 10.53 (`root`) vs 0.04 (`fair`),
`cap_hit_rate` 0.418 vs 0.144. `MIN_SHARE` floors the pair share at 24
when every remaining pair can still receive it; otherwise the leftover
is split evenly so later pairs still get a search. Decisions where
`consensus_lethal` already spent the cap are not counted — neither
allocator had a budget.

When `tt=1`, each `choose` builds an empty
`HashMap<(u64, u8, bool), f32>` keyed by
`(search_key_id(state), remaining depth, side-to-move-is-me)` and consults
it in `search_own` / `search_opp` before expanding a node. After a
state's value is computed it is stored. The table is dropped at the end
of the decision and is never shared across roots or decisions (the K
determinized roots have different hidden hands and therefore different
keys). A hit does not increment the node cap — that is the point. A
cached value may have been computed under a different cycle-guard
`line`; reusing it is the standard transposition approximation. `tt=1`
is the default. `tt=0` restores the pre-#32 search.

`arena-bench --stats` prints, after the JSON line, one `search-stats`
line per seat with means per decision:

```text
search-stats A h0: decisions=N nodes/decision=… cap_hit_rate=… candidates/decision=… pairs_skipped/decision=… skipped_worlds/decision=… lethal_nodes/decision=… unscored/decision=… opp_leaves/decision=… opp_cap_hit_rate=… tt_hits/decision=… tt_stores/decision=… opp_lethal_checks/decision=… opp_lethal_found/decision=… opp_lethal_evo_found/decision=… opp_lethal_nodes/decision=… opp_solver_calls/decision=… opp_solver_found/decision=… opp_solver_unknown/decision=… opp_solver_nodes/decision=… chose_with_lethal_root/decision=… cands_with_lethal_root/decision=… fuse_overshoot/decision=… horizon_leaves/decision=… horizon_nodes/decision=… horizon_fallback/decision=… mull_table/decision=… mull_fallback/decision=… open_hidden/decision=… open_hosts/decision=…
```

`decisions` is `choose` count; `nodes` are `apply`s; `cap_hit_rate` is
the fraction of decisions that exhausted `node_cap`; `candidates` are
legal actions kept after the Bonus-PP filter; `pairs_skipped` is
`k × |subset| − attempted` (pairs never given a search after
`consensus_lethal` left leftover budget) per decision;
`lethal_nodes` are nodes spent by the consensus-lethal check;
`unscored` counts search-path decisions where no candidate was scored
(the bot then plays the first candidate unevaluated). With the default
`lcap=0.5` the consensus-lethal check leaves at least half the node
budget for search; `unscored` remains possible with `lcap=1`;
`fuse_overshoot` counts uncharged applies used to finish a partner
choice at a leaf (`fusemacro=1` only);
`horizon_leaves` counts leaves scored through horizon finish-and-reply;
`horizon_nodes` counts reserve applies not charged to the pair cap;
`horizon_fallback` counts mid-turn horizon finishes that could not end
the turn and fell back to the bare leaf value;
`skipped_worlds` counts root worlds skipped because `node_cap` bound
before the pair ran;
`open_hidden` / `open_hosts` (`info=open` only) count privately removed
cards dealt into the opponent hand or deck and revealed fuse hosts held
fixed per determinized root;
`opp_leaves` /
`endpts_static_leaves` (finished own-turn lines scored as mix static + points because `mix.value[p] == 0` and that phase has no cut, with no modelled reply) /
`opp_cap_hit_rate` describe the opponent model; `tt_hits` / `tt_stores`
are transposition-table lookups that returned a value and writes
(`0` when `tt=0`); `opp_lethal_checks` / `opp_lethal_found` /
`opp_lethal_evo_found` / `opp_lethal_ward_found` / `opp_lethal_slot_found` /
`opp_lethal_through_found` / `opp_lethal_nodes` are sweeps run, lethals
found, lethals found *only* through an evolve branch, and applies spent
by the `olethal` sweep (`0` when `olethal=0`; the default is `olethal=1`;
`opp_lethal_evo_found` stays 0 unless `oevo=1`, which is the default).
`opp_solver_calls` / `opp_solver_found` / `opp_solver_unknown` /
`opp_solver_nodes` are bounded [`forced_lethal`] runs after a sweep miss,
kills found, budget-starved [`Unknown`] results, and applies spent
(`0` when `olsolve=0`; the default is `olsolve=0`).
`own_solver_calls` / `own_solver_found` / `own_solver_taken` /
`own_solver_rejected` / `own_solver_unknown` / `own_solver_nodes` /
`own_solver_nodes_max` are [`forced_lethal_det`] runs on the bot's turn,
kills found on the first world, kills confirmed and played, rejections
(a root did not confirm or `line[0]` was not legal), budget-starved
[`Unknown`] results, applies spent, and the per-call maximum
(`0` when `tkill=0`; the default is `tkill=0`).
`own_roll_calls` / `own_roll_found` / `own_roll_taken` /
`own_roll_rejected` / `own_roll_lines_rejected` / `own_roll_unknown` /
`own_roll_nodes` / `own_roll_nodes_max` are [`forced_lethal_accepting`] runs
after a deterministic miss: kills found and accepted under rerolled dice on
every root and played; decision-level rejections when no line was accepted;
candidate lines rejected during search; budget-starved [`Unknown`] results;
applies spent; and the per-call maximum (`0` when `tkroll=0` or `tkill=0`;
the default is `tkroll=0`).
`hb_checks` / `hb_worlds_removable` / `hb_overrides` / `hb_unknown` are
held-back-check counters; `hb_nodes` / `hb_nodes_max` are applies spent
outside `node_cap` (`0` when `hbcheck=0`; the default is `hbcheck=0`).
`chose_with_lethal_root` is the fraction of searched decisions whose
chosen candidate had at least one determinization at exactly `-wv`
(the clamp floor; compared with a small epsilon).
`cands_with_lethal_root` is the same test summed over every candidate
offered at that decision, so the chosen-vs-available ratio is readable.
Both stay 0 on the `one_ply` / consensus-lethal / no-search paths.
Non-H0 seats print
`decisions=0`.

`BonusPp` is considered only in the **activate** direction
(`!bonus_pp.active`); cancel is never chosen. Cycles are skipped: only Choice and Mulligan states are checked, because
every other `apply` bumps `step_counter` and the key includes it. A repeat
of one of those states on the current line is dropped. Mulligan: swap
every card whose cost is ≥ 4 (both seats).

Value: leader-defense difference, board (atk+def with Ward/Storm/evolved
weights), hand size, next-turn PP / EP / SEP, crest / countdown presence;
terminal = ±∞ on a single root, finite-clamped when averaging. That
arithmetic is `value=v0`. The default leaf is the built-in
`h0-linear-v4` net (`value=net`, encoding 3). `value=v1` adds
saturated shadows / earth / faith / rally, spellboost counters on cards
that print Spellboost, a threshold-shaped “live” bonus for hand cards
that pay those resources or check Rally, and a count of Last Words
followers on the field — all from a state-free `NeedsTable` built next
to `when_cards`. Weights are the `w_*` keys.

`arena-bench` accepts `--policy` / `--vs` as `parse_spec` strings (unknown
names exit with the parser message) and drives games through `play_game`.
`--stats` adds the per-seat search-stat lines described above (JSON
fields are unchanged). Seeding is unchanged: `seed.wrapping_add(g)`,
`First::A`, `policy_rng(s)` shared by both seats. Caps:
`engine::limits::{MAX_TURNS, MAX_ACTIONS}` = 60 / 800.

## Throughput

M1's benchmark reports games/second for both engines on the same seeded games. No speedup factor is claimed in M0.

## Bindings (`wasm/`, M4)

JSON-neutral JS API over `arena-engine` compiled to WASM. The client never depends on Rust types — every method takes or returns a JSON string (or a thrown string). `apply` accepts a `NeutralAction` exactly as `arena-replay` reads it (`from_neutral` / `apply_neutral`). Undo/redo is not an engine concept; the client keeps `clone()` snapshots.

JSON strings (not `serde-wasm-bindgen` JS objects) so the wire format is the same as `docs/trace-format.md` and a JS client can replay traces without a type mapping.

The WASM binary `include_str!`s every authored `cards/**/*.json` except `cards/official/`, produced by `wasm/build.rs`. The engine crate itself gains no wasm dependency.

| Method | Returns | Notes |
|---|---|---|
| `new Game(seed, deckA, deckB, first, boundaryDeaths?)` | `Game` | `seed` is a bigint or number; `deckA` / `deckB` are JSON multisets `{id: n}`; `first` is `"coin"` \| `"a"` \| `"b"`; optional `boundaryDeaths` is `"rulebook"` (default) or `"as_recorded"` (recording switch: E47, every rule from before the review of 2026-12-24, the pre-E55 oldest-copy draw, and the rules from before E56). `clone()` keeps it. |
| `boundaryDeaths()` | string | `"rulebook"` \| `"as_recorded"` |
| `legal()` | string | JSON array of `NeutralAction`, same order as `legal_actions` |
| `apply(action)` | string | JSON array of `Event`; throws a string naming the action and `legal` length on `Illegal` |
| `snapshot()` | string | `CanonicalState` JSON (`snapshot_json`) |
| `full()` | string | the full `State` as JSON (perfect information; the client masks nothing yet) |
| `hash()` | string | `u64` as a decimal string |
| `phase()` | string | `"mulligan"` \| `"main"` \| `"choice"` \| `"end"` \| `"terminal"` |
| `clone()` | `Game` | deep copy for undo/redo |
| `free()` | void | wasm-bindgen drop |
| `acting()` | string | `"a"` / `"b"` — whose decision the current phase waits for (`acting_player`) |
| `active()` | string | `"a"` / `"b"` — the player whose turn it is |
| `turn()` | number | round number (`0` during mulligan) |
| `winner()` | string \| null | `"a"` / `"b"` / `null` |
| `botAction(policy, seed)` | string | one `NeutralAction` JSON for the acting player. `policy` is any `parse_spec` string (it always was — `by_name` is `parse_spec`; the `Game` caches a `Box<dyn Policy>` keyed by that string). `seed` is a bigint or number. Unknown specs throw a string. |
| `botActionValue(policy, seed)` | string | `{"action":<NeutralAction>,"value":<number\|null>}` — fresh `H0` per call (like Python `bot_action_value`), with `value` = `last_value()` after `choose`. |
| `h0JobStart(policy, seed)` | string | Begin a stepped H0 decision on this position. Returns `{"step":"done","action":…,"value":…}`, `{"step":"kill","roll":true\|false}`, `{"step":"await_roll"}`, or `{"step":"worlds","budgets":[…]}`. Replaces any prior job on this `Game`. |
| `h0KillDet(policy, seed)` / `h0KillRoll(policy, seed)` | string | Run one kill solver on any `Game` at the same position (rebuilds roots from `state` + `spec` + `seed`). JSON `KillDetOutcome` / `KillRollOutcome` (includes `stats`). |
| `h0JobKillDet(outcomeJson)` / `h0JobKillRoll(outcomeJson)` | string | Feed an outcome from another worker; returns the next step JSON. |
| `h0JobWorld(policy, seed, r, budget)` | string | One world's `search_world` budget slice; JSON `WorldOutcome` (`acc_bits` / `worst_bits` are raw `f32` bits). |
| `h0JobFinish(outcomesJson)` | string | Merge world outcomes (any order; each `r` exactly once) and run holdback / lost-rank suffix; returns `{"step":"done",…}`. |
| `cardText(id)` | string | JSON `{id, name, text, kind, cost, …}` from the baked bundle. Cards also include `crests` and `forms` (see below). Crest / faith ids omit both (do not recurse). |
| `bundleInfo()` | string | `{cards, crests, bytes}` |
| `version()` | string | git SHA baked at build, or `"dev"` |
| `botPolicies()` | string | JSON array from `engine::policy::names()` — `["random","first-legal","h0"]`. The client lists those with distinct labels (e.g. **Quick — 2 000 nodes** = `h0`, **Medium — 6 000 nodes** = `h0:nodes=6000`, plus build-time **Full strength** from `py/serve.py`, custom specs, and **Custom spec…**; desktop default Medium, phone default Quick, stored as `svwb.botPolicy`; the two Full strength entries are stored as `served:strong` / `served:cheat` so the choice survives a new served spec). Engine `H0::default()` stays 2 000 nodes: sweep2 measured `h0:nodes=6000` at 0.562 [0.547, 0.577] over 4 096 games (reverse seating 0.553 [0.531, 0.574]; +6.2 pt, both seats) vs current `h0`. |
| `modeChoiceInfo()` | string | `{source, options}` JSON while a `ChoiceNode::Modes` is open (`options[m]` is the printed label for mode index `m`); `null` otherwise. Not folded into `full()` — the client calls this when painting the mode modal. |
| `handInfo(player)` | string | Per-card hand presentation for `"a"` / `"b"`: `[{pos, id, base_cost, cost, form, playable, gates, blocked_reason}]`. Each `gates[]` entry is `{kind, label, need, have, met, glow}`. Artifact thresholds use `kind: "artifacts"`; X-damage cards use `need: 0`. **Followers** whose abilities summon a self-counting card (e.g. Sephie / Ecstatic Scholar / Enamored Researcher summoning Obsessed Test Subject) emit `kind: "enterCount"` with `label: "Obsessed Test Subjects entered"`, `need` from the summoned card's `enterCountAtLeast.n` (5), `have` from the summoning player's `enter_counts` (no look-ahead), `met: have >= need`, `glow: false`. Spells that summon Test Subject (Humane Love, Obsidian Raven) and Test Subject itself show no `enterCount` line. Hand Combo gates use `label: "combo after playing"` and `have` includes the card being played on the owner's turn. `glow` is whether a met gate may yellow-highlight the hand card (info-only artifact and enterCount lines set `glow: false`). A yes-or-no condition ("your leader has taken damage this turn") has `need: 0, have: 0`; the client writes a tick or a cross. Every condition read as the card is played gives a gate, except what is known only while it resolves (`did`, `boundHas`), the `not` half of a choice, and `costEq` (Severed Ties); `engine/tests/info_conditions.rs` checks the whole pool. |
| `boardInfo(player)` | string | Occupied field slots in engine order: `[{slot, id, can_attack, can_attack_leader, rush_only, followers_only_this_turn, evolved, super_evolved, gates, cannot_attack_reason, named_counter}]`. `gates` use the same `GateInfo` shape as `handInfo`. Field Combo gates use `label: "combo"` and raw turn combo; the three Test Subject summoners retain `enterCount` lines (owner's current count, `need: 5`). Every field gate has `glow: false`. |
| `playerInfo(player)` | string | `{evolve_unlocked, super_evolve_unlocked, evolve_unlock_in, super_evolve_unlock_in, has_leader_barrier}` — evolve countdown presentation. |

`cardText` on a collectible / token adds two read-only arrays (no existing field changes):

| Field | Shape | Purpose |
|---|---|---|
| `crests` | `[{ id, name, text, faith, grantedBy }]` | Crests this card grants or is bound to. Authored `{op:"crest", gain}` walk first, then any further crest whose `granted_by` lists this card id (id order). `grantedBy` is that card's 8-digit id (exactly one per crest). Empty `[]` when none. An id that does not resolve in `card_db().crest` is skipped (client hover must not panic); the wasm sweep asserts resolved entries equal walked+granted_by ids. Crest / faith `cardText(id)` also returns `grantedBy` (no nested `crests`). |
| `forms` | `[{ kind: "enhance"\|"accelerate"\|"crystallize", cost, printed }]` | Straight passthrough of `card.modes()` in authored order. The client hides a `printed` line that already appears in `text` (Enhance); Accelerate / Crystallize lines are shown from here. |

Card image hashes are **not** a WASM binding. The M4 client reads `ui/public/catalog-images.json` (generated by `tools/gen-ui-catalog.mjs` from `cards/official/catalog.json`) so a catalog refresh does not require a wasm rebuild. Each entry is `id → {name, cost, class, kind, attack, defense, card, banner, evoCard, evoBanner, related}`. Image URLs follow `docs/design.md`: `https://shadowverse-wb.com/uploads/card_image/eng/card/<card>.png` (evolved art from `evoCard`), `referrerPolicy="no-referrer"`.

## Local bot server (`py/serve.py`)

A tiny stdlib HTTP server on the owner's PC so the web UI can spend H0's
node budget natively instead of in single-threaded wasm. Phone / laptop
without the server keep today's wasm path. Owner runbook:
`docs/local-bot.md`.

`Game.reseed(seed)` and `Game.bot_action(policy, seed)` on the Python
binding match the wasm methods (`state.reseed`; `by_name` + `policy_rng`
+ `choose` over `legal_actions`, returned as a NeutralAction dict). The
server constructs the policy per call (no cache). Unknown specs raise
`ValueError` naming the policy and `names()`.

Bind `127.0.0.1` only (`--host`, `--port 8765`). `--strong` (default
`h0:nodes=64000,horizon=3,k=16,tkill=10000,tkroll=8,hbcheck=2000,fuseguard=1,okill=15,hbk=16,alloc=world,threads=8,lostrank=4000,order=h0-order-v59,oorder=h0-order-v59,oopen=1,ocut=1,onext=0,deal=block,net=h0-value-v106,mull=leaf,mulls=256,mullcards=h0-mullcards-v1,osteps=12,xrules=thestae1+pp4+keep1+combo3,endpts=h0-endpts-v2,hand=h0-hand-v1,plans=16,planw=24,planin=12,planoopen=3,planhres=1600,rounds=2,roundw=64,roundp=8,roundin=12,roundshare=0.65/0.85/0.45/0.75/0.7,roundn0=8,roundbot=h0-quick-v1`) is the spec used whenever the request's `policy` is an
h0 variant (`h0`, `h0:nodes=6000`, `h0:…`) whose keys do **not** include the
exact token `info=all`. The default includes `okill=8` since sweep 48 (2026-10-10).
`okill=15` since 2026-10-19 (sweep 58, +6 Elo at eight worlds): after each of its lines the bot looks for the opponent's kill also through a Ward-break prefix, slot-freeing trades and play-through lines (plays that only open evolve lines, one follower attack per target); it thinks ≈ 5–7 % longer per decision.
`hbk=16` since 2026-10-11 (sweep 49): when the bot is about to end its turn with a kill attack available, it checks End Turn and each kill again on 16 fresh worlds.
`alloc=world,threads=8` since 2026-10-11: the search runs its worlds on 8 cores; moves are the same for any thread
count. `nodes=64000,k=16` since 2026-10-12 (sweep 50): sixteen sampled worlds instead of eight, about twice the thinking
time per decision on the same cores. `lostrank=4000` since 2026-10-12 (the owner's tablet games): in a turn where every move loses in every world, the bot re-ranks its moves without the opponent's reply instead of playing the first legal one; at sixteen worlds 4 000 nodes give each world the share 2 000 gave at eight. The default samples sixteen worlds at twice the previous
node cap. The served bot takes a deterministic kill before searching (`tkill`,
up to 10 000 solver applies outside the node cap; runbook 32 audit at results
`e2c8e1d`) and a chance-dependent kill only when it holds under eight rerolls
on every world (`tkroll`; sweep 34 at results `c3daad1`). When the search would
end the turn with a kill attack available, the served bot re-scores End Turn
against each kill attack, assuming the opponent's best sure removal line (up to
3 actions), and attacks when that scores better (`hbcheck`, up to 2 000 applies
per root, outside the node cap; decision holdback3, sweep 35 `376e3a8` and
review10 `729410e`). The served bot drops no-op fuses (a fuse whose every
`fused` effect needs PP it cannot pay, with no `wasFused` ability, hand below 9;
sweep 42, results `fdd50ab`, pooled 0.567, +46.6 Elo in the Test Subject mirror).
`oopen=1,onext=40` since 2026-10-15 (sweep 55, +12 Elo at eight worlds): the bot searches the opponent's first action
of his reply and looks one turn further at the end of each reply line; it thinks ≈ 1.5–2 × as long per decision.
`onext=0` since brief YG (2026-10-26; sweep 67: pooled 2 461 / 4 608 = 0.534, +23.7 Elo [+15.3, +32.2], against the same stack with `onext=40`, at eight
worlds): with the network leaf the bot no longer finishes its next turn greedily at the end of each reply line to
look for the opponent's kill after it; the leaf already prices that danger, and the look took about a third of each
decision. The bot thinks about a quarter less per decision (sweep 67's self-play at eight worlds: × 0.76 per action).
`order=h0-order-v59,oorder=h0-order-v53` since brief YA (2026-10-21; sweep 59, +9.7 Elo at eight worlds): the bot
ranks its own moves with a small neural network trained on the search's own scores and keeps the linear
`h0-order-v53` for its model of the opponent's replies; it thinks ≈ 30 % longer per decision.
`net=h0-value-v106` since brief ZE (2026-11-27; sweep 106: +7.3 Elo (4 096 games) against `leaf100q`, a leaf never
served, itself +2.9 Elo (3 072 games) against brief ZD's `h0-value-v97`, which was +9.7 Elo against brief ZC's
`h0-value-v92`, +5.3 against brief YY's `h0-value-v89`, +8.4 against brief YU's `h0-value-v87`, +7.5 against brief
YS's `h0-value-v83`, +4.0 against brief YR's `h0-value-v77`, +5.0 against brief YQ's `h0-value-v75`, +5.4 against
brief YP's `h0-value-v73`, +13.5 against brief YJ's `h0-value-v69`, +7 against brief YF's `h0-value-v66`, +4 against
brief YE's `h0-value-v65`, +9 against brief YC's `h0-value-v64`, itself +32 against `h0-linear-v4`, all at eight
worlds; it knows 410 card ids — every Forestcraft, Portalcraft and Abysscraft card — where `h0-value-v97` knows 245):
the bot scores the end of each line it reads — and, since brief YN, each opening mulligan — with a small neural network
trained on the results of its own games instead of the linear `h0-linear-v4`; it thinks ≈ 1.02× as long per decision at one thread and ≈ 1.07× at eight threads (52 positions: the review moments and forty meta self-play positions, interleaved passes).
`deal=block` since brief YK (2026-10-28; sweeps 70 and 70b: +5 Elo against the same stack with independent
deals, at eight worlds): the bot's worlds deal the opponent's hidden hand as consecutive blocks of one shuffle of
the cards it cannot rule out, so together they cover his possible hands evenly. The cheater (`info=all`) sees the
true hand and keeps its spec. The bot thinks as long as before (sweeps 70 and 70b's self-play: × 0.993 and × 0.964 games per hour against independent deals).
`mull=leaf,mulls=256` since brief YN (2026-10-30; sweeps 72 and 72b: +3.8 Elo against the same stack with the keep table, at eight
worlds): the bot keeps or swaps its first four cards by the leaf's value of every swap mask over 256 deals of the
cards it cannot see, not by the per-card keep table `mulligan-v3`. The cheater (`info=all`) keeps its spec. The
mulligan decision takes ≈ 0.1 s natively; the games it leads to take ≈ 8 % longer to think through (sweeps 72
and 72b's self-play: × 0.92 games per hour).
`mullcards=h0-mullcards-v1` since brief X6 (2026-12-19; box test 2 830 paired deals, +1.3 points of win rate against the same stack with `mull=leaf` alone, at no extra thinking time): the bot adds a fitted per-card score to each opening mask. A list that is not in the table is unchanged (plain leaf).
`endpts=h0-endpts-v1` since brief X7 (2026-12-19; 410 games against the live bot, score 0.563 SE 0.025; the same idea at bench strength 0.60 in 632 games): the bot judges the end of a turn with a mixture of the searched reply and the static value, plus measured points. The cheater (`info=all`) keeps its spec.
`--cheat` (default)
`h0:nodes=64000,horizon=3,k=16,info=all,tkill=10000,tkroll=8,hbcheck=2000,fuseguard=1,okill=15,hbk=16,alloc=world,threads=8,lostrank=4000,order=h0-order-v59,oorder=h0-order-v59,oopen=1,ocut=1,onext=0,osteps=12,net=h0-value-v106`)
is used for h0 variants whose keys include `info=all` (full-information
sparring); same `tkill` / `tkroll` behaviour. `random` / `first-legal` and any non-h0 spec pass through
unchanged — the server, not the client, decides H0 strength. `--origins` is
the CORS allow list (default
`https://arena-nu-one.vercel.app,http://localhost:5173,http://127.0.0.1:5173`);
a request whose `Origin` is not on the list is served but gets no
`Access-Control-Allow-Origin`. Allowed origins also get
`Access-Control-Allow-Headers: content-type`. `OPTIONS` is the preflight.
`--cards` defaults to the repo's `cards/` (same walk as `matchup.py`).

| Endpoint | Body / query | Reply |
|---|---|---|
| `GET /health` | — | `{"ok": true, "strong": "<spec>", "cheat": "<spec>", "cpus": <os.cpu_count()>, "version": "<git short HEAD or 'dev'>"}` |
| `POST /bot` | see below | `200 {"action": NeutralAction, "policy": "<effective spec>", "ms": <decision>, "hash": "<hash before the action>"}` |
| `POST /game` | position log + `winner` | `200 {"ok": true, "game_id": "<seed>-<8 hex>"}` |

`POST /bot` JSON:

```text
{
  "seed": "<u64 string>",
  "deckA": "<deck JSON string or {id: count}>",
  "deckB": "<deck JSON string or {id: count}>",
  "first": "a" | "b" | "coin",
  "actions": [ NeutralAction | {"reseed": "<u64 string>"} ],
  "policy": "<parse_spec>",
  "botSeed": "<u64 string>",
  "hash": "<optional client Game.hash() string>"
}
```

Replay contract: build `arena.Game(db, int(seed), deckA, deckB, first)`
with decks parsed the same way as `matchup.py`'s `parse_deck_json` (the
UI stores deck JSON strings; wasm `GameInner::new` parses the same
`{id: n}` shape), then apply every log step (`apply` or `reseed`). The
position log is exactly `Session.toPositionLog` (default options): seed,
decks, first, actions including F6/F8 `reseed` steps — applied actions
only, no `at` key. Export / Save Pos may append the redo tail with
`at` set to the applied count; see `PositionLog.at` in `ui/src/types.ts`.
If `hash` is present it is
compared to `str(game.hash())` before the decision; mismatch →
`409 {"error": "state hash mismatch", "server": "…", "client": "…"}`.
Other client errors → `400 {"error": "…"}`; unexpected → `500`. One
decision at a time (a lock); a second concurrent request waits. One
stdout line per `/bot`: policy, turn, ms, hash-ok, `game=<game_id>`.

`--games-dir` (default `results/games`) writes each vs-bot game as it
is played. `game_id` is `f"{seed}-{sha1(deckA|deckB|first)[:8]}"` over
the canonical decoded decks. On every successful `/bot` the server
writes `<games-dir>/<game_id>.json` with `v, game_id, seed, decks,
first, actions, policy, strong, engine, updated, final=false`, but
only overwrites when the incoming `actions` list is longer than the
stored one. `--no-games` disables this. IO errors are logged and
swallowed so a capture failure never breaks a bot reply.

`POST /game` is the finished-game counterpart (same CORS allow-list
and lock as `/bot`). The client posts `toPositionLog` plus
`{"winner":"a"|"b"|null}`. The same file is written with
`"final": true`, `"winner"`, and `"finished"` when the log is at least
as long as the stored one. Without it, capture would stop at the last
bot decision.

Client (`ui/src/main.ts` + `botStepRemote` in `session.ts`): on load and
when the mode becomes vs-bot, `GET http://127.0.0.1:8765/health` with
`AbortSignal.timeout(400)`. Success stores `{strong, cheat, cpus, version}`;
any failure is silent (`console.debug` at most) and the badge reads
`bot: browser`. A settings toggle **"Use local bot server when available"**
(`localStorage` `svwb.localBot`, default on) gates the probe and the
remote step. The badge (`#botBackendBadge`, next to the vs-bot policy
select) is `bot: local server (h0:nodes=64000,horizon=3,k=16,tkill=10000,tkroll=8,hbcheck=2000,fuseguard=1,okill=15,hbk=16,alloc=world,threads=8,lostrank=4000,order=h0-order-v59,oorder=h0-order-v59,oopen=1,ocut=1,onext=0,deal=block,net=h0-value-v106,mull=leaf,mulls=256,mullcards=h0-mullcards-v1,osteps=12,xrules=thestae1+pp4+keep1+combo3,endpts=h0-endpts-v2,hand=h0-hand-v1, 28 cpus)` or
`bot: local server (<cheat spec>, 28 cpus)` when the cheater policy is
selected, or `bot: browser`. While a remote decision is pending the badge reads
`bot: local server — thinking…`.

The vs-bot loop calls `botStepRemote` only when the seat's policy
starts with `h0` (never for `random` / `first-legal` — those stay
instant wasm). `nextBotSeed` is taken **once** per decision. On `200`
the returned action is applied through `applyAction` (same log / undo /
replay as a wasm move). On any failure (network, timeout 90 s, non-200,
JSON, or `applyAction` throwing illegal) the client falls back to wasm
**with that same seed** (`botStepWithSeed`) so rng consumption stays
one-seed-per-decision, logs one `console.warn`, and pins the badge to
`bot: browser (server error: …)` for the rest of the game. Hotseat,
undo/redo/reroll are untouched. Watch mode on the old page still uses a
plain wasm `botAction`; the new page plays each watched side at its
chosen strength, the same way as Play the bot.

When a vs-bot session reaches `phase() === "terminal"` and the local
server is in use (toggle on, not `?localbot=0`, health probe succeeded),
the client POSTs `toPositionLog(session)` plus `winner` to
`http://127.0.0.1:8765/game`, fire-and-forget (`AbortSignal.timeout(2000)`,
failures swallowed with one `console.debug`). Exactly once per session
(`reportedGameFor` guard, reset in `startSession`). With no server or
the toggle off, nothing is sent.

With no server reachable the client is unchanged: the same wasm
`botAction` calls, the same seeds, the same rng consumption. Existing
Playwright tests run without a server.

## Python (M5 foundation)

`py/` is a PyO3 `cdylib` (`arena-py`, imported as `arena`). JSON at the
boundary; dicts on the Python side. `matchup` and `play_random` run whole
games in Rust — the Python boundary is not on the per-action path.

`CardDb` is loaded from the filesystem (`CardDb::load`; `root` may be the
repo root or the `cards/` directory). `new_game` still `require_supported`s
every deck id. `State: Send` and `CardDb: Sync` so rayon can share one db.

`Game` methods that take a policy string (`bot_action`, `bot_action_value`,
`bot_action_explain`, `evaluate`, `endpts`, `opponent_value`, `determinize`,
`sample_opponent_hands`) keep parsed policies in a thread-local map keyed by
the exact string, at most 16 entries (the one used longest ago is dropped).
Each call clones the stored parse, so stats, bases, and per-turn caches do
not carry over. A network or table file that changes on disk after the first
parse is not noticed. `ARENA_POLICY_CACHE=0` (read once, at first use)
disables the cache. `arena.matchup` is unchanged.

| API | Notes |
|---|---|
| `arena.load_cards(root: str = "cards") -> CardDb` | Filesystem load, serde-validated. |
| `arena.deck_fingerprint(deck: dict[str, int]) -> str` | Canonical deck fingerprint: distinct ids sorted ascending as `<id>x<count>`, joined with `,`. Same as the engine's `deck_fingerprint_counts`. |
| `Game(db, seed, deck_a, deck_b, first="coin", opening_hands=None, crest_order="rulebook", boundary_deaths="rulebook")` | `deck_*` are `{id: count}`; `opening_hands` is the trace header shape. `crest_order` is `"rulebook"` (default: crest start-of-turn before Countdown) or `"as_recorded"` (pre-fix Countdown-before-SoT for bots-thread replay). `boundary_deaths` is `"rulebook"` (default: 0-defense followers at a turn boundary die before the turn passes) or `"as_recorded"` (pre-fix turn-passes-then-settle, every other rule from before the review of 2026-12-24, E48 to E54, the pre-E55 oldest-copy draw, and the rules from before E56). `crest_order="as_recorded"` implies `boundary_deaths="as_recorded"`. Any other value raises `ValueError`. Inherited by `clone()` / `determinize()` and every `bot_action_*` / search path (the game holds an `Arc<CardDb>` with the matching `as_recorded` flags). Invisible to `hash()`, `full()`, encodings, and explain records. |
| `Game.crest_order` | Read-only `"rulebook"` \| `"as_recorded"`. |
| `Game.boundary_deaths` | Read-only `"rulebook"` \| `"as_recorded"`. |
| `Game.legal() -> list[dict]` | `NeutralAction` dicts, engine order. Identical `NeutralAction`s appear once (two equal copies of one card in a `choose {card}` choice are one action; a copy that differs has its own entry with `hand_pos`, E54), so positions in this list can differ from the engine's legal indices, the `legal_index` / `chosen_index` of explain records. |
| `Game.legal_engine() -> list[dict]` | Same as `legal_actions` order (indices match recorded `chosen`; duplicates kept). Replay: `g.apply(g.legal_engine()[chosen[i]])`. |
| `Game.vocab() -> list[int]` | Sorted card-id vocabulary (`CardId.0`) for histogram encoding at this state — the `root_vocab` H0 uses for every leaf of a decision taken here. |
| `Game.encode(player, version=3, vocab=None) -> dict` | `{"features": list[float], "ids": list[int]}` from the deciding player's perspective. `player` is `"a"` or `"b"`; `version` is `1`, `2`, or `3`. `vocab=None` uses `encode_version`; a list uses `encode_with_vocab` (strictly ascending, as `vocab()` returns). Same row as `matchup(..., export=dir, encoding=version)` for that state and player. |
| `Game.evaluate(policy, player) -> float` | H0 leaf value (`H0::evaluate`) for an `h0` spec (`value`, `net`, `clip`, `bppv`). Non-`h0` policies raise `ValueError`. |
| `Game.apply(action, rng=None) -> list[dict]` | Event dicts. `rng` is the trace line's pick array (replay). Raises `arena.Illegal(str)`. |
| `Game.snapshot() -> dict` | `CanonicalState` (`docs/trace-format.md`). |
| `Game.full() -> dict` | Perfect-information dump of public `State` fields (instance ids, flags, ordered zones). |
| `Game.hash() -> int` | FNV-1a 64 of the canonical snapshot JSON. |
| `Game.phase` / `active` / `turn` / `winner` / `terminal` | `"mulligan"\|"main"\|"choice"\|"end"\|"terminal"`; `"a"/"b"`; `winner` is `str \| None`. |
| `Game.clone() -> Game` | Deep copy of `State` (search). |
| `Game.bot_action(policy, seed) -> dict` | One NeutralAction for the acting player (cached `parse_spec` clone + `policy_rng` + `choose`). |
| `Game.bot_action_value(policy, seed) -> dict` | Same decision as `bot_action`, plus `{"action": NeutralAction, "value": float \| None}` where `value` is the policy's `last_value()` after `choose` (`None` for policies that do not search, e.g. `random`). |
| `Game.bot_action_explain(policy, seed) -> dict` | Same decision as `bot_action_value` for `h0` specs, plus a per-candidate explain record (see below). Non-`h0` policies return `{"chosen": NeutralAction, "path": "opaque"}`. Recording does not change the chosen action or node count. |
| `Game.sample_opponent_hands(policy, seed, n) -> list[list[str]]` | `n` sampled opponent hands (card ids) for the side to move's opponent under the policy's `info`, `deal`, `hread`, and `hand` settings. Root seeds match `H0::choose`. `h0` only. |
| `Game.determinize(policy, seed) -> Game` | Hidden cards resampled from the side to move's perspective under the policy's `info` / `deal` / `hand` (single-world `determinize_block_hand`; `h0` only). Refuses `hread`. |
| `arena.forced_lethal(game, budget, det=False) -> dict` | Within-turn solver (`verdict`, `nodes`, optional `line` / `rng_dependent`). `det=True` is `forced_lethal_det`. |
| `arena.play_random(db, seed, deck_a, deck_b, first="coin") -> dict` | `{winner, turns, actions, first}`. Random-legal + `policy_rng`. |
| `arena.matchup(db, decks, games, seed, policy="random", threads=None, policy_a=None, policy_b=None, first="alternate", records=False, export=None, export_epsilon=0.0, encoding=1, game_offset=0, record_games=False) -> dict` | Every ordered pair including mirrors. `policy_a` / `policy_b` default to `policy` and accept any `parse_spec` string (a bad spec raises `ValueError` with the parser message). `first`: `"alternate"` (default) — game `g` of every pair is `First::A` when `g` is even and `First::B` when odd, so seats are mirrored at equal counts; `"coin"` — today's `First::Coin` (the game seed decides); `"a"` / `"b"`. Seeds are unchanged: `game_seed(seed, pair_index, game_index)` where `game_index` is the per-pair game index `g`; both seats share `policy_rng(game seed)` as the bench does. Optional `game_offset=K` (default `0`) plays indices `K..K+games−1` instead of `0..games−1` (same seed, first player, and `records[].g`); `export` with `K>0` is refused. `record_games` with `export=<dir>` is refused (export games use a separate play path). When `K>0`, the JSON includes `"game_offset": K`; `K=0` is byte-identical to before. Per pair `{games, a_wins, b_wins, draws, first_player_wins, a_games_as_first, a_wins_as_first, mean_turns, mean_actions, end}` where `draws = games − a_wins − b_wins` and `end` counts `{lethal, deckout, turn_cap, action_cap, no_legal, illegal}`. Top level: `seed, games, policy_a, policy_b, first, threads, matrix`. With `records=True`, a list `records` in job order of `{a, b, g, seed, first, winner, turns, actions, end, mull_a, mull_b}` (deck names, `"a"`/`"b"`/`None`, end reason as a string). `mull_a` / `mull_b` are each `{"hand": ["<id>", …], "swap": [bool, bool, bool, bool]}` or `null` (pre-mulligan hand in slot order and the confirm mask). With `record_games=True`, each record also has `chosen`, `paths` (path codes), `values` (`null` = NaN), and `final_hash` (16 hex digits) in the Python return dict; `matchup.py` strips those four keys from `--out`'s `records` and writes them only to the `--record-games` archive. The return dict includes `game_records` for drivers (not written to `--out` JSON by `matchup.py`). With `records=False` and `record_games=False` the output is byte-identical to before these fields were added. Same seed + same thread count → identical output including `records`; `threads=1` equals `threads=None`. `export=None` (default) is byte-identical to today — no extra files, no `"export"` key. `export=<dir>` writes training-sample shards (see Training samples (M5b)) and adds `"export": {dir, samples, games}`; `export_epsilon` is ε-greedy exploration on those games (inner policy still asked first). |
| `py/stats.py::wilson(k, n, z=1.96) -> (lo, hi)` | Wilson score interval for `k` successes in `n` trials, clipped to `[0, 1]`. `n == 0` → `(0.0, 1.0)`. |

`py/matchup.py` loads `oracle/decks/*.json` (plus `--deck-file` extras in the
client's `{id: count}` / `[ids]` shapes), prints the two existing tables, a
third table of A's decisive win rate with the Wilson 95 % interval, and a
summary block (overall rate, first-player rate, means, end-reason counts,
games/s, `os.cpu_count()`, per-deck row/column rates). `--policy-a` /
`--policy-b` default to `--policy`; `--first` defaults to `alternate`.
`--export <dir>` / `--export-epsilon <f>` (default 0) forward to `matchup`;
the summary prints `samples: N (k per game)` when exporting.
`--game-offset K` (default 0) forwards to `arena.matchup`; refused with
`--export` when `K>0`. `matchup.json` also stores `wilson95` per cell and `summary`.
`--record-games PATH` writes gzip JSON lines: header
`{v, policy_a, policy_b, seed, game_offset, games, first, engine, paths}` then one
game per line `{a, b, g, seed, first, winner, end, turns, actions, chosen, paths,
values, final_hash, mull_a, mull_b}` sorted by `(a, b, g)`. Does not change
`--out` JSON. `py/sweep.py` passes `--record-games <tag>/<stem>.games.jsonl.gz`
for every matchup by default; `--no-record-games` disables it (`RUN.json` records
`"record_games": true`). Publish does not copy `.games.jsonl.gz` files.

## H0 explain (`bot_action_explain`)

`Game.bot_action_explain(policy, seed)` returns the same `chosen` and `value`
as `bot_action_value` for `h0` specs. The sink is armed only for that call;
when not used, search behaviour and node accounting are unchanged.

For `h0`, the dict also carries:

| key | type | meaning |
|---|---|---|
| `path` | str | Which `H0::choose` branch decided: `single_legal`, `mulligan`, `one_ply`, `consensus_lethal`, `take_kill`, `take_kill_roll`, `search`, or `unscored` (search entered but no `(root, candidate)` pair scored, e.g. with `lcap=1`, the consensus-lethal check spent the entire node cap). |
| `k` | int | Determinized roots (`determinizations`; honoured under all `info` modes). |
| `node_cap` | int | Global node cap for the decision. |
| `alloc` | str | `fair`, `root`, or `world`. |
| `nodes` | int | Total `apply`s spent. |
| `nodes_lethal` | int | Nodes spent on the consensus-lethal check before search (0 on other paths). |
| `horizon_nodes` | int | Reserve applies spent on horizon finish-and-reply (not charged to `node_cap`). |
| `candidates` | list | One entry per root candidate, in candidate order. |
| `chosen_index` | int | Index in `legal` of the chosen action. |
| `tie_set` | list[int] | Every candidate whose aggregated value equals the maximum; the chosen index is the lowest. On `unscored`, every candidate. |
| `wbase` | int \| null | Turn base used when `wseed=turn` or `wbase` is set; absent when `wseed=off` and no `wbase`. |
| `wbase_reused` | bool | `true` when `wbase` came from the per-turn cache (`wseed=turn`). |
| `deal` | str | `indep` or `block` (`deal=` spec key). |
| `deal_seed` | int \| null | Shared shuffle seed when `deal=block`; absent when `deal=indep`. |
| `hread` | object \| null | When `hread` is on: `{eps_fa, eps_s, delta, m}`. Absent when off. |
| `hand` | str \| null | Weighted-hand model name when `hand=` is on. Absent when off. |
| `lost_rerank` | object \| null | When `lostrank>0` re-ranked a lost turn: `{aggregates, nodes, chosen_index}` (`aggregates` in candidate order; `chosen_index` is the legal index picked). Absent when the trigger did not fire. |
| `fuse_dropped` | int | Root fuse candidates dropped when `fuseguard=1` (`0` when off). |
| `mull` | object \| null | When `mull=leaf`: `{mode, samples, kept, margin, values, table_index, cards?}` — one mean leaf value per legal mulligan index, the built-in table index, and how many samples contributed. `cards` is present only with `mullcards=` when the player's list is in the table (scores per legal index); `values` stays the leaf means without those scores. Absent for other mulligan modes. |
| `endpts` | object \| null | When `endpts=` is on: `{phase, base, list}` — the phase of the decision, `points` of the decision position (the search subtracts this from every finished line), and the bot's list name (`other` if the fingerprint is missing). Omitted when the key is off. |
| `plans` | object \| null | When `plans>0` on a search-path decision: `{followed, candidates, chosen, look_changed, merged, rounds}`. `followed` is true when the live plan was replayed without a search. `candidates` are the compared plans (after merging plans that end in the same position in look worlds 0–3). `look_changed` is whether the look picked a different first action than the search. `merged` is how many candidates were dropped as equivalent (omitted when 0). Absent when `plans=0`. New rounds fields on each candidate (`round_mean`, `round_count`, `score`) and `rounds` itself are omitted when the rounds stage did not run. |

`plans.candidates[]` extra keys when `rounds>0` valued that plan: `round_mean` (continuation mean), `round_count` (worlds scored), `score` (blended look/continuation score). `plans.rounds`: `{share, look_changed, continuations, searches}` — blend `c`, whether this stage changed the look's choice, and the number of continuations and quick searches.

Each candidate entry:

| key | type | meaning |
|---|---|---|
| `legal_index` | int | Index in `legal`. |
| `action` | NeutralAction | That candidate. |
| `worlds` | list | One entry per determinized root `r` (exactly `k` worlds per candidate). |
| `root_agg` | float | Aggregated value over scored worlds. |
| `worst` | float | Worst clamped sample. |
| `n` | int | Worlds that scored this candidate. |

Each world entry:

| key | type | meaning |
|---|---|---|
| `r` | int | Determinized root index (`0 .. k-1`). |
| `raw` | float | `search_own` return before `finite`. |
| `clamped` | float | After `finite`. |
| `node_cap` | int | Cap for this `(root, candidate)` pair. |
| `nodes` | int | Nodes spent on this pair. |
| `hit_cap` | bool | Pair reached its cap. |
| `skipped` | bool | Pair never searched (global cap already spent, or `try_apply` failed at the root). |
| `pv` | list[NeutralAction] | Principal variation (first 12 actions of the line that produced the value). |
| `pv_len` | int | Full PV length in actions (may exceed `len(pv)`). |
| `end` | str \| null | `depth`, `cap`, `depth_reply`, `cap_reply`, `terminal`, `opp_reply`, `opp_open` (opening-search opponent reply on the greedy path), `opp_next` (reply leaf capped after bot turn + opponent next-turn lethal glance, `onext>0`), `own_next` (the bot's greedy next turn won, `onextwin` / `onextleaf`), `next_leaf` (scored after the bot's greedy next turn, `onextleaf`), `opp_lethal`, `opp_solver` (bounded [`forced_lethal`] kill on the greedy opponent path), `opp_search` (opponent beam search leaf), `tt` (transposition-table hit — no line behind it), or `static` (mix `value[p] == 0`: scored from static + points, no modelled reply). |
| `horizon_nodes` | int | Reserve applies on this pair (see decision `horizon_nodes`). |
| `leaf` | object \| null | `{value, phase, turn, active}` at the line end. **Invariant:** for scored worlds, `leaf.value == raw` (within float tolerance); it is the value the search returned, not a replay of `pv`. |
| `points` | float \| null | When `endpts=` is on and this world went through `opponent_reply`: `points(line end) − base`. Omitted when the key is off, on unfinished lines, and on terminal / transposition-table leaves. |

Replay check (tests): for worlds whose `end` is `depth`, `cap`, or `opp_reply` with `pv_len ≤ 12` and `tt` off, replaying `pv` from that world's determinized root under `value=v0` evaluates to `raw`.

Non-`h0` policies return only `{"chosen": NeutralAction, "path": "opaque"}`.

## Training samples (M5b)

`Recorder` wraps any `Box<dyn Policy>` and implements `Policy`. On each
`choose` for its seat it encodes the state (`Observation::LEN` = 545,
`IDS_LEN` = 220), records `value_v0` (the hand-written leaf), then asks
the inner policy. With probability `epsilon` it replaces that choice by a
uniform legal index **after** the inner call, so `epsilon = 0` consumes no
extra rng and is byte-identical. After the game the caller labels the
buffer: `+1` if that seat won, `−1` if it lost, `0` on a draw.
`Recorder::take` hands the buffer over. No file IO in the engine (wasm32
builds the module; it just is not used).

`arena.matchup(..., export=<dir>)` wraps both seats, labels both buffers
from the outcome, and appends samples under a mutex as rayon workers
finish. **Sample order is not deterministic across runs — the content
is.** Every sample carries `game_index = pair_index * games + g`
(`pair_index = i * n + j`, the same index `game_seed` uses) and a
per-seat `decision_index`. The multiset of samples for a given seed is
identical run to run. Files in `<export>/` are raw little-endian arrays
with no headers (`numpy.fromfile`; `py/samples.py::load` reshapes them):

| file | dtype | shape |
|---|---|---|
| `features.f32le` | f32 | N × 545 |
| `ids.u32le` | u32 | N × 220 |
| `labels.f32le` | f32 | N (`+1` / `−1` / `0`, acting player's outcome) |
| `aux.f32le` | f32 | N × 11 |
| `meta.json` | — | `{samples, feature_len, ids_len, aux_columns, layout, policy_a, policy_b, first, seed, games, epsilon, decks, engine_version}` |

`aux` columns, in order: `game_index`, `decision_index`, `side` (0 = A,
1 = B), `turn`, `phase` (0 mulligan, 1 main, 2 choice, 3 end, 4
terminal), `v0`, `legal_len`, `chosen`, `random` (0/1), `first_is_me`
(0/1), `search_v` (the inner policy's `last_value` at that decision, or
`NaN` when it did not search — mulligan, forced/`legal_len == 1`,
single-candidate, or a policy with no search). Indices 0–9 are
unchanged; `search_v` is the 11th (last) column. The ε-random
replacement does not change `search_v` (it is the value of the
position, not of the random action). `meta.layout` is
`Observation::LAYOUT` as `{name, offset, width}`.
`py/samples.py::load(dir)` returns numpy arrays `features (N, 545)
float32`, `ids (N, 220) uint32`, `labels (N,)`,
`aux (N, len(aux_columns))`, plus `meta` and `aux_columns`. Existing
10-column data sets (no `search_v`) still load. Numpy is a test/tool
dependency, not of the extension.

## Learned value (M5b-lite)

The default H0 leaf is the built-in `h0-linear-v4` model
(`engine/models/h0-linear-v4.json`, encoding 3, 961 features, 245-id
vocab, 13 zones), `include_str!`-embedded and parsed once through `OnceLock`
(`builtin_net()` / `BUILTIN_NET_NAME`). Provenance and the immutability
rule live in `engine/models/README.md`: model files are measured
artifacts — a retrained model is a new file with a new name and becomes
the default only after it passes the owner's yardstick bar.
The sweep-43 yardstick (`h0:net=<this file>` vs `h0` = v3, all 16 meta
decks; results `193f48a`, engine `3742a1b`): main 784 / 1 536 = 0.5104,
reverse 496 / 1 024 = 0.4844, pooled 1 280 / 2 560 = 0.5000
[0.4806, 0.5194] = +0.0 Elo [−13.5, +13.5] — promoted under the
"not worse" bar (pooled ≥ 0.49), not the `better` rule v2 and v3 passed;
throughput 1.03×. The search, the determinization, and the opponent model
stay exactly as they are.
`value=v0` is the hand-written leaf the bot used before learned defaults
and is byte-identical to that arithmetic. `h0:value=net` (no path) keeps
the built-in — it is the same as `"h0"`. `net=<name|path>` overrides the
built-in (`h0:net=<name|path>` alone means `h0:value=net,net=<name|path>`); use
`net=engine/models/h0-linear-v3.json` for the previous default leaf;
`net=engine/models/h0-linear-v2.json` for the v2 leaf;
`net=engine/models/h0-linear-v1.json` for the v1 leaf.
`net=` with `value=v0` or `value=v1` is a parse error naming both keys
(`net= requires value=net`). A missing file is a parse error naming the
path. The path may not contain commas. `spec()` prints nothing for the
built-in net and `value=net,net=<name|path>` when a path or name is set;
`h0_fields_eq` compares the path. `names()` is unchanged. The linear
leaf costs ~6 µs against v0's 0.15 µs (−14 % throughput on v1). The model
adds ~59 KB to the engine and to the wasm binary; `net=h0-value-v106` is the
embedded residual leaf the served specs use since brief ZE, `net=h0-value-v97` brief ZD's, `net=h0-value-v92` brief ZC's, `net=h0-value-v89` brief YY's, `net=h0-value-v87` brief YU's, `net=h0-value-v83` brief YS's, `net=h0-value-v77` brief YR's, `net=h0-value-v75` brief YQ's, `net=h0-value-v73` brief YP's, `net=h0-value-v69` brief YJ's, `net=h0-value-v66` brief YF's, `net=h0-value-v65` brief YE's, `net=h0-value-v64` brief YC's (≈ +1.4 MB each);
`ValueNet::load` is still the only `std::fs` user and is never called from wasm.

### Optional race block (linear only)

A linear model may carry an optional top-level `"race"` object:

```json
"race": {"version": 1, "names": [12 names], "mean": [12], "std": [12], "w": [12]}
```

Valid only with `"arch": "linear"`. The twelve inputs are pure functions of
the observation's HP scalars and follower attack on each board (see
`encode::race_features` / `py/race.py`). Names, in order: `lo5_me`, `lo10_me`,
`threat_me`, `near_me`, `margin_me`, `inter_me`, `lo5_opp`, `lo10_opp`,
`threat_opp`, `near_opp`, `margin_opp`, `inter_opp`. Forward adds
`Σ_j w[j] · (r[j] − mean[j]) / std[j]` to the linear pre-activation; with
`value_clipped` and `clip > 0`, each standardised race input is clamped to
`[−clip, clip]` like the dense features. Models without a race block are
unchanged. `py/train_value.py --race` fits the block (linear only; not with
`--optimizer lbfgs`).

### Stacked encoding-3 fit (`--stack-on`)

`py/train_value.py --stack-on BASE.json` fits only the eight new encoding-3
zones (rows `5..12`) on top of a frozen encoding-2 linear base (`h0-linear-v3`
or any v2 file with the standard five zones). Requirements: `--model linear`,
encoding-3 export shards, and a non-empty holdout. Refused with named errors:
non-v2 `BASE`, `--race`, `--optimizer lbfgs`, `--l2` (use `--l2-grid`), and an
empty holdout. The base pre-activation (dense features `0..566`, the five
standard zones, and any race block) is computed exactly as at inference, without
inverting `atanh`. New dense weights stay zero; index-0 weights in rows
`5..12` stay zero. When all new weights are zero the output model matches
`BASE` bit-for-bit on every state.

Deck controls (default on when shards carry `decks` and `games` in
`meta.json`): one-hot own deck, one-hot opponent deck, and first-player terms
fitted jointly but omitted from the output model. Use `--no-deck-controls` when
shard metadata is missing (or to test without them). L2 penalties are chosen by
coordinate search on `--l2-grid` (default `1e-6` … `1`) over crests, amulets,
entered, and cemetery groups; ties within `1e-9` keep the larger penalty. The
optimizer is deterministic full-batch L-BFGS in numpy. The report lists
holdout MSE after each penalty-group step, then a **final (training rows)**
line from a refit on training rows only (holdout never seen), then an all-rows
refit for the written leaf (that leaf's holdout score is in-sample). The four
penalty choices and the fifteen largest-magnitude weights per new zone are
stored with their **signed** values.

## Learned mulligan (keep tables)

The default `h0` uses the built-in `mulligan-v3` table
(`engine/models/mulligan-v3.json`, embedded like `h0-linear-v4`). `mull=builtin`
requests it explicitly; `mull=rule` restores cost ≥ 4 send back.
`mull=random` explores uniformly. `mull=leaf` (default off; not served in
`py/serve.py` or the UI bot levels) scores every legal mulligan mask on the
bot's own mulligan: for each of `mulls` samples (default 32) it
determinizes the decision state from the bot's side with the spec's `info`
(`determinize_block`, independent deals), applies the mask on that sample, and
if the bot mulligans first applies the opponent's keep-all mask; if the side to
move is then the opponent, it ends that turn (at most eight actions) until the
bot's first turn with the bot to move — the position the value leaf was trained
on. Each mask's value is the leaf from the bot's side (`Evaluator::value`, same
vocabulary as search). The mask with the highest sample mean wins (ties: lowest
legal index); if `mullm>0` and the best mean beats the built-in table by less
than `mullm`, the table mask is kept; if every sample drops, the table mask is
used. `mull=leaf` loads the built-in keep table for that fallback and for
`mullm`; it requires a value leaf (`net=` or the default `h0-linear-v4`).
`mullcards=<name|path>` (default off; only with `mull=leaf`) adds a fitted
per-card score in leaf points to each mask's mean, then chooses as today
(same ties, same `mullm`). Built-in name `h0-mullcards-v1` is embedded like
the keep table; a missing own-list fingerprint is plain `mull=leaf`; an
unknown opposing list uses that entry's `opponent["other"]` vector. The
leaf means and the random stream are unchanged. A
sweep on the owner's box decides whether to serve it. `mull=<path>` loads a JSON keep table at
parse time (same path rules as `net=`); `engine/models/mulligan-v1.json` and
`engine/models/mulligan-v2.json` replay earlier defaults exactly. At the bot's
own mulligan the engine computes a
**deck fingerprint** — the multiset of card ids in hand plus deck, written as
sorted `<id>x<count>` pairs joined with `,` — and looks up the deck. Seat is
`first` when `state.first == me`, else `second`. Table entries are `true` =
keep, `false` = send back; a missing card falls back to the rule for that card.
A missing deck uses the rule for the whole hand. `SearchStats` adds
`mull_table` and `mull_fallback`; `arena-bench --stats` prints them per
decision. `py/mulligan.py data` collects matchup chunks with mulligan records;
`py/mulligan.py fit` writes `table.json`, `fit.json`, `FIT.md`, and
`observations.csv.gz` per run; `py/mulligan.py shrink` pools one or more runs
into a shrinkage keep table (empirical Bayes by rule group). `shrink
--fresh-only DECK …` counts only the newest tag's observations for those decks
(older-tag rows for those decks are still included in the observation totals but
left out of the fit). To ship a new
built-in table: `data` and `fit` for each run → `shrink` over the runs → copy
the result to `engine/models/mulligan-v<N>.json` → a sweep → wire it in
`engine/src/policy/h0.rs` (same `include_str!` / `OnceLock` pattern as the
value net).

Keep table schema (version 1; extra keys are ignored):

```json
{
  "version": 1,
  "decks": {
    "<fingerprint>": {
      "name": "meta-rune-test-subject",
      "first":  {"10934110": true,  "10031210": false},
      "second": {"10934110": true,  "10031210": false}
    }
  },
  "meta": {"pool": "meta", "policy": "h0:mull=random", "games": 0, "fit": {}, "created": "…"}
}
```

`ValueNet::load(path)` parses `net.json` (`serde_json`; no ONNX runtime).
`ValueNet::value(&obs)` standardizes the 545 features with the stored
mean/std (std floored at `1e-3` at train time), adds per-zone card
terms, applies `tanh`, and returns **`scale × tanh(…)`**. Default
`scale = 60` puts a sure win at +60, below the terminal stand-in `wv`
(80), so `one_ply`'s `+3.0` face-attack bonus stays proportionate on the
v0 scale. Do not change `wv` or the bonus.

Model file (one JSON object, f32 values as JSON numbers):

```text
{
  "arch": "linear" | "mlp" | "residual",
  "encoding": 1 | 2 | 3,      // optional; default 1
  "feature_len": 545 | 567 | 961,
  "feat_mean": [feature_len], "feat_std": [feature_len],
  "vocab": [ids ascending, index 0 = 0],
  "zones": [{"name", "id_offset", "count", "hist_offset" | null, "stride"?} × 5 or × 13+],
  "scale": 60.0,
  "linear": {"w": [feature_len], "zone_w": [5 or n_zones][vocab], "b": f}
    | "mlp": {"emb": [vocab][emb], "w1": [hidden][545 + 5·emb],
              "b1": [hidden], "w2": [hidden], "b2": f},
  "trained_on": {"dirs", "rows", "games", "holdout": {…metrics}}
}
```

Unknown ids at inference map to index 0. Opponent-hand slots are always
0 and are ignored.

Zones (220 id slots, 5 groups):

| name | id slots | count weight |
|---|---|---|
| `own_hand` | `0..9` | 1 per slot |
| `own_deck` | `9..105` | `own_deck_hist` at feature offset 353 |
| `opp_board` | `IDS_OPP_BOARD..+5` | 1 per slot |
| `own_board` | `IDS_OWN_BOARD..+5` | 1 per slot |
| `opp_pool` | `IDS_OPP_POOL..+96` | `opp_known_pool_hist` at offset 449 |

`linear`: `tanh(w·x + Σ_zone Σ_slot count·W_zone[id] + b)` — one scalar
weight table per zone. `mlp`: per-zone weighted sums of a shared `emb`
(vocab × `emb`) concatenated with the 545 standardized features
(`545 + 5·emb`) → `hidden` ReLU → 1 → `tanh`.

`residual` (encoding 3 only; no `race` block): same top-level fields as a
linear encoding-3 model (`linear` with `w`, `zone_w`, `b`) plus an `mlp`
block. Per zone `z`, `e_z = Σ_slot count(slot)·emb[z][id(slot)]` (histogram
slots with count 0 contribute nothing; absent ids use vocab index 0). With
`x` the standardized features (optionally clamped to `[−clip, clip]` when
`clip > 0`, as for `value_clipped`):

`lin = b + Σ_i w_i x_i + zone_linear`; `h = ReLU(b1 + W1·[x ‖ e_0 ‖ … ‖ e_{Z−1}])`;
`pre = lin + b2 + w2·h`; value `scale × tanh(pre)`. The `mlp` object has
`emb`: `[zones][vocab][emb_dim]`, `w1`: `[hidden][feature_len + zones·emb_dim]`,
`b1`, `w2`, `b2`. Inference uses a sparse first layer when `clip` is 0 or 5.

The `Evaluator` computes `vocab(root)` **once per `choose`** from the
root state and reuses it for every leaf `encode_with_vocab`. A token
that first appears inside the search tree is simply not in the
histogram (its column stays empty). Training data uses the per-state
vocabulary, which is the same thing whenever no new token appeared.

The learned leaf is trained on one label per position — by default the
final outcome of the game, ±1. That label is the same for every
position of a game, so on a long game the early positions carry almost
no information, and it says nothing about *how good* a position is,
only who eventually won. A net that is good pointwise on outcome can
still rank siblings poorly inside the search. The standard remedy is
**search-improved targets**: at every decision H0 already computes a
value for the position (the K-root average of the chosen action's
search value, on the leaf's own scale), and that number is a far less
noisy teacher than the outcome.

`py/train_value.py --data <dir> [<dir> …] --model linear|mlp --out <net.json>`
loads every directory with `py/samples.py` into a single in-memory
layout (single-shard exports are mmap'd; multi-shard reads go straight
into preallocated arrays), then splits **by game** (`holdout` fraction
of distinct `game_index` values, offset per directory so games never
collide). Peak RAM is about **1.5× the export size on disk** (training
rows are gathered per batch; holdout rows stay raw for `predict`); on a
32 GB machine that is on the order of **10 M rows** at encoding 2
(≈ 3.2 kB/row). Flags: `--holdout` (default 0.1), `--epochs` (30),
`--seed`, `--hidden` (128), `--emb` (16), `--l2` (1e-4),
`--max-samples`, `--std-floor F` (default `1e-3`, floor under each
`feat_std`; stored in the model and report), `--optimizer adam|lbfgs`
(default `adam`; `lbfgs` is
**linear only** — full-batch L-BFGS with strong-Wolfe line search,
deterministic when `--holdout 0`, ignores `--epochs`; stop with
`--lbfgs-iters`, default 500, or gradient tolerance). Each L-BFGS
**function evaluation** is a full pass over the training rows (≈ one
Adam epoch), so use it for small data or exact reproduction, not as the
default leaf trainer), `--target
outcome|search|mix` (default `outcome` — trains exactly as before),
`--mix-weight w` (default 0.5; only meaningful with `mix`),
`--search-scale S` (default 60.0, the built-in net's `scale`), `--eval
MODEL [MODEL …]`. Per row
`s = clip(search_v / S, −1, 1)`; the training target is `outcome` →
`label`; `search` → `s`; `mix` → `(1 − w)·label + w·s`. Rows whose
`search_v` is `NaN`, and every row of a data set that has no
`search_v` column at all, use `label` regardless of `--target` (the
summary prints how many rows had a search value). Loss is MSE against
that target; Adam with `--l2` weight decay; early stopping on holdout
MSE (patience 3). Holdout metrics (`sign_acc`, `auc`, `mse`, by turn
band, the `v0` baseline) stay against the **outcome** label. The
report adds `optimizer` (`adam` or `lbfgs`), and for Adam `epochs_run` /
`best_epoch` (the epoch whose weights were kept; with `--holdout 0`,
`epochs_run == --epochs`). L-BFGS runs add `iterations`,
`function_evals`, `final_loss`, `grad_max`, and `stopped` (`tolerance`
or `iterations`). The report adds a `search_v` block alongside `v0`
(the search value's own sign accuracy / AUC against the outcome on the
held-out rows; skipped with a note when the column is absent) and,
when `--eval` is given, an `eval` map of each model JSON's
`metric_block` on those same rows (printed as `--- eval <basename>
---` after `v0`; unknown ids map to index 0 as in the engine).
`target`, `mix_weight`, `search_scale`, `std_floor`, and the search-row
count are written into the report and into `trained_on`. The model file
format does not change.

## One-command iteration (`py/iterate.py`)

```
python py/iterate.py --tag net3 --seed 401 [options]
```

A driver only: it calls `py/matchup.py` and `py/train_value.py` as
subprocesses (the venv interpreter, absolute paths, no `shell=True`) and
changes no engine or training behaviour. Everything lands under
`<root>/<tag>/` (`--root` defaults to `<repo>/results`). Stages run in
order and are resumable — a stage whose outputs already exist is skipped
with a `skip: <what>` line (`--force` reruns everything; `--only
data|train|yard|summary|publish` runs one stage; `--skip-data` and the
other `--skip-*` flags are the obvious negatives). Every subprocess argv
is printed before it runs; stdout/stderr is teed to
`<tag>/<name>.txt`. A non-zero exit stops the run naming the stage and
the log file. `<tag>/RUN.json` records the command line, start/end times
per stage, `git rev-parse HEAD`, `sys.version`, and `os.cpu_count()`.

| stage | what | files |
|---|---|---|
| **data** | `matchup.py --policy <bot>` (default `h0`) `--games G` (default 24) `--seed S --export <tag>/data-e0` and `--seed S+1 --export-epsilon <ε>` (default 0.1) `--export <tag>/data-e10`. `--decks` passed through when given. | `data-e0.txt` / `data-e10.txt`, the export directories, `data-e0.json` / `data-e10.json` |
| **train** | For each `--models` entry (default `linear mlp`): `train_value.py --data <tag>/data-e0 <tag>/data-e10 <extra --data dirs>` (new directories first so `--max-samples` keeps them) `--out <tag>/m.json --target` (default `outcome`) `--mix-weight` / `--search-scale` / `--eval` (default `engine/models/h0-linear-v3.json` when that file exists; skipped with a clear line when the eval model's encoding does not match the export shards) and `--epochs` / `--max-samples` when given. If `torch` is not importable and `mlp` is requested, that model is skipped with a clear line; the run does not fail. | `train-m.txt`, `m.json`, `m.report.json` |
| **yard** | For each trained model `C = h0:value=net,net=<absolute path of <tag>/m.json>` (the path may not contain a comma — the spec parser splits on commas) against `--baseline` (default `h0`): main (`--policy-a C --policy-b B --games` `--yard-games`, default 16), reverse seating (`--policy-a B --policy-b C --games` `--reverse-games`, default 8), sanity (`C` vs `random`, `--sanity-games` default 100, `--decks basic-forest`), throughput (`--policy C --games` `--tp-games` default 1), and a craft mirror per `--mirrors` deck (default `royal-nattui`, `--mirror-games` default 200). Once: `--policy B --games <tp-games>` → `tp-h0`. `--threads` passes through everywhere. `--yard-seed` (default 1) is independent of the data `--seed` so evaluation games are not the same shuffles the net trained on. | `main-m.txt/json`, `reverse-m.*`, `sanity-m.*`, `tp-m.*`, `mirror-<deck>-m.*`, `tp-h0.*` |
| **summary** | Written from the JSON files (never by parsing the text). | `SUMMARY.md` |
| **publish** | Off unless `--publish`. | copy into the results worktree (below) |

`--smoke` sets the whole run to a few minutes on 4 cpus for testing:
`--decks basic-forest basic-rune --games 1 --yard-games 1
--reverse-games 1 --sanity-games 4 --mirror-games 2 --tp-games 1
--epochs 2 --models linear`. Explicit flags still override. Everything
else is identical, including publish.

`SUMMARY.md` has a header (tag, seeds, bot, baseline, engine SHA, total
wall time and per-stage times); a **data** table (games, samples,
samples per game, first-player rate, throughput per run); a **holdout**
table per model (net / v0 / search_v / each eval baseline: sign acc,
AUC, MSE overall and by turn band — from `m.report.json`); a
**yardstick** table per model (main rate with the Wilson 95 % interval,
reverse seat as the candidate's rate `1 −` A's rate with the interval
flipped, sanity rate, throughput g/s vs `tp-h0`, each mirror's rate +
interval); and a **verdict** per model by the standing rule: `better` if
the main interval's low end > 0.50 **and** the reverse interval
(candidate's) low end > 0.50; `worse` if the main interval's high end <
0.50; `coin flip` if both intervals contain 0.50; otherwise
`unclear (…)` naming which side disagrees. It ends with the one line
the owner reads first: `verdict: <model> <better|worse|coin flip|unclear>
— main 0.5xx [lo, hi], reverse 0.5xx [lo, hi]` per model.

`--publish` (default off; `--publish-remote` default `origin`,
`--publish-branch` default `results`, `--publish-dir` default
`<repo>/../arena-results-wt`) copies `<tag>/*.txt`, `<tag>/*.json` and
`SUMMARY.md` — never the `data-*` directories — into
`<publish-dir>/<tag>/`. That directory is a `git worktree` of the
orphan branch `results`: if the branch exists on the remote,
`git worktree add <dir> <branch>` (or `git -C <dir> pull --ff-only`
when the worktree already exists); if not, `git worktree add --detach
<dir>`, `git -C <dir> checkout --orphan <branch>`, `git -C <dir> rm -rf
-q .`, an empty first commit, `git -C <dir> push -u <remote> <branch>`.
Then `git -C <dir> add -A`, `git -C <dir> commit -m "<tag> results
<YYYY-MM-DD>"`, `git -C <dir> push`. The main working tree is never
touched. A publish with nothing new to commit is not an error. Do not
push to `origin/results` from a test environment — tests use a
temporary bare remote only.

The script never writes under `engine/models/` — shipping a model stays
a reviewed PR (`engine/models/README.md`).

## Sweeps (`py/sweep.py`)

```
python py/sweep.py --tag sweep1 --candidates "h0:nodes=4000" "h0:depth=4,beam=8" "h0:k=8" --baseline h0 --publish
```

A measurement driver only: it calls `py/matchup.py` as a subprocess (the
venv interpreter, absolute paths, no `shell=True`) and runs no training.
Everything lands under `<root>/<tag>/` (`--root` defaults to
`<repo>/results`). Candidates are numbered in the order given;
**files are named by index, never by spec** (specs contain `:`, `=`, `,`
and paths): `<tag>/candidates.json` is
`[{"index": 1, "spec": "h0:nodes=4000"}, …]`, then `c01-screen.json/.txt`,
`c01-final.json`, `c01-reverse.json`, `tp-c01.json`, plus one
`tp-baseline.json`. Every spec is validated up front by a 0-game
`arena.matchup` call, which exercises `AnyPolicy::parse_spec` (the same
parser `by_name` uses); a bad token such as `h0:depht=2` stops the run
before any matchup file is written.

| stage | what | files |
|---|---|---|
| **screen** | For each candidate `C` vs `--baseline` `B` (default `h0`): `--policy-a C --policy-b B --games` `--screen-games` (default 4 = 1 024 games over the 16 decks), `--seed` (default 1). Once: `--policy B --games` `--tp-games` (default 1) → `tp-baseline`. Per candidate: `--policy C --games <tp-games>` → `tp-cNN`. `--decks` / `--threads` pass through. | `cNN-screen.*`, `tp-cNN.*`, `tp-baseline.*` |
| **finalists** | Rank by screen rate; keep the top `--finalists` (default 2) among those whose screen interval's **high** end is **above** 0.50 (already lost at ±3 % → no final; high end exactly 0.50 is not above). The choice and the reason for every candidate (`finalist`, `skipped: interval high 0.48 < 0.50`, `not in top 2`) go into `RUN.json` and the summary. | `RUN.json` |
| **final** | For each finalist: main `--games` `--final-games` (default 16 = 4 096) and reverse `--policy-a B --policy-b C --games` `--final-reverse` (default 8 = 2 048). Optional `--mirrors <deck …>` at `--mirror-games` (default none). Since this change, every final matchup passes `--game-offset` = `--screen-games` so games start after the screen's; main and reverse still share deals (roles swapped). `RUN.json` records `final_game_offset`; older runs without it resume at offset 0. With `--early-stop`, chunk `j` uses offset `S + j × chunk`; see below. | `cNN-final.*`, `cNN-reverse.*`, `cNN-mirror-<deck>.*`, optional `*.part<N>.*` |
| **summary** | Written from the JSON files (never by parsing the text). | `SUMMARY.md` |
| **publish** | Off unless `--publish`. Same flags and worktree / orphan-branch mechanics as `iterate.py` (`--publish-remote`, `--publish-branch`, `--publish-dir`). Copies `<tag>/*.txt`, `*.json`, `SUMMARY.md`; never touches the main working tree; nothing new to commit is not an error. | copy into the results worktree |

Stages are resumable per file exactly like `iterate.py`: a matchup whose
`.json` already exists is skipped (`--force` reruns; `--only
screen|final|summary|publish` runs one stage). Every subprocess argv is
printed and teed to `<tag>/<name>.txt`. `<tag>/RUN.json` records the
command line, engine SHA, per-stage times, and the finalist decisions.

`--smoke` sets `--decks basic-forest basic-rune --screen-games 1
--final-games 1 --final-reverse 1 --tp-games 1 --finalists 1` and, unless
`--baseline` is given, the `h0-fast` spec
`h0:depth=2,beam=2,k=1,nodes=80,value=v0,tt=0`. Explicit flags still
override.

`SUMMARY.md` has a header (tag, baseline, seed, engine SHA, wall time
per stage); a **screen** table sorted by rate (index, spec, rate +
Wilson interval, games, throughput g/s vs baseline, finalist decision);
a **final** table (index, spec, main rate + interval, reverse as the
candidate's rate with the interval flipped, mirrors), preceded by the per-pair
game range (`final games per pair: S … S+F−1, after the screen's`); a `verdict:` line
per finalist by the standing rule (`better` if both low ends > 0.50;
`worse` if the main high end < 0.50; `coin flip` if both intervals
contain 0.50; else `unclear (…)`); and a last line
`best: <spec> (<verdict>)` naming the finalist with the highest main
rate, or `best: none` when there is no finalist.

`py/runlib.py` is the shared home of the helpers both drivers import
(`verdict`, `format_verdict_line`, `reverse_candidate`, the tee runner,
the matchup caller, Wilson/rate formatting, publish / worktree, and the
`--early-stop` probability / merge helpers).

### Early stopping (`--early-stop`)

Opt-in. Without it, `sweep.py` is byte-identical to before. Flags (all
require `--early-stop` except as noted):

| flag | default | meaning |
|---|---|---|
| `--early-stop` | off | chunked finals with predictive stopping |
| `--stop-chunk C` | 2 | games per pair per chunk (even; must divide both final arms) |
| `--stop-thresholds T…` | `0.51` | pooled thresholds the runbook gates on |
| `--stop-gamma γ` | 0.02 | stop when one decision class reaches probability ≥ 1−γ |
| `--stop-min-games N` | 1 024 | no stop before N decisive final games this run |
| `--stop-futility γ` | off | after the class rule, stop when P(serving class) &lt; γ (serving = better at the highest pooled threshold) |
| `--stop-combine TAG` | none | confirm run: decide on counts combined with `<root>/TAG` |

After each chunk, exact class probabilities (Beta-binomial arms, stdlib
`math.lgamma` only) decide whether to continue. When `--stop-futility` is set,
the same min-games and reverse-arm guards apply; if no class has reached
probability ≥ 1−γ, the run stops once P(serving class) falls below that cutoff
(missing serving mass counts as zero). Chunk files
`<stem>-final.part<j>.json` merge into the arm JSON unchanged for readers.
`RUN.json` records `"early_stop"` (flags, per-finalist looks, stop/no-stop);
`SUMMARY.md` adds one `early stop:` line per finalist. With
`--stop-combine`, a `## combined with <TAG>` table sums counts from both runs.
`--mirrors` is refused with `--early-stop`.

## Blunder review (`py/review.py`)

```
python py/review.py --games results/games --tag review1
```

Replays captured vs-bot games (`py/serve.py --games-dir`) against a
deep reference and ranks the analysed seat's mistakes. A **blunder**
here is a decision, at a non-mulligan position with more than one
legal action, whose reference value is worse than the reference's own
choice:

```
cost = max(0, v_best − v_played)
```

`v_best` is `Game.bot_action_value(ref, seed_for(game_id, ply))["value"]`
— the K-root search value of the reference's chosen action, from the
acting player's perspective. `v_played` is that same reference's value
after the recorded action (terminal → `±wv`, default 80; otherwise the
reference value on the resulting position, negated when the acting
player changed so the number stays in the analysed player's frame).
Search noise can make `v_best − v_played` slightly negative; those
are clamped to 0 and counted (a large count means the reference is too
shallow to be a reference).

The default `--ref` is `h0:nodes=200000,k=16`. `k=16` is four times
H0's usual determinizations: hidden information is where a shallow
read goes wrong. `--side bot|human|both` (default `bot` = seat B
unless the log sets `humanSide`). `--threads` parallelises across
decisions (each rebuilds from the log). Seeds are
`seed_for(game_id, ply[, extra])` so a rerun is byte-identical.
`--only`, `--force`, `--cards`, `--top` (default 25), `--out`
(default `results/<tag>`).

Outputs under `results/<tag>/` (resumable per game; skip unless
`--force`):

| file | what |
|---|---|
| `<game_id>.json` | full decision list (`ply, turn, phase, acting, played, reference, v_played, v_best, cost, bot_value, position`) |
| `REVIEW.md` | per-game header + value trace (reference value at the start of each analysed turn), then the top-N blunders, then aggregates by turn band (1–3 / 4–6 / 7–9 / 10+), action kind (play / attack / evolve / end-turn / ability), and side, plus the clamped-negative count and the reference's mean decision time |
| `RUN.json` | `runlib` record (argv, engine SHA, stage times) |

Card names in `REVIEW.md` come from the card JSON `name` field under
`cards/` (plus `full()` instance names); ids when a name is missing.

`--publish` pushes the tag directory to the orphan `results` branch
with the same worktree / `--publish-remote` / `--publish-branch` /
`--publish-dir` mechanics as `sweep.py`. `REVIEW.md` is copied in
addition to the `.json` / `.txt` files `copy_tag_artifacts` already
takes. The main working tree is never touched.

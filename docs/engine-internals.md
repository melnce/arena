# Engine internals (M1)

How `arena-engine` is wired. The public contract is `docs/engine-api.md` and `docs/trace-format.md`.

## Crate

`engine/` is the `arena-engine` lib plus three bins:

- `arena-trace` — seeded random-legal self-play → JSONL
- `arena-replay` — ScriptedRng replay + snapshot/legal diff
- `arena-bench` — one JSON line of games/second

`#![forbid(unsafe_code)]`. No async, no wasm/js deps, no trait objects where an enum does.

## Card load

`CardDb::load(root)` walks `cards/**/*.json` except `cards/official/catalog.json`. The catalog is loaded as facts (keys that are 8-digit ids; `_meta` is ignored). Fixture cards live under `engine/tests/fixtures/cards/` and are merged with `load_extra_dir` — they are not authored under `cards/` (RD's partition).

A card whose data uses an M1-unsupported construct fails at `require_supported` with `Unsupported { card, construct }`. `legal_actions` never offers a play of such a card.

## Bonus PP toggle

`Action::BonusPp` is a toggle, matching the old engine (`canToggleSecondPlayerBonusPp`). The second player may activate the current-tier charge (early: their turns ≤ 5; late: from turn 6) and may cancel while the bonus orb is unspent (`pp_bonus > 0`), regardless of regular PP (regular orbs are spent first; the bonus orb last). Once the orb is spent, the toggle is locked for the rest of the turn and cancel is not offered. End of turn (after EOT effects, step 7) consumes the current-tier charge **only if the orb was spent** (`locked`); an activated, unspent orb is switched off and the charge stays (within its tier window — the early charge expires at the start of turn 6). Activate → cancel → activate in one turn is legal.

## Bindings

`as` / `{pick: bound, ref}` names live in `State.bindings` for one **resolution**. The map is cleared at the start of `apply`. Nested `seq` / `if` / `pay` frames share the live map, so an Evolve ability's `as: "g"` is visible to the Super-Evolve ability of the same card when both fire (rulebook: a super-evolve fires both lines unless the super line says `instead`). A reactive-queue drain between ops of the same list saves the map and restores it after the wave (`Aftermath::RestoreBindings`), so an enclosing `as` name survives enter-triggers that run before the next op (Netherworld Lieutenant: summon `as: s`, then buff the bound copy). Queued triggers themselves start from an empty map. A `ref` with no live binding is an empty set — never a runtime error. `CardDb::load` rejects a `ref` that no `as` on the same card could produce (`LoadError::UnboundRef`).

Enhance that does not `replacesBase` (Zeta & Bea) appends to the Fanfare list of the same resolution, so an `as` bound by the base Fanfare is visible to the tier. `replacesBase` (Splendor, L'Age d'Or, Ruthless Eld Sword) swaps the list; `choose pick: all optionsFrom: fanfare` then copies the Fanfare's `options` and runs them in printed order with no player choice.

`op:banish` binds field targets **before** the move so a later `copyOf {pick: bound}` still resolves the instance (it lives in that player's `banished` pile — Allure of the Mightiest / PR #14). Deck and hand targets are rebound as `TargetOpt::Card` **after** the banish so a later `{count: {pick: bound}}` or `{stat: {of: bound}}` sees the card id, not a stale hand/deck index.

## This card's cost

`Condition.costEq` is the played instance's current cost. Spells read the cemetery corpse written at play (`cost = paid`). Severed Ties "If this card's cost is 3" therefore sees a cost-set copy as 1 and does not chain. This is not Filter `costEq` (pool / event subject).

## Turn-boundary abilities

`ability_boundary` matches `StartOfTurn` only when `start` and `EndOfTurn` only when `!start`, and only when `a.zone()` matches the scan (field / hand / deck). `queue_turn_boundary` calls the same matcher for both boundaries with that flag, so an `endOfTurn { whose: opponent }` (Enhanced Puppet) does not fire at the opponent's start, and an `endOfTurn { whose: own }` (Puppet Theater, Dark Dimensions) does not fire at the owner's start. `enqueue_boundary` looks up abilities by index (no `Ability` clones) and also scans hand (and deck) so a `zone: hand` endOfTurn (Garodeth) fires; `when` conditions are evaluated at enqueue.

## When events

`Ability::When` is dispatched from game events (`raise_when`). Matching `When` abilities on both players' field cards **and crests** (plus hand/deck when `zone` says so) enqueue into the trigger queue: subject `filter` and `when` conditions at enqueue, `oncePerTurn` honoured, crests before board (active crest 3, active board 4, opponent crest 5, opponent board 6), entry order within a side. `ally_follower_enter` also reaches the entering follower's own `when`, unless the ability has `other: true` ("another", E53). Play reactions (`whenever you play`) and other cards' enter reactions wait until the whole Fanfare / spell has resolved, including across a Fanfare choice (E34, E45). The entrant's own `on:enter` comes before both (E38). `pick: entering` reads `State.event_subject`, re-resolved from the captured `event_inst_id` so a mid-resolution `compact_field` (Bahamut "Banish all other followers" then Camiscilla "evolve it") still finds the entering follower. `raise_when` restores the prior `event_subject` / `event_inst_id` after enqueue so a nested Earth Rite event (subject = leader) does not clobber an in-flight `pay` body's `pick: entering` (Emperor of Elements `10533110`). Play reactions after enter re-point `event_subject` at the played slot (Yuel).

`CardDb` builds a static `when` index at load: for each `(EventName, AbilityZone)`, the card ids (and crest ids) that print at least one `When` for that pair. `enqueue_when_on` does not clone zones; it walks field instances whose card id is in the index for `(event, Field)` or whose `granted_whens` count is non-zero (grants are dynamic and rare), crests in the crest index, and hand/deck only when the index has any entry for that `(event, zone)` — today's cards have no deck `When` for most events, so those scans cost nothing. Categories, entry order, `oncePerTurn` marks, and `filter`/`when` evaluation are unchanged.

`CardDb` also indexes start/end-of-turn abilities by `(AbilityZone, start)`. `enqueue_boundary` skips the hand and deck scans when `zone_has_boundary` is empty, so a deck without Sandalphon-style `zone: deck` `startOfTurn` costs nothing.

All 15 `EventName`s are raised where the engine produces them (enter, destroy, play, attack, evolve, draw, earth-rite spend, engage, leader restore, self-buff). None are a silent no-op.

`leader_restored` fires when a restore effect **resolves**, including a 0-heal while the leader is already at max defense. Official Cygames Q&A, Burnite, Anathema of Flame (`10144110`): _"Will Crest: Burnite's 'when your leader's defense is restored, deal 1 damage to it' ability activate if my leader's defense is restored by 0?"_ → _"Yes, it will."_ Same reading for Saint of Rehabilitation / Follower of the Tenets / Executor of the Vow (pinned by `saint_fox_per_restore_owner_turn_only`). `Condition.attackingFollower` is true from the attack declaration against a follower through Strike (Giada `10843110`) until AfterCombat; Verdilia crest evaluates it on `AllyFollowerAttacks`.

## `op:sequence`

Per-instance `CardInstance.sequence_index` (0-based, wraps after the last step). Official Q&A on Omerio: after the third ability the next destruction runs the first again. The cursor lives on the instance so it survives the trigger queue (City of Babelon / Omerio).

## `grantTraits.until`

`grantTraits.until` (`endOfTurn` / `endOfOpponentTurn`) is caster-relative: `endOfOpponentTurn` expires when the caster's opponent's turn ends, even if the grant sits on an enemy follower (Measured Attunement / Shaili). Grants are stored on `CardInstance.temp_traits` and `merge_remove`'d at that boundary. Stacked `"Can attack N times"` grants add `(N-1)` extra attacks (Verdilia + Armes official Q&A → 3).

`choose by: randomUnused` persists used option indices on the source instance or crest (`choose_used`). The remainder is not replenished — Slaus / crest:10574110 fire each option at most once; a later resolution with an empty remainder is a no-op (owner ruling 2026-08-13). `by: random` still rolls only within a single resolution.

`removeAbilities` without `on` ("remove all abilities") clears printed and granted abilities, keywords, damage caps and temporary grants; stat changes, traits and the evolved state stay (E53). `removeAbilities.on` strips every listed trigger from `printed_tags` (not only `lastWords`) and drops matching granted abilities. `play_form` then skips Enhance modes when the instance no longer carries `enhance`.

## Destroyed-this-match

`destroyed_history` records field followers **and** amulets (Kandima / Sublime Eld Tome / Depths of the Eld Tome). `Filter.destroyedThisMatch` reads that pool as `TargetOpt::Card`. A crystallized card is recorded as an amulet, and a copy of it from that pool comes back in its Crystallize form (E53).

## Hand transform

`op:transform` on a hand instance replaces it with `copyOf` from deck / hand / field / card (Encroached World: exact copy of a random enemy-deck card). Field transform is unchanged (no Last Words, no enter).

## Field transform

`op:transform` replaces the targeted field instance in its slot with `CardInstance::from_card` of the destination (new instance id). The original is dropped — no Last Words, no shadow, no cemetery, no leave triggers, no compact. The new card is a fresh print (base stats, unevolved, summoning-sick, printed keywords). It is not an enter: no Rally, no `enter_counts` / `enteredThisMatch`, no `on:enter` / `ally_enter`. Rush/Storm on the new card still allow attacking that turn (owner 2026-09-10). In-hand fuse `recipes.transformInto` is the same replacement on the host hand index and is unchanged. Sincerity (`10573310`) targets `any:any` on both boards; `choose {slot}` carries `player` on every option when the pool spans both boards (trace-format / Practice-Tool PR #392). `{slot}` alone means a one-board pool. Old traces that omit `player` prefer the enemy board.

Hand and deck transforms (Apathetic Gaze `10741310`) replace the instance in place with a fresh print of the destination id. Deck is a multiset: the instance's card id is rewritten (same instance id). `copyOf` with `pick: random` rolls independently per target via `resolve_select_rolling` (Grandeur `10533310` official Q&A: two Clay Golems each 50/50, not the same card for both). `exact: true` clones the rolled instance (cost modifiers included — glossary Exact Copy). `exact: false` is a fresh print of the rolled id.

## addToDeck / leaderModifier

`op:addToDeck` (Lhynkal `10534110`, Ephemeral Foxfire `10843310`) inserts fresh prints into the deck multiset (`position: random` appends, same as `returnToDeck`). No shadow. `op:leaderModifier` applies to the selected leader (enemy for Lhynkal's crest). `maxDefense` is forced `{set: N}` (Zooey `10444120`) or `{delta: N}` (Lhynkal crest). After either, current defense clamps to the new max. `delta` floors the max at 0; a leader whose max (and therefore defense) is 0 is destroyed and the game ends. The owner 2026-09-10 `max_defense` ruling is about follower defense, not leaders.

## Spellboost / crest destroy / hand removeAbilities

`op:spellboostHand` walks `on: spellboost` on each hand card. Optional `select` (Key Spirit `10931120`) boosts only the chosen card, `times` times. `Filter.hasSpellboost` is `printed_tags` containing `spellboost`. Crest `removeCrests` honors `filter.card` (`crest:{id}` / the 8-digit id). Default removal is **destroy** (Last Words queue — Insomniac Witch `10532110`). `banish: true` removes without Last Words (Alabaster Bahamut `10804110` mode 3). Unfiltered removal skips `faith` crests. `side: any` touches both leaders' crest areas (E46). Countdown expiry on a crest destroys and queues Last Words as today. `countdown` with `zone: crests` delays/advances the crest counter (Dragon's Vale Elder `10744120`). `removeAbilities` applies to hand and deck instances as well as field (Ripper-Clawed Thief `10941110` Last Words copy). Draw / returnToDeck / banish bind the affected card ids (`as`) so a later `{count: {pick: bound}}` or `{stat: {of: bound, which: cost}}` survives the zone move.

## Temp trait grants

`grantTraits.until` stores `(until, traits, caster)` on the instance. `endOfTurn` expires for everyone when the current turn ends; `endOfOpponentTurn` expires when the caster's opponent ends their turn (Maximum Love Bomb `10442310`). Mid-combat `attacksPerTurn: n` (Giada `10843110` Strike `if {attackingFollower}`, after this attack has already spent one) leaves `n-1` attacks remaining so the second attack is available after this one. `attacksPerTurn` is a budget: a grant of N raises a lower value to N and adds nothing to N or more (E52). A temporary grant remembers only the keywords it adds, so its end never removes a printed or lasting one. A 0-damage hit uses up Barrier (E53). Multi-card `returnToDeck` from hand captures each instance by id so later indexes stay valid (Noble Philosopher `10932120`).

## Invoke

`op:invoke` moves the sourced deck instance onto the field if there is a slot and `State.invoked_ids` does not already contain that card id this boundary window (one copy per name). No RNG pick. Full field: the card stays in the deck and `on:invoked` does not fire. A successful Invoke increments Rally and `enter_counts`, raises enter triggers, then enqueues `on:invoked`. `invoked_ids` is cleared at the start of each start-of-turn boundary.

## One evolve per follower, once per turn

`can_evolve` rejects an already-evolved instance. `rules/official-glossary.md` Evolution: "An evolved follower can't be evolved again" (owner 2026-09-10: cannot EP then SEP later). `legal_actions` therefore offers no super-evolve on a normally evolved follower even with SEP available and the turn unlocked. `PlayerState.evolved_this_turn` is set on a manual EP/SEP evolve and cleared at `begin_turn`; `can_evolve` also rejects both `evolve` and `evolve {super}` for the rest of that player's turn. Effect-granted evolves (`granted: true`) do not set the flag. Camiscilla's "evolve it" on an already-evolved Puppet is a no-op (no stats, no `evolves_used`, no evolve abilities) — same glossary sentence.

## Rally on play

A **played** follower's Rally increment is deferred until the play sequence is quiet (after Fanfare, including any Fanfare choice). Summons and reanimates still increment at entry. A `Fanfare: if Rally (N)` therefore sees the pre-entry count, as does the snapshot during that Fanfare's choice node.

## Resolution

`apply` runs the action then `drain_until_quiet`, one step per iteration:

1. Settle deaths: every follower at 0 defense leaves its slot, all together, and its Last Words and the reactions to its death join the back of the queue (E48). So a follower leaves right after the op that killed it, before the next op of the same ability.
2. If no ability is in flight (no effect list, no trigger wave with its `RestoreBindings` marker, no `ReleasePlayReactions` / `AfterStrikes` frame on top), flush the whole queue as one wave onto `pending_work`, first item on top.
3. Otherwise pop the next `pending_work` frame: one op of an effect list, or an aftermath (combat damage, the Countdowns and the draw of the turn start, the turn change). Nested bodies sit on top of the enclosing remainder.

**One ability runs to its end (E48, replaces E28).** Whatever an op triggers waits until the whole list has finished, and items raised while a wave resolves go behind that wave (E32 / Grimnir: (2) and (3) before the Last Words (4) that (1) just queued). `join_queue` sorts only the triggers of one event — one op, one action, one round of deaths — by the 8 categories, then board age, then printed order; triggers of different events keep the order of the events.

**E40:** when a flushed trigger (`When`, turn-boundary, enter — not Last Words / Leave / Strike / Clash) comes up for resolution, skip it if its `SourceRef` is a field instance that is no longer on the field (destroyed, banished, bounced, transformed — transform is a new instance), a crest that is neither on the board nor in `State.crest_step2_lost` for this turn start, or a hand/deck instance that is in neither zone (deck-zone start-of-turn is stored as `SourceRef::Hand`). Last Words are `SourceRef::Spell` and Leave is raised because the source left, so they are exempt. Same skip applies to play-reaction items flushed onto `pending_work` (E39). **Crest step-2 exception:** `SourceRef::Crest` is keyed by `granted_order` (not board index). At turn-start step 2 the engine queues crest start-of-turn triggers, then advances crest Countdowns; crests that hit 0 move to `crest_step2_lost` so their already-queued SoT still resolves (rulebook step 2 / Slaus). Lookups for queued crest work fall back to that list until `ContinueTurnStart` clears it; crest counts, conditions, `when` listeners, legal actions, encodings, and snapshots never treat step-2-lost crests as present. A crest removed any other way (effect / `removeCrests`) is not retained — E40 drops its queued items as today. Source: Shadowverse 効果処理 wiki, https://w.atwiki.jp/svkoukasyori/pages/16.html — 「ラストワード・「場を離れる時」以外の効果は、解決前に効果を持ったカードが場を離れた場合解決されない。」 plus 「ひとつの効果の解決中に他の誘発効果は割り込まない」. Owner 2026-09-10: Trap in the Woods vs three Knights kills only the first.

Countdown expiry captures doomed amulets/crests by instance id / `granted_order` before any destroy, so compact cannot retarget a neighbour. A `countdown delta` over a selector (Barbaros) likewise captures each hit by instance id before applying, so a Flag that reaches 0 and is destroyed does not steal the next Flag's slot. Fuse partner `legal` is `choose {card}` like every other hand choice.

**A played card (E34, E38, E45):** its whole body, then its own `on:enter` (category 0), then the play reactions, then the enter reactions, then whatever the body raised.

`apply_attack` writes `State.combat_opposing` (the attack target as a `TargetOpt`) before queuing Strike / Follower Strike / Clash, and clears it after combat damage. `pick: opposing` reads the combatant by instance id (Okita's "the opposing follower"), so it finds nothing once that follower is gone. The Strike / Clash wave ends with `Aftermath::AfterStrikes`: the knockback for a target that the wave destroyed, then the Last Words it raised, then `AfterCombat`. If a Strike or Clash has destroyed a combatant there is no combat damage, and a destroyed defender does not Clash (E49).

`grantTraits.until` (`endOfTurn` / `endOfOpponentTurn`) is caster-relative: `endOfOpponentTurn` expires when the caster's opponent's turn ends, even if the grant sits on an enemy follower (Measured Attunement / Shaili). Grants are stored on `CardInstance.temp_traits` and `merge_remove`'d at that boundary.

A `countdown` selector with `zone: crests` adjusts `CrestInstance.countdown` in place (Majestic Conquest "Delay the count of your Crest … by 2"). `filter.card` `10622310` matches crest id `crest:10622310`.

`summon { from }` **moves** the selected instance onto the field (Chloe "summon it"); a full field leaves the card where it is. `summon { copyOf }` always copies (exact or printed) regardless of zone — the hand/deck/field original stays (Cartographer). `addToHand { copyOf }` of several deck targets copies each resolved instance and does not remove the originals (Wolfraud exact copies of 6).

Hand-zone `when ally_draw` fires only on the drawn instance (`note_draw` takes the last same-id in hand). Other copies of the same card already in hand stay quiet (Swift Staffmaster).

A super-evolved follower on its owner's turn is still a legal `destroy` candidate; `destroy_by_ability` fizzles via `cantBeDestroyedByAbilities` / own-turn SE protection (E31). Lethal 0-defense still settles. The candidate pool is unchanged so `random_target` picks still match.

An op's targets are selected when that op is reached (after the previous ops of the list), then captured by instance id for that op only. Lethal damage and −X/−X leave a body at 0 defense only until the op has reached all its targets; then all deaths settle together (step 1). Explicit `destroy` / `banish` remove at once. A nested body (`repeat`, `if`/`else`, `seq`, `choose` options) is pushed on top of the enclosing remainder and resolves completely before the next enclosing op.

Super-evolve knockback (1 to the enemy leader when the SE attacker destroys the defender on its owner's turn) keys off the defender's instance id captured at attack declaration — not the follower that compacted into that slot after deaths.

`arena-replay` (and library replay) compare only `phase` and `winner` when both snapshots are `phase: terminal`; the rest of the state and `legal` are post-mortem.

When an effect list pauses for a player choice, the reactive queue is **not** drained first; it drains when the list completes (owner ruling 2026-09-10: Vorlalai discarded by Spilling Red summons after the destroy, not before the second selection). Choice-node snapshots therefore do not show reactions to earlier clauses of the same list.

A completed old-engine `fuse { host_pos, partner_pos }` line is applied by `apply_neutral`: start the fuse, map each `partner_pos` (pre-action hand position) to the index in `options`, then Confirm. Confirm with no partners is not legal. `Choose` with an out-of-range index is `NotLegal`.

## Skybound Art

The per-hand `skybound` counter is the number of allied evolves (player EP and effect-granted, ruling 2026-08-10) witnessed while **that copy** was in hand. It is stored only on hand instances whose printed text has a `skyboundArt` condition, starts at 0 for a newly added copy, and is omitted from the snapshot at 0. Evaluation adds the current round (`State.turn`, equal to the acting player's `turns_taken`) so the gauge is `turn + skybound`; Skybound Art fires at ≥ 10, Super Skybound Art at ≥ 15. The turn is not stored on the instance.

## Faith

At `new_game`, after decks and opening hands are dealt, every player whose starting deck or opening hand contains a card that carries a Faith gains that Faith crest (`faith:<id>`, no countdown, `faith: 0`) — the Sham-Nacha / engine-api rule. The crest's printed `when` increments `PlayerState.faith` (Yidmetra: `ally_evolve`; Lyanthoth: `ally_amulet_destroyed`). `pay faith N` spends only if the value is ≥ N, else the wrapped body fizzles. `grantAbility` onto `zone: crests, kind: faith` appends to `CrestInstance.granted` (not visible in CanonicalState; it fires when the event hits). Faith counts toward the five-icon cap but not toward "the number of crests" (rulings 2026-09-05/06).

## E39 — recording switch: play reactions before Fanfare / spell text

Play-time selections on the played card's own body (hand/field targets, mode picks — walked in text order through `seq` / leading `if` branches; see owner ruling 2026-09-27) open as `PendingKind::PlaySelect` after `enter_from_play` / spell corpse placement and **before** `finish_play_reactions`. Captured picks live in `play_picks` / `pending_play_choices`; deferred play-reaction queue items sit in `pending_play_choices.deferred_rx` until the last play-time pick completes.

**Every play (E45):** after `raise_when`, `finish_play_reactions` inserts `Aftermath::ReleasePlayReactions` at the `pending_work` index captured before spell `push_effects` / `enter_from_play` (carried through `PendingPlayChoices.body_insert_idx` on the pick path). When the whole Fanfare / spell body finishes, `run_aftermath` moves the items onto `state.queue` with `subject` / `subject_id` for the played instance (spells: `None`), then `drain_queue`. `next_frame_allows_queue_drain` is false while `ReleasePlayReactions` is the next frame. The deferred triggers are hashed via `w.debug` on the `Aftermath` frame in `search_key.rs`. The released reactions come before whatever the body raised, but after the played card's own `on:enter` (E38).

**Recording switch (E39):** when `CardDb::as_recorded.play_reactions_before_body` is true (test-only via `load_recorded_db` / `with_play_reactions_as_recorded`), `finish_play_reactions` calls `flush_play_reactions_ahead` instead — play reactions onto `pending_work` above the body (crest-then-board), with `FlushPlayLastWords` before the text. Matches every recording before PR #172.

**Recording switch (crest turn-start):** when `CardDb::as_recorded.crest_countdown_before_start_triggers` is true (test-only via `with_crest_turn_start_as_recorded` / `load_recorded_db`), `queue_turn_boundary` advances crest Countdowns before queuing crest start-of-turn triggers — the pre-fix order where Slaus's crest (`crest:10574110`) fired only twice. With the switch off (default), step 2 matches the rulebook: queue crest SoT, then tick. Amulets are unchanged under either setting (`tick_amulets` still runs before the board's SoT enqueue). Wired everywhere `with_play_reactions_as_recorded` is applied for pins (`h0_exact` live db, `h0_exact_games`, `load_recorded_db`) so committed pins stay green without re-pinning.

**Python `crest_order`:** `arena.Game(..., crest_order="rulebook"|"as_recorded")` exposes the same crest turn-start recording switch to the bots thread. `"rulebook"` (default) uses the live `CardDb`; `"as_recorded"` selects a lazily cached clone of that db with `crest_countdown_before_start_triggers` set (one clone per `load_cards`, shared by every as-recorded `Game`). `clone()` and every `bot_action_*` / explain / search path inherit it because they share the game's `Arc<CardDb>`. The setting does not appear in `hash()`, `full()` / snapshot JSON, search keys, encodings, or explain records — only behaviour changes, and only where Countdown-before-SoT differed. See `py/tests/test_crest_order_switch.py`. `crest_order="as_recorded"` also sets `turn_passes_before_boundary_deaths` (E47): every recording older than the crest fix is older than this one.

**Python `boundary_deaths`:** `arena.Game(..., boundary_deaths="rulebook"|"as_recorded")` is the E47 recording switch. `"rulebook"` (default) settles 0-defense followers after the wave and before the turn passes; `"as_recorded"` restores the pre-fix order. Inherited by `clone()` and `determinize()`. Invisible to `hash()`, `full()`, encodings, and explain records. See `py/tests/test_boundary_deaths_switch.py`.

The same Q&A is why World of Games counts a same-base-cost card on either side (`WORLD_OF_GAMES_COUNTS_EITHER_SIDE`; owner _"yes any card"_). The old engine counted allied cards only.

## E37 — evolve reactions before the evolving follower's Evolve list

An evolve has no Fanfare-style exception, so the general same-timing rule applies: crests first, then board abilities (turn boundaries: start-of-turn crests are step 2, board abilities step 3; same-timing crests resolve in grant order).

The Faith's "Whenever an allied follower evolves, increase this faith's value by 1" and the evolving follower's printed `Evolve:` / `Super-Evolve:` are both triggered by the evolve. The crest resolves first, so at the Evolve ability's choice node the faith already shows +1. Implementation: `raise_when(ally_evolve)` is flushed onto `pending_work` **above** the evolving follower's Evolve/Super-Evolve list; reactions raised *during* that list still wait (A2 / enter-play E34). When an ability evolves the follower, its "when this follower evolves" list waits in the queue with the other reactions (category 4 / 6, so still after the crests) until that ability has finished (E48). **Owner 2026-09-10:** _"evolve comes first so the faith ticks up first."_ No official Cygames Q&A exists for this ordering.

## E36 — `random_target` among surviving board cards

A `side: any` random pool (Oluon) qualifies keys with the player (`a:slot:0`, `leader:b`) so two leaders or two `slot:0`s do not collapse on scripted replay. Single-side pools still emit `slot:N` / `leader`.

Recorded `chose.slot` is the 0-based index among **surviving** cards on that player's field at roll time (followers at 0 defense / marked for destruction and amulets at countdown 0 are skipped; order preserved), not the raw field slot. In a `randomDistinct` wave the first chosen slot is also skipped at later rolls (the old engine applies that destroy before the next roll). A non-distinct `random` wave does not skip a follower that survived the first pick — it stays in the numbering. Live play still picks by index into the candidate list. Scripted replay matches the survivor-index label first; if that misses, a raw field slot is accepted as an alias when that label is not already a survivor key of another candidate (M1 ramp traces numbered by raw slot). Aliases are not added for live RNG.

## Questions for the owner

Asked; arena follows the rulebook/text until he says otherwise.

1. **World of Games counting itself.** A later 1-cost play sees World of Games (base 1) as "a card on the field other than it". The printed "other than it" excludes only the played card.
2. **Granted `attacksPerTurn: n` after attacks already made this turn.** Rulebook is silent. Implemented as `attacks_left += (n - 1)` so stacked extras remain usable this turn (Giada Strike if attacking a follower).
3. **Duplicate-id draw after `returnToDeck`.** Settled by E55: every copy is equally likely. Recordings from before 26 December 2026 keep the oldest-copy rule via `oldest_copy_drawn`.
4. **E38 — entrant's own `on:enter` vs older `ally_enter`.** Settled 2026-12-24 by the official FAQ (Crest: Yuel & Societte): the entrant's own ability first (category 0), then the reactions to the play, then those to the entry, however old the reacting card is.
5. **E40 — source must still be in its zone.** See Resolution §1. Trap in the Woods vs a 3-Knight summon: three `enemy_follower_enter` items queue (no mid-effect interrupt); the first destroys the first Knight and the trap; the other two skip. Crest Countdown losses in turn-start step 2 are the sole exception (retained in `crest_step2_lost` for already-queued SoT only).
6. **E41 — sacrifice Engage still refers to its card.** Printed order destroys the amulet first, then resolves the rest of the Engage text. That text still means that card: `source_card_id` for a `SourceRef::Field` falls back to the instance in the owner's cemetery, then banished pile (newest first), so `replicate` and mode labels (`mode_choice_info`) work after the destroy. Earrings of Sunlight replicates its Fanfare; De La Fille's Gleaming Gems shows printed mode labels on Engage. E40 still drops *other* cards' queued triggers when their field source is gone; this is last-known information for the Engage's own `SourceRef::Field`, not an exception to E40.
7. **E42 — `randomNamed` summon source.** `{randomNamed: [id, …]}` picks one listed id uniformly at random and summons a **fresh** print of that card (never from deck). Each summon emits one `random_card` pick (`among` none). A full field skips before the pick (ruling 2026-08-12) — no RNG, no Rally. Crest: Kukishiro, Mistbloom uses this for Fox of Purity / Holy Falcon. `{randomFrom: Filter}` remains deck-only (Sophia, Adahime, Verdilia & Castelle, Curiosity Abounds).
8. **E43 — `op:evolve` binds `as` on the picked-target path.** In `apply_effect`, `Effect::Evolve` calls `maybe_bind` on the resolved targets before evolving (same instance ids as `Destroy` / `Banish`). Sofina, Inspiring Strength mode 2: evolve another random Ward follower `as: t`, then buff `{pick: bound, ref: t}`. `apply_effect_with_targets` is unchanged (Remi & Rami Super-Evolve).
9. **E44 — a burned draw is not a draw.** Glossary **Draw**: a card that would enter the hand but is destroyed because the hand is full (shadow in cemetery) does not raise `ally_draw` and is not bound by the draw effect's `as`. Turn-start draw and `op:draw` only call `note_draw` when the drawn instance actually entered the hand (by instance id). Official Q&A on Kukishiro's crest with a full hand. Opening-hand and mulligan `draw_one` callers are unchanged; `Event::Draw`, shadows, and `hidden_removals` are unchanged.
   Since 28 December 2026 `Event::Burn` follows the `Event::Draw` of such a card, and also tells of a card that an effect adds or returns to a full hand. It changes no state.
10. **E45 — play reactions after the whole body on every play.** All `ally_card_played` / `ally_spell_played` sources defer via `ReleasePlayReactions` (see E39 § every play). `play_reactions_before_body` recordings keep flush-ahead E39.
11. **E46 — `removeCrests` side and banish.** `Selector.side` on crest ops follows `apply_crest_countdown`: `ally` / `enemy` / `any` (both leaders). Optional `banish` (default false): true = remove matched crests with `CrestRemove` only; false = destroy and queue crest Last Words. Faith icons never match an unfiltered remove.
12. **E47 — deaths at a turn boundary settle before the turn passes (2026-12-24).** Rulebook end-of-turn step 6 (resolve the queue, further triggers included) comes before step 7 (the turn ends); start-of-turn step 7 comes before step 8 (the draw). Official Q&A `90051140`: both Ominous Artifact γ fire before Rotting Zombie's Last Words. Owner report 2026-12-24: Great Hart of the Glacial Realm (`10714120`) killed Netherworld Lieutenant (`10951120`) at end of turn; the Rush 2/1 copy should have been able to attack the leader. `drain_until_quiet` settles 0-defense deaths when the next frame is `ContinueTurnEnd` or `ContinueTurnStart`. Recording switch `AsRecorded.turn_passes_before_boundary_deaths` (Python `boundary_deaths="as_recorded"`; implied by `crest_order="as_recorded"`; wasm `new Game(..., boundaryDeaths)` / replay-log `boundaryDeaths`) keeps the pre-fix order. When nobody is at 0 defense, `hash` and `search_key` are unchanged.
13. **E48 — one ability at a time (rules review of 2026-12-24).** An ability runs to its end before anything it triggered resolves, deaths happen at once, triggers wait in the order of their events. Rulebook "No stack, but an event queue" and "Effects resolve", Japanese spec, official FAQ. Replaces E28 and the late deaths. An evolution by an ability waits in line as well.
14. **E49 — combat.** Strike / Clash wave, knockback for a target it destroyed, its Last Words, combat damage. A destroyed defender does not Clash. Official FAQ (Medusa against Eustace), rulebook "Combat Timing Specifics".
15. **E50 — turn start.** Crest abilities, crest Countdowns, field abilities, amulet Countdowns, the opponent's abilities and Invokes form one wave (`Aftermath::Countdown` sits between the triggers); the Last Words come after it and before the draw. Official Q&A `10404110`, official FAQ (Crest: Slaus with Serene Sanctuary).
16. **E51 — turn-boundary abilities.** Their conditions are read when the turn ends or starts. Granted abilities count, abilities a follower has lost do not.
17. **E52 — attacks per turn.** "Can attack N times per turn" is a budget: a second grant of the same N adds nothing (official Q&As Verdilia & Castelle and Send 'Em Packing). Before, every attack of a super-evolved follower with Crest: Verdilia & Castelle gave it another one.
18. **E53 — evolving, silence, Barrier, single rules.** "Super-Evolve:" needs super-evolution points (official Q&A Olivia). "Remove all abilities" takes keywords and Evolve abilities. At most 2 evolution points of each kind. 0 damage uses up Barrier. An exact copy has its own attacks. `other: true` on a `when` leaves the bearer out, without it a reanimated follower counts itself (official Q&A Mukan). Crystallized cards come back as amulets. Ambush ends with ability damage. `replicate` with `activate: true` (Omegotep) is the Fanfare itself, so "Fanfare abilities don't activate" applies.
19. **E54 — which copy.** A choice between cards in hand (a target or a fuse partner) offers every copy that differs from the ones to its left, compared by content without the id (`search_key::same_content`). Before, all copies of a card were one choice and the leftmost was taken, so of two Blaze Destroyers for 2 and 9 only the one for 2 could be discarded. Equal copies stay one choice. The client taps a position and asks `engineActionToNeutral` for its name.
20. **E55 — every copy is as likely as any other (26 December 2026).** A draw (and a `randomFrom` / deck search of an id) is a uniform pick of the instances, not "the oldest copy of that id". Of copies that are equal in everything that matters for a card in the deck, a draw and `randomFrom` take the first one, so a match whose copies do not differ stays bit for bit what it was, deck order included. A random search takes the rolled copy itself, as it always did; the log names its place among the copies of that id when an older copy differs. `summoning_sick`, `spellboost_count`, and `skybound` (unless the card prints a Skybound Art) do not count, nor do `id` and `hand_since`. The recorded pick names the drawn card in `chose` as before; `copy` is how many copies of that id stand before the taken one among the candidates, left out when 0. A scripted pick with `copy: k` takes the k-th copy (from 0); without `copy`, the first, so every older log means what it meant. `AsRecorded.oldest_copy_drawn` (default false) restores the pre-E55 rule; it is set wherever `rules_before_2026_12_24` is set.
21. **E56 — evolving gives + attack and defense; a spell does not count itself (27 December 2026).** Both seen in the real client, ranked games of 26 December 2026. (1) The +2/+2 or +3/+3 of an evolution is "given + attack or defense": `apply_evolve_action` raises `self_buffed_up` in the same wave as `ally_evolve`. Ruflet (`10812110`), evolved with an evolution point, summoned her Fairy; Tia (`10814120`) has the same words. The recording shows an evolution point; super-evolution and evolution by an ability follow from the text, they give the same stats. "Once on each of your turns" counts the evolution and every other gain together. (2) A played spell does not count itself for its own Necromancy. With five shadows Hark to the Night Song (`10753310`, Necromancy (6)) did nothing extra: the counter went to six and stayed. The counter goes up at the play, as in the client; `Effect::Pay` asks whether the price was there without the spell. The other spell with a Necromancy is Advent of the Eld Sight (`10651310`). Last Words still count the follower that died and the spell that killed it (official FAQ, Q&A `11054120`). `AsRecorded.rules_before_2026_12_27` (default false) restores both; `rules_before_2026_12_24` includes it.

**Recording switch for E48 to E56:** `AsRecorded.rules_before_2026_12_24` keeps every rule as it was, sets `oldest_copy_drawn`, and includes `rules_before_2026_12_27`. `with_rules_before_2026_12_24` in `engine/tests/common/mod.rs` sets it and loads Mari's old filter; `with_boundary_deaths_as_recorded`, Python `boundary_deaths="as_recorded"` and the wasm `boundaryDeaths` include it, because every recording older than E47 is older than the review. Tests that pin the bot's search use `load_pinned_rules_db()`, so a rule change does not move their pins.

## Defense debuff and `max_defense`

A stat debuff lowers `max_defense` by the same amount; current defense drops by the same amount; healing restores up to the new maximum. Example: a 7/5 (max 7) given −0/−4 becomes 7/1 (max 3). Owner ruling 2026-09-10: modifications define the max (Azurifrit's "fully restore" goes to the buffed maximum).

## State notes

- Field slots are entry order, compacted on leave.
- Deck is an unordered `Vec` treated as a multiset; draws pick uniformly via the state's RNG (E55). When several copies of an id differ (Thestae's crest +1/+1 on a deck follower vs a copy just returned from hand), the rolled instance is taken; a draw and `randomFrom` of equal copies collapse to the first. A random search takes the rolled copy itself; the log names its place when an older copy differs. A recorded `draw` of that id without `copy` takes the first copy in vec order (old logs). `returnToDeck position: random` appends (the old emitter's shuffle is `raw` and ignored).
- `enter_counts` is every follower entry this match (play, summon, reanimate), keyed by card id. Obsessed Test Subject's "5 other allied copies have entered" subtracts this copy. Reanimate is an enter (glossary: it summons a copy onto the field).
- `Condition.deckHasNoDuplicates` is a deck-multiset uniqueness check (Cutthroat / Bluerust). `pick: lowest` over leaders returns **all ties** (Tyrannical Fists Q&A). `grantTraits.until` stores instance `temp_traits` (caster-relative; see above) and `merge_remove`s at the matching end-of-turn. `leaderModifier.damageTakenBonus` applies to the **selected** leader and stacks (Beelzebub Q&A). Crest Last Words fire when countdown hits 0 (`expire_crest`). `enemy_follower_destroyed` is raised on the opponent of the destroyed follower's owner (Lifestealer). `addToDeck` appends (`position: random` is a multiset). Multi-choose binds **append** across remaining picks of the same op (`bind_append`) so a later `bound` sees every pick. `op: select` opens a choice and binds (`as`) with no other effect — an empty pool binds nothing, so a later `Amount.stat` is 0 (Cassius `10473110`).
- Earth sigils: a counter plus `earth_slot` (which amulet holds the stack). When an Earth Sigil amulet enters, every other allied Earth Sigil is **banished** (no shadow, no Last Words) and the new amulet takes their counts (official glossary Earth Sigil; owner 2026-09-10 "yes banish them instead"). "Gain X earth sigils" increments the holder on the field, else summons one Magic Sediment with count X; no holder and a full board loses the sigil. A full board still blocks *playing* an Earth Sigil amulet (ruling 2026-09-10).
- Clue: per-instance `clue_count` on Clue-tribe amulets (default 0; omitted from search_key / snapshot while zero). On enter (play/summon/invoke), other allied Clues are banished via `banish_from_field` (raises `self_banished` / `ally_card_banished`; no shadow, no Last Words) and their counts add to the new amulet (`clue_count = 1 + sum`). Unlike Earth Sigil, a full field skips merge entirely. `pay resource: clues` subtracts from the allied Clue amulet; at ≤0 it is **destroyed** (shadow, LW, destroy reactions). Clue untargetability is `traits.aura` only (no separate `is_clue()` choose filter). Per-player `engaged_amulet_this_turn` / `engaged_clue_amulet_this_turn` are set on every amulet Engage and cleared for **both** players at every turn start; they enter hash / search_key / snapshot JSON **only when** `State.track_engage_history` is true (a starting-deck ∪ `named_reachable` card reads those conditions). Engage reaction order is unchanged (raise `ally_engage` then Engage body).
- `hash` is FNV-1a 64 of the sorted-key canonical snapshot JSON.

## Construct match arms (post-M3 audit)

Every `match` on `Condition`, `Filter` / `inst_matches_filter`, `Amount`, `TriggerTag` / `on`, and `EventName` either resolves the variant or is listed here.

| Arm | Status | Reason |
|---|---|---|
| `Condition` (all keys incl. `engagedAmuletThisTurn` / `engagedClueAmuletThisTurn`) | live | `eval_cond` covers every variant. Parameters `n` / `of` / `key` / `filter` / `select` / `card` / `side` / `kind` / `other` / `ref` are fields of those keys, not constructs. |
| `Filter` keys except `destroyedThisMatch` | live | `inst_matches_filter`. `destroyedThisMatch` switches the candidate pool (`pool_destroyed_history`) rather than scoring a live instance. |
| `Amount` variants | live | `eval_amount`. `Amount::Counter` for `var` / `skyboundHand` is **0** — Skybound lives on the hand instance (`skybound_of`), and `op:counter skyboundHand` stays an honest stub. Filter predicates use `eval_amount_simple` (non-int Amount → 0); pool filters author integer literals. |
| `Amount::Sub` | live, no floor | Marlone wraps `max(0, sub(…))`. A bare `sub` may be negative (`Amount::Neg` is the authored negative). |
| `on: leave` (non-banish) | **fixed** | Bounce / return-to-deck from field now enqueue Leave (Ghost `90051130` stay a replacement via `leave_redirects_to_banish`). Destroy still uses Last Words, not a second Leave. |
| `on: static` `modifier.suppress` | **fixed** | Crest / field statics suppress the listed `TriggerTag`s on matching instances, including play-time Fanfare / Enhance (Milteo & Luzen `crest:10554110`, Mino Q&A). `CardDb` indexes the printed card/crest ids that carry a non-empty `suppress`; `static_suppresses_tag` id-checks the board first and returns false without walking abilities when none are in play (legal-actions hot path). |
| `Ability::replaces` | SuperEvolve only | `replaces_evolve` ignores `replaces` on any other `on`. Pool use is Super-Evolve `instead` (`10002110`). |
| `Ability::Static.tag()` | maps to `When` | Static has no `effects`; it is never enqueued as a When. |
| `TriggerTag::Enhance` | mode, not `on` | Enhance is `Mode::Enhance`. The tag exists so `suppress: ["enhance"]` can strip the mode. `play_form` also requires `printed_tags` to still contain `enhance` (`removeAbilities`). |
| `EventName` (all 19) | live | Raised at enter / destroy / play / attack / evolve / draw / earth-rite / engage / restore / self-buff / self-banished / ally-card-banished / enemy-follower-banished. |
| `pool_candidates` `Zone::Crests` | empty | Crests are not card instances. `countdown` / `removeCrests` / `grantAbility` special-case `zone: crests`. |

`on:static` is no longer in `m1_unsupported_list` — suppress resolves. `Zone::Cemetery` is a live pool (card ids).

## Inert match arms (`apply.rs`)

Every `match` on `Effect`, `CardSource`, and `Selector.pick` / `zone` / `kind` that discards a variant (`_ => {}`, `_ => Ok(())`, `unreachable!`, a `continue` that skips the construct) is one of:

| site | discarded | why |
|---|---|---|
| `apply_counter` `_ => {}` | `skyboundHand` | Honest stub (`op:counter skyboundHand` in `require_supported`). Other `CounterKey`s are handled. |
| `deal_to_opt` / `restore_opt` `_ => {}` | hand / deck / card / mode | Damage and restore apply to leaders and field slots only. A hand/deck pick is a no-target, not an ignored op. |
| `remove_abilities_opt` `_ => {}` | leader / card | `removeAbilities` walks field, hand, and deck instances. Leaders have no ability list. |
| `banish_opt` `_ => {}` | leader / card | Banish moves field / hand / deck instances. A leader cannot be banished. |
| `bounce_opt` `_ => {}` | leader / hand | Bounce is field → hand, or a `Card`/`Deck` pick pulled from the deck. Hand already in hand. |
| `return_deck_opt` `_ => {}` | leader / deck / card | Return-to-deck takes field or hand. |
| `grant_traits_opt` / `remove_traits_opt` | non-slot | Traits live on field instances. |
| `RefPick::Selected` / `Attacker` / `Defender` | those picks | No pool card uses them (`selected` omitted; Cassius is `op: select` + bind). Resolve as empty. |
| `pool_candidates` `Zone::Crests` | generic crest pool | Crests are not card instances. `countdown` / `removeCrests` / `grantAbility` special-case `zone: crests`. |
| `CardSource::From` / `RandomFrom` on `addToDeck` / `transform` | those sources | `Illegal::Unsupported`. Summon / addToHand implement them. |
| `Aftermath` `_ => {}` | unused aftermath tags | Exhaustive elsewhere; leftover tags are no-ops by construction. |

`Zone::Cemetery` is a real pool (card ids) so `copyOf` / `addToHand` / counts from the cemetery resolve. That was a silent empty pool and is now implemented.

`choose by: randomUnused` used to share the `by: random` arm (distinct only inside one resolution). Persistence is now on the instance/crest; the unused-vs-random distinction is no longer a silent no-op.

## H0 search and `horizon`

`policy/h0.rs` runs determinized own-turn search (`search_own`, depth/beam)
then hands off to the opponent model (`opponent_reply`: lethal sweep, then
greedy line). By default a leaf cut off at depth 0 or the pair's node cap
returns the masked leaf value; a line that has just played `EndTurn` when the
cap is already exhausted is scored the same way because the cap check runs
before the turn-over hand-off.

`horizon` (default `0`, off) changes that. Level `1` routes finished turns
through `opponent_reply` before the cap check. Levels `2`–`3` finish a
mid-turn cutoff (pending bot choices at level `2`, `greedy_until_end` first
at level `3`), apply `EndTurn` when possible, then reply. Finish-and-reply
work gets `max(remaining pair budget, hres)` applies; only the portion up to
the pair cap is charged to `node_cap`, the rest is counted in
`horizon_nodes` and the shared `nodes` counter is clamped back so later
pairs keep their fair shares. Level `1` also takes the reserve when the
turn is over and fewer than `hres` nodes remain in the pair budget. Leaves
scored this way are not stored in the TT. Explain marks mid-turn or
cap-exhausted cutoffs `depth_reply` / `cap_reply` instead of `depth` /
`cap` (a sweep kill stays `opp_lethal`; a solver kill stays `opp_solver`; a finished turn with budget left
keeps the reply's own end). Fuse overshoot paths are unchanged.

## Tests

Integration tests under `engine/tests/` load the repo's `cards/` plus fixtures. Soak is opt-in: `ARENA_SOAK_GAMES=N cargo test --release soak` (fixed fixture deck in `soak.rs`; class-matrix random decks in `soak_random.rs`, default N=20). Discriminating construct pins live under `engine/tests/constructs_*.rs` (synthetic cards in `engine/tests/fixtures/cards/constructs/`). Coverage is `docs/construct-fixtures.md` (`python3 tools/constructs.py --write`).

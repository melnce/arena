# Official FAQ: gameplay rules

Source: the gameplay tab of the official support FAQ, https://shadowverse-wb.com/ja/usersupport/?tab=2 (Japanese; the page loads its entries by script). Read on 2026-12-24. The entries are summarised here in our own words, only where they settle a rule of the engine. The per-card answers of the card pages are in `official-qa.md`. Where this file and an owner ruling differ, the owner ruling wins.

"Test" names the test that holds the rule; files without a path are in `engine/tests/`, and tests without a file are in `rules_review_2026_12_24.rs`.

## Order of resolution

- Triggers never interrupt an ability that is resolving. They wait in line and resolve in the order they were triggered. Test: `an_ability_finishes_before_the_last_words_it_caused`.
- Playing a follower: Fanfare, then the follower's own "when this card enters the field", then "when you play …" of crests and field cards, then "when … enters the field" of crests and field cards. Test: `an_entering_follower_resolves_its_own_ability_first`.
- An ability in the line does nothing when its card has left the field by then (E40). A follower that has only lost its abilities in the meantime still resolves what was already triggered.
- Attack: Strike and Clash of the attacker, then Clash of the defender, then damage. A defender that has been destroyed by then does nothing (Medusa against Eustace). Test: `a_destroyed_defender_does_not_clash`.
- End of the turn: conditions are read when the turn ends, not when the ability's turn comes. Crests come first, in the order they were gained, then the field. Test: `turn_end_conditions_are_read_when_the_turn_ends`.
- Start of the turn: crest abilities, then Countdowns and the destruction of amulets, then Invoke, then Last Words, then the draw. Tests: `crest_abilities_come_before_the_countdown_of_amulets`, `invoke_comes_before_the_last_words_of_a_countdown`.
- When both leaders reach 0 defense at the same time, the player whose turn it is loses.

## Evolution

- "Evolve:" needs evolution points or super-evolution points, "Super-Evolve:" needs super-evolution points. A follower evolved by an ability has only "when this follower evolves". Test: `an_ability_that_super_evolves_does_not_activate_super_evolve`.
- There are at most 2 super-evolution points. The engine uses the same maximum for evolution points. Test: `evolution_points_never_exceed_two`.
- On its own turn, the end of the turn included, a super-evolved follower can't be destroyed by abilities and takes 0 damage. It keeps this after losing all abilities. Test: `a_silenced_follower_has_no_evolve_ability`.
- Crest: Yuel & Societte is used up by the first follower played in the turn, even if that one is already evolved.

## Damage and keywords

- 0 damage is damage taken: "takes damage but isn't destroyed" activates against a follower with 0 attack. It also uses up Barrier (GameWith and the Japanese wiki, checked the same day). Test: `zero_damage_uses_up_barrier`.
- "Takes 1 more damage" adds up. "Damage taken is 0" and Barrier still win.
- Split damage goes from the oldest follower to the newest, up to the defense of each. A follower with Barrier uses up its share. What is left goes to the leader, or to the last follower if the ability names only followers.
- Ambush ends when the follower attacks or deals damage with an ability. Test: `ambush_ends_when_an_ability_of_the_follower_deals_damage`.
- A follower that "can attack 2 times" after one attack has one more attack; a second grant of 2 adds nothing. Test: `attack_grants_do_not_add_up`.
- Attack can go below 0 and counts as 0; a later +N starts from the negative value.
- "Attacked this turn" counts even when the attacker is gone.

## Losing abilities, copies, transformation

- "Remove all abilities" takes everything the follower can do, also Evolve and Super-Evolve abilities. Tribes, stat changes and the protection from super-evolution stay.
- An exact copy does not remember that the original has attacked. Test: `an_exact_copy_has_its_own_attacks`.
- A transformation is no entry: "enters the field" does not activate.
- A crystallized card is an amulet with only its Crystallize ability and that base cost. Kandima brings it back as an amulet. Test: `kandima_brings_back_crystallized_amulets`.

## Counting

- Kandima and Resurrection Tuner: a card destroyed more often is more likely to come. The second pick is another card.
- Rally does not count the card's own entry during its Fanfare.
- Necromancy in Last Words counts the follower that has just died and the spell that killed it.
- World of Games compares base costs at the play and advances once per card played.
- "Costs X" about a card in the deck means its current cost.
- Eld Crystals: each point of faith goes to X, Y or Z at random.
- Omegotep repeats its Fanfare at most 20 times.
- A card burned by a full hand is not drawn.
- The bonus play point counts neither for Overflow nor for the maximum.
- Faith is not a crest in counts; crests and faith share the 5 places, and nobody gets the same crest twice.

## Playing and selecting

- Followers and amulets can be played without a valid target; the rest of the text resolves. Spells need every target they select.
- Two modes picked at once are one choice, and no mode can be picked twice.
- Cassius and Burnite without a card to select deal 0 damage.
- Accelerate and Crystallize change the base cost to their own cost.
- Milteo & Luzen's crest switches Enhance off: the normal cost is paid.
- Earth Sigils can't be selected.

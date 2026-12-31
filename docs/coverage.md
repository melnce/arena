# Coverage — Rotation pool (set 11 all classes authored)

Judged from official Cygames `skill_text` in `cards/official/catalog.json` (markup stripped the same way as crests). The old repo is not the source of card texts. Ops and conditions are a clause-by-clause verb walk (`tools/coverage_lib.py`), not a keyword scan of the table itself.

Status:

- `expressible` — the closed schema can write the printed text (one construction per meaning).
- `needs: <construct>` — a named construct is missing; do not guess.
- `question: <line>` — behaviour is unclear; listed in the PR for the owner.

`faith:90034330` is the same Faith as `faith:10634120` (identical official text; the token reads the faith counter). It stays a coverage row because the catalog has that SE; there is no second Faith file.

## Cards

| id | name | triggers | ops/combinators | conditions | status |
|---|---|---|---|---|---|
| `10001110` | Indomitable Fighter | — | buff, mode:enhance | — | expressible |
| `10001120` | Leah, Bellringer Angel | lastWords, evolve | draw | — | expressible |
| `10001130` | Quake Goliath | — | — | — | expressible |
| `10001210` | Detective's Lens | engage | destroy | — | expressible |
| `10002110` | Arriet, Luxminstrel | evolve, superEvolve | restore | — | expressible |
| `10002120` | Caravan Mammoth | — | — | — | expressible |
| `10002210` | Adventurers' Guild | fanfare, engage | draw, grantTraits, destroy | — | expressible |
| `10011110` | Fairy Tamer | fanfare | addToHand | — | expressible |
| `10011120` | Stray Beastman | fanfare | counter | — | expressible |
| `10011130` | Gentle Treant | fanfare, strike | restore, evolve | combo | expressible |
| `10011210` | Wild Profusion | fanfare, enter/when | addToHand, damage | — | expressible |
| `10012110` | May, Journey Elf | fanfare | damage | combo | expressible |
| `10012120` | Selwyn, Sonic Archer | superEvolve | returnToHand | — | expressible |
| `10012310` | Bug Alert | — | damage, returnToHand | — | expressible |
| `10021110` | Flashstep Quickblader | — | — | — | expressible |
| `10021120` | Arms Peddler | lastWords | draw | — | expressible |
| `10021130` | Centaur Centurion | — | — | — | expressible |
| `10021310` | Way of the Maid | — | draw, returnToDeck | — | expressible |
| `10022110` | Royal Coachwoman | lastWords | summon | — | expressible |
| `10022120` | Rusty, Luxcard Trickster | superEvolve | draw, grantTraits | — | expressible |
| `10022210` | Ancestral Crown | enter/when | buff | — | expressible |
| `10031110` | Dazzling Runeknight | fanfare | buff, grantTraits, pay, spellboostHand, choose, repeat | — | expressible |
| `10031210` | Witch's New Brew | fanfare, engage | draw, counter | — | expressible |
| `10031310` | Foresight | — | draw | — | expressible |
| `10031320` | Truth Summons | — | summon | — | expressible |
| `10032110` | Remi & Rami, Two-Faced Witch | fanfare, superEvolve | summon, buff, evolve, pay | — | expressible |
| `10032120` | Blaze Destroyer | spellboost | cost | — | expressible |
| `10032310` | Arcane Eruption | — | draw, damage, pay | — | expressible |
| `10041110` | Searing Firenewt | fanfare | damage | — | expressible |
| `10041120` | Axe-Wielding Dragonslayer | — | — | — | expressible |
| `10041130` | Warrior of the Deep | fanfare | damage | — | expressible |
| `10041310` | Strike of the Dragonewt | — | damage | overflow | expressible |
| `10042110` | Draconic Berserker | evolve, superEvolve | damage | — | expressible |
| `10042120` | Battleforged Dragon Keeper | — | summon, mode:enhance | — | expressible |
| `10042310` | Dragonsign | — | draw | maxPpAtLeast | expressible |
| `10051110` | Mistress of the Fanged | — | — | — | expressible |
| `10051120` | Night Fiend | fanfare | damage | — | expressible |
| `10051130` | Devious Lesser Mummy | fanfare | grantTraits, pay | — | expressible |
| `10051310` | Chaos Cyclone | — | draw, reanimate, choose | — | expressible |
| `10052110` | Lilith, Enchanting Succubus | lastWords | addToHand | — | expressible |
| `10052120` | Amorous Necromancer | evolve, superEvolve | summon, grantTraits | — | expressible |
| `10052310` | Soul Predation | — | draw, destroy | — | expressible |
| `10061110` | Soulcure Sister | fanfare | restore | — | expressible |
| `10061120` | Fox of Purity | — | — | — | expressible |
| `10061130` | Winged Warrior | fanfare, evolve | buff, replicate | — | expressible |
| `10061210` | Avian Statue | lastWords, engage | summon | — | expressible |
| `10062110` | Ironfist Priest | evolve, superEvolve | banish | — | expressible |
| `10062120` | Sacred Griffon | engage | grantTraits | — | expressible |
| `10062210` | Winged Statue | lastWords, engage | summon | — | expressible |
| `10071110` | Kitty Cannoneer | fanfare | addToHand | — | expressible |
| `10071120` | Puppet Lancer | fanfare | addToHand | — | expressible |
| `10071130` | Mechanized Beast | — | — | — | expressible |
| `10071310` | Bullet from Beyond | — | addToHand, destroy | — | expressible |
| `10072110` | Electric Whip Lass | fanfare | addToHand | — | expressible |
| `10072120` | Mecha Cavalier | evolve, superEvolve | summon | — | expressible |
| `10072210` | Puppet Theater | fanfare, endOfTurn | addToHand | — | expressible |
| `10131320` | Stormy Blast | spellboost | damage | — | expressible |
| `10401110` | Katalina, Sky's Protector | fanfare | damage | skyboundArt | expressible |
| `10401120` | Vyrn, Bestest Pal | fanfare | evolve | — | expressible |
| `10402110` | Yuni, Cosmic Legacy | endOfTurn | restore | — | expressible |
| `10403110` | Gran & Djeeta, Valiant Skyfarers | fanfare | draw, damage, evolve, choose | skyboundArt | expressible |
| `10403120` | Lyria, Skydestined | — | draw, pp, mode:enhance | — | expressible |
| `10404110` | Sandalphon, Primarch Successor | fanfare, invoke/invoked, startOfTurn, zone:deck | damage, invoke, returnToHand, crest, repeat | skyboundArt, evolved, evolvedCountAtLeast | expressible |
| `10411110` | Kou & You, Love and Hatred | strike | restore | — | expressible |
| `10411120` | Manamel, Super Cutest | anyEvolve, endOfTurn | damage, evolve | — | expressible |
| `10411310` | Comet Drive | — | draw, damage | evolved | expressible |
| `10412110` | Chloe, What a Gal | — | summon, returnToHand, mode:enhance | — | expressible |
| `10412120` | Anthuria, Toe-Tapping Torch | fanfare | grantTraits | — | expressible |
| `10412310` | Starry Sky | — | damage, crest | combo | expressible |
| `10413110` | Cupitan, Iridescent Archer | fanfare, anyEvolve | damage, evolve, repeat | skyboundArt | expressible |
| `10413310` | Alfheimr | — | draw, restore, buff, grantTraits, choose | skyboundArt | expressible |
| `10414110` | Ewiyar, Wind Personified | fanfare | ep | skyboundArt | expressible |
| `10414120` | Yuel & Societte, Dancing Duo | fanfare, superEvolve | damage, crest, repeat | — | expressible |
| `10421110` | Randall, Feet Fighter | — | grantTraits, mode:enhance | — | expressible |
| `10421120` | Arthur, Staunch Dragon | evolve | summon | — | expressible |
| `10421130` | Mordred, Illusory Lion | evolve | summon | — | expressible |
| `10422110` | Aglovale, Lord of Frost | fanfare | damage | — | expressible |
| `10422120` | Feather, Bombastic Brawler | — | — | — | expressible |
| `10422130` | Fiorito, Muscles in Bloom | — | — | — | expressible |
| `10423110` | Golden Knight, True King's Blade | fanfare | damage, restore, choose, mode:enhance | — | expressible |
| `10423310` | Knightly Ardor | — | restore, buff, grantTraits, pp, choose | — | expressible |
| `10424110` | Zeta & Bea, Crimson and Blue | fanfare | summon, grantTraits, mode:enhance | — | expressible |
| `10424120` | Seofon, Leader of the Eternals | fanfare | evolve | skyboundArt | expressible |
| `10431110` | Philosophia, Cryptic Sophist | fanfare | draw | — | expressible |
| `10431120` | Suframare, Wandering Tutor | evolve, endOfTurn | grantTraits, spellboostHand | — | expressible |
| `10431310` | Rune Portal | — | damage, restore | — | expressible |
| `10432110` | Ezecrain, Portent of Vengeance | fanfare | damage, counter | — | expressible |
| `10432120` | Mireille & Risette, Penitent Duo | fanfare | summon, evolve, pay | — | expressible |
| `10432310` | Unleashed | — | draw, damage, choose | — | expressible |
| `10433110` | Elmott, Remembrance Aflame | fanfare, superEvolve | damage, removeAbilities, crest | — | expressible |
| `10433310` | Alchemic Flare | — | damage, counter | skyboundArt | expressible |
| `10434110` | Wamdus, Water Personified | fanfare, superEvolve, spellboost | damage, buff, grantTraits, spellboostHand, choose | — | expressible |
| `10434120` | Cagliostro, Genius Alchemist | fanfare | addToHand, evolve, crest, counter | skyboundArt | expressible |
| `10441110` | Joel, Wave Chaser | — | — | — | expressible |
| `10441120` | Mari, Meg's Bestie | endOfTurn, zone:hand | buff, cost | — | expressible |
| `10441310` | Crescent Tube Ride | endOfTurn | buff, crest | — | expressible |
| `10442110` | Izmir, Frigid Fate | fanfare, anyEvolve | damage, evolve | — | expressible |
| `10442120` | Mugen, Steel-Bodied Honesty | fanfare, superEvolve | grantTraits, destroy | skyboundArt | expressible |
| `10442310` | Maximum Love Bomb | — | damage, grantTraits | — | expressible |
| `10443110` | Meg, Girl Next Door | fanfare, enter/when | grantTraits | skyboundArt | expressible |
| `10443310` | Primal Beast Absorption | — | addToHand, banish | — | expressible |
| `10444110` | Wilnas, Flame Personified | fanfare, evolve | damage, replicate | — | expressible |
| `10444120` | Zooey, Ally of the World | fanfare | grantTraits, leaderModifier, mode:enhance | — | expressible |
| `10451110` | Almeida, Headstrong Miner | — | buff, evolve, mode:enhance | — | expressible |
| `10451120` | Vaseraga, Unyielding Scythe | lastWords | summon, damage | — | expressible |
| `10451310` | Valiant Edge | — | damage, crest | — | expressible |
| `10452110` | Nezha, Soaring War God | endOfTurn | damage | — | expressible |
| `10452120` | Satyr, Open-Hearted Rover | fanfare | evolve | evolved | expressible |
| `10452130` | Baal, Elemental Resonance | fanfare | damage, buff, choose | — | expressible |
| `10453110` | Nehan, Dispenser of Samsara | fanfare | damage, evolve | — | expressible |
| `10453310` | Corruption | — | buff, destroy | skyboundArt | expressible |
| `10454110` | Fediel, Darkness Personified | fanfare, endOfTurn | buff, evolve, pay, reanimate | — | expressible |
| `10454120` | Belial, Archangel of Cunning | fanfare, superEvolve | damage, crest | skyboundArt | expressible |
| `10461110` | Troue, Heroic Visionary | engage | grantTraits | — | expressible |
| `10461120` | Lamretta, Sisterly Shepherd | evolve, endOfTurn | damage, grantTraits | evolved | expressible |
| `10461210` | Awed and Inspired | engage | draw, destroy, transform | — | expressible |
| `10462110` | Sara, Graphos's Chosen | evolve | buff, destroy, mode:enhance | — | expressible |
| `10462120` | Sophia, Zeyen Priestess | fanfare, superEvolve | summon, grantTraits | — | expressible |
| `10462210` | Skyfaring Vessel | engage, zone:hand | destroy, evolve, cost | — | expressible |
| `10463110` | Tikoh, Asclepian Surgeon | evolve, engage | damage, restore | — | expressible |
| `10463210` | De La Fille's Gleaming Gems | engage | draw, destroy, choose | — | expressible |
| `10464110` | Galleon, Earth Personified | endOfTurn | evolve | — | expressible |
| `10464120` | Vira, Luminous Primal Knight | fanfare | banish | skyboundArt | expressible |
| `10471110` | Sho, Reborn Night King | fanfare | grantTraits | — | expressible |
| `10471120` | Tsubasa, Blazing Gearcyclist | fanfare | — | skyboundArt | expressible |
| `10471130` | Isaac, Congenial Engineer | lastWords | addToHand | — | expressible |
| `10472110` | Eustace, Howl of Thunder | fanfare, clash | damage, evolve | skyboundArt | expressible |
| `10472120` | Ilsa, Brutal Drill Sergeant | fanfare | damage, choose, repeat | — | expressible |
| `10472310` | Stone Breaker | — | damage, repeat | — | expressible |
| `10473110` | Cassius, Sky-Yearning Arrival | fanfare, lastWords | addToHand, damage | — | expressible |
| `10473310` | Chaos Legion | — | damage | skyboundArt | expressible |
| `10474110` | Lu Woh, Light Personified | fanfare | damage, buff, repeat, crest | skyboundArt | expressible |
| `10474120` | Beelzebub, Supreme King | fanfare | damage, removeAbilities, leaderModifier | — | expressible |
| `10501110` | Monster Litterateur | fanfare | buff | — | expressible |
| `10502110` | Goddess of Starlight | evolve | addToHand, discard | — | expressible |
| `10502120` | Behemoth General | evolve | destroy | — | expressible |
| `10503210` | World of Games | lastWords | draw | — | expressible |
| `10503310` | Fate of the World | — | draw, damage, destroy, mode:enhance | — | expressible |
| `10504110` | Getenou, Eightfold Glory | fanfare | draw, discard, choose | — | expressible |
| `10511110` | Prudent Tanuki | evolve | draw | — | expressible |
| `10511120` | Battledore Woodsmaiden | fanfare, evolve, enter/when | summon, damage, replicate | — | expressible |
| `10511310` | Flight of the Swarmpetal | — | addToHand, damage | — | expressible |
| `10512110` | Flowering Friendship | fanfare | summon, evolve | combo | expressible |
| `10512120` | Fairy Beastwhisperer | — | — | — | expressible |
| `10512310` | Quiet Encouragement | — | damage | combo | expressible |
| `10513110` | Spirited Skipper | fanfare, evolve, superEvolve | summon, grantTraits, replicate | — | expressible |
| `10513310` | Grace of the Swarmpetal | — | draw | — | expressible |
| `10514110` | Wolfraud, Skybound Hanged Man | fanfare, evolve, superEvolve | addToHand, discard, cost | — | expressible |
| `10514120` | Miroku, Swarmpetal | fanfare, evolve | addToHand, damage, pp, replicate, choose | — | expressible |
| `10521110` | Altruistic Aristocrat | fanfare | restore, discard | — | expressible |
| `10521120` | Smoke-Shrouded Beauty | fanfare, evolve | addToHand, buff, grantTraits | — | expressible |
| `10521310` | Extravagance of the Goldbloom | — | damage, discard, repeat | — | expressible |
| `10522110` | Swift Staffmaster | fanfare | draw, restore, cost | — | expressible |
| `10522120` | Amphibian Goldmuncher | evolve, endOfTurn | addToHand, damage | — | expressible |
| `10522310` | Serenity's Shield | — | summon, mode:enhance | — | expressible |
| `10523110` | Unmoving Tactician | superEvolve, endOfTurn | summon, buff | — | expressible |
| `10523310` | Splendor of the Goldbloom | — | addToHand, mode:enhance | — | expressible |
| `10524110` | Oluon, Raging Chariot | endOfTurn | damage, repeat | evolved | expressible |
| `10524120` | Unkei, Goldbloom | fanfare, superEvolve | addToHand, banish, crest | — | expressible |
| `10531110` | Terraforming Wizard | fanfare, superEvolve | summon, counter | — | expressible |
| `10531120` | Waterbending Charmwielder | fanfare | damage, spellboostHand, repeat | — | expressible |
| `10531310` | Metamorphosis of the Dawnblossom | — | draw, discard | — | expressible |
| `10532110` | Insomniac Witch | fanfare, evolve | destroy, crest | — | expressible |
| `10532120` | Woodsong Haikumaster | fanfare, lastWords, spellboost | draw, cost, spellboostHand | — | expressible |
| `10532310` | Kitty Cunning | — | summon, restore, counter, pay, choose | — | expressible |
| `10533110` | Emperor of Elements | fanfare, enter/when, superEvolve | summon, evolve, pay, grantTraits | — | expressible |
| `10533310` | Grandeur of the Dawnblossom | — | transform | — | expressible |
| `10534110` | Lhynkal, Wandering Fool | fanfare, superEvolve | addToDeck, crest | — | expressible |
| `10534120` | Ara, Dawnblossom | fanfare, evolve, spellboost | damage, transform, cost | — | expressible |
| `10541110` | Springwell Steward | evolve, superEvolve | damage | — | expressible |
| `10541120` | Stormy Shamisen Shredder | fanfare, enter/when | summon, restore | — | expressible |
| `10541310` | Blade of the Crestpetal | — | draw, damage | — | expressible |
| `10542110` | Ironmace Dragoon | fanfare | summon, damage | — | expressible |
| `10542120` | Jellyfish Dancer | fanfare, enter/when | addToHand, grantTraits | — | expressible |
| `10542310` | Roar of Prominence | — | damage | — | expressible |
| `10543110` | Ruinbringer | superEvolve | damage, banish | — | expressible |
| `10543310` | Sloth of the Crestpetal | — | damage, repeat | overflow | expressible |
| `10544110` | Erntz, Governing Justice | evolve, endOfTurn | damage, restore, grantTraits | evolved | expressible |
| `10544120` | Yube, Crestpetal | fanfare, evolve | summon, discard, crest, pp | — | expressible |
| `10551110` | Support Wolf | — | buff, grantTraits, mode:enhance | — | expressible |
| `10551120` | Crimson Soulmancer | fanfare, evolve | reanimate, replicate | — | expressible |
| `10551310` | Valor of the Nightblossom | — | addToDeck, damage | — | expressible |
| `10552110` | Fickle Necromancer | fanfare, evolve | summon | — | expressible |
| `10552120` | Friendly Blue Ogre | fanfare, evolve | draw, grantTraits, replicate | — | expressible |
| `10552310` | Tyrannical Fists | — | damage | — | expressible |
| `10553110` | Lifestealer | fanfare, evolve | damage, restore, transform | — | expressible |
| `10553310` | Rigor of the Nightblossom | — | crest | — | expressible |
| `10554110` | Milteo & Luzen | fanfare, anyEvolve, anySuperEvolve | destroy, crest, reanimate | — | expressible |
| `10554120` | Shakdoh, Nightblossom | fanfare, superEvolve | draw, damage, returnToDeck, replicate, repeat | — | expressible |
| `10561110` | Prescient Priestess | fanfare, evolve | damage, replicate | — | expressible |
| `10561120` | Bouquet Believer | — | draw, grantTraits, mode:enhance | turnOwner | expressible |
| `10561310` | Malice of the Mistbloom | — | draw, returnToDeck | — | expressible |
| `10562110` | Immovable Paladin | fanfare | summon | — | expressible |
| `10562120` | Desperate Shrinemouse | fanfare, evolve | draw, damage, replicate | turnOwner | expressible |
| `10562210` | Protective Shell | engage | draw, destroy | — | expressible |
| `10563110` | Saint of Rehabilitation | fanfare, evolve, superEvolve | summon, restore, replicate | turnOwner | expressible |
| `10563210` | Resolve of the Mistbloom | fanfare, engage | draw, damage, destroy, returnToDeck | — | expressible |
| `10564110` | Sofina, Inspiring Strength | fanfare, endOfTurn | buff, evolve, choose | evolved | expressible |
| `10564120` | Kukishiro, Mistbloom | fanfare | draw, returnToDeck, crest | — | expressible |
| `10571110` | Marionette Master | fanfare | summon, grantTraits, mode:enhance | — | expressible |
| `10571120` | Flowering Artisan | fanfare | draw, damage | — | expressible |
| `10571310` | Light of the Dewdrop | — | draw | — | expressible |
| `10572110` | New-Age Cartographer | fanfare, superEvolve | addToHand, summon | — | expressible |
| `10572120` | Lunar Bunny | — | evolve | — | expressible |
| `10572310` | Resurrection Tuner | — | addToHand, discard | — | expressible |
| `10573110` | Neuron Disrupter | fanfare, lastWords | draw | — | expressible |
| `10573310` | Sincerity of the Dewdrop | — | transform | — | expressible |
| `10574110` | Slaus, Revolving Wheel of Fortune | startOfTurn, endOfTurn | restore, buff, banish, cost, crest, choose | evolved | expressible |
| `10574120` | Imari, Dewdrop | fanfare, superEvolve | summon, draw, discard | evolved | expressible |
| `10601110` | Muddled Onlooker | lastWords | damage | — | expressible |
| `10601120` | Disrupted Commoner | fanfare | destroy | — | expressible |
| `10602210` | Encroached World | engage | transform | — | expressible |
| `10603110` | Beast Lost to the Dark | fanfare | choose | — | expressible |
| `10603210` | Dark Dimensions | endOfTurn | damage | — | expressible |
| `10604110` | Omegotep, the Dreaded One | fanfare, superEvolve | damage, buff, destroy, pp, replicate, choose | — | expressible |
| `10611110` | Motherly Forestdweller | fanfare, evolve | addToHand, summon | — | expressible |
| `10611120` | Monkey of Paradise | fanfare | evolve | combo | expressible |
| `10611310` | Advent of the Eld Lance | — | summon, damage | — | expressible |
| `10612110` | Kindly Executor | fanfare | addToHand | — | expressible |
| `10612120` | Howling Wolfman | — | — | — | expressible |
| `10612310` | Floral Offering | zone:hand | draw, cost | — | expressible |
| `10613110` | Merciful Attendant | fanfare | summon, restore | — | expressible |
| `10613310` | Nurturing Eld Lance | — | summon, destroy, choose | — | expressible |
| `10614110` | Althenia, Nurturing Bloom | fanfare, superEvolve | summon, destroy | — | expressible |
| `10614120` | Sathanid, Eld Lance | fanfare | addToHand, damage, counter, pay | — | expressible |
| `10621110` | Fearless Soldier | — | buff, mode:enhance | — | expressible |
| `10621120` | Idle Maid | fanfare | draw, returnToDeck | — | expressible |
| `10621310` | Advent of the Eld Sword | — | summon, buff, mode:enhance | — | expressible |
| `10622110` | Loyal Guard | evolve | damage, buff, mode:enhance | — | expressible |
| `10622120` | Navy Cat | fanfare | destroy | — | expressible |
| `10622310` | Majestic Conquest | — | crest, mode:enhance | — | expressible |
| `10623110` | Heartless Strategist | fanfare | addToHand, destroy, pp, mode:enhance | — | expressible |
| `10623310` | Ruthless Eld Sword | — | draw, damage, choose, mode:enhance | — | expressible |
| `10624110` | Noel IV, Ruthless Warlord | fanfare, superEvolve | summon, buff, grantTraits, mode:enhance | — | expressible |
| `10624120` | Yidmetra, Eld Sword | fanfare, evolve | addToHand, buff, counter, pay | — | expressible |
| `10631110` | Crystalspawn | — | — | — | expressible |
| `10631120` | Daydream Librarian | fanfare, superEvolve | summon, grantTraits | — | expressible |
| `10631310` | Advent of the Eld Crystals | — | summon | — | expressible |
| `10632110` | Enraptured Student | fanfare, enter/when | summon, restore | — | expressible |
| `10632120` | Adventurous Grimoire | lastWords | summon, spellboostHand, mode:enhance | — | expressible |
| `10632310` | Reaved Order | — | draw, destroy | — | expressible |
| `10633110` | Spellbound Professor | fanfare, evolve | summon, buff | — | expressible |
| `10633310` | Bewitching Eld Crystals | — | summon, buff, grantTraits, choose, mode:enhance | — | expressible |
| `10634110` | Shymm, Love Bewitched | fanfare, superEvolve | summon, crest | — | expressible |
| `10634120` | Calge-Danthla, Eld Crystals | fanfare, evolve, enter/when, zone:hand | addToHand, summon, grantTraits, cost | — | expressible |
| `10641110` | Resolute Dragonewt | fanfare, lastWords | draw, discard | — | expressible |
| `10641120` | Fruitfish | lastWords | summon, restore, mode:enhance | — | expressible |
| `10641310` | Advent of the Eld Blades | discarded | addToHand, buff, cost | — | expressible |
| `10642110` | Decisive Swordmaster | fanfare | discard | — | expressible |
| `10642120` | Spiked Dragon | anyEvolve, endOfTurn | damage, evolve | — | expressible |
| `10642310` | Spilling Red | — | destroy, discard | — | expressible |
| `10643110` | Impeding Pugilist | fanfare, evolve | damage, discard, replicate | — | expressible |
| `10643310` | Beheading Eld Blades | discarded | addToHand, damage, cost | — | expressible |
| `10644110` | Sagatsumatsu, Fair Beheader | fanfare | addToHand, discard | — | expressible |
| `10644120` | Vorlalai, Eld Blades | evolve, superEvolve, discarded | addToHand, summon | — | expressible |
| `10651110` | Reverent Demon | lastWords | draw, damage | — | expressible |
| `10651120` | Ghost Dodger | lastWords | addToHand | — | expressible |
| `10651310` | Advent of the Eld Sight | — | draw, restore, pay | — | expressible |
| `10652110` | Yearnful Necromancer | — | reanimate, mode:enhance | — | expressible |
| `10652120` | Devilish Heartbreaker | evolve | damage, grantTraits, mode:enhance | — | expressible |
| `10652310` | Allure of the Mightiest | — | summon, banish | — | expressible |
| `10653110` | Deprived Destroyer | fanfare, anyEvolve | summon, destroy, evolve | — | expressible |
| `10653310` | Depletive Eld Sight | — | damage, ep, choose | — | expressible |
| `10654110` | Armes, Depletive Demon | superEvolve, clash | grantTraits, destroy | — | expressible |
| `10654120` | Bibatii, Eld Sight | fanfare, anyEvolve | addToHand, evolve, pay | — | expressible |
| `10661110` | Prostrating Coward | lastWords, enter/when | summon, restore, mode:crystallize | — | expressible |
| `10661210` | Unholy Water | lastWords, engage | draw, destroy | — | expressible |
| `10661310` | Advent of the Eld Tome | — | draw | — | expressible |
| `10662110` | Venerating Dyer | lastWords | summon, mode:crystallize | — | expressible |
| `10662120` | Pegasus Rider | fanfare, evolve | summon, replicate | — | expressible |
| `10662210` | Scripture of Salvation | lastWords | draw, damage, restore | — | expressible |
| `10663110` | Worshipful Crusader | fanfare, lastWords, evolve | summon, destroy, mode:crystallize | — | expressible |
| `10663210` | Sublime Eld Tome | fanfare, lastWords | summon, destroy, pp | — | expressible |
| `10664110` | Kandima, Sublime Hatred | fanfare, lastWords, superEvolve | summon, damage, destroy | — | expressible |
| `10664120` | Lyanthoth, Eld Tome | fanfare, endOfTurn | addToHand, destroy, counter, pay | — | expressible |
| `10671110` | Shoddy Plaything | fanfare | summon, draw, mode:accelerate | — | expressible |
| `10671120` | Brilliant Inventor | fanfare | summon, grantTraits | — | expressible |
| `10671310` | Advent of the Eld Axe | — | draw, damage | — | expressible |
| `10672110` | Substandard Puppet | fanfare | summon, evolve, mode:accelerate | — | expressible |
| `10672120` | Timid Pioneer | fanfare | banish | — | expressible |
| `10672310` | Myriad Designs | — | summon, buff | — | expressible |
| `10673110` | Ludicrous Ordnance | fanfare, evolve, endOfTurn | summon, damage, mode:accelerate | — | expressible |
| `10673310` | Unfeeling Eld Axe | enter/when, zone:hand | damage, evolve, cost | — | expressible |
| `10674110` | Camiscilla, Unfeeling Heart | fanfare, superEvolve, enter/when | summon, damage, evolve | — | expressible |
| `10674120` | Yog-Zentha, Eld Axe | fanfare | addToHand | — | expressible |
| `10701110` | Altaro Superfan | evolve | draw | — | expressible |
| `10701310` | Tears of Degradation | — | banish | — | expressible |
| `10702110` | Intrepid Newshound | lastWords, superEvolve | summon, draw | — | expressible |
| `10703110` | Hedonistic Socialite | fanfare | damage, discard | — | expressible |
| `10703210` | City of Babelon | engage, endOfTurn | damage, restore, destroy, discard, sequence | — | expressible |
| `10704110` | Illamrita, Designated Target | lastWords, strike, followerStrike, endOfTurn | grantTraits, banish, crest | — | expressible |
| `10704120` | Altaro, Mayor of Babelon | endOfTurn | draw | — | expressible |
| `10711110` | Macrobear | fanfare | summon | — | expressible |
| `10711120` | Elven Trapper | fanfare | addToHand, returnToHand, returnToDeck | — | expressible |
| `10711310` | Cognitive Shift | — | draw, returnToDeck | — | expressible |
| `10712110` | Virewind Fencer | fanfare | grantTraits | combo | expressible |
| `10712120` | Hawkeyed Tactician | fanfare, evolve | damage, counter, replicate | — | expressible |
| `10712310` | Minimized Anxiety | — | restore, crest | combo | expressible |
| `10713110` | Frostbow Sniper | fanfare, endOfTurn | draw, damage | combo | expressible |
| `10713310` | Magnified Malice | — | damage, crest | combo | expressible |
| `10714110` | Thestae, Anathema of Distortion | fanfare, evolve | crest, counter | — | expressible |
| `10714120` | Great Hart of the Glacial Realm | fanfare, superEvolve, endOfTurn | addToHand, damage, crest | — | expressible |
| `10721110` | Bombastic Bombardier | fanfare, zone:hand | damage, cost | — | expressible |
| `10721120` | High-Strung Liaison | fanfare | addToHand, summon | — | expressible |
| `10721310` | Measured Attunement | — | damage, grantTraits | rally | expressible |
| `10722110` | Sharp-Eared Operative | lastWords, evolve | summon, damage | — | expressible |
| `10722120` | Metronomic Medic | fanfare, evolve | summon, draw, damage | — | expressible |
| `10722310` | Orchestrated Silence | — | addToHand, grantTraits | rally | expressible |
| `10723110` | Knellclaw Lieutenant | fanfare | summon, buff, grantTraits, choose | — | expressible |
| `10723310` | Caesura al Fine | — | damage | rally | expressible |
| `10724110` | Gildaria, Anathema of Attunement | fanfare, anyEvolve, enter/when | summon, grantTraits, evolve, crest | rally, turnOwner | expressible |
| `10724120` | Cesar, Accordant Major | fanfare, superEvolve | summon, buff, grantTraits, destroy | — | expressible |
| `10731110` | Dainty Horror | fanfare | evolve, pay | — | expressible |
| `10731120` | Little Beastie | fanfare, evolve | damage, counter, replicate | — | expressible |
| `10731310` | Heel, My Dearie | zone:hand | draw, cost, counter, pay | — | expressible |
| `10732110` | Charming Monster | lastWords, superEvolve | summon, counter, pay | — | expressible |
| `10732120` | Pretty Predator | fanfare | counter | — | expressible |
| `10732310` | Haphazard Snacking | — | damage, counter, pay, choose | — | expressible |
| `10733110` | Sweet Abomination | fanfare, evolve | draw, damage, pay, replicate, choose | — | expressible |
| `10733310` | Bottomless Gluttony | zone:hand | destroy, cost, counter, pay | — | expressible |
| `10734110` | Lilanthim, Anathema of Predation | fanfare, evolve | destroy, crest, pay | — | expressible |
| `10734120` | Beloved Masterpiece | fanfare, lastWords, superEvolve | summon, damage, pay | — | expressible |
| `10741110` | Dragonewt Promoter | — | summon, mode:enhance | — | expressible |
| `10741120` | Carrier Wyvern | fanfare, evolve | buff | — | expressible |
| `10741310` | Apathetic Gaze | — | transform | — | expressible |
| `10742110` | Gallant Gatekeeper | fanfare | destroy | — | expressible |
| `10742120` | Draconic Part-Timer | fanfare, endOfTurn | restore, evolve | evolved | expressible |
| `10742310` | Lazing Flame | — | draw, restore | overflow | expressible |
| `10743110` | Dragonewt Pathfinder | fanfare | grantTraits, destroy, evolve, choose | — | expressible |
| `10743310` | Blackflame Deluge | — | damage | — | expressible |
| `10744110` | Burnite, Anathema of Ash | fanfare, superEvolve | damage, crest | — | expressible |
| `10744120` | Dragon's Vale Elder | fanfare, superEvolve | summon, crest | — | expressible |
| `10751110` | Lulumi, Vamp on the Keys | lastWords | addToHand | — | expressible |
| `10751120` | Raz, Demon on the Drums | lastWords, evolve | summon, damage | — | expressible |
| `10751310` | Soul Tuning | — | draw, buff | — | expressible |
| `10752110` | Highwire Feline | fanfare, evolve | summon, damage, replicate | — | expressible |
| `10752120` | Juggler Corvid | fanfare | destroy, reanimate | — | expressible |
| `10752310` | Harmony of Youth | — | summon, evolve | — | expressible |
| `10753110` | Beastmaster Bones | fanfare, superEvolve, enter/when | summon, grantTraits, destroy | — | expressible |
| `10753310` | Hark to the Night Song | — | damage, pay | — | expressible |
| `10754110` | Adahime, Anathema of Death | fanfare, superEvolve, enter/when | summon, buff, grantTraits | — | expressible |
| `10754120` | Macmillan, Reaper of Ceremonies | fanfare, enter/when | summon, damage, buff, grantTraits, pay | turnOwner | expressible |
| `10761110` | Reverend of Finance | fanfare, lastWords | summon, draw | — | expressible |
| `10761120` | Missionary of Recruitment | fanfare, evolve | draw, damage | — | expressible |
| `10761210` | Earrings of Sunlight | fanfare, engage | draw, destroy, returnToDeck, replicate | — | expressible |
| `10762110` | Sister of Strategic Development | fanfare | damage | — | expressible |
| `10762120` | Holy Hawk of Communications | fanfare | restore, banish | — | expressible |
| `10762210` | Timepiece of Perfection | engage | damage, destroy, mode:enhance | — | expressible |
| `10763110` | Deacon of Security | fanfare, lastWords | restore, grantTraits, evolve | — | expressible |
| `10763210` | Trident of Eroding Tides | fanfare, engage | damage, destroy | — | expressible |
| `10764110` | Rodeo, Anathema of Adjudication | fanfare, evolve | summon | — | expressible |
| `10764120` | Initia, Chief Ordination Officer | fanfare, superEvolve | restore, banish, replicate | — | expressible |
| `10771110` | Brusque Barkeep | evolve, enter/when | summon, restore | — | expressible |
| `10771120` | Beat Breaker | fanfare | summon | — | expressible |
| `10771310` | Freerunning | — | addToHand, choose | — | expressible |
| `10772110` | Cool Courier | fanfare, evolve | addToHand, replicate | — | expressible |
| `10772120` | Audacious Artist | fanfare | summon, destroy | — | expressible |
| `10772310` | Blink Step | — | buff | — | expressible |
| `10773110` | Brazen Broadcaster | fanfare, enter/when | summon, grantTraits, mode:enhance | — | expressible |
| `10773310` | Warp Slash | — | damage | — | expressible |
| `10774110` | Scarlet, Anathema of Dislocation | fanfare | damage | — | expressible |
| `10774120` | Myuu, Hot on His Heels | evolve, superEvolve, enter/when | summon, damage, grantTraits | — | expressible |
| `10801110` | Hamsa, Sculpted Divinity | evolve | buff | — | expressible |
| `10801120` | Reina, Timeless Wanderer | fanfare | ep | — | expressible |
| `10802110` | Alfied, Squire of Joy | fanfare, evolve | damage, grantTraits | — | expressible |
| `10802310` | Legacy of the Brave | — | addToHand, draw | — | expressible |
| `10803110` | Aika, Elegy of Loss | fanfare, evolve | addToHand, replicate | — | expressible |
| `10803310` | Wills United | — | damage, buff, reanimate, choose | — | expressible |
| `10804110` | Alabaster Bahamut | fanfare | banish, choose | — | expressible |
| `10804120` | Olivia, Proud Dark Angel | fanfare | — | — | expressible |
| `10811110` | Marlone, Scales of the Past | fanfare | destroy | — | expressible |
| `10811120` | Citrus, Heretical Hermit | fanfare, evolve | summon, replicate | — | expressible |
| `10811130` | Moelle, Gloomy Maiden | fanfare | draw, returnToDeck | — | expressible |
| `10812110` | Ruflet, Primeval Fairy | lastWords | addToHand, summon | — | expressible |
| `10812120` | Lycoris, Barbs of Passion | fanfare | summon | — | expressible |
| `10812310` | Peaceful Solitude | — | restore, destroy | — | expressible |
| `10813110` | Michelle, Kind Mindreader | fanfare | summon, grantTraits | — | expressible |
| `10813310` | Curiosity Abounds | — | summon, buff | — | expressible |
| `10814110` | Setus & Maisha, Bladerights | fanfare | buff, destroy | — | expressible |
| `10814120` | Tia, Eternal Crystalian | — | addToHand, buff, mode:enhance | — | expressible |
| `10821110` | Naht & Vince, Force and Order | fanfare, superEvolve | summon, damage, replicate | — | expressible |
| `10821120` | Shaili, Prowling Assassin | evolve | grantTraits | — | expressible |
| `10821130` | Sasha, Knight Everlasting | fanfare, evolve | summon, grantTraits | — | expressible |
| `10822110` | Katze, Magical Thief | evolve | addToHand, damage | — | expressible |
| `10822120` | Oda Nobunaga | fanfare | damage | — | expressible |
| `10822310` | Shared Existence | — | summon, buff, mode:enhance | — | expressible |
| `10823110` | Okita Souji | fanfare, strike, followerStrike | damage, evolve | evolved | expressible |
| `10823310` | Slice of Domesticity | — | damage, restore, choose | — | expressible |
| `10824110` | Bunny & Baron, Fate's Bullet | fanfare, evolve | addToHand, summon, damage | rally | expressible |
| `10824120` | Mars, Conflagrant Commander | fanfare, superEvolve, enter/when | summon, buff, grantTraits | — | expressible |
| `10831110` | Meowskers, Roly-Poly Mk II & Djeana | fanfare, evolve | damage, spellboostHand, replicate | — | expressible |
| `10831120` | Poppy, Mysterian Secretary | fanfare | addToHand | — | expressible |
| `10831310` | Stormy Blast | spellboost | damage | — | expressible |
| `10832110` | Sammy & Marie, Flowers of Joy | fanfare, spellboost | draw, cost | — | expressible |
| `10832310` | Harmonious Meal | — | restore, spellboostHand | — | expressible |
| `10832320` | Earth-Shattering Bolt | — | addToHand, damage, pay | — | expressible |
| `10833110` | Tico, Mysterian Spellcrafter | fanfare, evolve, superEvolve | addToHand, cost, crest | — | expressible |
| `10833310` | Amethyst's Naptime | spellboost | draw, restore, pp | — | expressible |
| `10834110` | Tetra & Ladica, Forest BFFs | fanfare, spellboost | addToHand | — | expressible |
| `10834120` | Ginger, Disastrous Word | fanfare, evolve, enter/when | summon, grantTraits, spellboostHand | — | expressible |
| `10841110` | Gido, Leader of the Pack | fanfare | evolve | — | expressible |
| `10841120` | Sandstorm Watchdragon | lastWords | draw | — | expressible |
| `10841130` | Spirit of Wadatsumi | fanfare, evolve | addToHand, crest | — | expressible |
| `10842110` | Reef & Lolo, Serene Sirens | fanfare, endOfTurn | addToHand, summon | — | expressible |
| `10842120` | Kimika, Cook of Happiness | fanfare, evolve | draw, restore, discard, replicate | — | expressible |
| `10842310` | Art of Decay | — | damage | — | expressible |
| `10843110` | Giada, Peerless Flame of War | strike | grantTraits | — | expressible |
| `10843310` | Ephemeral Foxfire | — | addToDeck, draw, damage | overflow | expressible |
| `10844110` | Drache & Aluzard, Burning Blood | fanfare, lastWords | evolve, crest | — | expressible |
| `10844120` | Lumiore & Argente, Shining Wings | fanfare, superEvolve | draw, damage, discard, mode:accelerate | — | expressible |
| `10851110` | Anisage, Clear Resolve | — | — | — | expressible |
| `10851120` | Lilith, Devilish Cutie | lastWords, strike | addToHand, damage | — | expressible |
| `10851130` | Limil, Devilish Bunny | fanfare, evolve | summon, replicate | — | expressible |
| `10852110` | Fiole, Devilish Matriarch | fanfare, enter/when | summon, grantTraits | — | expressible |
| `10852120` | Marsha, Dark Knight | fanfare, evolve | damage, replicate | — | expressible |
| `10852310` | Bittersweet Departures | — | damage, restore, counter | — | expressible |
| `10853110` | Suzy, Sincere Hexcaster | fanfare, evolve | buff | — | expressible |
| `10853310` | Ebb and Flow | — | draw, returnToDeck | — | expressible |
| `10854110` | Itsurugi & Taketsumi, Brothers | fanfare, evolve | draw, damage, restore, pp, ep, choose | — | expressible |
| `10854120` | Ceres, Liminal Rose | fanfare, clash, endOfTurn | damage, restore, cost, pay | — | expressible |
| `10861110` | Lilium, Witch of the Tomes | lastWords, evolve | draw, damage, removeAbilities | — | expressible |
| `10861120` | Theresa, Ergon Priestess | fanfare | summon, buff, grantTraits | — | expressible |
| `10861130` | Grant, Hunter of Undeath | fanfare, evolve | destroy, replicate | — | expressible |
| `10862110` | Edeth, Voice of Heaven | lastWords, superEvolve | summon, destroy | — | expressible |
| `10862120` | Viche, Abyssal Researcher | zone:hand | cost | — | expressible |
| `10862310` | Lingering Threat | — | banish, mode:enhance | — | expressible |
| `10863110` | Colette, Holy Exorcist | fanfare, anyEvolve | damage, evolve, repeat | evolved | expressible |
| `10863210` | Academy Hijinks | endOfTurn | draw, restore | evolved | expressible |
| `10864110` | Verdilia & Castelle, Sisters | fanfare, superEvolve | summon, crest | — | expressible |
| `10864120` | Zoe, Dazzling Hope | fanfare, evolve | damage, restore, crest, choose | — | expressible |
| `10871110` | Kratos, Everyday Joy | lastWords | summon | — | expressible |
| `10871120` | Leona, Overbearing Guardian | superEvolve | grantTraits | — | expressible |
| `10871130` | Zerk, Artifact Manipulator | fanfare | addToHand | — | expressible |
| `10872110` | Layla, Artificial Gift of Life | lastWords | addToHand | — | expressible |
| `10872120` | Lazuli, Gateway Connector | fanfare | addToHand | — | expressible |
| `10872310` | Unsullied Days | — | draw, restore | — | expressible |
| `10873110` | Miriam, Reciprocator | fanfare | summon, destroy | — | expressible |
| `10873310` | The Journey Ahead | — | damage, ep | — | expressible |
| `10874110` | Asher & Lydia, Paths Beyond | fanfare, anyEvolve | grantTraits, destroy, evolve, mode:enhance | — | expressible |
| `10874120` | Eudie, Your Dependable Mentor | fanfare, evolve | addToHand, evolve | — | expressible |
| `10901110` | Jailor of Antiquity | fanfare | damage, mode:accelerate | — | expressible |
| `10901310` | Initiation of Rebirth | — | draw | — | expressible |
| `10902110` | Blade Angel | fanfare | buff | — | expressible |
| `10903110` | Warden of Selflessness | fanfare, evolve | addToHand, damage, pp | — | expressible |
| `10903210` | Azvaldt, Penitentiary of Chaos | lastWords, endOfTurn | summon, buff, destroy | — | expressible |
| `10904110` | Zerael, Sundered Rebirth | fanfare, invoke/invoked, endOfTurn, zone:deck | damage, invoke | — | expressible |
| `10911110` | Sprouting Initiate | fanfare | draw | combo | expressible |
| `10911120` | Jungle Youth | — | — | — | expressible |
| `10911210` | Trap in the Woods | enter/when | destroy | — | expressible |
| `10912110` | Leafshadow Assassin | fanfare | addToHand, grantTraits | combo | expressible |
| `10912120` | Primate Plotters | fanfare, evolve | addToHand, replicate | — | expressible |
| `10912310` | Verdant Ring Kindred | — | addToHand, damage, choose | combo | expressible |
| `10913110` | Virid Lieutenant | fanfare, evolve | draw, buff, grantTraits | combo | expressible |
| `10913310` | Crimson Incense | endOfTurn, zone:hand | draw, destroy, cost | combo | expressible |
| `10914110` | Magachiyo, Aromatic Convict | fanfare, superEvolve | damage, grantTraits | combo | expressible |
| `10914120` | Hien, Redolent Revenant | fanfare, lastWords, zone:hand | summon, damage, cost | — | expressible |
| `10921110` | Open-Sea Scout | fanfare, evolve | addToHand, summon | — | expressible |
| `10921120` | Kindred Cavalrywoman | — | — | — | expressible |
| `10921310` | Phalanx | — | summon, grantTraits, mode:enhance | — | expressible |
| `10922110` | Whirlpool Gunner | fanfare | addToHand, summon | — | expressible |
| `10922120` | Ferocious Commander | fanfare | summon, buff, grantTraits, mode:enhance | — | expressible |
| `10922310` | Severed Ties | — | addToHand, damage, cost | — | expressible |
| `10923110` | Roughwater First Mate | fanfare, evolve, superEvolve | addToHand, summon, damage, replicate | — | expressible |
| `10923310` | L'Age d'Or | — | summon, damage, mode:enhance | — | expressible |
| `10924110` | Barbaros, Rebellious Convict | fanfare | summon | — | expressible |
| `10924120` | Beltezore, Valorous Revenant | — | — | — | expressible |
| `10931110` | Obsessed Test Subject | enter/when | buff | — | expressible |
| `10931120` | Key Spirit | fanfare, evolve, spellboost | damage, repeat | — | expressible |
| `10931310` | Miscalculated Experiment | — | addToHand | — | expressible |
| `10932110` | Enamored Researcher | fanfare, evolve | summon, grantTraits, mode:enhance | — | expressible |
| `10932120` | Noble Philosopher | fanfare | draw, returnToDeck | — | expressible |
| `10932310` | Humane Love | — | addToHand, summon, buff | — | expressible |
| `10933110` | Ecstatic Scholar | fanfare, superEvolve, fused | summon, draw, grantTraits | wasFused | expressible |
| `10933310` | Obsidian Raven | — | summon, damage, repeat | — | expressible |
| `10934110` | Sephie, Maven Convict | fanfare, superEvolve, fused | summon, pp, crest, pay | — | expressible |
| `10934120` | Phylene, Cleansing Revenant | spellboost | cost | — | expressible |
| `10941110` | Ripper-Clawed Thief | fanfare, lastWords | addToHand, grantTraits | — | expressible |
| `10941120` | Cave Dragon | fanfare | evolve | overflow | expressible |
| `10941310` | Drake Whelp's Tantrum | — | summon, damage, mode:enhance | — | expressible |
| `10942110` | High-Spirited Marauder | strike | buff | — | expressible |
| `10942120` | Dragonfolk Butler | fanfare, evolve | restore, buff, pp | — | expressible |
| `10942310` | Parting Jaws | — | damage, discard | — | expressible |
| `10943110` | Barren-Earth Tyrant | fanfare, evolve | summon, damage | — | expressible |
| `10943310` | Artiglio | — | damage | — | expressible |
| `10944110` | Antemaria, Piercing Convict | fanfare | grantTraits | — | expressible |
| `10944120` | Normagdala, Ravening Revenant | fanfare, evolve | draw, restore, buff, replicate, choose | — | expressible |
| `10951110` | Ruthless Blitzer | fanfare | damage | — | expressible |
| `10951120` | Netherworld Lieutenant | lastWords | summon, buff, grantTraits | — | expressible |
| `10951310` | Spooky Surprise | — | summon | — | expressible |
| `10952110` | Void Colonel | lastWords | summon, restore, destroy, mode:crystallize | — | expressible |
| `10952120` | Sparkly Demoness | fanfare | damage, destroy | — | expressible |
| `10952310` | Chains of the Past | — | damage, mode:enhance | — | expressible |
| `10953110` | Rampaging Commander | fanfare, superEvolve | draw, damage | — | expressible |
| `10953310` | Reaper's Due | lastWords | summon | — | expressible |
| `10954110` | Istyndet vs. Mitilykket | fanfare, superEvolve | damage, crest, reanimate, repeat | — | expressible |
| `10954120` | Garodeth vs. Zeth | fanfare, endOfTurn, zone:hand | damage, grantTraits, cost, choose | — | expressible |
| `10961110` | Follower of the Tenets | — | evolve | turnOwner | expressible |
| `10961120` | Peryton | fanfare | summon | — | expressible |
| `10961210` | Roaring Basilica | lastWords, engage | summon, damage | — | expressible |
| `10962110` | Agent of the Testaments | fanfare, endOfTurn | restore, grantTraits | — | expressible |
| `10962120` | Miraculous Al-mi'raj | lastWords, engage | summon, mode:crystallize | — | expressible |
| `10962310` | Vow of Devotion | — | damage, restore, choose | — | expressible |
| `10963110` | Executor of the Vow | fanfare, superEvolve | restore, destroy, replicate | turnOwner | expressible |
| `10963210` | Juratio | fanfare, engage | draw, restore, destroy | — | expressible |
| `10964110` | Erralde, Signet Convict | fanfare, evolve | destroy, crest | — | expressible |
| `10964120` | Omerio, Winged Revenant | evolve | summon, damage, restore, destroy, sequence | — | expressible |
| `10971110` | Bluerust Underling | fanfare | damage | — | expressible |
| `10971120` | Twindrone Engineer | fanfare, evolve | summon, replicate | — | expressible |
| `10971310` | Dimensional Selection | — | summon, damage, choose | — | expressible |
| `10972110` | Ironwork Bodyguard | fanfare | damage, restore | — | expressible |
| `10972120` | Blade Puppeteer | fanfare, enter/when | summon, damage | — | expressible |
| `10972310` | Disgraceful Banishment | — | draw, discard | — | expressible |
| `10973110` | Steelforged Right Hand | fanfare | grantTraits, destroy | — | expressible |
| `10973310` | Soulforge | — | destroy | — | expressible |
| `10974110` | Cutthroat, Fluxblade Convict | evolve | draw, crest | — | expressible |
| `10974120` | Aizeden, Killshot Revenant | fanfare, superEvolve, enter/when | summon, destroy, replicate | — | expressible |
| `11001110` | Exias, Angel of Love | fanfare | addToHand | — | expressible |
| `11002110` | Dynames, Angel of Piety | fanfare, evolve | addToHand, damage, replicate | — | expressible |
| `11002210` | Scene of Deicide | endOfTurn | summon, banish | — | expressible |
| `11003110` | Kyrios, Angel of Aspiration | fanfare | addToHand, damage | — | expressible |
| `11003210` | Nacreheim, Utopian World | engage, when | draw, restore, pay | — | expressible |
| `11004110` | Rezeal, Goddess of Nacreheim | fanfare, superEvolve | damage, crest | — | expressible |
| `11011110` | Debonair Dogsitter | fanfare, evolve | summon, restore | — | expressible |
| `11011120` | Wolf Pack Lackey | fanfare, evolve | summon, replicate | — | expressible |
| `11011310` | Natural Reincarnation | fanfare | summon, evolve, mode:enhance | — | expressible |
| `11012110` | Inquiring Mischief | enter/when | buff | — | expressible |
| `11012120` | Garden Elf | endOfTurn | addToHand | — | expressible |
| `11012310` | Untamed Testimony | fanfare | summon, crest | — | expressible |
| `11013110` | Sleuth's Best Friend | fanfare, evolve | summon | — | expressible |
| `11013310` | Nosche's Interrogation | fanfare | addToHand, damage, grantTraits | — | expressible |
| `11014110` | Nosche, Theriophone Detective | fanfare, superEvolve | summon, buff | — | expressible |
| `11014120` | Heartening Hyphae | fanfare, superEvolve | summon, draw, replicate, repeat | — | expressible |
| `11021110` | Guileless Newsie | when, lastWords | summon, buff, swapStats, mode:enhance | — | expressible |
| `11021120` | Bejeweled Lady | fanfare, when | addToHand, damage | — | expressible |
| `11021310` | Onward, Charge! | fanfare | summon, grantTraits, evolve | — | expressible |
| `11022110` | Cheeky Architect | when, fanfare, evolve | summon, damage, buff, swapStats | — | expressible |
| `11022120` | Errant Knight | fanfare, superEvolve | banish, replicate | — | expressible |
| `11022310` | Dichotomous Forensics | fanfare | damage | engagedClueAmuletThisTurn | expressible |
| `11023110` | Placid Dilettante | when, fanfare, evolve | summon, buff, swapStats, setStats, grantTraits | — | expressible |
| `11023310` | No Life's Cross-Examination | fanfare | summon | engagedClueAmuletThisTurn | expressible |
| `11024110` | No Life, Dichotomous Detective | when, fanfare | summon, buff, swapStats, grantTraits | — | expressible |
| `11024120` | Almaelys, Affluent Strategist | fanfare, evolve, superEvolve | addToHand, crest | — | expressible |
| `11031110` | Dedicated Aide | fanfare, when | summon, buff | — | expressible |
| `11031120` | Wily Witch | fanfare | damage, counter, pay, choose | — | expressible |
| `11031310` | Atelier Relocation | fanfare | summon, grantTraits, mode:enhance | — | expressible |
| `11032110` | Leisurely Attendant | when, fanfare | summon, restore, cost | — | expressible |
| `11032120` | Ruler of Tempests | fanfare, enter/when, evolve | summon, damage, pay, replicate | — | expressible |
| `11032310` | Discerning Melody | fanfare | summon, damage | engagedAmuletThisTurn | expressible |
| `11033110` | Dramatic Assistant | fanfare, when, evolve | summon, damage, pp | — | expressible |
| `11033310` | Noeinhowell's Interrogation | fanfare | addToHand, crest | — | expressible |
| `11034110` | Noeinhowell, Hymnodic Detective | fanfare, when, evolve | summon, damage, crest | — | expressible |
| `11034120` | Infernal Chimera | fanfare | damage, counter | — | expressible |
| `11041110` | Obliviationist Marauder | lastWords | addToHand | — | expressible |
| `11041120` | Freezing Icenewt | fanfare | damage, buff, mode:enhance | — | expressible |
| `11041310` | Dance of the Waterwyrm | fanfare | draw, restore | overflow | expressible |
| `11042110` | Obliviationist Smuggler | fanfare | addToHand, destroy | — | expressible |
| `11042120` | Dragonewt Scout | strike | evolve | — | expressible |
| `11042310` | Collection Manifest | fanfare | draw, damage, discard | — | expressible |
| `11043110` | Obliviationist Mugger | fanfare, evolve | damage, discard | — | expressible |
| `11043310` | Bird's-Eye View | fanfare | choose, addToHand, summon, damage, buff | — | expressible |
| `11044110` | Leizaut, Calamity of Obliviation | fanfare | damage, banish, discard | — | expressible |
| `11044120` | Jerva, Wyrm Unyielding | fanfare, superEvolve | damage, grantTraits, leaderModifier | — | expressible |
| `11051110` | Diligent Undertaker | lastWords | addToHand, summon | — | expressible |
| `11051120` | Vengeful Capra | lastWords | damage | — | expressible |
| `11051310` | Runaway Souls | fanfare | addToHand | — | expressible |
| `11052110` | Solemn Gravekeeper | fanfare, when, evolve | summon, buff, grantTraits | turnOwner | expressible |
| `11052120` | Restive Centaur | strike | damage, pay | — | expressible |
| `11052310` | Last Will and Testament | fanfare | addToHand, summon | — | expressible |
| `11053110` | Attending Amanuensis | fanfare, when, superEvolve | summon, restore, grantTraits, replicate | turnOwner | expressible |
| `11053310` | Nocturne's Interrogation | fanfare | damage, banish | — | expressible |
| `11054110` | Nocturne, Postmortem Detective | fanfare, when, evolve | addToHand, summon, buff, grantTraits | turnOwner | expressible |
| `11054120` | Gremory, Doom Dispeller | lastWords, evolve | draw, crest, pay | — | expressible |
| `11061110` | Desolationist Refiner | lastWords | addToHand | — | expressible |
| `11061120` | Combative Monk | strike | buff, grantTraits | — | expressible |
| `11061310` | Solitary Cultivation | fanfare | buff, grantTraits | — | expressible |
| `11062110` | Desolationist Tamer | fanfare, evolve | addToHand, pp | — | expressible |
| `11062120` | Winged Accordionist | fanfare, evolve | summon, buff | — | expressible |
| `11062310` | Destructive Propagation | fanfare | summon, mode:enhance | — | expressible |
| `11063110` | Desolationist Rehabilitator | fanfare, superEvolve | summon, draw, restore, banish | — | expressible |
| `11063310` | Fruitless Testimony | fanfare | summon, damage, crest, choose | — | expressible |
| `11064110` | Lapinette, Calamity of Desolation | fanfare, evolve, superEvolve | summon, banish, crest | — | expressible |
| `11064120` | Parareligious Idol | when, evolve | summon, banish | turnOwner | expressible |
| `11071110` | Extinctionist Majordomo | lastWords | addToHand | — | expressible |
| `11071120` | Otherworldly Intruder | — | — | — | expressible |
| `11071310` | Incohesive Construction | fanfare | addToHand, grantTraits | — | expressible |
| `11072110` | Extinctionist Socialite | fanfare, when, evolve | addToHand, draw, damage | — | expressible |
| `11072120` | Bestial Beamcannoneer | fanfare | summon | — | expressible |
| `11072310` | Hand of Extinction | fused, fanfare | summon, damage | wasFused | expressible |
| `11073110` | Extinctionist Dandy | fanfare, when | addToHand, restore, destroy | — | expressible |
| `11073310` | Calamity in Custody | fused, fanfare | summon, restore, destroy, pay | — | expressible |
| `11074110` | Lineage, Calamity of Extinction | fused, fanfare | summon, leaderModifier, destroy | wasFused | expressible |
| `11074120` | Dimensional Wanderer | when, lastWords, superEvolve | grantTraits, crest | — | expressible |
| `11101110` | Delivery Goblin Mage | lastWords | draw | — | expressible |
| `11101310` | Escort Mission | — | buff | — | expressible |
| `11102110` | Rosso, Seraph of Charity | fanfare, evolve | summon, grantTraits | — | expressible |
| `11102310` | Cupid Strike | — | damage | — | expressible |
| `11103110` | Feena, Super Cute Santa | fanfare, evolve | damage, summon, replicate, mode:enhance | — | expressible |
| `11103310` | Stealthy Snack Break | — | summon, crest, choose | — | expressible |
| `11104110` | Alice, Wonderland Festival | fanfare, evolve | transform, crest | — | expressible |
| `11104120` | Gabriel, Charitable Angel | when | grantTraits, buff, sequence | — | expressible |
| `11111110` | Fledgling Fashionista | fanfare, evolve | addToHand | — | expressible |
| `11111120` | Sparkling Treant | lastWords | damage | — | expressible |
| `11111310` | Path of Scales | fanfare | crest | — | expressible |
| `11112110` | Midwinter Leaf Man | fanfare | grantTraits | — | expressible |
| `11112120` | Reindeer Candlebearer | enhance | summon, mode:enhance | — | expressible |
| `11112310` | Nomadic Lessons | fanfare | draw, damage | — | expressible |
| `11113110` | Lily, Niveous Nostalgia | fanfare, when, evolve | addToHand, summon, buff, grantTraits | — | expressible |
| `11113310` | Deck the Tree | fanfare | draw, returnToHand | combo | expressible |
| `11114110` | Rayne, Illuminated Smith | fanfare, evolve, superEvolve | summon, evolve, crest | — | expressible |
| `11114120` | Piercye, Queen of Beauty | fanfare, when | draw, damage, pp | — | expressible |
| `11121110` | Charitable Thief | fanfare | addToHand | — | expressible |
| `11121120` | Jolly Pugilist | fanfare | draw, restore | — | expressible |
| `11121310` | Weapon Appraisal | fanfare, enhance | addToHand, draw, mode:enhance | — | expressible |
| `11122110` | Floating Scout | fanfare, enhance | summon, mode:enhance | — | expressible |
| `11122120` | Lucius, Blizzard Blade | fanfare, when, enhance | summon, draw, evolve, mode:enhance | — | expressible |
| `11122310` | Sneaky, Sneaky | fanfare | summon, destroy | — | expressible |
| `11123110` | Teena, Hoarfrost Blaze | enhance | addToHand, pp, mode:enhance | — | expressible |
| `11123310` | Monika's Taste Test | fanfare, enhance | summon, buff, evolve, mode:enhance | — | expressible |
| `11124110` | Albert, Frosted Lightning | enhance | summon, damage, mode:enhance | — | expressible |
| `11124120` | Lecia & Nano, Twilight Gifts | evolve, enhance | summon, crest, mode:enhance | — | expressible |
| `11131110` | Sprite Charmer | spellboost, fanfare, lastWords | summon, spellboostHand | — | expressible |
| `11131120` | Snowman Conjurer | fanfare, endOfTurn, evolve | summon, spellboostHand | — | expressible |
| `11131310` | Mirage Strike | spellboost, fanfare | destroy, cost | — | expressible |
| `11132110` | Glorious Witch | fanfare, superEvolve | summon, buff | — | expressible |
| `11132120` | Frozen Fae Owl | fanfare, evolve | draw, spellboostHand, replicate | — | expressible |
| `11132310` | Walking on Water | spellboost, fanfare | grantTraits, cost | — | expressible |
| `11133110` | Melvie, Starry Princess | lastWords, superEvolve | draw, restore, counter, pay | — | expressible |
| `11133310` | Flurrying Guidance | spellboost, fanfare | summon | — | expressible |
| `11134110` | Bergent, Destructive Festival | fanfare, evolve | summon, grantTribes, crest | — | expressible |
| `11134120` | Daria, Polar Ascension | spellboost, fanfare | draw, returnToDeck, cost, spellboostHand, repeat | — | expressible |
| `11141110` | Frost Dragon | fanfare | draw, damage | — | expressible |
| `11141120` | Mermaid of the Deep | fanfare, evolve | summon, buff | — | expressible |
| `11141310` | Let Sleeping Dragons Lie | — | summon, grantTraits | overflow | expressible |
| `11142110` | Dragonwear Craftsman | fanfare, evolve | replicate, pp | — | expressible |
| `11142120` | Zell, Mistralreader | fanfare, evolve | draw, damage | overflow | expressible |
| `11142310` | Fierce Landing | — | summon, damage | — | expressible |
| `11143110` | Eyfa, Mistralrider | fanfare | summon | overflow | expressible |
| `11143310` | Gifts of Fellowship | — | cost | — | expressible |
| `11144110` | Fennie, Legendary Phoenix | fanfare | damage, cost | costLte | expressible |
| `11144120` | Filene, Whitefrost Cheer | fanfare, evolve | summon, mode:crystallize, damage, destroy | overflow | expressible |
| `11151110` | Snowball Scamps | fanfare, lastWords | damage | — | expressible |
| `11151120` | Fiend of the Frozen Depths | fanfare | destroy | — | expressible |
| `11151310` | Bladebound | — | damage | — | expressible |
| `11152110` | Seductive Spideress | fanfare, evolve | damage, grantTraits | — | expressible |
| `11152120` | Almina, Santa Trainee | fanfare, evolve | draw, summon | leaderTakenDamageThisTurn | expressible |
| `11152310` | Monstrous Resurrection | — | damage, reanimate | — | expressible |
| `11153110` | Nhilm & Hejve, Wishful Twins | strike | damage, grantTraits | — | expressible |
| `11153310` | Hellhound's Snow Day | — | summon | leaderTakenDamageThisTurn | expressible |
| `11154110` | Vania, Moonlit Princess | fanfare, superEvolve, evolve | damage, crest | — | expressible |
| `11154120` | Cerberus, Festive Hellfire | fanfare, evolve | addToHand, damage | — | expressible |
| `11161110` | Snowbound Sprinter | fanfare | summon | — | expressible |
| `11161120` | Lightfooted Reindeer | — | buff, grantTraits, mode:enhance | — | expressible |
| `11161310` | Blessing of the Fount | — | restore, draw, mode:enhance | — | expressible |
| `11162110` | Crafty Merchant | fanfare, when | restore, damage | turnOwner | expressible |
| `11162120` | Priest of the Holy Cudgel | fanfare | banish | — | expressible |
| `11162310` | Punishment from Above | — | destroy | — | expressible |
| `11163110` | Unica, Festival Dancer | endOfTurn | restore, mode:enhance | evolved | expressible |
| `11163310` | Refined Baking | — | returnToDeck, crest | — | expressible |
| `11164110` | Elana, Winter Prayer | evolve, superEvolve | summon, restore | — | expressible |
| `11164120` | Aether, Wings of Snow White | fanfare, evolve | draw, damage | — | expressible |
| `11171110` | Festival Pup | fanfare | buff | — | expressible |
| `11171120` | Resting Mechanic | fanfare, evolve | addToHand, summon | — | expressible |
| `11171310` | Imprudent Excavation | — | summon | — | expressible |
| `11172110` | Frozen Puppeteer | fanfare, evolve | addToHand, summon, grantTraits | — | expressible |
| `11172120` | Carnelia, Devoted Heart | fanfare, superEvolve | addToHand, summon, grantTraits | — | expressible |
| `11172310` | Puppet Mass Production | — | addToHand | — | expressible |
| `11173110` | Lazuli, Warmth Connector | — | draw, evolve, cost, mode:enhance | — | expressible |
| `11173310` | Innocent Shopping Spree | — | damage, restore | — | expressible |
| `11174110` | Orchis & Zwei, Wintry Hearts | fanfare, superEvolve | addToHand, summon, grantTraits, crest | — | expressible |
| `11174120` | Vesha, Herald of Tranquility | fanfare, lastWords, endOfTurn | summon, destroy, discard | — | expressible |
| `90001120` | Frosty Snowman | — | — | — | expressible |
| `90001130` | Snow Knight | — | — | — | expressible |
| `90001140` | Wild Snowman | — | — | — | expressible |
| `90001210` | Divine Evidence | engage | draw, pay | — | expressible |
| `90011110` | Fairy | — | — | — | expressible |
| `90011120` | Springbloom Fairy | endOfTurn | evolve | — | expressible |
| `90011310` | Deepwood Bounty | — | restore | — | expressible |
| `90014110` | Eve, Blade of Crystalia | — | — | — | expressible |
| `90014330` | Depths of the Eld Lance | — | evolve | — | expressible |
| `90021110` | Knight | — | — | — | expressible |
| `90021120` | Steelclad Knight | — | — | — | expressible |
| `90021130` | Naht's Henchman | — | — | — | expressible |
| `90021210` | Dread Pirate's Flag | lastWords | damage | — | expressible |
| `90021310` | Gilded Blade | — | damage | — | expressible |
| `90021320` | Gilded Goblet | — | restore | — | expressible |
| `90021330` | Gilded Boots | — | buff, grantTraits | — | expressible |
| `90021340` | Gilded Necklace | — | buff, grantTraits | — | expressible |
| `90021350` | Glittering Gold | — | draw, damage, choose | — | expressible |
| `90022110` | Wretch | — | — | — | expressible |
| `90024320` | Depths of the Eld Sword | — | damage, mode:enhance | — | expressible |
| `90024330` | Desperados' Shot | — | damage, repeat | — | expressible |
| `90031110` | Clay Golem | — | — | — | expressible |
| `90031120` | Guardian Golem | — | — | — | expressible |
| `90031210` | Magic Sediment | engage | counter | — | expressible |
| `90031310` | Mysterian Missile | — | damage | — | expressible |
| `90034320` | Ars Magna | — | damage, restore | — | expressible |
| `90034330` | Depths of the Eld Crystals | — | summon, damage, restore, counter | — | expressible |
| `90034340` | Delta Cannon | — | damage | — | expressible |
| `90034350` | Send 'Em Packing | — | grantTraits | — | expressible |
| `90041110` | Fire Drake Whelp | — | — | — | expressible |
| `90041120` | Vastwing Dragon | — | — | — | expressible |
| `90041130` | Majestic Megalorca | — | — | — | expressible |
| `90044330` | Depths of the Eld Blades | discarded | damage, restore | — | expressible |
| `90051110` | Skeleton | — | — | — | expressible |
| `90051120` | Bat | — | — | — | expressible |
| `90051130` | Ghost | endOfTurn | banish | — | expressible |
| `90051140` | Rotting Zombie | lastWords | summon | — | expressible |
| `90054330` | Depths of the Eld Sight | — | draw | — | expressible |
| `90061110` | Holy Falcon | — | — | — | expressible |
| `90061120` | Holyflame Tiger | — | — | — | expressible |
| `90061130` | Regal Falcon | — | — | — | expressible |
| `90061140` | Bunnies of Desolation | enter/when, lastWords | damage, banish, evolve | — | expressible |
| `90064210` | Rings of Moonlight | endOfTurn | damage | — | expressible |
| `90064220` | Elana's Prayer | when | buff | turnOwner | expressible |
| `90064320` | Depths of the Eld Tome | — | addToHand, damage, destroy | — | expressible |
| `90071110` | Puppet | — | destroy | — | expressible |
| `90071120` | Enhanced Puppet | — | destroy | — | expressible |
| `90071130` | Analyzing Artifact | enter/when | draw | — | expressible |
| `90071140` | Ancient Artifact | — | — | — | expressible |
| `90071150` | Mystic Artifact | — | — | — | expressible |
| `90071160` | Radiant Artifact | — | — | — | expressible |
| `90071210` | Gear of Ambition | fused | transform | — | expressible |
| `90071220` | Gear of Remembrance | fused | transform | — | expressible |
| `90072110` | Striker Artifact | fused | transform | — | expressible |
| `90072120` | Fortifier Artifact | fused | transform | — | expressible |
| `90073110` | Ominous Artifact α | fused, endOfTurn | restore, transform | wasFused | expressible |
| `90073120` | Ominous Artifact β | endOfTurn | damage | — | expressible |
| `90073130` | Ominous Artifact γ | endOfTurn | damage | — | expressible |
| `90074110` | Masterwork Artifact Ω | fanfare | damage, restore | — | expressible |
| `90074140` | Imari's Little Buddies | — | — | — | expressible |
| `90074150` | Warden of the Trigger | lastWords | restore | — | expressible |
| `90074320` | Depths of the Eld Axe | — | addToHand, cost | — | expressible |

## Crests / Faith

| id | name | triggers | ops/combinators | conditions | status |
|---|---|---|---|---|---|
| `crest:10404110` | Crest: Sandalphon, Primarch Successor | endOfTurn | restore | — | expressible |
| `crest:10412310` | Crest: Starry Sky | lastWords | addToHand, damage | — | expressible |
| `crest:10414120` | Crest: Yuel & Societte, Dancing Duo | — | evolve | — | expressible |
| `crest:10433110` | Crest: Elmott, Remembrance Aflame | startOfTurn | damage | — | expressible |
| `crest:10434120` | Crest: Cagliostro, Genius Alchemist | startOfTurn | addToHand, pay | — | expressible |
| `crest:10441310` | Crest: Crescent Tube Ride | endOfTurn | buff | — | expressible |
| `crest:10451310` | Crest: Valiant Edge | endOfTurn | damage, restore | — | expressible |
| `crest:10453310` | Crest: Corruption | endOfTurn | damage | — | expressible |
| `crest:10454120` | Crest: Belial, Archangel of Cunning | lastWords | damage | — | expressible |
| `crest:10474110` | Crest: Lu Woh, Light Personified | — | buff | — | expressible |
| `crest:10524120` | Crest: Unkei, Goldbloom | endOfTurn | addToHand | — | expressible |
| `crest:10532110` | Crest: Insomniac Witch | lastWords | damage | — | expressible |
| `crest:10534110` | Crest: Lhynkal, Wandering Fool | enter/when | leaderModifier | — | expressible |
| `crest:10544120` | Crest: Yube, Crestpetal | — | addToHand, buff | — | expressible |
| `crest:10553310` | Crest: Rigor of the Nightblossom | endOfTurn | summon, draw, grantTraits | — | expressible |
| `crest:10554110` | Crest: Milteo & Luzen | static, when | evolve | — | expressible |
| `crest:10564120` | Crest: Kukishiro, Mistbloom | — | summon, draw | turnOwner | expressible |
| `crest:10574110` | Crest: Slaus, Revolving Wheel of Fortune | startOfTurn | damage, buff, cost, choose | — | expressible |
| `crest:10622310` | Crest: Majestic Conquest | — | summon | — | expressible |
| `crest:10634110` | Crest: Shymm, Love Bewitched | — | buff | — | expressible |
| `crest:10704110` | Crest: Illamrita, Designated Target | lastWords | summon, evolve | — | expressible |
| `crest:10712310` | Crest: Minimized Anxiety | lastWords | addToHand | — | expressible |
| `crest:10713310` | Crest: Magnified Malice | lastWords | addToHand | — | expressible |
| `crest:10714110` | Crest: Thestae, Anathema of Distortion | endOfTurn | buff | combo | expressible |
| `crest:10714120` | Crest: Great Hart of the Glacial Realm | endOfTurn | addToHand | combo | expressible |
| `crest:10724110` | Crest: Gildaria, Anathema of Attunement | enter/when | damage | turnOwner | expressible |
| `crest:10734110` | Crest: Lilanthim, Anathema of Predation | — | summon, evolve | — | expressible |
| `crest:10744110` | Crest: Burnite, Anathema of Ash | startOfTurn | damage | — | expressible |
| `crest:10744120` | Crest: Dragon's Vale Elder | endOfTurn | summon | — | expressible |
| `crest:10833110` | Crest: Tico, Mysterian Spellcrafter | — | damage | — | expressible |
| `crest:10841130` | Crest: Spirit of Wadatsumi | enter/when | buff | — | expressible |
| `crest:10844110` | Crest: Drache & Aluzard, Burning Blood | lastWords | addToHand, cost | — | expressible |
| `crest:10864110` | Crest: Verdilia & Castelle, Sisters | — | grantTraits | — | expressible |
| `crest:10864120` | Crest: Zoe, Dazzling Hope | lastWords | summon, evolve | — | expressible |
| `crest:10934110` | Crest: Sephie, Maven Convict | enter/when | grantTraits | — | expressible |
| `crest:10954110` | Crest: Istyndet vs. Mitilykket | lastWords, endOfTurn | destroy | — | expressible |
| `crest:10964110` | Crest: Erralde, Signet Convict | endOfTurn | damage, restore | — | expressible |
| `crest:10974110` | Crest: Cutthroat, Fluxblade Convict | — | evolve | — | expressible |
| `crest:11004110` | Crest: Rezeal, Goddess of Nacreheim | when | summon, grantTraits, grantAbility | — | expressible |
| `crest:11012310` | Crest: Untamed Testimony | startOfTurn | summon | — | expressible |
| `crest:11024120` | Crest: Almaelys, Affluent Strategist | endOfTurn | addToHand, cost, sequence | — | expressible |
| `crest:11033310` | Crest: Noeinhowell's Interrogation | when | damage, restore, destroy, ep, sequence | — | expressible |
| `crest:11034110` | Crest: Noeinhowell, Hymnodic Detective | when | pp | — | expressible |
| `crest:11054120` | Crest: Gremory, Doom Dispeller | endOfTurn | counter | — | expressible |
| `crest:11063310` | Crest: Fruitless Testimony | startOfTurn | addToHand, restore | — | expressible |
| `crest:11064110` | Crest: Lapinette, Calamity of Desolation | startOfTurn | summon | — | expressible |
| `crest:11074120` | Crest: Dimensional Wanderer | when, lastWords | summon | — | expressible |
| `crest:11103310` | Crest: Stealthy Snack Break | — | restore | turnOwner | expressible |
| `crest:11104110` | Crest: Alice, Wonderland Festival | — | buff, ep | turnOwner | expressible |
| `crest:11111310` | Crest: Path of Scales | endOfTurn | buff | — | expressible |
| `crest:11114110` | Crest: Rayne, Illuminated Smith | lastWords | summon, grantTraits, evolve | — | expressible |
| `crest:11124120` | Crest: Lecia & Nano, Twilight Gifts | when, endOfTurn | damage | — | expressible |
| `crest:11134110` | Crest: Bergent, Destructive Festival | when, startOfTurn | summon, buff, grantTribes | — | expressible |
| `crest:11154110` | Crest: Vania, Moonlit Princess | when | summon, grantTraits | turnOwner | expressible |
| `crest:11163310` | Crest: Refined Baking | endOfTurn | draw, restore | — | expressible |
| `crest:11174110` | Crest: Orchis & Zwei, Wintry Hearts | when | grantTraits | — | expressible |
| `faith:10614120` | Faith: Sathanid, Eld Lance | — | counter | — | expressible |
| `faith:10624120` | Faith: Yidmetra, Eld Sword | — | counter | — | expressible |
| `faith:10634120` | Faith: Calge-Danthla, Eld Crystals | enter/when | counter | — | expressible |
| `faith:10664120` | Faith: Lyanthoth, Eld Tome | — | counter | — | expressible |
| `faith:90034330` | Faith: Depths of the Eld Crystals | enter/when | counter | — | expressible |

## Totals

- rows: 793 (set-11 Neutral + Haven + Forest + Sword + Rune + Dragon + Abyss + Portal + tokens + crests/faith as listed)
- expressible: 793
- needs: 0
- question: 0

## Regenerating the id list


The pool is derived from the committed Cygames catalog:

```bash
python3 tools/list-pool.py
```

Expected: 516 rotation + 58 reachable tokens + 40 Crest + 5 Faith = 573 + 51 (set-10 parts 2+3 add Bunnies + 8 crests; class cards already in the 516). Re-derived from `cards/official/catalog.json` (2026-10-31 fetch after set 10 / Deicide in Nacreheim).

`tools/coverage-check.py` (CI) walks every row's official `skill_text` (or crest/faith specific-effect text) in that catalog and asserts the ops/conditions columns contain the verbs listed in `tools/coverage_lib.py`.


# Deck lists (`oracle/decks/`)

Named pools live in `POOLS.json`. Sidecars: `POOLS.json`, `meta-pool.json` (meta refresh provenance).

## `pro` pool (tournament lists)

Three public lists from **RAGE Shadowverse Japan Championship 2026 Season 3** grand finals (**2026-10-25**), same card set as the current `meta` lists:

| Stem | Player |
|------|--------|
| `pro-forest-lind` | Lind (Forest) |
| `pro-portal-lind` | Lind (Portalcraft) |
| `pro-sword-maya` | Maya (Swordcraft) |

These decks are **not** in the `all` pool (that set is frozen for engine identity goldens). The site deck menu only offers Rotation-legal lists, so these `pro` lists (set 4 cards) are no longer in the menu; the files stay for tests, tools, and recorded games.

**Mulligan:** there is no fitted `h0-mullcards-v1` table for these fingerprints — lookup returns `None` and the bot uses search alone during mulligan. That is intentional.

Refresh `meta` with `py/meta_decks.py` without removing `pro-*`, `wgp-*`, `s11-*`, or `s11bot-*` files; the script preserves the `pro`, `wgp`, `s11`, `s11new`, and `s11bot` pools in `POOLS.json`.

## `wgp` pool (World Grand Prix 2026)

Fourteen public lists from the **World Grand Prix 2026** (10 and 12 December 2026), one typical list for each of the 14 deck types among the 92 lists of the tournament. With set 10, set 4 left Rotation. These decks are **not** in the `all` pool.

Stormy Blast is printed twice (`10131320` and `10831310`, same card); the arena's decks use `10831310`.

| file | list of | lists of this type at the tournament |
|------|---------|--------------------------------------|
| `wgp-forest-combo` | Akisu (Grand Finals) | 28 |
| `wgp-rune-test-subject` | jinokko (Day 1) | 16 |
| `wgp-haven-bunny` | SHO (Day 1) | 11 |
| `wgp-dragon-ramp` | RyoRyo (Grand Finals) | 8 |
| `wgp-portal-fusion` | MRG glory (Day 1) | 6 |
| `wgp-rune-dawnblossom` | lichking (Grand Finals) | 4 |
| `wgp-abyss-midrange` | Akisu (Grand Finals) | 4 |
| `wgp-sword-pirate` | TK Rag (Day 1) | 4 |
| `wgp-rune-earth` | Beita (Grand Finals) | 4 |
| `wgp-forest-tempo` | Beita (Grand Finals) | 3 |
| `wgp-portal-artifact` | BeCuz (Day 1) | 1 |
| `wgp-rune-chimera` | TK Rag (Day 1) | 1 |
| `wgp-portal-highlander` | VL Mattsu (Day 1) | 1 |
| `wgp-rune-spell` | REV vsai (Day 1) | 1 |

The site deck menu only offers Rotation-legal lists. After set 5 left Rotation, these `wgp` lists with set-5 cards left the menu; the files stay for tests, tools, and recorded games.

## `s11` pool (Winterfest Wonders, set 11)

Twenty-four public lists from the official deck portal after the 2026-12-24 release (collected 2026-12-24 to 2026-12-26), one typical list for each deck type that is played now. These decks are **not** in the `all` pool. Pool `s11new` holds three newer lists that are also **not** in `all` (one collected 2026-12-29, two from the bot search of 2026-12-30).

Since **2026-12-29** the site deck menu shows the `s11new` list for Fennie Dragon instead of the 26 December version, because that list is only 30 of 40 cards the same as what people publish or play now. The original `s11-dragon-fennie` file stays for engine tests, goldens, the bot mulligan table, and saved matches.

| file | label | in | out |
|------|-------|----|-----|
| `s11-dragon-fennie-1229` | Fennie Dragon | 3 Kimika, 2 Dragonewt Promoter, 2 Frost Dragon, 2 Fierce Landing, 1 Vorlalai | 3 Dynames, 3 Obliviationist Mugger, 2 Alabaster Bahamut, 1 Exias, 1 Sagatsumatsu |

The site menu is pool `s11` first (labels below, no suffix; Fennie Dragon uses the `s11new` file), then pool `s11bot` (labels below, `(bot)` suffix), then remaining Rotation-legal `wgp` lists, then the rest as today. The default deck for both players is the first menu entry (`s11-sword-enhance`).

| file | label | share of the published lists |
|------|-------|------------------------------|
| `s11-sword-enhance` | Enhance Sword | 16.1 % |
| `s11-rune-spell` | Spell Rune | 10.0 % |
| `s11-haven-elana` | Elana Haven | 9.7 % |
| `s11-abyss-vania` | Aggro Vania Abyss | 9.6 % |
| `s11-dragon-fennie` | Fennie Dragon | 8.2 % |
| `s11-portal-puppet-artifact` | Puppet Artifact Portal | 7.5 % |
| `s11-forest-tempo` | Tempo Forest | 5.2 % |
| `s11-portal-puppet` | Puppet Portal | 4.1 % |
| `s11-portal-fusion` | Fusion Portal | 4.0 % |
| `s11-portal-cutthroat` | Cutthroat Portal | 3.2 % |
| `s11-haven-bunny` | Bunny Haven | 2.3 % |
| `s11-forest-alice` | Alice Forest | 1.8 % |
| `s11-abyss-midrange` | Midrange Abyss | 1.7 % |
| `s11-haven-amulet` | Amulet Haven | 1.7 % |
| `s11-forest-combo` | Combo Forest | 1.5 % |
| `s11-abyss-snow` | Snow Abyss | 1.5 % |
| `s11-dragon-aggro` | Aggro Dragon | 1.2 % |
| `s11-forest-evolve` | Evolve Forest | 1.1 % |
| `s11-sword-clue` | Clue Sword | 1.0 % |
| `s11-sword-pirate` | Pirate Sword | 1.0 % |
| `s11-rune-test-subject` | Test Subject Rune | 0.9 % |
| `s11-sword-rally` | Rally Sword | 0.8 % |
| `s11-rune-earth` | Earth Rune | 0.8 % |
| `s11-dragon-discard` | Discard Dragon | 0.6 % |

## `s11bot` pool (found by the bot, set 11)

Twelve lists from the bot's own deck search on **2026-12-27**: a model of the strength of all lists of a class, learned from practice games, that goes uphill card by card; the winners were played by a stronger bot on the same deals against the best published list of their type. They are a snapshot of the first days of the set. These decks are **not** in the `all` pool.

Since **2026-12-30** the site deck menu shows newer `s11new` lists for Verdilia Haven and Midrange Sword instead of the 27 December bot versions, from a second bot search weighted against the Japanese tier list of that day. The original `s11bot-haven-verdilia` and `s11bot-sword-midrange` files stay for engine tests and saved matches.

Since **2027-01-02** the pool also has `s11bot-abyss-vania-aggro`: the fast Vania deck that people play (`s11-abyss-vania`), made better by games between stronger bots. In: 3 Feena, 2 Devious Lesser Mummy, 2 Lulumi, 1 Itsurugi & Taketsumi, 1 Chains of the Past, 1 Gremory. Out: 3 Lilith, Enchanting Succubus, 3 Seductive Spideress, 2 Bladebound, 2 Hellhound's Snow Day. From that day on the fast lists are called "Aggro Vania Abyss" in the menu, because they share only 25 of 40 cards with `s11bot-abyss-vania` and have other good and bad matchups.

The same day a deck search that plays whole lists and learns from every game found a better version of `s11bot-abyss-vania`: `s11bot-abyss-vania-0102`, "Vania Abyss (bot, new)". In: 3 Void Colonel, 2 Highwire Feline. Out: 2 Hellhound's Snow Day, 1 Allure of the Mightiest, 1 Dynames, 1 Snowball Scamps. The older list stays in the menu beside it for now.

The same search found better lists for four more types, played against the older ones on some 5,000 new deals each by quick and by stronger bots: Puppet Artifact Portal, Tempo Forest, Bunny Haven and Verdilia Haven. They stand in the pool `s11new` and take the places of the older `(bot)` lists in the menu; the older files stay for engine tests and saved matches. For Spell Rune, Midrange Abyss and Midrange Sword it found nothing better.

| file | label | takes the place of | in | out | points of win rate vs the list it replaces | official deck link |
|------|-------|--------------------|----|-----|----------------------------------------|-------------------|
| `s11bot-haven-verdilia-1230` | Verdilia Haven (bot) | `s11bot-haven-verdilia` | 3 Avian Statue, 2 Hedonistic Socialite, 2 Lapinette, 1 Theresa | 2 Olivia, 2 Unica, 1 Altaro, 1 Executor of the Vow, 1 Juratio, 1 Fruitless Testimony | +7 (small fast bots), +11 (stronger bot, error 1.6) | https://shadowverse-wb.com/en/deck/detail/?hash=1.6.cOMQ.cOMQ.cOMQ.er46.er46.f3lA.f3lA.fRes.fRes.fRes.fRf0.fS9g.fS9g.fSNk.fSNk.fSNk.fSNu.fSNu.fSNu.fq4w.fq4w.fq4w.fqJ8.fqM6.fqM6.fqM6.fqoE.fqoE.fqoE.gCjU.gCmc.gCmc.gCz6.gCz6.gCz6.gDCk.gDCk.gDCk.gbNc.gbQk |
| `s11bot-sword-midrange-1230` | Midrange Sword (bot) | `s11bot-sword-midrange` | 1 Yidmetra, 1 Lucius, 1 Teena, 1 Monika's Taste Test, 1 Albert | 3 Sharp-Eared Operative, 1 High-Strung Liaison, 1 Knellclaw Lieutenant | +2 (error 0.8) | https://shadowverse-wb.com/en/deck/detail/?hash=1.2.cEZs.cEZs.cEZs.eXnk.eXnk.eXnk.eXnu.eXnu.eXnu.evTW.ewCE.ewCE.ewCE.ewCO.ewCO.ewCO.fIAc.fIck.fIck.fIck.fIcu.fIcu.fIcu.gRM-.gRM-.gRM-.gRN8.gRN8.gRN8.gRcc.gRcc.gRcc.gRfk.gRfk.gRfk.gRsE.gRsE.gRsE.gRsO.gRsO |
| `s11bot-portal-puppet-artifact-0102` | Puppet Artifact Portal (bot) | `s11bot-portal-puppet-artifact` | 2 Warp Slash, 2 Carnelia, 1 Cool Courier, 1 Festival Pup | 2 Ludicrous Ordnance, 1 Puppet Lancer, 1 Myuu, 1 Incohesive Construction, 1 Lazuli | +4 (stronger bot, error 0.6), +1 (quick bots, error 0.7) | https://shadowverse-wb.com/en/deck/detail/?hash=1.7.ejlM.f5jk.f5jk.f5jk.f5wE.f5wE.f5wE.f69s.f69s.f69s.f6C-.f6C-.f6C-.f6PU.f6PU.f6PU.f6Pe.f6Pe.fUp-.fUp-.fUp-.fUq8.fUq8.fUq8.ftEe.ftEe.ftEe.gF9u.gF9u.gdKc.gdKc.gdaE.gdaO.gdaO.gddM.gddM.gddM.ge3U.ge3U.ge3U |
| `s11bot-forest-tempo-0102` | Tempo Forest (bot) | `s11bot-forest-tempo` | 2 Citrus, 1 Althenia, 1 Michelle, 1 Sprouting Initiate, 1 Untamed Testimony | 3 Reindeer Candlebearer, 2 Fledgling Fashionista, 1 Intrepid Newshound | +1 (stronger bot, error 0.7), +2 (quick bots, error 0.8) | https://shadowverse-wb.com/en/deck/detail/?hash=1.1.eVLU.eVLU.et1G.et1G.et1G.fFRm.fFRm.fFws.fGAU.fGAU.fGAU.fGAe.fGAe.fGAe.fds6.fds6.fds6.fe5k.fea-.fea-.fea-.g0WE.g0WE.g0WE.g0ZM.g0ZM.g0ZM.g0_U.g0_U.g0_U.gOh6.gPAM.gPAM.gPAM.gPP-.gPP-.gPP-.gPQ8.gPQ8.gPQ8 |
| `s11bot-haven-bunny-0102` | Bunny Haven (bot) | `s11bot-haven-bunny` | 2 Avian Statue, 2 Trident of Eroding Tides, 2 Theresa | 1 Winged Statue, 1 Colette, 1 Academy Hijinks, 1 Roaring Basilica, 1 Erralde, 1 Refined Baking | +3 (stronger bot, error 0.7), +3 (quick bots, error 0.8) | https://shadowverse-wb.com/en/deck/detail/?hash=1.6.cOMQ.cOMQ.cOMQ.f3lA.f3lA.f3lA.fRes.fRes.fRes.fRf0.fRf0.fSNk.fSNk.fSNk.fSNu.fSNu.fSNu.fqJ8.fqJ8.fqJ8.fqoE.fqoE.f-3-.f-3-.f-3-.gCjU.gCjU.gCmc.gCmc.gCmc.gCz6.gCz6.gCz6.gD0E.gDCk.gDCk.gDCk.gbNc.gbNc.gbNc |
| `s11bot-haven-verdilia-0102` | Verdilia Haven (bot) | `s11bot-haven-verdilia-1230` | 3 Winged Statue, 1 Trident of Eroding Tides, 1 Academy Hijinks, 1 Juratio | 2 Vow of Devotion, 1 Hedonistic Socialite, 1 Desolationist Tamer, 1 Unica, 1 Refined Baking | +1 (stronger bot, error 0.7), +1 (quick bots, error 0.8) | https://shadowverse-wb.com/en/deck/detail/?hash=1.6.cOMQ.cOMQ.cOMQ.cOc2.cOc2.cOc2.er46.f3lA.f3lA.f3lA.fRes.fRes.fRes.fRf0.fS9g.fS9g.fS9g.fSNk.fSNk.fSNk.fSNu.fSNu.fSNu.fq4w.fq4w.fq4w.fqJ8.fqM6.fqaA.fqoE.fqoE.fqoE.gCmc.gCmc.gCz6.gCz6.gCz6.gDCk.gDCk.gDCk |

| file | label | points better than the best published list of its type (bot against bot) | official deck link |
|------|-------|-----------------------------------------------------------------------------|-------------------|
| `s11bot-portal-puppet-artifact` | Puppet Artifact Portal (bot) | +3 | https://shadowverse-wb.com/en/deck/detail/?hash=1.7.cQnG.ejlM.ejlM.ejlM.f5jk.f5jk.f5jk.f5wE.f5wE.f69s.f69s.f69s.f6C-.f6PU.f6PU.f6PU.f6Pe.f6Pe.f6Pe.fUp-.fUp-.fUp-.fUq8.fUq8.fUq8.ftEe.ftEe.ftEe.gEzE.gF9u.gF9u.gdKc.gdaE.gddM.gddM.gddM.gdps.ge3U.ge3U.ge3U |
| `s11bot-abyss-midrange` | Midrange Abyss (bot) | +4 | https://shadowverse-wb.com/en/deck/detail/?hash=1.5.f0oG.f11k.f11k.f11k.f1KU.f1KU.f1KU.f1W-.f1W-.f1W-.f1X8.f1X8.f1X8.fPCm.fPCm.fPCm.fPxU.fPxU.fPxU.fndG.fndG.fnsk.fnsk.fnsk.foL-.foL-.foL-.foM8.foM8.foM8.f-3-.gAme.gAme.gAme.gYxM.gZA-.gZA-.gZB8.gZB8.gZB8 |
| `s11bot-portal-extinction` | Extinction Puppet Portal (bot) | +6 | https://shadowverse-wb.com/en/deck/detail/?hash=1.7.cQnG.cQnG.cQnG.cR2I.cR2I.cR2I.ejYs.ejlM.ejlM.fDkE.fUp-.fUp-.fUp-.fUq8.fUq8.fUq8.fslO.fslO.ftEe.ftEe.ftEe.gEw6.gF9k.gF9k.gF9k.gFCs.gFCs.gFCs.gFSU.gFe-.gdaE.gdaE.gdaE.gddM.gddM.gddM.gdps.ge3U.ge3U.ge3U |
| `s11bot-abyss-vania` | Vania Abyss (bot) | +2 | https://shadowverse-wb.com/en/deck/detail/?hash=1.5.eegM.f11k.f1KU.f1KU.f1KU.f1W-.f1W-.f1W-.f1X8.f1X8.f1X8.fPCm.fPCm.fPCm.fPxU.fPxU.fo6M.foM8.foM8.foM8.f-3-.f-3-.f-3-.gAme.gAme.gAme.gYS6.gYVE.gYVE.gYxM.gYxM.gYxM.gY-U.gY-U.gZA-.gZA-.gZA-.gZB8.gZB8.gZB8 |
| `s11bot-abyss-vania-0102` | Vania Abyss (bot, new) | +2 against `s11bot-abyss-vania` (quick bots, error 0.7), level with it (stronger bot) | https://shadowverse-wb.com/en/deck/detail/?hash=1.5.f11k.f11k.f11k.f1KU.f1KU.f1KU.f1W-.f1W-.f1W-.f1X8.f1X8.f1X8.fPCm.fPCm.fPCm.fPxU.fPxU.fnsk.fnsk.fnsk.fo6M.foM8.foM8.foM8.f-3-.f-3-.gAme.gAme.gAme.gYVE.gYVE.gYxM.gYxM.gYxM.gZA-.gZA-.gZA-.gZB8.gZB8.gZB8 |
| `s11bot-abyss-vania-aggro` | Aggro Vania Abyss (bot) | +7 (stronger bot, error 1.3) | https://shadowverse-wb.com/en/deck/detail/?hash=1.5.cLuw.cLuw.cLuw.f0o6.f0o6.f1KU.f1KU.f1KU.f1W-.f1W-.fPCm.fPCm.fPCm.fPxU.fnd6.fnd6.fnd6.fnvs.fnvs.fnvs.fo6M.fo6M.fo6M.foM8.foM8.foM8.gAme.gMk6.gMk6.gMk6.gYxM.gYxM.gYxM.gY-U.gZA-.gZA-.gZA-.gZB8.gZB8.gZB8 |
| `s11bot-forest-tempo` | Tempo Forest (bot) | +2 | https://shadowverse-wb.com/en/deck/detail/?hash=1.1.eVLU.eqqU.et1G.et1G.et1G.fGAU.fGAU.fGAU.fGAe.fGAe.fGAe.fds6.fds6.fe5k.fea-.fea-.fea-.g0WE.g0WE.g0WE.g0ZM.g0ZM.g0_U.g0_U.g0_U.gOh6.gOh6.gOh6.gOwu.gOwu.gOwu.gPAM.gPAM.gPAM.gPP-.gPP-.gPP-.gPQ8.gPQ8.gPQ8 |
| `s11bot-haven-bunny` | Bunny Haven (bot) | +7 | https://shadowverse-wb.com/en/deck/detail/?hash=1.6.cOMQ.cOc2.f3lA.fRes.fRes.fRes.fS86.fS9g.fSNk.fSNk.fSNk.fSNu.fSNu.fSNu.fq4w.fqJ8.fqJ8.fqJ8.fqoE.fqoE.fqoE.f-3-.f-3-.f-3-.gCjU.gCjU.gCmc.gCmc.gCmc.gCz6.gCz6.gCz6.gD0E.gDCk.gDCk.gDCk.gbNc.gbNc.gbNc.gbQk |
| `s11bot-sword-midrange` | Midrange Sword (bot) | +7 | https://shadowverse-wb.com/en/deck/detail/?hash=1.2.cEZs.cEZs.cEZs.eXnk.eXnk.eXnk.eXnu.eXnu.evTW.evTW.evi-.evi-.evi-.evyc.ewCE.ewCE.ewCE.ewCO.ewCO.ewCO.fIAc.fIck.fIck.fIck.fIcu.fIcu.fIcu.gRM-.gRM-.gRM-.gRN8.gRN8.gRcc.gRcc.gRfk.gRfk.gRsE.gRsE.gRsO.gRsO |
| `s11bot-haven-verdilia` | Verdilia Haven (bot) | +6 | https://shadowverse-wb.com/en/deck/detail/?hash=1.6.erJu.f3lA.f3lA.fDkO.fDkO.fRes.fRes.fRes.fS9g.fS9g.fSNk.fSNk.fSNk.fSNu.fSNu.fSNu.fq4w.fq4w.fq4w.fqJ8.fqM6.fqM6.fqM6.fqYc.fqaA.fqoE.fqoE.fqoE.gCjU.gCmc.gCmc.gCz6.gCz6.gCz6.gD0E.gDCk.gbNc.gbNc.gbNc.gbQk |
| `s11bot-sword-clue` | Clue Sword (bot) | +4 | https://shadowverse-wb.com/en/deck/detail/?hash=1.2.cEZs.cEZs.cEZs.eXnk.eXnk.eXnk.eXnu.eXnu.evTW.evi-.evi-.ewCE.ewCE.ewCE.ewCO.ewCO.ewCO.fDkE.fDkE.fHts.fIck.fIck.fIck.f-LA.g2is.g2is.g2is.g2yU.g2yU.g2yU.g3C6.g3C6.g3C6.g3FE.g3FE.g3Rk.g3Rk.g3Rk.gRfk.gRsO |
| `s11bot-rune-test-subject` | Test Subject Rune (bot) | +4 | https://shadowverse-wb.com/en/deck/detail/?hash=1.3.cH3E.fDXk.fDXk.fDXk.fKNE.fKNE.fKNE.fKZk.fKZk.fKpM.fKpM.fKpM.fKsU.fKsU.fL2-.fikc.fikc.fikc.fink.fink.fi-E.fi-E.fi-E.fj1M.fj1M.fj1M.fjDs.fjDs.fjDs.fjG-.fjG-.fjG-.fjTU.fjTU.fjTU.gTck.gTck.gTck.gTpO.gUIU |
| `s11bot-dragon-aggro` | Aggro Dragon (bot) | +6 | https://shadowverse-wb.com/en/deck/detail/?hash=1.4.cJSM.ecgE.ecgE.ecgE.ecgO.fDE-.flAs.flAs.flAs.flD-.flD-.flD-.flQU.flQU.flQU.flg6.flg6.flg6.fljE.fljE.fljE.flvk.flvk.flvk.flvu.g7bM.g7bM.g7bM.g7r8.g7r8.g7r8.g8KO.g8KO.g8KO.gMk6.gMk6.gMnE.gWku.gWku.gWku |
| `s11bot-rune-spell` | Spell Rune (bot) | +5 | https://shadowverse-wb.com/en/deck/detail/?hash=1.3.cH3E.cH3E.cH3E.eZYE.eZYE.fKK6.fKK6.fKK6.fKNE.fKNE.fKNE.fKZk.fKZk.fKZk.fKpM.fKpM.fKpM.fKsU.fKsU.fKsU.fL2-.fL2-.fL2-.fL38.fL38.fjTe.fjTe.fjTe.gTck.gTck.gTck.gTpO.gTpO.gTpO.gU5-.gU5-.gUIU.gUIe.gUIe.gUIe |
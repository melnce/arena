//! Rules review of 2026-12-24: E48 to E53 and single cards. Every test drives real actions through
//! `apply`. Sources are named at each test; "JP spec" is 「シャドバWBの仕様」.

use arena_engine::event::{Event, EventTarget};
use arena_engine::{
    apply, legal_actions, Action, AttackTarget, CardDb, CardKind, Phase, PlayerId, Slot, State,
};

mod common;
use common::*;

const A: PlayerId = PlayerId::A;
const B: PlayerId = PlayerId::B;
/// 2/2 follower without text.
const VANILLA: &str = "88001110";
const LIEUTENANT: &str = "10951120";
/// 2/1, Last Words: Deal 1 damage to the enemy leader.
const ONLOOKER: &str = "10601110";
/// 0/2, Last Words: Draw a card.
const LEAH: &str = "10001120";

/// A to move on turn 9 with 10 play points, both hands, boards and crest areas empty.
fn fresh(db: &CardDb, seed: u64) -> State {
    let mut st = started(db, seed);
    skip_to_player_turn(db, &mut st, A, 9);
    for p in PlayerId::ALL {
        clear_hand(&mut st, p);
        st.player_mut(p).field = Default::default();
        st.player_mut(p).crests.clear();
    }
    give_pp(&mut st, A, 10, 10);
    st
}

fn set_defense(st: &mut State, who: PlayerId, slot: u8, n: i32) {
    let f = st.field_inst_mut(who, slot).unwrap();
    f.defense = n;
    f.max_defense = n;
}

fn super_evolved(st: &mut State, who: PlayerId, slot: u8) {
    let f = st.field_inst_mut(who, slot).unwrap();
    f.evolved = true;
    f.super_evolved = true;
    f.attack += 3;
    f.defense += 3;
    f.max_defense += 3;
}

/// Applies `action`, answers its choices with `picks` (option indices), and returns the events in
/// short form: `DmgB0:3!` is 3 lethal damage to slot 0 of B, `DmgBL:1` 1 damage to the leader of B.
fn log(db: &CardDb, st: &mut State, action: Action, picks: &[u8]) -> String {
    let mut events = apply(db, st, action).expect("legal action");
    let mut picks = picks.iter();
    while matches!(st.phase, Phase::Choice { .. }) {
        let i = *picks.next().expect("a pick for every choice");
        events.extend(apply(db, st, Action::Choose(i)).expect("legal pick"));
    }
    let name = |c: arena_engine::CardId| {
        let full = db.card(c).unwrap().name().to_string();
        full.split(',').next().unwrap().replace(' ', "")
    };
    let short = |e: &Event| {
        Some(match e {
            Event::TurnEnd { player } => format!("End{player:?}"),
            Event::TurnStart { player, .. } => format!("Start{player:?}"),
            Event::Draw { player, .. } => format!("Draw{player:?}"),
            Event::Destroy { card, .. } => format!("Destroy({})", name(*card)),
            Event::Banish { card, .. } => format!("Banish({})", name(*card)),
            Event::Summon { player, card, .. } => format!("Summon{player:?}({})", name(*card)),
            Event::Damage {
                target,
                amount,
                lethal,
            } => {
                let who = match target {
                    EventTarget::Slot(p, s) => format!("{p:?}{}", s.0),
                    EventTarget::Leader(p) => format!("{p:?}L"),
                };
                format!("Dmg{who}:{amount}{}", if *lethal { "!" } else { "" })
            }
            Event::Restore {
                target: EventTarget::Leader(p),
                amount,
            } => format!("Heal{p:?}L:{amount}"),
            Event::Evolve { slot, .. } => format!("Evolve{}", slot.0),
            Event::CrestGain { player, .. } => format!("Crest{player:?}"),
            _ => return None,
        })
    };
    events
        .iter()
        .filter_map(short)
        .collect::<Vec<_>>()
        .join(" ")
}

fn play(db: &CardDb, st: &mut State, card: &str, picks: &[u8]) -> String {
    let hand = put_hand(db, st, A, card);
    log(db, st, Action::Play { hand }, picks)
}

fn attack(db: &CardDb, st: &mut State, target: AttackTarget) -> String {
    let attacker = Slot(0);
    log(db, st, Action::Attack { attacker, target }, &[])
}

const FIRST: AttackTarget = AttackTarget::Slot(Slot(0));

fn end_turn_log(db: &CardDb, st: &mut State) -> String {
    log(db, st, Action::EndTurn, &[])
}

fn field(db: &CardDb, st: &State, who: PlayerId) -> Vec<String> {
    let cards = st.player(who).field.iter().flatten();
    cards
        .map(|c| {
            let name = db.card(c.card).unwrap().name().to_string();
            format!("{} {}/{}", name, c.attack, c.defense)
        })
        .collect()
}

// ----- E48: an ability runs to its end, deaths happen at once, triggers wait in line -----

/// JP spec, Soul Predation on Lilim: destroy, draw 2, then the Last Words. Rulebook "Effects
/// resolve": "the death triggers wait".
#[test]
fn an_ability_finishes_before_the_last_words_it_caused() {
    let db = load_db();
    let mut st = fresh(&db, 1);
    put_field(&db, &mut st, A, LIEUTENANT);
    assert_eq!(
        play(&db, &mut st, "10052310", &[0]),
        "Destroy(NetherworldLieutenant) DrawA DrawA SummonA(NetherworldLieutenant)"
    );
}

/// Triggers join the back of the queue: Leah dies first, the draw comes second.
#[test]
fn triggers_resolve_in_the_order_of_their_events() {
    let db = load_db();
    let mut st = fresh(&db, 2);
    put_field(&db, &mut st, A, "88001730"); // whenever you draw a card, 1 damage to the enemy leader
    put_field(&db, &mut st, B, LEAH);
    assert_eq!(
        play(&db, &mut st, "10913310", &[0]),
        "Destroy(Leah) DrawA DrawB DmgBL:1"
    );
}

/// Deaths of one event: active player first, then board age.
#[test]
fn deaths_of_one_event_are_sorted() {
    let db = load_db();
    let mut st = fresh(&db, 3);
    put_field(&db, &mut st, A, ONLOOKER);
    put_field(&db, &mut st, B, LEAH);
    put_field(&db, &mut st, B, ONLOOKER);
    let got = play(&db, &mut st, "10453310", &[]); // Corruption: -2/-2 to all followers
    assert_eq!(
        got,
        "Destroy(MuddledOnlooker) Destroy(Leah) Destroy(MuddledOnlooker) CrestA CrestB DmgBL:1 DrawB DmgAL:1"
    );
}

/// Unfeeling Eld Axe evolves Colette and deals its 6 damage; only then her "when this follower
/// evolves" pings.
#[test]
fn an_evolution_by_an_ability_does_not_interrupt_it() {
    let db = load_db();
    let mut st = fresh(&db, 4);
    put_field(&db, &mut st, A, "10863110");
    st.field_inst_mut(A, 0).unwrap().base_cost = 5;
    put_field(&db, &mut st, B, VANILLA);
    set_defense(&mut st, B, 0, 9);
    assert_eq!(
        play(&db, &mut st, "10673310", &[]),
        "Evolve0 DmgB0:6 DmgB0:1 DmgB0:1"
    );
}

/// Official FAQ, Crest: Yuel & Societte: a follower's own "when this follower enters the field" comes
/// before the crest's "when you play a follower"; the Fanfare comes before both (E38).
#[test]
fn an_entering_follower_resolves_its_own_ability_first() {
    let db = load_db();
    let mut st = fresh(&db, 8);
    put_crest(&mut st, A, "crest:10414120");
    st.player_mut(A).leader_defense = 10;
    let got = play(&db, &mut st, "10661110", &[]); // Prostrating Coward: enters, restore 2
    assert_eq!(got, "SummonA(ProstratingCoward) HealAL:2 Evolve0");
}

/// Trap in the Woods answers the first enemy follower that enters. All of Brazen Broadcaster's
/// followers are on the field by then, so the Mystic Artifact has its Rush.
#[test]
fn enter_reactions_wait_for_the_whole_play() {
    let db = load_db();
    let mut st = fresh(&db, 5);
    put_field(&db, &mut st, B, "10911210");
    let got = play(&db, &mut st, "10773110", &[]);
    let last_summon = got.rfind("SummonA").unwrap();
    assert!(got.find("Destroy").unwrap() > last_summon, "{got}");
}

/// Flowering Artisan answers the playing of the spell, so its ability stands in line before the Last
/// Words that the spell caused.
#[test]
fn play_reactions_come_before_what_the_card_caused() {
    let db = load_db();
    let mut st = fresh(&db, 7);
    put_field(&db, &mut st, A, ONLOOKER);
    put_field(&db, &mut st, A, "10571120");
    let s = put_field(&db, &mut st, B, VANILLA);
    set_defense(&mut st, B, s, 9);
    assert_eq!(
        play(&db, &mut st, "10052310", &[0]),
        "Destroy(MuddledOnlooker) DrawA DrawA DmgB0:3 DmgBL:1"
    );
}

/// A follower that one end-of-turn ability kills is gone before the next one: Ominous Artifact γ
/// kills one of five, so Crest: Lilanthim has room.
#[test]
fn a_dead_follower_frees_its_slot_for_the_next_ability() {
    let db = load_db();
    let mut st = fresh(&db, 6);
    put_field(&db, &mut st, A, "90073130");
    for _ in 0..4 {
        let s = put_field(&db, &mut st, B, VANILLA);
        set_defense(&mut st, B, s, 9);
    }
    put_field(&db, &mut st, B, VANILLA);
    put_crest(&mut st, B, "crest:10734110");
    let got = end_turn_log(&db, &mut st);
    assert!(got.contains("SummonB(Lilanthim) Evolve4"), "{got}");
}

/// Okita's second hit kills the target. The third one finds nobody; the follower that moves into the
/// free slot is not "the opposing follower".
#[test]
fn a_dead_target_is_not_replaced_by_its_neighbour() {
    let db = load_db();
    let mut st = fresh(&db, 7);
    put_field(&db, &mut st, A, "10823110");
    st.field_inst_mut(A, 0).unwrap().evolved = true;
    for _ in 0..2 {
        let s = put_field(&db, &mut st, B, VANILLA);
        set_defense(&mut st, B, s, 5);
    }
    assert_eq!(
        attack(&db, &mut st, FIRST),
        "DmgB0:3 DmgB0:3! Destroy(SynthVanilla)"
    );
    assert_eq!(field(&db, &st, B), ["Synth Vanilla 2/5"]);
}

// ----- E49: Strike and Clash, knockback, Last Words, then the damage exchange -----

/// Rulebook "Combat Timing Specifics" 5 and 6; JP spec attack steps 4 to 8.
#[test]
fn last_words_of_a_strike_resolve_before_combat_damage() {
    let db = load_db();
    let mut st = fresh(&db, 10);
    st.player_mut(A).shadows = 9;
    put_field(&db, &mut st, A, "11052120"); // Strike: Necromancy (4) - 4 damage to all enemy followers
    put_field(&db, &mut st, B, ONLOOKER);
    put_field(&db, &mut st, B, VANILLA);
    set_defense(&mut st, B, 1, 20);
    let got = attack(&db, &mut st, AttackTarget::Slot(Slot(1)));
    assert_eq!(
        got,
        "DmgB0:4! DmgB1:4 Destroy(MuddledOnlooker) DmgAL:1 DmgB0:6 DmgA0:2"
    );

    // The same as a race: A at 1 defense dies before its 6 damage lands.
    let mut st = fresh(&db, 11);
    st.player_mut(A).shadows = 9;
    st.player_mut(A).leader_defense = 1;
    st.player_mut(B).leader_defense = 6;
    put_field(&db, &mut st, A, "11052120");
    put_field(&db, &mut st, B, ONLOOKER);
    attack(&db, &mut st, AttackTarget::Leader);
    assert_eq!(st.winner, Some(B));
}

/// Official Q&A Medusa: the 1 damage of a super-evolved attacker also comes when its Follower Strike
/// destroys the target, and it comes before the target's Last Words.
#[test]
fn knockback_after_a_strike_or_clash_kill() {
    let db = load_db();
    for attacker in ["10823110", "10654110"] {
        // Okita (3 x 3 damage), Armes (destroy)
        let mut st = fresh(&db, 12);
        put_field(&db, &mut st, A, attacker);
        super_evolved(&mut st, A, 0);
        put_field(&db, &mut st, B, ONLOOKER);
        for p in PlayerId::ALL {
            st.player_mut(p).leader_defense = 1;
        }
        attack(&db, &mut st, FIRST);
        assert_eq!(st.winner, Some(A), "{attacker}");
    }
}

/// JP spec, Medusa against Lino: 「リノを破壊し、リノの能力は働かない。」
#[test]
fn a_destroyed_defender_does_not_clash() {
    let db = load_db();
    for (attacker, defense, want) in [
        ("10823110", 3, "DmgB0:3! Destroy(Eustace)"),
        ("10654110", 4, "Destroy(Eustace)"),
    ] {
        let mut st = fresh(&db, 13);
        put_field(&db, &mut st, A, attacker);
        put_field(&db, &mut st, B, "10472110");
        set_defense(&mut st, B, 0, defense);
        assert_eq!(attack(&db, &mut st, FIRST), want);
    }
}

// ----- E50: turn start -----

/// Official Q&A 10404110 (two answers): the count runs out, Invoke, Last Words, "when this card is
/// invoked", then the turn's draw. The amulet's slot is free for the Invoke.
#[test]
fn invoke_comes_before_the_last_words_of_a_countdown() {
    let db = load_db();
    let mut st = fresh(&db, 20);
    put_field(&db, &mut st, B, "10662210"); // Last Words: draw 2, restore 2
    st.field_inst_mut(B, 0).unwrap().countdown = Some(1);
    st.player_mut(B).evolves_used = 6;
    put_deck(&db, &mut st, B, "10404110");
    assert_eq!(
        end_turn_log(&db, &mut st),
        "EndA StartB SummonB(Sandalphon) DrawB DrawB HealBL:0 CrestB DrawB"
    );

    let mut st = fresh(&db, 21);
    put_field(&db, &mut st, B, "10961210"); // Last Words: summon a Holyflame Tiger
    st.field_inst_mut(B, 0).unwrap().countdown = Some(1);
    for _ in 0..4 {
        put_field(&db, &mut st, B, VANILLA);
    }
    st.player_mut(B).evolves_used = 6;
    put_deck(&db, &mut st, B, "10404110");
    assert_eq!(
        end_turn_log(&db, &mut st),
        "EndA StartB SummonB(Sandalphon) CrestB DrawB"
    );
    assert_eq!(field(&db, &st, B).len(), 4, "no room for the Tiger");
}

/// Rulebook start-of-turn steps 7 and 8: Last Words of a crest come before the draw, so a 9th card
/// from them fits and the drawn card is the one that burns.
#[test]
fn crest_last_words_come_before_the_draw() {
    let db = load_db();
    let mut st = fresh(&db, 22);
    put_crest_cd(&mut st, B, "crest:10412310", 1); // Starry Sky: 1 damage, add a Starry Sky
    for _ in 0..8 {
        put_hand(&db, &mut st, B, VANILLA);
    }
    assert_eq!(end_turn_log(&db, &mut st), "EndA StartB DmgAL:1 DrawB");
    assert_eq!(st.player(B).hand.len(), 9);
    assert!(hand_has(&st, B, "10412310"));
}

/// The same steps with an Invoke: Sandalphon is on the field when Crest: Insomniac Witch runs out.
#[test]
fn crest_last_words_come_after_an_invoke() {
    let db = load_db();
    let mut st = fresh(&db, 24);
    put_crest_cd(&mut st, B, "crest:10532110", 1); // Last Words: 3 damage to all followers
    st.player_mut(B).evolves_used = 6;
    put_deck(&db, &mut st, B, "10404110");
    assert_eq!(
        end_turn_log(&db, &mut st),
        "EndA StartB SummonB(Sandalphon) DmgB0:3 CrestB DrawB"
    );
}

/// Official FAQ, Crest: Slaus + Serene Sanctuary: start-of-turn abilities of crests come before the
/// Countdown of amulets. The field is still full when the crest summons.
#[test]
fn crest_abilities_come_before_the_countdown_of_amulets() {
    let db = load_db();
    let mut st = fresh(&db, 23);
    put_crest_cd(&mut st, B, "crest:11012310", 2); // summon an Inquiring Mischief
    put_field(&db, &mut st, B, "10662210"); // Last Words: draw 2, restore 2
    st.field_inst_mut(B, 0).unwrap().countdown = Some(1);
    for _ in 0..4 {
        put_field(&db, &mut st, B, VANILLA);
    }
    let got = end_turn_log(&db, &mut st);
    assert_eq!(got, "EndA StartB DrawB DrawB HealBL:0 DrawB");
}

// ----- E51: abilities at the turn boundary -----

/// Rulebook "State-based condition checking" (official FAQ) and official Q&A Goldmuncher + Crest:
/// Unkei: the condition is read when the turn ends.
#[test]
fn turn_end_conditions_are_read_when_the_turn_ends() {
    let db = load_db();
    // Galleon evolves the second follower first; it was unevolved when the turn ended.
    for (card, want) in [
        ("10524110", "EndA Evolve1 DmgB0:7 StartB DrawB"),
        ("10544110", "EndA Evolve1 DmgB0:8 HealAL:8 StartB DrawB"),
    ] {
        let mut st = fresh(&db, 30);
        put_field(&db, &mut st, A, "10464110");
        st.field_inst_mut(A, 0).unwrap().evolved = true;
        put_field(&db, &mut st, A, card);
        put_field(&db, &mut st, B, VANILLA);
        set_defense(&mut st, B, 0, 50);
        st.player_mut(A).leader_defense = 5;
        assert_eq!(end_turn_log(&db, &mut st), want, "{card}");
    }
    // One spell in hand; the crest adds the second one too late.
    let mut st = fresh(&db, 31);
    put_crest(&mut st, A, "crest:10524120");
    put_field(&db, &mut st, A, "10522120");
    put_hand(&db, &mut st, A, "10031310");
    put_field(&db, &mut st, B, VANILLA);
    set_defense(&mut st, B, 0, 50);
    assert_eq!(end_turn_log(&db, &mut st), "EndA StartB DrawB");
}

/// Illamrita gives the follower "At the end of your turn, banish this card."
#[test]
fn a_given_end_of_turn_ability_works() {
    let db = load_db();
    let mut st = fresh(&db, 32);
    put_field(&db, &mut st, A, "10704110");
    put_field(&db, &mut st, B, VANILLA);
    set_defense(&mut st, B, 0, 20);
    attack(&db, &mut st, FIRST);
    end_turn_log(&db, &mut st);
    let got = end_turn_log(&db, &mut st);
    assert_eq!(got, "EndB Banish(SynthVanilla) StartA DrawA");
}

/// Elmott, "remove all abilities from it": keywords, damage caps and turn abilities go (rulebook
/// "Ability buffs/debuffs").
#[test]
fn a_silenced_follower_has_no_abilities_left() {
    let db = load_db();
    for card in ["10654110", "10041120", "10924120", "10401110"] {
        let mut st = fresh(&db, 33);
        put_field(&db, &mut st, B, card);
        set_defense(&mut st, B, 0, 30);
        st.field_inst_mut(B, 0).unwrap().traits.aura = None; // so that Elmott can select it
        play(&db, &mut st, "10433110", &[0]);
        let f = st.field_inst(B, 0).unwrap();
        assert_eq!(f.traits.snapshot_tags(), Vec::<String>::new(), "{card}");
        assert_eq!(f.defense, 27, "{card}");
    }
    let mut st = fresh(&db, 34);
    put_field(&db, &mut st, B, "90073130"); // Ominous Artifact γ: 3 damage to all enemy followers
    set_defense(&mut st, B, 0, 20);
    play(&db, &mut st, "10433110", &[0]);
    end_turn_log(&db, &mut st);
    assert_eq!(end_turn_log(&db, &mut st), "EndB StartA DrawA");

    let mut st = fresh(&db, 35);
    put_field(&db, &mut st, B, "90051130"); // Ghost: "When this card leaves the field, banish it."
    let shadows = st.player(B).shadows;
    play(&db, &mut st, "10433110", &[0]);
    assert_eq!(st.player(B).shadows, shadows + 1);
}

// ----- E52: "Can attack N times per turn" is a maximum -----

/// Attacks against a follower that never dies until no attack is left.
fn attacks_made(db: &CardDb, st: &mut State, target: AttackTarget) -> usize {
    let attacker = Slot(0);
    let mut n = 0;
    while n < 9 && apply(db, st, Action::Attack { attacker, target }).is_ok() {
        n += 1;
        st.player_mut(B).leader_defense = 20;
        if let Some(f) = st.field_inst_mut(B, 0) {
            f.defense = f.max_defense;
        }
    }
    n
}

/// Rulebook "Attacks per turn"; official Q&As Verdilia & Castelle and Send 'Em Packing on Armes (3).
#[test]
fn attack_grants_do_not_add_up() {
    let db = load_db();
    let crest = "crest:10864110";
    let mut st = fresh(&db, 40);
    put_field(&db, &mut st, A, "10843110"); // Giada
    put_field(&db, &mut st, B, VANILLA);
    set_defense(&mut st, A, 0, 99);
    set_defense(&mut st, B, 0, 99);
    assert_eq!(attacks_made(&db, &mut st.clone(), FIRST), 2, "Giada");
    super_evolved(&mut st, A, 0);
    put_crest(&mut st, A, crest);
    assert_eq!(attacks_made(&db, &mut st, FIRST), 2, "Giada with the crest");

    for (card, supered, want) in [
        (VANILLA, false, 2),
        ("10411110", false, 2), // Kou & You: 2 times
        ("10654110", true, 3),  // Armes: super-evolved, 3 times
    ] {
        let mut st = fresh(&db, 41);
        put_field(&db, &mut st, A, card);
        if supered {
            let slot = Slot(0);
            let super_evolve = true;
            log(&db, &mut st, Action::Evolve { slot, super_evolve }, &[]);
        }
        set_defense(&mut st, A, 0, 99);
        play(&db, &mut st, "90034350", &[0]); // Send 'Em Packing
        let got = attacks_made(&db, &mut st, AttackTarget::Leader);
        assert_eq!(got, want, "Send 'Em Packing on {card}");
    }
}

// ----- E53: evolution by an ability, copies, Barrier, crystallized amulets -----

/// Official Q&A Olivia (Arriet): "Super-Evolve abilities only activate when the follower is
/// super-evolved using SEP." "When this follower evolves" still works.
#[test]
fn an_ability_that_super_evolves_does_not_activate_super_evolve() {
    let db = load_db();
    let mut st = fresh(&db, 45);
    put_field(&db, &mut st, A, "10844120"); // Lumiore & Argente, Super-Evolve: Draw 3 cards.
    put_field(&db, &mut st, A, "10724110"); // Gildaria: when she evolves, 2 Steelclad Knights
    let hand = put_hand(&db, &mut st, A, "10424120"); // Seofon
    st.player_mut(A).hand[hand as usize].skybound = 9;
    let got = log(&db, &mut st, Action::Play { hand }, &[]);
    assert!(!got.contains("DrawA"), "{got}");
    assert_eq!(got.matches("SummonA(SteelcladKnight)").count(), 2, "{got}");
    assert_eq!(st.field_inst(A, 0).unwrap().attack, 9);
}

/// Official FAQ, "remove all abilities": Evolve abilities are gone; stats, traits and what
/// super-evolution itself gives stay.
#[test]
fn a_silenced_follower_has_no_evolve_ability() {
    let db = load_db();
    let mut st = fresh(&db, 46);
    put_field(&db, &mut st, B, "10544120"); // Yube, Evolve: discard a card, gain a crest
    set_defense(&mut st, B, 0, 9);
    play(&db, &mut st, "10433110", &[0]);
    end_turn(&db, &mut st);
    let evolve = |slot| Action::Evolve {
        slot: Slot(slot),
        super_evolve: false,
    };
    assert_eq!(log(&db, &mut st, evolve(0), &[]), "Evolve0");
    assert!(crest_ids(&st, B).is_empty());

    let mut st = fresh(&db, 47);
    put_field(&db, &mut st, B, VANILLA);
    super_evolved(&mut st, B, 0);
    set_defense(&mut st, B, 0, 20);
    play(&db, &mut st, "10433110", &[0]);
    end_turn(&db, &mut st);
    attack(&db, &mut st, FIRST);
    assert_eq!(st.field_inst(B, 0).unwrap().defense, 17, "only Elmott's 3");
}

/// Official glossary, Exact Copy: "not whether or not it had attacked … that turn".
#[test]
fn an_exact_copy_has_its_own_attacks() {
    let db = load_db();
    let mut st = fresh(&db, 48);
    put_field(&db, &mut st, B, "10421130"); // Mordred: Storm
    end_turn(&db, &mut st);
    attack(&db, &mut st, AttackTarget::Leader);
    end_turn(&db, &mut st);
    clear_hand(&mut st, A);
    give_pp(&mut st, A, 10, 10);
    play(&db, &mut st, "10652310", &[0]); // Allure of the Mightiest
    assert_eq!(attack(&db, &mut st, AttackTarget::Leader), "DmgBL:2");
}

/// 0 damage is damage taken (official FAQ Garmiu against a 0-attack follower), so it uses up Barrier;
/// official Q&A Cassius: "You'll just deal 0 damage to all enemy followers."
#[test]
fn zero_damage_uses_up_barrier() {
    let db = load_db();
    let mut st = fresh(&db, 49);
    put_field(&db, &mut st, A, VANILLA);
    st.field_inst_mut(A, 0).unwrap().traits.barrier = Some(true);
    put_field(&db, &mut st, B, LEAH);
    attack(&db, &mut st, FIRST);
    assert!(!st.field_inst(A, 0).unwrap().is_barrier());

    let mut st = fresh(&db, 49);
    put_field(&db, &mut st, B, "10403120"); // Lyria: Barrier
    play(&db, &mut st, "10473110", &[]);
    assert!(!st.field_inst(B, 0).unwrap().is_barrier());
}

/// Official Q&A Mukan: reanimated, it is Departed and its own "Whenever an allied Departed follower
/// enters the field" applies to it. "Another" leaves the bearer out.
#[test]
fn a_reanimated_follower_reacts_to_its_own_entry() {
    let db = load_db();
    let mut st = fresh(&db, 63);
    put_field(&db, &mut st, A, "10753110"); // Beastmaster Bones
    put_field(&db, &mut st, B, VANILLA);
    st.field_inst_mut(B, 0).unwrap().attack = 9;
    attack(&db, &mut st, FIRST);
    play(&db, &mut st, "10652110", &[]); // Yearnful Necromancer
    assert!(st.field_inst(A, 1).unwrap().is_storm());
    let mut st = fresh(&db, 64);
    play(&db, &mut st, "10754110", &[]); // Adahime: another allied Abysscraft follower
    assert!(!st.field_inst(A, 0).unwrap().is_rush());
}

/// Official FAQ: a crystallized card is an amulet with only its Crystallize ability and that base
/// cost. Kandima and Sublime Eld Tome bring it back in that form.
#[test]
fn kandima_brings_back_crystallized_amulets() {
    let db = load_db();
    for (card, pp) in [("10661110", 2), ("10662110", 1), ("10962120", 1)] {
        let mut st = fresh(&db, 65);
        give_pp(&mut st, A, pp, 9);
        play(&db, &mut st, card, &[]);
        st.field_inst_mut(A, 0).unwrap().countdown = Some(1);
        end_turn(&db, &mut st);
        end_turn(&db, &mut st);
        give_pp(&mut st, A, 10, 10);
        play(&db, &mut st, "10664110", &[]);
        let f = st.field_inst(A, 2).expect("the amulet");
        assert_eq!(f.card, cid(card));
        assert_eq!((f.kind, f.base_cost), (CardKind::Amulet, pp));
        assert_eq!(f.countdown, Some(3));
    }
}

/// Owner 2026-09-02, Initiation of Rebirth: ties for the highest base cost are rolled.
#[test]
fn initiation_of_rebirth_rolls_ties() {
    let db = load_db();
    let mut seen = std::collections::BTreeSet::new();
    for seed in 0..30 {
        let mut st = fresh(&db, 300 + seed);
        st.player_mut(A).deck.clear();
        for _ in 0..4 {
            put_deck(&db, &mut st, A, VANILLA);
        }
        put_field(&db, &mut st, A, ONLOOKER);
        put_field(&db, &mut st, A, "11054120"); // Gremory, base cost 2 as well
        play(&db, &mut st, "10453310", &[]); // Corruption: -2/-2 to all followers
        set_defense(&mut st, A, 0, 2);
        give_pp(&mut st, A, 10, 10);
        play(&db, &mut st, "10453310", &[]);
        give_pp(&mut st, A, 10, 10);
        play(&db, &mut st, "10901310", &[]);
        let p = st.player(A);
        let added = p
            .hand
            .iter()
            .chain(&p.deck)
            .filter(|c| c.card != cid(VANILLA));
        seen.extend(added.map(|c| c.card.as_str()));
    }
    assert_eq!(seen.len(), 2, "{seen:?}");
}

// ----- single rules and cards -----

/// The end of a temporary ability leaves the printed or lasting one alone.
#[test]
fn a_temporary_ability_does_not_take_the_printed_one_along() {
    let db = load_db();
    let leader_attack = |st: &State| {
        legal_actions(&db, st).contains(&Action::Attack {
            attacker: Slot(0),
            target: AttackTarget::Leader,
        })
    };
    // Maximum Love Bomb on Galleon (printed: can't attack)
    let mut st = fresh(&db, 50);
    put_field(&db, &mut st, B, "10464110");
    set_defense(&mut st, B, 0, 30);
    play(&db, &mut st, "10442310", &[0]);
    for _ in 0..3 {
        end_turn(&db, &mut st);
    }
    assert_eq!(st.active, B);
    assert!(!leader_attack(&st), "Galleon");
    // Leona gives lasting Ambush to a follower with Ambush until the opponent's turn ends
    let mut st = fresh(&db, 51);
    play(&db, &mut st, "10962110", &[]);
    put_field(&db, &mut st, A, "10871120");
    let evolve = Action::Evolve {
        slot: Slot(1),
        super_evolve: true,
    };
    log(&db, &mut st, evolve, &[0]);
    end_turn(&db, &mut st);
    end_turn(&db, &mut st);
    assert!(st.field_inst(A, 0).unwrap().ambush_blocks(), "Agent");
}

/// Official glossary, Ambush: lost when the follower "deals damage with an ability".
#[test]
fn ambush_ends_when_an_ability_of_the_follower_deals_damage() {
    let db = load_db();
    let mut st = fresh(&db, 52);
    put_field(&db, &mut st, A, "10714120"); // Great Hart
    let f = st.field_inst_mut(A, 0).unwrap();
    f.traits.ambush = Some(true);
    f.flags.ambush_active = true;
    end_turn(&db, &mut st.clone());
    let mut quiet = st.clone();
    end_turn(&db, &mut quiet);
    assert!(
        quiet.field_inst(A, 0).unwrap().ambush_blocks(),
        "nobody was hit"
    );
    put_field(&db, &mut st, B, VANILLA);
    end_turn(&db, &mut st);
    assert!(!st.field_inst(A, 0).unwrap().ambush_blocks());
}

/// A lasting cost change made while a temporary one runs stays; a temporary one also ends in the
/// deck (official Q&A 90044310).
#[test]
fn cost_changes_apply_in_order() {
    let db = load_db();
    let mut st = fresh(&db, 53);
    let h = put_hand(&db, &mut st, A, "10032120") as usize; // Blaze Destroyer: Spellboost, cost -1
    st.player_mut(A).hand[h].flags.eot_cost = Some(10);
    st.player_mut(A).hand[h].cost = 11;
    play(&db, &mut st, "10031310", &[]);
    assert_eq!(st.player(A).hand[0].cost, 10);
    let mut deck = st.clone();
    let card = deck.player_mut(A).hand.remove(0);
    deck.player_mut(A).deck.push(card);
    for st in [&mut st, &mut deck] {
        end_turn(&db, st);
    }
    assert_eq!(st.player(A).hand[0].cost, 9);
    let id = st.player(A).hand[0].id;
    let in_deck = deck.player(A).deck.iter().find(|c| c.id == id).unwrap();
    assert_eq!(in_deck.cost, 9);
}

/// "Recover 1 evolution point" and "Recover 2 super-evolution points" at full points.
#[test]
fn evolution_points_never_exceed_two() {
    let db = load_db();
    let mut st = fresh(&db, 54);
    play(&db, &mut st, "10801120", &[]);
    give_pp(&mut st, A, 10, 10);
    play(&db, &mut st, "10804120", &[]);
    assert_eq!((st.player(A).ep, st.player(A).sep), (2, 2));
    st.player_mut(A).ep = 0;
    give_pp(&mut st, A, 10, 10);
    play(&db, &mut st, "10801120", &[]);
    assert_eq!(st.player(A).ep, 1);
}

/// Official glossary, Earth Sigil: the count is on the amulet.
#[test]
fn a_banished_sigil_amulet_takes_its_sigils_along() {
    let db = load_db();
    let mut st = fresh(&db, 55);
    put_field(&db, &mut st, B, "10031210");
    st.player_mut(B).earth = 3;
    st.player_mut(B).earth_slot = Some(0);
    play(&db, &mut st, "10804110", &[1]); // Alabaster Bahamut: banish all amulets
    assert_eq!((st.player(B).earth, st.player(B).earth_slot), (0, None));
}

#[test]
fn hand_selections_respect_the_card_kind() {
    let db = load_db();
    let hand = ["10961210", "10031310", VANILLA, LEAH]; // amulet, spell, two followers
    let mut st = fresh(&db, 56);
    put_field(&db, &mut st, A, "10741120"); // Carrier Wyvern: select a follower in your hand
    for c in hand {
        put_hand(&db, &mut st, A, c);
    }
    let evolve = Action::Evolve {
        slot: Slot(0),
        super_evolve: false,
    };
    apply(&db, &mut st, evolve.clone()).unwrap();
    assert_eq!(legal_actions(&db, &st).len(), 2);

    let mut st = fresh(&db, 57);
    put_field(&db, &mut st, A, "10761120"); // Missionary of Recruitment: X is the amulets in your hand
    for c in hand {
        put_hand(&db, &mut st, A, c);
    }
    put_field(&db, &mut st, B, VANILLA);
    set_defense(&mut st, B, 0, 30);
    assert_eq!(log(&db, &mut st, evolve, &[]), "Evolve0 DmgB0:1");
}

#[test]
fn single_card_texts() {
    let db = load_db();
    // Primal Beast Absorption: banish it and add a copy of it to your hand
    let mut st = fresh(&db, 58);
    put_field(&db, &mut st, B, LEAH);
    play(&db, &mut st, "10443310", &[0]);
    assert!(hand_has(&st, A, LEAH), "Primal Beast Absorption");
    // Beheading Eld Blades: X is this card's cost
    for cost in [7, 5, 3] {
        let mut st = fresh(&db, 59);
        put_field(&db, &mut st, B, VANILLA);
        set_defense(&mut st, B, 0, 20);
        let hand = put_hand(&db, &mut st, A, "10643310");
        st.player_mut(A).hand[hand as usize].cost = cost;
        let got = log(&db, &mut st, Action::Play { hand }, &[]);
        assert_eq!(got, format!("DmgB0:{cost}"));
    }
    // Miraculous Al-mi'raj as an amulet: Engage (1): advance its count by 1
    let mut st = fresh(&db, 60);
    give_pp(&mut st, A, 2, 9);
    play(&db, &mut st, "10962120", &[]);
    let count = st.field_inst(A, 0).unwrap().countdown.unwrap();
    log(&db, &mut st, Action::Engage { slot: Slot(0) }, &[]);
    assert_eq!(st.field_inst(A, 0).unwrap().countdown, Some(count - 1));
    // Reaper's Due selects an allied follower: not playable without one
    let mut st = fresh(&db, 61);
    let hand = put_hand(&db, &mut st, A, "10953310");
    assert!(!legal_actions(&db, &st).contains(&Action::Play { hand }));
    // Mari buffs a super-evolved follower, not an evolved one
    let mut st = fresh(&db, 62);
    put_field(&db, &mut st, A, "10441120");
    put_field(&db, &mut st, A, VANILLA);
    st.field_inst_mut(A, 1).unwrap().evolved = true;
    end_turn(&db, &mut st);
    assert_eq!(field(&db, &st, A)[1], "Synth Vanilla 2/2");
}

/// Official Q&A 10604110: with Crest: Milteo & Luzen the 4th ability gives +4/+4, but the Fanfare it
/// would activate stays off. "Replicate" is not the ability itself and works.
#[test]
fn omegotep_with_crest_milteo_and_luzen() {
    let db = load_db();
    let mut buffed = 0;
    for seed in 0..60 {
        let mut st = fresh(&db, 200 + seed);
        put_crest(&mut st, A, "crest:10554110");
        put_field(&db, &mut st, A, "10604110");
        put_field(&db, &mut st, B, VANILLA);
        let evolve = Action::Evolve {
            slot: Slot(0),
            super_evolve: true,
        };
        log(&db, &mut st, evolve, &[]);
        let attack = st.field_inst(A, 0).unwrap().attack;
        assert!(attack == 7 || attack == 11, "seed {seed}: {attack}");
        buffed += usize::from(attack == 11);
    }
    assert!(buffed > 0);
}

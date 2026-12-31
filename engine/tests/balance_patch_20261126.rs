//! 2026-11-26 balance patch — stats and authored text for six buffs plus
//! two rewordings. Written against the printed Cygames texts of 2026-12-24;
//! red on `main` (patch of 09-29 / set 10) before the card files landed.

use arena_engine::{
    apply, legal_actions, Action, AttackTarget, CardKind, ChoiceNode, Phase, PlayerId, Slot,
    TargetOpt,
};

mod common;
use common::*;

const WOLFRAUD: &str = "10514110";
const EMPEROR: &str = "10533110";
const YUBE: &str = "10544120";
const SHAKDOH: &str = "10554120";
const LILANTHIM: &str = "10734110";
const MUGGER: &str = "11043110";
const RAMPAGING: &str = "10953110";
const ART_OF_DECAY: &str = "10842310";
const GOLEM: &str = "90031120";
const KNIGHT: &str = "90021110";
const VANILLA: &str = "88001110";
const BIG: &str = "88001320";
const TANK: &str = "89500001";
const FORESIGHT: &str = "10031310";
const APATHETIC: &str = "10741310";
const ZOOEY: &str = "10444120";
const MARSHA: &str = "10852120";

fn set_round(st: &mut arena_engine::State, who: PlayerId, n: u32) {
    st.player_mut(who).turns_taken = n;
    st.turn = n;
}

fn grant_evolve(db: &arena_engine::CardDb, st: &mut arena_engine::State, slot: u8, supered: bool) {
    let me = st.active;
    if supered {
        set_round(st, me, st.player(me).turns_taken.max(7));
        st.player_mut(me).sep = st.player(me).sep.max(1);
    } else {
        set_round(st, me, st.player(me).turns_taken.max(5));
        st.player_mut(me).ep = st.player(me).ep.max(1);
    }
    st.player_mut(me).evolved_this_turn = false;
    apply(
        db,
        st,
        Action::Evolve {
            slot: Slot(slot),
            super_evolve: supered,
        },
    )
    .expect("evolve");
}

fn drain_choice(db: &arena_engine::CardDb, st: &mut arena_engine::State) {
    while matches!(st.phase, Phase::Choice { .. }) {
        choose(db, st, 0);
    }
}

fn put_deck(db: &arena_engine::CardDb, st: &mut arena_engine::State, who: PlayerId, id: &str) {
    let card = db.card(cid(id)).expect("card");
    let inst = arena_engine::CardInstance::from_card(card, st.alloc_id());
    st.player_mut(who).deck.push(inst);
}

fn field_slot(st: &arena_engine::State, who: PlayerId, id: &str) -> u8 {
    st.player(who)
        .field
        .iter()
        .position(|s| s.as_ref().is_some_and(|c| c.card.as_str() == id))
        .expect(id) as u8
}

fn choice_field_ids(st: &arena_engine::State) -> Vec<String> {
    let Phase::Choice { node, .. } = &st.phase else {
        panic!("expected Choice phase, got {:?}", st.phase);
    };
    match node {
        ChoiceNode::Targets { options, .. } => options
            .iter()
            .filter_map(|t| match t {
                TargetOpt::Slot { player, slot } => st
                    .player(*player)
                    .field
                    .get(*slot as usize)
                    .and_then(|s| s.as_ref())
                    .map(|c| c.card.as_str().to_string()),
                _ => None,
            })
            .collect(),
        other => panic!("expected Targets, got {other:?}"),
    }
}

fn can_attack_leader(db: &arena_engine::CardDb, st: &arena_engine::State, slot: u8) -> bool {
    legal_actions(db, st).iter().any(|a| {
        matches!(
            a,
            Action::Attack {
                attacker,
                target: AttackTarget::Leader,
            } if attacker.0 == slot
        )
    })
}

fn crest_has(st: &arena_engine::State, who: PlayerId, id: &str) -> bool {
    st.player(who).crests.iter().any(|c| c.id == id)
}

#[test]
fn patch_stats_from_db() {
    let db = load_db();
    let w = db.card(cid(WOLFRAUD)).unwrap();
    assert_eq!(w.cost(), 2);
    assert_eq!(w.attack(), 1);
    assert_eq!(w.defense(), 1);

    let e = db.card(cid(EMPEROR)).unwrap();
    assert_eq!(e.cost(), 7);
    assert_eq!(e.attack(), 4);
    assert_eq!(e.defense(), 4);

    let y = db.card(cid(YUBE)).unwrap();
    assert_eq!(y.cost(), 3);
    assert_eq!(y.attack(), 1);
    assert_eq!(y.defense(), 2);

    let s = db.card(cid(SHAKDOH)).unwrap();
    assert_eq!(s.cost(), 9, "Shakdoh, Nightblossom: cost 10 → 9");

    let l = db.card(cid(LILANTHIM)).unwrap();
    assert_eq!(l.cost(), 6, "Lilanthim, Anathema of Predation: cost 7 → 6");

    let m = db.card(cid(MUGGER)).unwrap();
    assert_eq!(m.cost(), 4);
    assert_eq!(m.attack(), 4, "Obliviationist Mugger: 3/3 → 4/4");
    assert_eq!(m.defense(), 4, "Obliviationist Mugger: 3/3 → 4/4");
    assert_eq!(m.kind(), CardKind::Follower);
}

#[test]
fn wolfraud_normal_evolve_six_at_own_costs() {
    let db = load_db();
    let mut st = started(&db, 261_101);
    let me = PlayerId::A;
    let opp = PlayerId::B;
    st.player_mut(opp).deck.clear();
    for id in [VANILLA, BIG, KNIGHT, ZOOEY, MARSHA, APATHETIC] {
        put_deck(&db, &mut st, opp, id);
    }
    give_pp(&mut st, me, 2, 2);
    st.player_mut(me).hand.clear();
    play_id(&db, &mut st, me, WOLFRAUD);
    drain_choice(&db, &mut st);
    let slot = field_slot(&st, me, WOLFRAUD);
    grant_evolve(&db, &mut st, slot, false);
    drain_choice(&db, &mut st);
    assert_eq!(
        st.player(me).hand.len(),
        6,
        "Evolve: Add an exact copy each of 6 random cards"
    );
    let mut got: Vec<_> = st
        .player(me)
        .hand
        .iter()
        .map(|c| (c.card.as_str().to_string(), c.cost))
        .collect();
    got.sort();
    let mut expect: Vec<_> = [VANILLA, BIG, KNIGHT, ZOOEY, MARSHA, APATHETIC]
        .iter()
        .map(|id| (id.to_string(), db.card(cid(id)).unwrap().cost()))
        .collect();
    expect.sort();
    assert_eq!(
        got, expect,
        "normal evolve gives 6 cards at their own costs"
    );
}

#[test]
fn wolfraud_super_evolve_six_cheaper_zero_stays_zero() {
    let db = load_db();
    let mut st = started(&db, 261_102);
    let me = PlayerId::A;
    let opp = PlayerId::B;
    st.player_mut(opp).deck.clear();
    for id in [VANILLA, BIG, KNIGHT, ZOOEY, MARSHA, APATHETIC] {
        put_deck(&db, &mut st, opp, id);
    }
    give_pp(&mut st, me, 2, 2);
    st.player_mut(me).hand.clear();
    play_id(&db, &mut st, me, WOLFRAUD);
    drain_choice(&db, &mut st);
    let slot = field_slot(&st, me, WOLFRAUD);
    grant_evolve(&db, &mut st, slot, true);
    drain_choice(&db, &mut st);
    assert_eq!(
        st.player(me).hand.len(),
        6,
        "Super-Evolve still adds 6 (Evolve line + Super-Evolve: Reduce their costs by 1.)"
    );
    let mut by_id = std::collections::BTreeMap::new();
    for c in &st.player(me).hand {
        by_id.insert(c.card.as_str().to_string(), c.cost);
    }
    assert_eq!(by_id[VANILLA], 0, "vanilla cost 1 → 0");
    assert_eq!(by_id[BIG], 3, "Synth Big cost 4 → 3");
    assert_eq!(
        by_id[KNIGHT], 0,
        "Super-Evolve: Reduce their costs by 1. — a cost 0 card stays 0"
    );
    assert_eq!(by_id[ZOOEY], 4, "Zooey cost 5 → 4");
    assert_eq!(by_id[MARSHA], 4, "Marsha cost 5 → 4");
    assert_eq!(by_id[APATHETIC], 3, "Apathetic Gaze cost 4 → 3");
}

#[test]
fn wolfraud_super_evolve_discards_old_hand() {
    let db = load_db();
    let mut st = started(&db, 261_103);
    let me = PlayerId::A;
    let opp = PlayerId::B;
    st.player_mut(opp).deck.clear();
    for id in [VANILLA, BIG, KNIGHT, ZOOEY, MARSHA, APATHETIC] {
        put_deck(&db, &mut st, opp, id);
    }
    give_pp(&mut st, me, 2, 2);
    st.player_mut(me).hand.clear();
    put_hand(&db, &mut st, me, FORESIGHT);
    play_id(&db, &mut st, me, WOLFRAUD);
    drain_choice(&db, &mut st);
    assert!(
        st.player(me)
            .hand
            .iter()
            .any(|c| c.card.as_str() == FORESIGHT),
        "Foresight still in hand before evolve"
    );
    let slot = field_slot(&st, me, WOLFRAUD);
    grant_evolve(&db, &mut st, slot, true);
    drain_choice(&db, &mut st);
    assert!(
        st.player(me)
            .hand
            .iter()
            .all(|c| c.card.as_str() != FORESIGHT),
        "Evolve: Discard your hand."
    );
    assert_eq!(st.player(me).hand.len(), 6);
}

#[test]
fn wolfraud_four_left_in_enemy_deck_gives_four() {
    let db = load_db();
    let mut st = started(&db, 261_104);
    let me = PlayerId::A;
    let opp = PlayerId::B;
    st.player_mut(opp).deck.clear();
    for id in [VANILLA, BIG, KNIGHT, ZOOEY] {
        put_deck(&db, &mut st, opp, id);
    }
    give_pp(&mut st, me, 2, 2);
    st.player_mut(me).hand.clear();
    play_id(&db, &mut st, me, WOLFRAUD);
    drain_choice(&db, &mut st);
    let slot = field_slot(&st, me, WOLFRAUD);
    grant_evolve(&db, &mut st, slot, false);
    drain_choice(&db, &mut st);
    assert_eq!(
        st.player(me).hand.len(),
        4,
        "with only 4 cards left in the opponent's deck it gives 4"
    );
}

#[test]
fn wolfraud_card_drawn_later_is_not_cheaper() {
    let db = load_db();
    let mut st = started(&db, 261_105);
    let me = PlayerId::A;
    let opp = PlayerId::B;
    st.player_mut(opp).deck.clear();
    for id in [VANILLA, BIG, KNIGHT, ZOOEY, MARSHA, FORESIGHT] {
        put_deck(&db, &mut st, opp, id);
    }
    st.player_mut(me).deck.clear();
    put_deck(&db, &mut st, me, APATHETIC);
    give_pp(&mut st, me, 2, 2);
    st.player_mut(me).hand.clear();
    play_id(&db, &mut st, me, WOLFRAUD);
    drain_choice(&db, &mut st);
    let slot = field_slot(&st, me, WOLFRAUD);
    grant_evolve(&db, &mut st, slot, true);
    drain_choice(&db, &mut st);
    assert_eq!(st.player(me).hand.len(), 6);
    // Draw a card that was never one of the six copies.
    give_pp(&mut st, me, 1, 2);
    let h = put_hand(&db, &mut st, me, FORESIGHT);
    play(&db, &mut st, h);
    drain_choice(&db, &mut st);
    let drawn = st
        .player(me)
        .hand
        .iter()
        .find(|c| c.card.as_str() == APATHETIC)
        .expect("drew Apathetic Gaze");
    assert_eq!(
        drawn.cost, 4,
        "a card drawn later is not cheaper; reduction stays on the copies"
    );
}

#[test]
fn emperor_super_evolve_offers_allied_golems_storm_attacks_leader() {
    let db = load_db();
    let mut st = started(&db, 261_201);
    let me = PlayerId::A;
    let opp = PlayerId::B;
    put_field(&db, &mut st, opp, TANK);
    give_pp(&mut st, me, 7, 7);
    st.player_mut(me).hand.clear();
    play_id(&db, &mut st, me, EMPEROR);
    drain_choice(&db, &mut st);
    let golem_slots: Vec<u8> = st
        .player(me)
        .field
        .iter()
        .enumerate()
        .filter(|(_, s)| s.as_ref().is_some_and(|c| c.card.as_str() == GOLEM))
        .map(|(i, _)| i as u8)
        .collect();
    assert_eq!(
        golem_slots.len(),
        2,
        "Fanfare: Summon 2 copies of Guardian Golem."
    );
    let emp = field_slot(&st, me, EMPEROR);
    grant_evolve(&db, &mut st, emp, true);
    let offered = choice_field_ids(&st);
    assert_eq!(
        offered,
        vec![GOLEM.to_string(), GOLEM.to_string()],
        "Super-Evolve: Select an allied Golem follower on the field and give it Storm. — Emperor is no Golem"
    );
    choose(&db, &mut st, 0);
    drain_choice(&db, &mut st);
    let g0 = st.field_inst(me, golem_slots[0]).unwrap();
    let g1 = st.field_inst(me, golem_slots[1]).unwrap();
    assert_eq!(g0.traits.storm, Some(true), "chosen Golem gains Storm");
    assert_ne!(
        g1.traits.storm,
        Some(true),
        "unchosen Golem is not given Storm"
    );
    assert!(
        can_attack_leader(&db, &st, golem_slots[0]),
        "the chosen one can attack the leader at once"
    );
}

#[test]
fn emperor_super_evolve_no_golem_asks_no_choice() {
    let db = load_db();
    let mut st = started(&db, 261_202);
    let me = PlayerId::A;
    let emp = put_field(&db, &mut st, me, EMPEROR);
    put_field(&db, &mut st, me, VANILLA);
    grant_evolve(&db, &mut st, emp, true);
    assert!(
        !matches!(st.phase, Phase::Choice { .. }),
        "with no allied Golem follower on the field nothing happens"
    );
    let emp_i = st.field_inst(me, emp).unwrap();
    assert_ne!(
        emp_i.traits.storm,
        Some(true),
        "The Emperor itself is no Golem"
    );
}

#[test]
fn emperor_normal_evolve_gives_no_storm() {
    let db = load_db();
    let mut st = started(&db, 261_203);
    let me = PlayerId::A;
    let g = put_field(&db, &mut st, me, GOLEM);
    let emp = put_field(&db, &mut st, me, EMPEROR);
    grant_evolve(&db, &mut st, emp, false);
    drain_choice(&db, &mut st);
    assert!(
        !matches!(st.phase, Phase::Choice { .. }),
        "a normal evolve gives no Storm"
    );
    assert_ne!(
        st.field_inst(me, g).unwrap().traits.storm,
        Some(true),
        "a normal evolve gives no Storm"
    );
}

#[test]
fn yube_evolve_raises_max_pp_then_crest() {
    let db = load_db();
    let mut st = started(&db, 261_301);
    let me = PlayerId::A;
    give_pp(&mut st, me, 3, 3);
    st.player_mut(me).hand.clear();
    put_hand(&db, &mut st, me, VANILLA);
    play_id(&db, &mut st, me, YUBE);
    drain_choice(&db, &mut st);
    let yube = field_slot(&st, me, YUBE);
    let max0 = st.player(me).pp_max;
    grant_evolve(&db, &mut st, yube, false);
    assert!(matches!(st.phase, Phase::Choice { .. }), "discard a card");
    choose(&db, &mut st, 0);
    drain_choice(&db, &mut st);
    assert_eq!(
        st.player(me).pp_max,
        max0 + 1,
        "Evolve: … Gain 1 max play point."
    );
    assert!(
        crest_has(&st, me, "crest:10544120"),
        "Gain Crest: Yube, Crestpetal."
    );
}

#[test]
fn yube_evolve_empty_hand_still_ramps_and_crests() {
    let db = load_db();
    let mut st = started(&db, 261_302);
    let me = PlayerId::A;
    give_pp(&mut st, me, 3, 3);
    st.player_mut(me).hand.clear();
    play_id(&db, &mut st, me, YUBE);
    drain_choice(&db, &mut st);
    assert_eq!(st.player(me).hand.len(), 0, "empty hand after play");
    let yube = field_slot(&st, me, YUBE);
    let max0 = st.player(me).pp_max;
    grant_evolve(&db, &mut st, yube, false);
    assert!(
        !matches!(st.phase, Phase::Choice { .. }),
        "empty-hand discard fizzles; no choice"
    );
    assert_eq!(
        st.player(me).pp_max,
        max0 + 1,
        "with an empty hand too: Gain 1 max play point."
    );
    assert!(
        crest_has(&st, me, "crest:10544120"),
        "with an empty hand too: Gain Crest: Yube, Crestpetal."
    );
}

#[test]
fn yube_evolve_max_pp_stops_at_10() {
    let db = load_db();
    let mut st = started(&db, 261_303);
    let me = PlayerId::A;
    give_pp(&mut st, me, 10, 10);
    st.player_mut(me).hand.clear();
    play_id(&db, &mut st, me, YUBE);
    drain_choice(&db, &mut st);
    let yube = field_slot(&st, me, YUBE);
    grant_evolve(&db, &mut st, yube, false);
    drain_choice(&db, &mut st);
    assert_eq!(
        st.player(me).pp_max,
        10,
        "Max play points stop at 10 as everywhere"
    );
    assert!(crest_has(&st, me, "crest:10544120"));
}

#[test]
fn mugger_evolve_deals_4() {
    let db = load_db();
    let mut st = started(&db, 261_401);
    let me = PlayerId::A;
    put_field(&db, &mut st, PlayerId::B, TANK);
    let mug = put_field(&db, &mut st, me, MUGGER);
    grant_evolve(&db, &mut st, mug, false);
    drain_choice(&db, &mut st);
    assert_eq!(
        st.player(PlayerId::B)
            .field
            .iter()
            .flatten()
            .next()
            .unwrap()
            .defense,
        6,
        "Evolve: Select an enemy follower on the field and deal it 4 damage. — tank 10−4=6"
    );
}

#[test]
fn rampaging_commander_same_damage() {
    let db = load_db();
    let mut st = started(&db, 261_501);
    let me = PlayerId::A;
    let opp = PlayerId::B;
    put_field(&db, &mut st, opp, TANK);
    st.player_mut(me).leader_defense = 20;
    st.player_mut(opp).leader_defense = 20;
    give_pp(&mut st, me, 6, 6);
    st.player_mut(me).hand.clear();
    play_id(&db, &mut st, me, RAMPAGING);
    drain_choice(&db, &mut st);
    assert_eq!(
        st.player(opp)
            .field
            .iter()
            .flatten()
            .next()
            .unwrap()
            .defense,
        7,
        "Fanfare: Deal 3 damage to all enemy followers and both leaders. — tank 10−3"
    );
    assert_eq!(st.player(me).leader_defense, 17, "3 to both leaders");
    assert_eq!(st.player(opp).leader_defense, 17, "3 to both leaders");
}

#[test]
fn art_of_decay_same_damage() {
    let db = load_db();
    let mut st = started(&db, 261_502);
    let me = PlayerId::A;
    let opp = PlayerId::B;
    put_field(&db, &mut st, opp, TANK);
    st.player_mut(opp).leader_defense = 20;
    give_pp(&mut st, me, 6, 6);
    st.player_mut(me).hand.clear();
    play_id(&db, &mut st, me, ART_OF_DECAY);
    drain_choice(&db, &mut st);
    assert_eq!(
        st.player(opp)
            .field
            .iter()
            .flatten()
            .next()
            .unwrap()
            .defense,
        6,
        "Deal 4 damage to a random enemy follower and the enemy leader."
    );
    assert_eq!(st.player(opp).leader_defense, 16, "4 to the enemy leader");
}

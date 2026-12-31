//! Encoding 3 public numbers at 144..152 and board slot 18 (`granted_count`).

use arena_engine::{
    apply, encode_sparse, encode_version, encode_with_vocab, vocab, Action, EncodingVersion,
    PlayerId, Slot, SparseObs, VocabTable,
};

mod common;
use common::*;

const YIDMETRA: &str = "10624120";
const FIGHTER: &str = "10001110";
const SPLENDOR: &str = "10523310";
const VANILLA: &str = "88001110";

fn grant_evolve(db: &arena_engine::CardDb, st: &mut arena_engine::State, slot: u8) {
    let me = st.active;
    if st.player(me).turns_taken < 5 {
        set_round(st, me, 5);
    }
    let ep = st.player(me).ep.max(1);
    st.player_mut(me).ep = ep;
    apply(
        db,
        st,
        Action::Evolve {
            slot: Slot(slot),
            super_evolve: false,
        },
    )
    .expect("evolve");
}

fn hidden_of(st: &arena_engine::State, me: PlayerId) -> [f32; 9] {
    let mut v = [0.0f32; 9];
    for (k, who) in [me, me.opponent()].into_iter().enumerate() {
        let p = st.player(who);
        v[k] = p.crests.iter().map(|c| c.granted.len()).sum::<usize>() as f32;
        v[2 + k] = (1..=8)
            .filter(|n| p.played_base_costs_this_match.contains(n))
            .count() as f32;
        v[4 + k] = p.crests.iter().map(|c| c.sequence_index).sum::<u32>() as f32;
        v[6 + k] = p.leader_mods.len() as f32;
    }
    v
}

fn assert_hidden_features(st: &arena_engine::State, db: &arena_engine::CardDb) {
    let vcb = vocab(st);
    let mut table = VocabTable::new();
    table.bind(&vcb);
    let mut sparse = SparseObs::new();
    for me in [PlayerId::A, PlayerId::B] {
        let want = hidden_of(st, me);
        let dense = encode_with_vocab(st, me, &vcb, EncodingVersion::V3, Some(db));
        encode_sparse(st, me, &table, db, &mut sparse);
        for (k, w) in want.iter().enumerate() {
            let i = 144 + k;
            assert_eq!(
                dense.features[i].to_bits(),
                w.to_bits(),
                "dense feat {i} me={me:?} want={w} got={}",
                dense.features[i]
            );
        }
        let mut seen = std::collections::BTreeSet::new();
        for &(i, v) in &sparse.feats {
            seen.insert(i);
            let d = dense.features[i as usize];
            assert_eq!(d.to_bits(), v.to_bits(), "sparse feat {i} me={me:?}");
        }
        for (i, &v) in dense.features.iter().enumerate() {
            if v != 0.0 {
                assert!(
                    seen.contains(&(i as u16)),
                    "dense nonzero {i} missing me={me:?}"
                );
            }
        }
        for (feat_off, who) in [(153usize, me), (253, me.opponent())] {
            for slot in 0..5 {
                let granted = st.player(who).field[slot]
                    .as_ref()
                    .map(|c| c.granted.len() as f32)
                    .unwrap_or(0.0);
                let i = feat_off + slot * 20 + 18;
                assert_eq!(
                    dense.features[i].to_bits(),
                    granted.to_bits(),
                    "board granted feat {i} me={me:?}"
                );
            }
        }
        let v1 = encode_version(st, me, EncodingVersion::V1, None);
        let v2 = encode_version(st, me, EncodingVersion::V2, Some(db));
        for i in 0..9 {
            let hand = st.player(me).hand.get(i);
            let once = f32::from(hand.is_some_and(|c| !c.once_used.is_empty()));
            assert_eq!(v1.features[144 + i].to_bits(), once.to_bits());
            assert_eq!(v2.features[144 + i].to_bits(), once.to_bits());
        }
    }
}

#[test]
fn yidmetra_crest_ability_is_encoded() {
    let db = load_db();
    let mut st = started_decks(&db, 400, &[YIDMETRA], &[VANILLA]);
    let me = PlayerId::A;
    give_pp(&mut st, me, 4, 4);
    st.player_mut(me).hand.clear();
    play_id(&db, &mut st, me, FIGHTER);
    drain_choice(&db, &mut st);
    give_pp(&mut st, me, 5, 5);
    st.player_mut(me).hand.clear();
    play_id(&db, &mut st, me, SPLENDOR);
    drain_choice(&db, &mut st);
    st.player_mut(me).faith = 5;
    st.player_mut(me).hand.clear();
    give_pp(&mut st, me, 2, 2);
    play_id(&db, &mut st, me, YIDMETRA);
    drain_choice(&db, &mut st);
    let slot = st
        .player(me)
        .field
        .iter()
        .position(|s| s.as_ref().is_some_and(|c| c.card.as_str() == YIDMETRA))
        .expect("Yidmetra on field") as u8;
    grant_evolve(&db, &mut st, slot);
    let grants: usize = st.player(me).crests.iter().map(|c| c.granted.len()).sum();
    assert!(
        grants >= 1,
        "Yidmetra evolve grants the Faith crest an ability"
    );
    let obs = encode_version(&st, me, EncodingVersion::V3, Some(&db));
    assert_eq!(obs.features[144], grants as f32);
    assert_hidden_features(&st, &db);
}

#[test]
fn azvaldt_base_costs_played_are_encoded() {
    let db = load_db();
    let mut st = started_decks(&db, 9, &[VANILLA], &[VANILLA]);
    let me = PlayerId::A;
    st.player_mut(me).played_base_costs_this_match = vec![1, 2, 3, 4, 5, 6, 7, 8].into();
    st.player_mut(me.opponent()).played_base_costs_this_match = vec![2, 2, 5].into();
    let obs = encode_version(&st, me, EncodingVersion::V3, Some(&db));
    assert_eq!(obs.features[146], 8.0);
    assert_eq!(obs.features[147], 2.0);
    assert_hidden_features(&st, &db);
}

#[test]
fn crest_sequence_index_is_encoded() {
    let db = load_db();
    let mut st = started_decks(&db, 11, &[VANILLA], &[VANILLA]);
    let me = PlayerId::A;
    st.player_mut(me)
        .crests
        .push(arena_engine::state::CrestInstance {
            id: "crest:10714110".into(),
            countdown: Some(2),
            faith: false,
            once_used: vec![],
            granted_order: 1,
            granted: vec![],
            choose_used: Default::default(),
            sequence_index: 3,
        });
    st.player_mut(me.opponent())
        .crests
        .push(arena_engine::state::CrestInstance {
            id: "faith:10554110".into(),
            countdown: None,
            faith: true,
            once_used: vec![],
            granted_order: 1,
            granted: vec![],
            choose_used: Default::default(),
            sequence_index: 1,
        });
    let obs = encode_version(&st, me, EncodingVersion::V3, Some(&db));
    assert_eq!(obs.features[148], 3.0);
    assert_eq!(obs.features[149], 1.0);
    assert_hidden_features(&st, &db);
}

#[test]
fn leader_mods_are_encoded() {
    let db = load_db();
    let mut st = started_decks(&db, 13, &[VANILLA], &[VANILLA]);
    let me = PlayerId::A;
    st.player_mut(me).leader_mods = vec![
        arena_engine::state::LeaderMod {
            max_defense: Some(1),
            damage_cap: None,
            damage_taken_bonus: 0,
            until: None,
        },
        arena_engine::state::LeaderMod {
            max_defense: None,
            damage_cap: Some(3),
            damage_taken_bonus: 0,
            until: Some(arena_engine::card::Until::EndOfTurn),
        },
    ]
    .into();
    st.player_mut(me.opponent()).leader_mods = vec![arena_engine::state::LeaderMod {
        max_defense: None,
        damage_cap: None,
        damage_taken_bonus: 1,
        until: None,
    }]
    .into();
    let obs = encode_version(&st, me, EncodingVersion::V3, Some(&db));
    assert_eq!(obs.features[150], 2.0);
    assert_eq!(obs.features[151], 1.0);
    assert_eq!(obs.features[152], 0.0);
    assert_hidden_features(&st, &db);
}

#[test]
fn follower_granted_count_is_encoded() {
    let db = load_db();
    let mut st = started_decks(&db, 15, &[VANILLA], &[VANILLA]);
    let me = PlayerId::A;
    let slot = put_field(&db, &mut st, me, VANILLA);
    let opp = put_field(&db, &mut st, me.opponent(), VANILLA);
    let grant = arena_engine::card::Ability::LastWords {
        printed: "granted".into(),
        effects: arena_engine::card::Effects::empty(),
        zone: None,
        once_per_turn: None,
        when: None,
        replaces: None,
    };
    st.player_mut(me).field[slot as usize]
        .as_mut()
        .unwrap()
        .granted
        .push(grant.clone());
    st.player_mut(me).field[slot as usize]
        .as_mut()
        .unwrap()
        .granted
        .push(grant.clone());
    st.player_mut(me.opponent()).field[opp as usize]
        .as_mut()
        .unwrap()
        .granted
        .push(grant);
    let obs = encode_version(&st, me, EncodingVersion::V3, Some(&db));
    assert_eq!(obs.features[153 + 18], 2.0);
    assert_eq!(obs.features[253 + 18], 1.0);
    assert_hidden_features(&st, &db);
}

#[test]
fn match_without_grants_zeros_except_base_costs() {
    let db = load_db();
    let mut st = started_decks(&db, 17, &[VANILLA], &[VANILLA]);
    let me = PlayerId::A;
    give_pp(&mut st, me, 2, 2);
    st.player_mut(me).hand.clear();
    play_id(&db, &mut st, me, VANILLA);
    drain_choice(&db, &mut st);
    let obs = encode_version(&st, me, EncodingVersion::V3, Some(&db));
    assert_eq!(obs.features[144], 0.0);
    assert_eq!(obs.features[145], 0.0);
    assert!(obs.features[146] > 0.0, "own played a base cost");
    assert_eq!(obs.features[148], 0.0);
    assert_eq!(obs.features[149], 0.0);
    assert_eq!(obs.features[150], 0.0);
    assert_eq!(obs.features[151], 0.0);
    assert_eq!(obs.features[152], 0.0);
    assert_hidden_features(&st, &db);
}

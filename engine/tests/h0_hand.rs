//! Weighted opponent-hand deal (`hand=`): parse, exact sampling, block
//! stratification, stay/mulligan, and sabotage.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;
use std::time::Instant;

use arena_engine::determinize::{determinize_block, determinize_block_hand, Info};
use arena_engine::hand::{
    pp_column, HandDeal, HandOpts, HandTable, BUILTIN_HAND_NAME, BUILTIN_HAND_V2_NAME,
};
use arena_engine::{
    apply, builtin_hand, builtin_hand_v2, kill_det, kill_roll, legal_actions, new_game, policy_rng,
    weighted_hand_inclusion_probs, world, AnyPolicy, CardDb, CardId, CardInstance, First,
    GameConfig, H0Job, JobStep, KillDetOutcome, KillRollOutcome, Phase, PlayerId, Policy,
    WorldOutcome, Xoshiro256ss, H0,
};

mod common;
use common::*;

const SERVED_STRONG: &str = "h0:nodes=64000,horizon=3,k=16,tkill=10000,tkroll=8,hbcheck=2000,fuseguard=1,okill=15,hbk=16,alloc=world,threads=8,lostrank=4000,order=h0-order-v59,oorder=h0-order-v59,oopen=1,onext=0,osteps=12,deal=block,net=h0-value-v106,mull=leaf,mulls=256,mullcards=h0-mullcards-v1,endpts=h0-endpts-v1,xrules=thestae1+pp4+keep1+combo3";
const SERVED_MAX: &str = "h0:nodes=64000,horizon=3,k=16,tkill=10000,tkroll=8,hbcheck=2000,fuseguard=1,okill=15,hbk=16,alloc=world,threads=8,lostrank=4000,order=h0-order-v59,oorder=h0-order-v59,oopen=3,onext=0,osteps=12,deal=block,net=h0-value-v106,mull=leaf,mulls=256,mullcards=h0-mullcards-v1,endpts=h0-endpts-v1,hres=1600,bestof=2,xrules=thestae1+pp4+keep1+combo3";

fn parse_h0(spec: &str) -> H0 {
    match AnyPolicy::parse_spec(spec).unwrap_or_else(|e| panic!("{spec}: {e}")) {
        AnyPolicy::H0(h) => h,
        other => panic!("{spec} parsed as {other:?}"),
    }
}

fn zeros_table() -> Arc<HandTable> {
    let cost = vec![vec![0.0f64; 10]; 11];
    let json = serde_json::json!({ "kind": "hand", "cards": {}, "cost": cost });
    Arc::new(HandTable::from_json_named("zeros", &json.to_string()).expect("zeros"))
}

fn write_zeros_path() -> std::path::PathBuf {
    let cost = vec![vec![0.0f64; 10]; 11];
    let json = serde_json::json!({ "kind": "hand", "cards": {}, "cost": cost });
    let path = std::env::temp_dir().join(format!("arena-hand-zeros-{}.json", std::process::id()));
    std::fs::write(&path, serde_json::to_vec(&json).expect("json")).expect("write");
    path
}

fn split_stay_rest(
    state: &arena_engine::State,
    me: PlayerId,
) -> (Vec<CardInstance>, Vec<CardInstance>, usize) {
    let opp = me.opponent();
    let hand_size = state.player(opp).hand.len();
    let (_, additions) = state.player(opp).derive_public_knowledge();
    let mut add_left: BTreeMap<CardId, u32> = BTreeMap::new();
    for id in additions {
        *add_left.entry(id).or_insert(0) += 1;
    }
    let mut hand: Vec<CardInstance> = state.player(opp).hand.iter().cloned().collect();
    let mut deck: Vec<CardInstance> = state.player(opp).deck.iter().cloned().collect();
    hand.sort_by(|a, b| a.card.cmp(&b.card).then(a.id.cmp(&b.id)));
    deck.sort_by(|a, b| a.card.cmp(&b.card).then(a.id.cmp(&b.id)));
    let mut stay = Vec::new();
    let mut rest = Vec::new();
    for inst in hand {
        if let Some(n) = add_left.get_mut(&inst.card) {
            if *n > 0 {
                *n -= 1;
                stay.push(inst);
                continue;
            }
        }
        rest.push(inst);
    }
    rest.extend(deck);
    stay.sort_by(|a, b| a.card.cmp(&b.card).then(a.id.cmp(&b.id)));
    rest.sort_by(|a, b| a.card.cmp(&b.card).then(a.id.cmp(&b.id)));
    let need = hand_size.saturating_sub(stay.len());
    (stay, rest, need)
}

fn shuffle_like(items: &mut [CardInstance], rng: &mut Xoshiro256ss) {
    if items.len() < 2 {
        return;
    }
    for i in (1..items.len()).rev() {
        let j = rng.gen_range((i + 1) as u32) as usize;
        items.swap(i, j);
    }
}

fn legacy_draws(
    state: &arena_engine::State,
    me: PlayerId,
    root_seed: u64,
    deal_seed: u64,
    world: u32,
    block: bool,
) -> (Vec<u32>, Vec<u32>) {
    let (mut stay, mut rest, need) = split_stay_rest(state, me);
    if block {
        let mut rng = Xoshiro256ss::from_seed(deal_seed);
        shuffle_like(&mut rest, &mut rng);
        if !rest.is_empty() {
            let n = rest.len();
            rest.rotate_left((world as usize * need) % n);
        }
    } else {
        let mut rng = Xoshiro256ss::from_seed(root_seed);
        shuffle_like(&mut rest, &mut rng);
    }
    let take = need.min(rest.len());
    stay.extend(rest.drain(..take));
    if block {
        let mut rng = Xoshiro256ss::from_seed(root_seed);
        shuffle_like(&mut rest, &mut rng);
    }
    (
        stay.iter().map(|c| c.id).collect(),
        rest.iter().map(|c| c.id).collect(),
    )
}

fn zone_ids(items: &[CardInstance]) -> Vec<u32> {
    items.iter().map(|c| c.id).collect()
}

fn zone_multiset(items: &[CardInstance]) -> BTreeMap<(u32, u32), u32> {
    let mut m = BTreeMap::new();
    for inst in items {
        *m.entry((inst.card.0, inst.id)).or_insert(0) += 1;
    }
    m
}

fn distinct_pool_fixture(db: &CardDb) -> (arena_engine::State, PlayerId) {
    let mut st = started(db, 4242);
    let me = PlayerId::A;
    let opp = PlayerId::B;
    clear_hand(&mut st, opp);
    st.player_mut(opp).deck.clear();
    let ids = [
        "10021110", "10041110", "10423110", "10544110", "10674120", "10754120", "10834110",
        "10954120", "10031310", "10444110", "10534120", "10644110",
    ];
    for id in &ids[..4] {
        put_hand(db, &mut st, opp, id);
    }
    for id in &ids[4..] {
        put_deck(db, &mut st, opp, id);
    }
    give_pp(&mut st, opp, 4, 4);
    give_pp(&mut st, me, 5, 5);
    st.active = me;
    (st, me)
}

fn collect_turns(db: &CardDb, turns: &[u32]) -> Vec<arena_engine::State> {
    let decks = load_pinned_corpus_decks_sorted(db);
    let mut found: BTreeMap<u32, arena_engine::State> = BTreeMap::new();
    let mut seed = 3u64;
    while found.len() < turns.len() && seed < 80_000 {
        let da = &decks[seed as usize % decks.len()];
        let dbk = &decks[(seed as usize / 5) % decks.len()];
        let Ok(mut state) = new_game(
            db,
            GameConfig {
                seed,
                deck_a: da.clone(),
                deck_b: dbk.clone(),
                first: First::A,
                opening_hands: None,
            },
        ) else {
            seed += 1;
            continue;
        };
        let mut rng = policy_rng(seed);
        let mut nact = 0u32;
        while state.winner.is_none() && !matches!(state.phase, Phase::Terminal) {
            if matches!(state.phase, Phase::Main) && turns.contains(&state.turn) {
                found.entry(state.turn).or_insert_with(|| state.clone());
                if found.len() >= turns.len() {
                    break;
                }
            }
            if state.turn > 12 || nact >= 400 {
                break;
            }
            let legal = legal_actions(db, &state);
            if legal.is_empty() {
                break;
            }
            let idx = rng.gen_range(legal.len() as u32) as usize;
            if apply(db, &mut state, legal[idx].clone()).is_err() {
                break;
            }
            nact += 1;
        }
        seed += 1;
    }
    turns.iter().filter_map(|t| found.get(t).cloned()).collect()
}

fn cheap_served(spec: &str) -> String {
    spec.replace("nodes=64000", "nodes=80")
        .replace("nodes=8000", "nodes=80")
        .replace("threads=8", "threads=1")
        .replace("tkill=10000", "tkill=0")
        .replace("tkroll=8", "tkroll=0")
        .replace("hbcheck=2000", "hbcheck=0")
        .replace("hbk=16", "hbk=0")
        .replace("okill=15", "okill=0")
        .replace("lostrank=4000", "lostrank=0")
        .replace(",bestof=2", "")
        .replace(",hres=1600", "")
        .replace(",endpts=h0-endpts-v1", "")
}

fn decide(
    spec: &str,
    db: &CardDb,
    st: &arena_engine::State,
    seed: u64,
) -> (usize, Option<u32>, String) {
    let legal = legal_actions(db, st);
    let mut h = parse_h0(spec);
    h.threads = 1;
    let mut rng = policy_rng(seed);
    let idx = h.choose(db, st, &legal, &mut rng);
    (
        idx,
        h.last_value.map(f32::to_bits),
        format!("{:?}", h.stats),
    )
}

#[test]
fn spec_round_trip_and_refuse() {
    let ok = AnyPolicy::parse_spec("h0:hand=h0-hand-v1").unwrap();
    assert_eq!(ok.spec(), "h0:hand=h0-hand-v1");
    let explicit_open = AnyPolicy::parse_spec("h0:info=open,hand=h0-hand-v1").unwrap();
    assert_eq!(explicit_open.spec(), "h0:hand=h0-hand-v1");
    assert!(AnyPolicy::parse_spec("h0:hread=on,hand=h0-hand-v1").is_err());
    assert!(AnyPolicy::parse_spec("h0:hread=on,info=draws,hand=h0-hand-v1").is_err());
    let h = parse_h0("h0:hand=h0-hand-v1");
    assert_eq!(h.hand_path.as_deref(), Some(BUILTIN_HAND_NAME));
    assert_eq!(h.hand.as_ref().unwrap().card_count(), 230);
    assert_eq!(h.info, Info::Open);
    let all = parse_h0("h0:info=all,hand=h0-hand-v1");
    assert!(all.hand.is_some());
    let fair = parse_h0("h0:info=fair,hand=h0-hand-v1");
    assert!(fair.hand.is_some());
    let draws = parse_h0("h0:info=draws,hand=h0-hand-v1");
    assert!(draws.hand.is_some());
    assert!(AnyPolicy::parse_spec("h0:hand=").is_err());
}

#[test]
fn builtin_table_parses() {
    let t = builtin_hand();
    assert_eq!(t.path, BUILTIN_HAND_NAME);
    assert_eq!(t.card_count(), 230);
    assert_eq!(pp_column(0), 0);
    assert_eq!(pp_column(9), 9);
    assert_eq!(pp_column(10), 9);
    assert_eq!(pp_column(-3), 0);
}

#[test]
fn hand_v2_has_a_row_for_every_wgp_card() {
    let t = builtin_hand_v2();
    assert_eq!(t.path, BUILTIN_HAND_V2_NAME);
    assert_eq!(t.card_count(), 546);
    let text = std::fs::read_to_string(repo_root().join("oracle/decks/POOLS.json")).expect("POOLS");
    let pools: serde_json::Value = serde_json::from_str(&text).expect("pools json");
    let stems = pools["wgp"]
        .as_array()
        .expect("wgp pool")
        .iter()
        .map(|v| v.as_str().expect("stem").to_string())
        .collect::<Vec<_>>();
    assert_eq!(stems.len(), 14, "World Grand Prix pool");
    for stem in &stems {
        let deck = load_deck_file(repo_root().join(format!("oracle/decks/{stem}.json")));
        assert!(!deck.is_empty(), "{stem} empty");
        let mut seen = BTreeSet::new();
        for id in &deck {
            if !seen.insert(*id) {
                continue;
            }
            assert!(t.has_card(*id), "{stem} card {id:?} has no h0-hand-v2 row");
        }
    }
}

#[test]
fn without_hand_matches_legacy_sixty() {
    let db = load_db();
    let decks = load_pinned_corpus_decks_sorted(&db);
    let mut n = 0usize;
    let mut seed = 11u64;
    while n < 60 && seed < 80_000 {
        let da = &decks[seed as usize % decks.len()];
        let dbk = &decks[(seed as usize / 7) % decks.len()];
        let Ok(mut state) = new_game(
            &db,
            GameConfig {
                seed,
                deck_a: da.clone(),
                deck_b: dbk.clone(),
                first: First::A,
                opening_hands: None,
            },
        ) else {
            seed += 1;
            continue;
        };
        let mut rng = policy_rng(seed);
        let mut nact = 0u32;
        while state.winner.is_none() && !matches!(state.phase, Phase::Terminal) {
            if state.turn >= 2 && matches!(state.phase, Phase::Main) {
                let me = state.active;
                for (block, deal_seed, world) in
                    [(false, 0u64, 0u32), (true, seed.wrapping_mul(3), 3u32)]
                {
                    let got = determinize_block(
                        &state,
                        me,
                        seed,
                        deal_seed,
                        world,
                        Info::Draws,
                        None,
                        block,
                        None,
                    );
                    let (hand, deck) = legacy_draws(&state, me, seed, deal_seed, world, block);
                    let opp = me.opponent();
                    assert_eq!(
                        zone_ids(&got.player(opp).hand),
                        hand,
                        "hand n={n} block={block}"
                    );
                    assert_eq!(
                        zone_ids(&got.player(opp).deck),
                        deck,
                        "deck n={n} block={block}"
                    );
                    let via_hand = determinize_block_hand(
                        &state,
                        me,
                        seed,
                        deal_seed,
                        world,
                        Info::Draws,
                        None,
                        block,
                        None,
                        None,
                    );
                    assert_eq!(
                        zone_ids(&via_hand.player(opp).hand),
                        zone_ids(&got.player(opp).hand)
                    );
                }
                n += 1;
                break;
            }
            if nact >= 200 {
                break;
            }
            let legal = legal_actions(&db, &state);
            if legal.is_empty() {
                break;
            }
            let idx = rng.gen_range(legal.len() as u32) as usize;
            if apply(&db, &mut state, legal[idx].clone()).is_err() {
                break;
            }
            nact += 1;
        }
        seed += 1;
    }
    assert!(n >= 60, "need 60 positions, got {n}");
}

#[test]
fn without_hand_cheap_served_decisions() {
    let db = load_db();
    let positions = collect_turns(&db, &[2, 3, 4, 5, 6, 7]);
    assert!(
        positions.len() >= 4,
        "need positions, got {}",
        positions.len()
    );
    let specs = [cheap_served(SERVED_STRONG), cheap_served(SERVED_MAX)];
    let mut n = 0usize;
    for spec in &specs {
        assert!(!spec.contains("hand="), "served spec must not set hand");
        for (i, st) in positions.iter().cycle().take(30).enumerate() {
            if matches!(st.phase, Phase::Mulligan { .. } | Phase::Terminal) {
                continue;
            }
            let seed = 1000 + i as u64;
            let a = decide(spec, &db, st, seed);
            let b = decide(spec, &db, st, seed);
            assert_eq!(a, b, "{spec} pos {i}");
            n += 1;
        }
    }
    assert!(n >= 60, "need 60 decisions, got {n}");
}

#[test]
fn zeros_table_uniform_over_worlds() {
    let db = load_db();
    let (st, me) = distinct_pool_fixture(&db);
    let opp = me.opponent();
    let hd = HandDeal {
        table: &zeros_table(),
        opts: HandOpts::default(),
    };
    let (_, rest, need) = split_stay_rest(&st, me);
    let n_rest = rest.len();
    let n_worlds = 20_000usize;
    let mut counts: BTreeMap<u32, u32> = BTreeMap::new();
    let before = zone_multiset(
        &st.player(opp)
            .hand
            .iter()
            .chain(st.player(opp).deck.iter())
            .cloned()
            .collect::<Vec<_>>(),
    );
    for r in 0..n_worlds {
        let seed = 17 + r as u64;
        let d = determinize_block_hand(
            &st,
            me,
            seed,
            0,
            r as u32,
            Info::Draws,
            None,
            false,
            None,
            Some(hd),
        );
        assert_eq!(d.player(opp).hand.len(), st.player(opp).hand.len());
        let after = zone_multiset(
            &d.player(opp)
                .hand
                .iter()
                .chain(d.player(opp).deck.iter())
                .cloned()
                .collect::<Vec<_>>(),
        );
        assert_eq!(after, before, "world {r} multiset");
        let stay_ids: Vec<u32> = split_stay_rest(&st, me).0.iter().map(|c| c.id).collect();
        for inst in d.player(opp).hand.iter() {
            if stay_ids.contains(&inst.id) {
                continue;
            }
            *counts.entry(inst.id).or_insert(0) += 1;
        }
    }
    let p = need as f64 / n_rest as f64;
    let se = (p * (1.0 - p) / n_worlds as f64).sqrt();
    let tol = 4.0 * se;
    for inst in &rest {
        let f = counts.get(&inst.id).copied().unwrap_or(0) as f64 / n_worlds as f64;
        assert!(
            (f - p).abs() <= tol,
            "card {} freq {f} vs p={p} tol={tol}",
            inst.id
        );
    }
}

#[test]
fn real_table_matches_exact_probs() {
    let db = load_db();
    let table = builtin_hand();
    let hd = HandDeal {
        table: &table,
        opts: HandOpts::default(),
    };
    let positions = collect_turns(&db, &[2, 4, 6, 8, 9]);
    assert_eq!(positions.len(), 5, "need turns 2,4,6,8,9");
    let n_worlds = 20_000usize;
    for (pi, st) in positions.iter().enumerate() {
        let me = st.active;
        let opp = me.opponent();
        let (_, rest, need) = split_stay_rest(st, me);
        if rest.is_empty() || need == 0 || need >= rest.len() {
            continue;
        }
        let col = pp_column(st.player(opp).pp_max);
        let log_w: Vec<f64> = rest
            .iter()
            .map(|inst| table.log_weight(inst.card, inst.base_cost, col))
            .collect();
        let exact = weighted_hand_inclusion_probs(&log_w, need);
        let mut counts = vec![0u32; rest.len()];
        let id_index: BTreeMap<u32, usize> =
            rest.iter().enumerate().map(|(i, c)| (c.id, i)).collect();
        for r in 0..n_worlds {
            let d = determinize_block_hand(
                st,
                me,
                100 + r as u64,
                0,
                r as u32,
                Info::Draws,
                None,
                false,
                None,
                Some(hd),
            );
            for inst in d.player(opp).hand.iter() {
                if let Some(&i) = id_index.get(&inst.id) {
                    counts[i] += 1;
                }
            }
        }
        for i in 0..rest.len() {
            let p = exact[i];
            let f = counts[i] as f64 / n_worlds as f64;
            let se = (p * (1.0 - p).max(0.0) / n_worlds as f64).sqrt().max(1e-6);
            let tol = 4.0 * se;
            assert!(
                (f - p).abs() <= tol,
                "pos {pi} turn {} card {} freq {f} vs p={p} tol={tol}",
                st.turn,
                rest[i].id
            );
        }
    }
}

fn occupancy_spread(
    st: &arena_engine::State,
    me: PlayerId,
    hd: HandDeal<'_>,
    block: bool,
    n_seeds: u32,
    info: Info,
) -> f64 {
    let opp = me.opponent();
    let rest_ids: Vec<u32> = if info == Info::Open {
        split_open_pool(st, me).1.iter().map(|c| c.id).collect()
    } else {
        split_stay_rest(st, me).1.iter().map(|c| c.id).collect()
    };
    let mut sum = 0.0;
    let mut sum_sq = 0.0;
    let mut n = 0.0;
    for seed in 1..=n_seeds {
        let mut occ: BTreeMap<u32, u32> = BTreeMap::new();
        for world in 0..8u32 {
            let d = determinize_block_hand(
                st,
                me,
                seed as u64 * 17 + u64::from(world),
                seed as u64,
                world,
                info,
                None,
                block,
                None,
                Some(hd),
            );
            for inst in d.player(opp).hand.iter() {
                if rest_ids.contains(&inst.id) {
                    *occ.entry(inst.id).or_insert(0) += 1;
                }
            }
        }
        for id in &rest_ids {
            let k = occ.get(id).copied().unwrap_or(0) as f64;
            sum += k;
            sum_sq += k * k;
            n += 1.0;
        }
    }
    let mean = sum / n;
    sum_sq / n - mean * mean
}

#[test]
fn block_deal_spreads_tighter_than_indep() {
    let db = load_db();
    let (st, me) = distinct_pool_fixture(&db);
    let table = builtin_hand();
    let hd = HandDeal {
        table: &table,
        opts: HandOpts::default(),
    };
    let n_seeds = 2000u32;
    let block = occupancy_spread(&st, me, hd, true, n_seeds, Info::Draws);
    let indep = occupancy_spread(&st, me, hd, false, n_seeds, Info::Draws);
    assert!(
        block < indep * 0.75,
        "block occupancy variance {block} should be clearly below indep {indep}"
    );
}

#[test]
fn public_card_stays_in_every_world() {
    let db = load_db();
    let (mut st, me) = distinct_pool_fixture(&db);
    let opp = me.opponent();
    let known = st.player(opp).hand[0].card;
    let known_id = st.player(opp).hand[0].id;
    st.player_mut(opp).public_hand_additions.push(known);
    let table = builtin_hand();
    let hd = HandDeal {
        table: &table,
        opts: HandOpts::default(),
    };
    for r in 0..200u32 {
        let d = determinize_block_hand(
            &st,
            me,
            9 + u64::from(r),
            1,
            r,
            Info::Draws,
            None,
            true,
            None,
            Some(hd),
        );
        assert!(
            d.player(opp).hand.iter().any(|c| c.id == known_id),
            "world {r} missing public card"
        );
    }
}

#[test]
fn mulligan_identical_with_and_without_hand() {
    let db = load_db();
    let mut st = new_game(
        &db,
        GameConfig {
            seed: 99,
            deck_a: pad_deck(&["88001110"], 40),
            deck_b: pad_deck(&["88001110"], 40),
            first: First::A,
            opening_hands: None,
        },
    )
    .expect("game");
    assert!(matches!(st.phase, Phase::Mulligan { .. }));
    let legal = legal_actions(&db, &st);
    let spec_off = "h0:mull=rule";
    let spec_on = "h0:mull=rule,hand=h0-hand-v1";
    let mut a = parse_h0(spec_off);
    let mut b = parse_h0(spec_on);
    let mut rng_a = policy_rng(7);
    let mut rng_b = policy_rng(7);
    let ia = a.choose(&db, &st, &legal, &mut rng_a);
    let ib = b.choose(&db, &st, &legal, &mut rng_b);
    assert_eq!(ia, ib);
    apply(&db, &mut st, legal[ia].clone()).expect("mull");
}

#[test]
fn sabotage_own_pp_invert_perm_each_fail() {
    let db = load_db();
    let (mut st, me) = distinct_pool_fixture(&db);
    let opp = me.opponent();
    give_pp(&mut st, me, 9, 9);
    give_pp(&mut st, opp, 2, 2);
    let table = builtin_hand();
    let (_, rest, need) = split_stay_rest(&st, me);
    assert!(need > 0 && need < rest.len());
    let col_opp = pp_column(st.player(opp).pp_max);
    let col_own = pp_column(st.player(me).pp_max);
    assert_ne!(col_opp, col_own);
    let log_opp: Vec<f64> = rest
        .iter()
        .map(|c| table.log_weight(c.card, c.base_cost, col_opp))
        .collect();
    let log_own: Vec<f64> = rest
        .iter()
        .map(|c| table.log_weight(c.card, c.base_cost, col_own))
        .collect();
    let log_inv: Vec<f64> = log_opp.iter().map(|x| -x).collect();
    let p_opp = weighted_hand_inclusion_probs(&log_opp, need);
    let p_own = weighted_hand_inclusion_probs(&log_own, need);
    let p_inv = weighted_hand_inclusion_probs(&log_inv, need);
    let l1 = |a: &[f64], b: &[f64]| a.iter().zip(b).map(|(x, y)| (x - y).abs()).sum::<f64>();
    assert!(l1(&p_opp, &p_own) > 0.05, "own-pp column must change probs");
    assert!(l1(&p_opp, &p_inv) > 0.05, "invert must change probs");

    let n_worlds = 8_000usize;
    let mut counts_own = vec![0u32; rest.len()];
    let mut counts_inv = vec![0u32; rest.len()];
    let id_index: BTreeMap<u32, usize> = rest.iter().enumerate().map(|(i, c)| (c.id, i)).collect();
    let hd_own = HandDeal {
        table: &table,
        opts: HandOpts {
            use_own_pp: true,
            ..HandOpts::default()
        },
    };
    let hd_inv = HandDeal {
        table: &table,
        opts: HandOpts {
            invert: true,
            ..HandOpts::default()
        },
    };
    for r in 0..n_worlds {
        let seed = 50 + r as u64;
        let d_own = determinize_block_hand(
            &st,
            me,
            seed,
            0,
            r as u32,
            Info::Draws,
            None,
            false,
            None,
            Some(hd_own),
        );
        let d_inv = determinize_block_hand(
            &st,
            me,
            seed,
            0,
            r as u32,
            Info::Draws,
            None,
            false,
            None,
            Some(hd_inv),
        );
        for inst in d_own.player(opp).hand.iter() {
            if let Some(&i) = id_index.get(&inst.id) {
                counts_own[i] += 1;
            }
        }
        for inst in d_inv.player(opp).hand.iter() {
            if let Some(&i) = id_index.get(&inst.id) {
                counts_inv[i] += 1;
            }
        }
    }
    let mut fail_own = false;
    let mut fail_inv = false;
    for i in 0..rest.len() {
        let p = p_opp[i];
        let se = (p * (1.0 - p).max(0.0) / n_worlds as f64).sqrt().max(1e-6);
        let tol = 4.0 * se;
        let f_own = counts_own[i] as f64 / n_worlds as f64;
        let f_inv = counts_inv[i] as f64 / n_worlds as f64;
        if (f_own - p).abs() > tol {
            fail_own = true;
        }
        if (f_inv - p).abs() > tol {
            fail_inv = true;
        }
    }
    assert!(fail_own, "own-pp sabotage should miss honest inclusion");
    assert!(fail_inv, "invert sabotage should miss honest inclusion");

    let hd_ok = HandDeal {
        table: &table,
        opts: HandOpts::default(),
    };
    let hd_perm = HandDeal {
        table: &table,
        opts: HandOpts {
            perm_per_world: true,
            ..HandOpts::default()
        },
    };
    let spread_ok = occupancy_spread(&st, me, hd_ok, true, 800, Info::Draws);
    let spread_bad = occupancy_spread(&st, me, hd_perm, true, 800, Info::Draws);
    assert!(
        spread_bad > spread_ok * 1.15,
        "perm-per-world sabotage should widen occupancy variance ({spread_bad} vs honest {spread_ok})"
    );
}

#[test]
fn explain_records_hand_name() {
    let db = load_db();
    let (st, _) = distinct_pool_fixture(&db);
    let legal = legal_actions(&db, &st);
    let mut h = parse_h0("h0:hand=h0-hand-v1,nodes=40,k=2,value=v0,olethal=0");
    h.arm_explain();
    let mut rng = policy_rng(3);
    h.choose(&db, &st, &legal, &mut rng);
    let rec = h.take_explain().expect("explain");
    assert_eq!(rec.hand.as_deref(), Some(BUILTIN_HAND_NAME));
}

#[test]
fn zeros_path_parses() {
    let path = write_zeros_path();
    let spec = format!("h0:info=draws,hand={}", path.display());
    let h = parse_h0(&spec);
    assert_eq!(h.hand.as_ref().unwrap().card_count(), 0);
}

fn with_hand(spec: &str) -> String {
    format!("{spec},hand=h0-hand-v1")
}

fn split_open_pool(
    state: &arena_engine::State,
    me: PlayerId,
) -> (Vec<CardInstance>, Vec<CardInstance>, usize) {
    let opp = me.opponent();
    let (_, additions) = state.player(opp).derive_public_knowledge();
    let mut add_left: BTreeMap<CardId, u32> = BTreeMap::new();
    for id in additions {
        *add_left.entry(id).or_insert(0) += 1;
    }
    let mut fixed = Vec::new();
    let mut unknown_hand = Vec::new();
    for inst in state.player(opp).hand.iter().cloned() {
        if inst.flags.was_fused {
            fixed.push(inst);
            continue;
        }
        if let Some(n) = add_left.get_mut(&inst.card) {
            if *n > 0 {
                *n -= 1;
                fixed.push(inst);
                continue;
            }
        }
        unknown_hand.push(inst);
    }
    let h = unknown_hand.len();
    let mut pool = unknown_hand;
    pool.extend(state.player(opp).deck.iter().cloned());
    let mut seen = BTreeSet::new();
    for &id in state.player(opp).hidden_removals.iter() {
        if !seen.insert(id) {
            continue;
        }
        if let Some(inst) = state.player(opp).cemetery.iter().find(|c| c.id == id) {
            pool.push(inst.clone());
        } else if let Some(inst) = state.player(opp).banished.iter().find(|c| c.id == id) {
            pool.push(inst.clone());
        }
    }
    pool.sort_by(|a, b| a.card.cmp(&b.card).then(a.id.cmp(&b.id)));
    (fixed, pool, h)
}

fn with_hidden_removed(db: &CardDb, st: &mut arena_engine::State, me: PlayerId) -> u32 {
    let opp = me.opponent();
    let card = db.card(cid("10714110")).expect("hidden card");
    let inst = CardInstance::from_card(card, st.alloc_id());
    let id = inst.id;
    let card_id = inst.card;
    st.player_mut(opp).cemetery.push(inst);
    st.note_hidden_removal(opp, id, card_id);
    id
}

fn with_fused_host(st: &mut arena_engine::State, me: PlayerId) -> u32 {
    let opp = me.opponent();
    let id = st.player(opp).hand[0].id;
    st.player_mut(opp).hand[0].flags.was_fused = true;
    id
}

fn serde_round<T: serde::Serialize + serde::de::DeserializeOwned>(v: &T) -> T {
    serde_json::from_str(&serde_json::to_string(v).unwrap()).unwrap()
}

fn decide_threads(
    spec: &str,
    threads: u32,
    db: &CardDb,
    st: &arena_engine::State,
    seed: u64,
) -> (usize, Option<u32>, String) {
    let legal = legal_actions(db, st);
    let mut h = parse_h0(spec);
    h.threads = threads;
    let mut rng = policy_rng(seed);
    let idx = h.choose(db, st, &legal, &mut rng);
    (
        idx,
        h.last_value.map(f32::to_bits),
        format!("{:?}", h.stats),
    )
}

fn drive_job(spec: &str, db: &CardDb, st: &arena_engine::State, seed: u64) -> (usize, Option<u32>) {
    let (mut job, mut step) = H0Job::start(db, st, spec, seed).unwrap_or_else(|e| panic!("{e}"));
    loop {
        match step {
            JobStep::Done { index, value } => {
                return (index as usize, value.map(f32::to_bits));
            }
            JobStep::Kill { roll } => {
                if roll {
                    let out: KillRollOutcome =
                        serde_round(&kill_roll(db, st, spec, seed).expect("kill_roll"));
                    step = job.provide_kill_roll(db, out).expect("roll");
                } else {
                    let out: KillDetOutcome =
                        serde_round(&kill_det(db, st, spec, seed).expect("kill_det"));
                    step = job.provide_kill_det(db, out).expect("det");
                }
            }
            JobStep::AwaitRoll => step = JobStep::Kill { roll: true },
            JobStep::Tasks { .. } => panic!("unexpected plans tasks step"),
            JobStep::Worlds { budgets } => {
                let mut outs = Vec::with_capacity(budgets.len());
                for (r, budget) in budgets.iter().enumerate() {
                    let wo: WorldOutcome =
                        serde_round(&world(db, st, spec, seed, r, *budget).expect("world"));
                    outs.push(wo);
                }
                step = job.finish(db, &outs).expect("finish");
            }
        }
    }
}

#[test]
fn world_r_alone_matches_batch() {
    let db = load_db();
    let (st, me) = distinct_pool_fixture(&db);
    let opp = me.opponent();
    let table = builtin_hand();
    let hd = HandDeal {
        table: &table,
        opts: HandOpts::default(),
    };
    let deal_seed = 99u64;
    for info in [Info::Draws, Info::Open] {
        for block in [false, true] {
            for r in 0..8u32 {
                let alone = determinize_block_hand(
                    &st,
                    me,
                    7 + u64::from(r),
                    deal_seed,
                    r,
                    info,
                    None,
                    block,
                    None,
                    Some(hd),
                );
                let in_batch: Vec<_> = (0..8u32)
                    .map(|w| {
                        determinize_block_hand(
                            &st,
                            me,
                            7 + u64::from(w),
                            deal_seed,
                            w,
                            info,
                            None,
                            block,
                            None,
                            Some(hd),
                        )
                    })
                    .collect();
                assert_eq!(
                    zone_ids(&alone.player(opp).hand),
                    zone_ids(&in_batch[r as usize].player(opp).hand),
                    "{info:?} block={block} r={r} hand"
                );
                assert_eq!(
                    zone_ids(&alone.player(opp).deck),
                    zone_ids(&in_batch[r as usize].player(opp).deck),
                    "{info:?} block={block} r={r} deck"
                );
            }
        }
    }
}

#[test]
fn threads_job_identity_with_hand() {
    let db = load_db();
    let positions = collect_turns(&db, &[2, 3, 4, 5, 6, 7, 8, 9]);
    assert!(
        positions.len() >= 8,
        "need positions, got {}",
        positions.len()
    );
    let cases: Vec<_> = positions.into_iter().cycle().take(10).collect();
    let specs = [
        with_hand(&cheap_served(SERVED_STRONG)),
        with_hand(&cheap_served(SERVED_MAX)),
    ];
    for spec in &specs {
        for (i, st) in cases.iter().enumerate() {
            if matches!(st.phase, Phase::Mulligan { .. } | Phase::Terminal) {
                continue;
            }
            let seed = 2000 + i as u64;
            let t1 = decide_threads(spec, 1, &db, st, seed);
            for threads in [3u32, 8] {
                let got = decide_threads(spec, threads, &db, st, seed);
                assert_eq!(got, t1, "{spec} threads={threads} pos {i}");
            }
            let job = drive_job(spec, &db, st, seed);
            assert_eq!(job.0, t1.0, "{spec} job idx pos {i}");
            assert_eq!(job.1, t1.1, "{spec} job value pos {i}");
        }
    }
}

#[test]
fn hand_move_time_cheap_report() {
    let db = load_db();
    let positions = collect_turns(&db, &[2, 3, 4, 5, 6, 7, 8, 9]);
    let cases: Vec<_> = positions.into_iter().cycle().take(20).collect();
    assert!(cases.len() >= 20, "need 20, got {}", cases.len());
    let off = cheap_served(SERVED_STRONG);
    let on = with_hand(&cheap_served(SERVED_STRONG));
    for spec in [&off, &on] {
        let _ = decide(spec, &db, &cases[0], 1);
    }
    let mut t_off = 0.0;
    let mut t_on = 0.0;
    for (i, st) in cases.iter().enumerate() {
        let seed = 3000 + i as u64;
        let a = Instant::now();
        let _ = decide(&off, &db, st, seed);
        t_off += a.elapsed().as_secs_f64();
        let b = Instant::now();
        let _ = decide(&on, &db, st, seed);
        t_on += b.elapsed().as_secs_f64();
    }
    let ratio = t_on / t_off.max(1e-9);
    eprintln!(
        "hand_move_time_cheap: 20 pos off {t_off:.4}s ({:.4}s/move) on {t_on:.4}s ({:.4}s/move) ×{ratio:.4}",
        t_off / 20.0,
        t_on / 20.0,
    );
}

fn count_open_inclusions(
    st: &arena_engine::State,
    me: PlayerId,
    hd: HandDeal<'_>,
    n_worlds: usize,
    block: bool,
) -> (Vec<CardInstance>, usize, Vec<u32>, usize) {
    let opp = me.opponent();
    let (fixed, pool, need) = split_open_pool(st, me);
    let mut counts = vec![0u32; pool.len()];
    let id_index: BTreeMap<u32, usize> = pool.iter().enumerate().map(|(i, c)| (c.id, i)).collect();
    let want_len = st.player(opp).hand.len();
    for r in 0..n_worlds {
        let d = determinize_block_hand(
            st,
            me,
            17 + r as u64,
            3,
            r as u32,
            Info::Open,
            None,
            block,
            None,
            Some(hd),
        );
        assert_eq!(d.player(opp).hand.len(), want_len, "world {r} hand size");
        for inst in &fixed {
            assert!(
                d.player(opp).hand.iter().any(|c| c.id == inst.id),
                "world {r} missing fixed {}",
                inst.id
            );
        }
        for inst in d.player(opp).hand.iter() {
            if let Some(&i) = id_index.get(&inst.id) {
                counts[i] += 1;
            }
        }
    }
    (pool, need, counts, n_worlds)
}

#[test]
fn open_zeros_table_uniform_over_worlds() {
    let db = load_db();
    let (mut st, me) = distinct_pool_fixture(&db);
    let hidden_id = with_hidden_removed(&db, &mut st, me);
    let hd = HandDeal {
        table: &zeros_table(),
        opts: HandOpts::default(),
    };
    let (pool, need, counts, n_worlds) = count_open_inclusions(&st, me, hd, 20_000, false);
    assert!(need > 0 && need < pool.len());
    assert!(pool.iter().any(|c| c.id == hidden_id));
    let p = need as f64 / pool.len() as f64;
    let se = (p * (1.0 - p) / n_worlds as f64).sqrt();
    let tol = 4.0 * se;
    for (i, inst) in pool.iter().enumerate() {
        let f = counts[i] as f64 / n_worlds as f64;
        assert!(
            (f - p).abs() <= tol,
            "open card {} freq {f} vs p={p} tol={tol}",
            inst.id
        );
    }
}

#[test]
fn open_real_table_matches_exact_probs() {
    let db = load_db();
    let table = builtin_hand();
    let hd = HandDeal {
        table: &table,
        opts: HandOpts::default(),
    };
    let mut positions = collect_turns(&db, &[2, 4, 6, 8, 9]);
    assert_eq!(positions.len(), 5, "need turns 2,4,6,8,9");
    let me0 = positions[0].active;
    with_hidden_removed(&db, &mut positions[0], me0);
    let me1 = positions[1].active;
    with_fused_host(&mut positions[1], me1);
    let n_worlds = 20_000usize;
    for (pi, st) in positions.iter().enumerate() {
        let me = st.active;
        let opp = me.opponent();
        let (fixed, pool, need) = split_open_pool(st, me);
        if pool.is_empty() || need == 0 || need >= pool.len() {
            continue;
        }
        let col = pp_column(st.player(opp).pp_max);
        let log_w: Vec<f64> = pool
            .iter()
            .map(|inst| table.log_weight(inst.card, inst.base_cost, col))
            .collect();
        let exact = weighted_hand_inclusion_probs(&log_w, need);
        let mut counts = vec![0u32; pool.len()];
        let id_index: BTreeMap<u32, usize> =
            pool.iter().enumerate().map(|(i, c)| (c.id, i)).collect();
        for r in 0..n_worlds {
            let d = determinize_block_hand(
                st,
                me,
                100 + r as u64,
                0,
                r as u32,
                Info::Open,
                None,
                false,
                None,
                Some(hd),
            );
            for inst in &fixed {
                assert!(
                    d.player(opp).hand.iter().any(|c| c.id == inst.id),
                    "pos {pi} world {r} missing fixed {}",
                    inst.id
                );
            }
            for inst in d.player(opp).hand.iter() {
                if let Some(&i) = id_index.get(&inst.id) {
                    counts[i] += 1;
                }
            }
        }
        for i in 0..pool.len() {
            let p = exact[i];
            let f = counts[i] as f64 / n_worlds as f64;
            let se = (p * (1.0 - p).max(0.0) / n_worlds as f64).sqrt().max(1e-6);
            let tol = 4.0 * se;
            assert!(
                (f - p).abs() <= tol,
                "open pos {pi} turn {} card {} freq {f} vs p={p} tol={tol}",
                st.turn,
                pool[i].id
            );
        }
    }
}

#[test]
fn open_block_deal_spreads_tighter_than_indep() {
    let db = load_db();
    let (st, me) = distinct_pool_fixture(&db);
    let table = builtin_hand();
    let hd = HandDeal {
        table: &table,
        opts: HandOpts::default(),
    };
    let n_seeds = 2000u32;
    let block = occupancy_spread(&st, me, hd, true, n_seeds, Info::Open);
    let indep = occupancy_spread(&st, me, hd, false, n_seeds, Info::Open);
    assert!(
        block < indep * 0.75,
        "open block occupancy variance {block} should be clearly below indep {indep}"
    );
}

#[test]
fn open_public_and_fused_stay_in_every_world() {
    let db = load_db();
    let (mut st, me) = distinct_pool_fixture(&db);
    let opp = me.opponent();
    let known = st.player(opp).hand[0].card;
    let known_id = st.player(opp).hand[0].id;
    st.player_mut(opp).public_hand_additions.push(known);
    let fused_id = st.player(opp).hand[1].id;
    st.player_mut(opp).hand[1].flags.was_fused = true;
    let table = builtin_hand();
    let hd = HandDeal {
        table: &table,
        opts: HandOpts::default(),
    };
    for r in 0..200u32 {
        let d = determinize_block_hand(
            &st,
            me,
            9 + u64::from(r),
            1,
            r,
            Info::Open,
            None,
            true,
            None,
            Some(hd),
        );
        assert!(
            d.player(opp).hand.iter().any(|c| c.id == known_id),
            "world {r} missing public card"
        );
        assert!(
            d.player(opp).hand.iter().any(|c| c.id == fused_id),
            "world {r} missing fused host"
        );
    }
}

#[test]
fn served_specs_parse_and_worlds_differ() {
    let db = load_db();
    let (st, _) = distinct_pool_fixture(&db);
    for spec in [SERVED_STRONG, SERVED_MAX] {
        let on = format!("{spec},hand=h0-hand-v1");
        let parsed = parse_h0(&on);
        assert!(parsed.hand.is_some(), "{spec}");
        assert_eq!(parsed.info, Info::Open);
        let mut hoff = parse_h0(spec);
        let mut hon = parse_h0(&on);
        let a = hoff.sample_opponent_hands(&st, 11, 16);
        let b = hon.sample_opponent_hands(&st, 11, 16);
        assert_ne!(a, b, "{spec} worlds must change with hand=");
    }
}

#[cfg_attr(debug_assertions, ignore = "release: served strong timing")]
#[test]
fn hand_move_time_served_strong() {
    let db = load_db();
    let positions = collect_turns(&db, &[2, 3, 4, 5, 6, 7, 8, 9]);
    let cases: Vec<_> = positions.into_iter().cycle().take(20).collect();
    assert!(cases.len() >= 20, "need 20, got {}", cases.len());
    let off = SERVED_STRONG.replace("threads=8", "threads=1");
    let on = format!("{off},hand=h0-hand-v1");
    for spec in [&off, &on] {
        let _ = decide(spec, &db, &cases[0], 1);
    }
    let mut t_off = 0.0;
    let mut t_on = 0.0;
    for (i, st) in cases.iter().enumerate() {
        let seed = 3000 + i as u64;
        let a = Instant::now();
        let _ = decide(&off, &db, st, seed);
        t_off += a.elapsed().as_secs_f64();
        let b = Instant::now();
        let _ = decide(&on, &db, st, seed);
        t_on += b.elapsed().as_secs_f64();
    }
    let ratio = t_on / t_off.max(1e-9);
    eprintln!(
        "hand_move_time_served_strong: 20 pos off {t_off:.4}s ({:.4}s/move) on {t_on:.4}s ({:.4}s/move) ×{ratio:.4}",
        t_off / 20.0,
        t_on / 20.0,
    );
}

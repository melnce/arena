//! Sparse residual eval from the state, `public_id`, and kill-search identity.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::PathBuf;

use arena_engine::{
    accumulate_hidden, accumulate_hidden_avx, accumulate_hidden_scalar, apply, apply_neutral,
    builtin_order_v59, builtin_value_v106, encode_with_vocab, forced_lethal, hash, legal_actions,
    new_game, policy_rng, public_id, set_lethal_use_snapshot_hash, vocab, Action, CardDb, CardId,
    EncodingVersion, First, GameConfig, Phase, PlayerId, Policy, Random, State, ValueNet,
    SABOTAGE_EMPTY_OCCUPIED, SABOTAGE_NO_REBUILD, SABOTAGE_SKIP_AMULET,
};
use serde_json::Value;

mod common;
use common::*;

fn review_games() -> Vec<PathBuf> {
    let mut out = Vec::new();
    for rev in ["review13", "review14"] {
        let dir = repo_root()
            .join("py/tests/fixtures")
            .join(rev)
            .join("games");
        if let Ok(rd) = fs::read_dir(dir) {
            for e in rd.flatten() {
                if e.path().extension().and_then(|s| s.to_str()) == Some("json") {
                    out.push(e.path());
                }
            }
        }
    }
    out.sort();
    out
}

fn deck_from_json(v: &Value) -> Vec<CardId> {
    let map = v.as_object().expect("deck");
    let mut sorted = BTreeMap::new();
    for (id, n) in map {
        sorted.insert(id.clone(), n.as_u64().unwrap_or(0) as usize);
    }
    let mut out = Vec::new();
    for (id, count) in sorted {
        let cid = CardId::parse(&id).unwrap_or_else(|| panic!("bad id {id}"));
        out.extend(std::iter::repeat_n(cid, count));
    }
    out
}

fn replay_capture(db: &CardDb, cap: &Value, n: usize) -> Option<State> {
    let seed = cap["seed"].as_u64().expect("seed");
    let deck_a = deck_from_json(&cap["deckA"]);
    let deck_b = deck_from_json(&cap["deckB"]);
    let first = match cap.get("first").and_then(|v| v.as_str()) {
        Some("b") | Some("B") => First::B,
        Some("a") | Some("A") => First::A,
        _ => First::Coin,
    };
    let mut st = new_game(
        db,
        GameConfig {
            seed,
            deck_a,
            deck_b,
            first,
            opening_hands: None,
        },
    )
    .ok()?;
    for step in cap["actions"].as_array().expect("actions").iter().take(n) {
        if step.get("reseed").is_some() {
            st.reseed(step["reseed"].as_u64().expect("reseed"));
            continue;
        }
        let mut body = serde_json::Map::new();
        for (k, v) in step.as_object().expect("step") {
            if k == "value" || k == "bot_value" {
                continue;
            }
            body.insert(k.clone(), v.clone());
        }
        let neu: arena_engine::NeutralAction = serde_json::from_value(Value::Object(body)).ok()?;
        apply_neutral(db, &mut st, &neu).ok()?;
    }
    Some(st)
}

fn collect_recorded(db: &CardDb, want: usize) -> Vec<State> {
    let mut out = Vec::new();
    let mut saw = CollectFlags::default();
    for path in review_games() {
        let cap: Value =
            serde_json::from_str(&fs::read_to_string(&path).expect("read")).expect("json");
        let max_ply = cap["actions"].as_array().map(|a| a.len()).unwrap_or(0);
        for ply in 0..=max_ply {
            let Some(st) = replay_capture(db, &cap, ply) else {
                continue;
            };
            saw.note(&st);
            out.push(st);
            if out.len() >= want {
                return out;
            }
        }
    }
    let decks = load_pinned_corpus_decks(db);
    let mut rng = policy_rng(7);
    let mut rand = Random;
    let n_decks = decks.len().max(2);
    for gi in 0..80 {
        let i = gi % (n_decks - 1);
        let mut st = new_game(
            db,
            GameConfig {
                seed: 1000 + gi as u64,
                deck_a: decks[i].clone(),
                deck_b: decks[i + 1].clone(),
                first: if gi % 2 == 0 { First::A } else { First::B },
                opening_hands: None,
            },
        )
        .expect("game");
        saw.note(&st);
        out.push(st.clone());
        for _ply in 0..120 {
            if st.winner.is_some() || matches!(st.phase, Phase::Terminal) {
                saw.note(&st);
                out.push(st.clone());
                break;
            }
            let legal = legal_actions(db, &st);
            if legal.is_empty() {
                saw.note(&st);
                out.push(st.clone());
                break;
            }
            let i = rand.choose(db, &st, &legal, &mut rng);
            if apply(db, &mut st, legal[i].clone()).is_err() {
                break;
            }
            saw.note(&st);
            out.push(st.clone());
            if out.len() >= want {
                break;
            }
        }
        if out.len() >= want {
            break;
        }
    }
    // Constructed edges: crest, amulet countdown, hidden removal, off-vocab token.
    let mut extra = started(db, 11);
    skip_to_player_turn(db, &mut extra, PlayerId::A, 1);
    put_crest_cd(&mut extra, PlayerId::A, "crest:10001210", 3);
    put_crest(&mut extra, PlayerId::B, "faith:10614120");
    let slot = put_field(db, &mut extra, PlayerId::A, "10001210");
    extra.field_inst_mut(PlayerId::A, slot).unwrap().countdown = Some(2);
    extra.field_inst_mut(PlayerId::A, slot).unwrap().kind = arena_engine::CardKind::Amulet;
    let tok = put_field(db, &mut extra, PlayerId::B, "90071220");
    extra.field_inst_mut(PlayerId::B, tok).unwrap().countdown = None;
    extra.player_mut(PlayerId::B).hidden_removals.push(99);
    extra
        .player_mut(PlayerId::B)
        .hidden_removal_cards
        .push(cid("10461110"));
    saw.note(&extra);
    out.push(extra);
    let mut fuse = started(db, 6);
    clear_hand(&mut fuse, PlayerId::A);
    put_hand(db, &mut fuse, PlayerId::A, "90071210");
    put_hand(db, &mut fuse, PlayerId::A, "90071220");
    let _ = apply(db, &mut fuse, Action::Fuse { host: 0 });
    saw.note(&fuse);
    out.push(fuse);
    let mut done = started(db, 5);
    done.winner = Some(PlayerId::A);
    done.phase = Phase::Terminal;
    saw.note(&done);
    out.push(done);
    assert!(
        saw.mulligan && saw.choice && saw.finished && saw.crest && saw.amulet && saw.hidden,
        "coverage {saw:?}"
    );
    out
}

#[derive(Default, Debug)]
struct CollectFlags {
    mulligan: bool,
    choice: bool,
    finished: bool,
    crest: bool,
    amulet: bool,
    hidden: bool,
}

impl CollectFlags {
    fn note(&mut self, st: &State) {
        match &st.phase {
            Phase::Mulligan { .. } => self.mulligan = true,
            Phase::Choice { .. } => self.choice = true,
            Phase::Terminal => self.finished = true,
            _ => {}
        }
        if st.winner.is_some() {
            self.finished = true;
        }
        for p in &st.players {
            if !p.crests.is_empty() {
                self.crest = true;
            }
            if p.field.iter().flatten().any(|c| c.countdown.is_some()) {
                self.amulet = true;
            }
            if !p.hidden_removals.is_empty() {
                self.hidden = true;
            }
        }
    }
}

fn max_diff_on(net: &ValueNet, db: &CardDb, states: &[State], clip: f32) -> (f32, usize) {
    let mut max_d = 0.0f32;
    let mut n = 0usize;
    for st in states {
        let vcb = vocab(st);
        assert!(
            vcb.len() <= 96 || net.vocab_ids().len() > 96,
            "need a vocab wider than 96 on the net"
        );
        for me in [PlayerId::A, PlayerId::B] {
            let fast = net.value_state(st, me, &vcb, db, clip).expect("fast route");
            let obs = encode_with_vocab(st, me, &vcb, EncodingVersion::V3, Some(db));
            let dense = net.value_standardize_forward(&obs, clip);
            let d = (fast - dense).abs();
            if d > max_d {
                max_d = d;
            }
            n += 1;
        }
    }
    (max_d, n)
}

#[test]
fn a_fast_value_within_0_001_of_dense() {
    let db = load_recorded_db();
    let states = collect_recorded(&db, 2200);
    assert!(states.len() >= 2000, "recorded positions {}", states.len());
    let v59 = builtin_order_v59();
    let v106 = builtin_value_v106();
    assert!(
        v59.vocab_ids().len() > 96,
        "v59 vocab {}",
        v59.vocab_ids().len()
    );
    assert!(
        v106.vocab_ids().len() > 96,
        "v106 vocab {}",
        v106.vocab_ids().len()
    );
    let mut largest = 0.0f32;
    let mut n = 0usize;
    for net in [&*v59, &*v106] {
        for clip in [0.0f32, 5.0] {
            let (d, k) = max_diff_on(net, &db, &states, clip);
            largest = largest.max(d);
            n += k;
        }
    }
    eprintln!("(a) {n} values, largest difference {largest}");
    assert!(largest <= 0.001, "largest difference {largest}");
}

#[test]
fn b_accumulate_avx_scalar_same_bits() {
    for hidden in [7usize, 8, 32, 64, 65] {
        for n in [0usize, 1, 300] {
            let cols: Vec<f32> = (0..n.max(1) * hidden)
                .map(|i| ((i as i32 % 17) - 8) as f32 * 0.125)
                .collect();
            let items: Vec<(u32, f32)> = (0..n)
                .map(|i| ((i % n.max(1)) as u32, ((i as i32 % 9) - 4) as f32 * 0.25))
                .collect();
            let mut scalar = vec![0.5f32; hidden];
            accumulate_hidden_scalar(&mut scalar, &items, &cols);
            let mut avx = vec![0.5f32; hidden];
            let used = accumulate_hidden_avx(&mut avx, &items, &cols);
            if used {
                assert_eq!(
                    scalar.iter().map(|x| x.to_bits()).collect::<Vec<_>>(),
                    avx.iter().map(|x| x.to_bits()).collect::<Vec<_>>(),
                    "hidden={hidden} n={n}"
                );
            }
            let mut dispatch = vec![0.5f32; hidden];
            accumulate_hidden(&mut dispatch, &items, &cols);
            assert_eq!(
                scalar.iter().map(|x| x.to_bits()).collect::<Vec<_>>(),
                dispatch.iter().map(|x| x.to_bits()).collect::<Vec<_>>(),
                "dispatch hidden={hidden} n={n}"
            );
        }
    }
}

fn eq_ids(a: &State, b: &State) {
    let ha = hash(a);
    let hb = hash(b);
    let ia = public_id(a);
    let ib = public_id(b);
    assert_eq!(ia == ib, ha == hb, "public_id {ia}/{ib} hash {ha}/{hb}");
}

fn mutate_each_snapshot_field(st: &State) {
    let mut t = st.clone();
    t.turn = t.turn.wrapping_add(1);
    eq_ids(st, &t);

    let mut t = st.clone();
    t.active = t.active.opponent();
    eq_ids(st, &t);

    let mut t = st.clone();
    t.winner = Some(PlayerId::A);
    eq_ids(st, &t);

    let mut t = st.clone();
    t.phase = match t.phase {
        Phase::Main | Phase::Combat => Phase::End,
        _ => Phase::Main,
    };
    eq_ids(st, &t);

    for who in [PlayerId::A, PlayerId::B] {
        for (label, f) in [
            (
                "combo",
                (|p: &mut arena_engine::PlayerState| p.combo += 1)
                    as fn(&mut arena_engine::PlayerState),
            ),
            ("earth", |p| p.earth += 1),
            ("ep", |p| p.ep += 1),
            ("evolves_used", |p| p.evolves_used += 1),
            ("faith", |p| p.faith += 1),
            ("leader_defense", |p| p.leader_defense += 1),
            ("leader_max", |p| p.leader_max += 1),
            ("pp", |p| p.pp += 1),
            ("pp_max", |p| p.pp_max += 1),
            ("rally", |p| p.rally += 1),
            ("sep", |p| p.sep += 1),
            ("shadows", |p| p.shadows += 1),
        ] {
            let _ = label;
            let mut t = st.clone();
            f(t.player_mut(who));
            eq_ids(st, &t);
        }
        let mut t = st.clone();
        t.player_mut(who).bonus_pp.active = !t.player(who).bonus_pp.active;
        eq_ids(st, &t);

        let mut t = st.clone();
        t.player_mut(who).engaged_amulet_this_turn = !t.player(who).engaged_amulet_this_turn;
        eq_ids(st, &t);
        let mut t = st.clone();
        t.player_mut(who).engaged_clue_amulet_this_turn =
            !t.player(who).engaged_clue_amulet_this_turn;
        eq_ids(st, &t);
        let mut t = st.clone();
        if let Some(c) = t.player_mut(who).field.iter_mut().flatten().next() {
            c.clue_count = c.clue_count.saturating_add(1);
        }
        eq_ids(st, &t);

        let mut t = st.clone();
        t.player_mut(who).deck.reverse();
        assert_eq!(hash(st), hash(&t), "deck order is a multiset");
        assert_eq!(public_id(st), public_id(&t), "deck order must not matter");

        if t.player(who).cemetery.len() > 1 {
            let mut u = st.clone();
            u.player_mut(who).cemetery.reverse();
            assert_eq!(hash(st), hash(&u));
            assert_eq!(public_id(st), public_id(&u));
        }

        let mut t = st.clone();
        if let Some(c) = t.player_mut(who).hand.first_mut() {
            c.cost += 1;
        }
        eq_ids(st, &t);

        let mut t = st.clone();
        if let Some(c) = t.player_mut(who).field.iter_mut().flatten().next() {
            c.attack += 1;
        }
        eq_ids(st, &t);

        let mut t = st.clone();
        if let Some(c) = t.player_mut(who).crests.first_mut() {
            c.countdown = Some(c.countdown.unwrap_or(0) + 1);
        }
        eq_ids(st, &t);

        let mut t = st.clone();
        let put_zero = |c: &mut arena_engine::CardInstance| {
            c.vars.entry(arena_engine::card::VarKey::X).or_insert(0);
        };
        if let Some(c) = t.player_mut(who).hand.first_mut() {
            put_zero(c);
        } else if let Some(c) = t.player_mut(who).field.iter_mut().flatten().next() {
            put_zero(c);
        }
        assert_eq!(hash(st), hash(&t), "vars 0 omitted from snapshot");
        assert_eq!(public_id(st), public_id(&t), "vars 0 must not matter");
    }
}

#[test]
fn c_public_id_tracks_hash_equality() {
    let db = load_recorded_db();
    let states = collect_recorded(&db, 400);
    assert!(states.len() >= 200);
    let mut pairs_same = 0usize;
    for st in &states {
        assert_eq!(public_id(st) == public_id(st), hash(st) == hash(st));
        mutate_each_snapshot_field(st);
        pairs_same += 1;
    }
    // Distinct positions: equal ids iff equal hashes.
    for i in 0..states.len().min(80) {
        for j in i + 1..states.len().min(80) {
            eq_ids(&states[i], &states[j]);
        }
    }
    eprintln!("(c) mutated {pairs_same} positions");
}

fn verdict_tuple(v: &arena_engine::LethalVerdict) -> (u8, Vec<Action>, u32, bool) {
    match v {
        arena_engine::LethalVerdict::Lethal {
            line,
            nodes,
            rng_dependent,
        } => (1, line.clone(), *nodes, *rng_dependent),
        arena_engine::LethalVerdict::None { nodes } => (0, Vec::new(), *nodes, false),
        arena_engine::LethalVerdict::Unknown { nodes } => (2, Vec::new(), *nodes, false),
    }
}

#[test]
fn d_kill_search_matches_hash_keying() {
    let db = load_recorded_db();
    let states = collect_recorded(&db, 320);
    assert!(states.len() >= 300);
    let mut n = 0usize;
    for st in states.iter().take(300) {
        set_lethal_use_snapshot_hash(true);
        let old = forced_lethal(&db, st, 400);
        set_lethal_use_snapshot_hash(false);
        let new = forced_lethal(&db, st, 400);
        assert_eq!(
            verdict_tuple(&old),
            verdict_tuple(&new),
            "kill search diverged"
        );
        n += 1;
    }
    eprintln!("(d) {n} recorded positions, same verdict/line/nodes");
}

#[test]
fn e_scratch_follows_vocab_and_net_uid() {
    let db = load_recorded_db();
    let decks = load_pinned_corpus_decks(&db);
    assert!(decks.len() >= 2);
    let a = new_game(
        &db,
        GameConfig {
            seed: 3,
            deck_a: decks[0].clone(),
            deck_b: decks[1].clone(),
            first: First::A,
            opening_hands: None,
        },
    )
    .expect("a");
    let b = new_game(
        &db,
        GameConfig {
            seed: 4,
            deck_a: decks[decks.len() - 1].clone(),
            deck_b: decks[decks.len() - 2].clone(),
            first: First::B,
            opening_hands: None,
        },
    )
    .expect("b");
    let v59 = builtin_order_v59();
    let v106 = builtin_value_v106();
    let va = vocab(&a);
    let vb = vocab(&b);
    let clip = 5.0f32;
    let fresh_a_59 = v59.value_state(&a, PlayerId::A, &va, &db, clip).unwrap();
    let fresh_b_106 = v106.value_state(&b, PlayerId::B, &vb, &db, clip).unwrap();
    // Alternate games and nets on this thread.
    let mut last = 0.0f32;
    for i in 0..8 {
        let (st, vcb, net, me) = if i % 2 == 0 {
            (&a, &va, &*v59, PlayerId::A)
        } else {
            (&b, &vb, &*v106, PlayerId::B)
        };
        last = net.value_state(st, me, vcb, &db, clip).unwrap();
        if i % 2 == 0 {
            assert_eq!(last.to_bits(), fresh_a_59.to_bits());
        } else {
            assert_eq!(last.to_bits(), fresh_b_106.to_bits());
        }
    }
    let _ = last;
    // A newly parsed net at a recycled address still has its own uid.
    let json = fs::read_to_string(crate_dir().join("models/h0-order-v59.json")).expect("v59");
    let parsed1 = ValueNet::from_json(&json).expect("p1");
    let v1 = parsed1
        .value_state(&a, PlayerId::A, &va, &db, clip)
        .unwrap();
    drop(parsed1);
    let parsed2 = ValueNet::from_json(&json).expect("p2");
    let v2 = parsed2
        .value_state(&a, PlayerId::A, &va, &db, clip)
        .unwrap();
    assert_eq!(v1.to_bits(), v2.to_bits());
    assert_eq!(v1.to_bits(), fresh_a_59.to_bits());
}

#[test]
fn value_state_matches_value_clipped_fast() {
    let db = load_recorded_db();
    let states = collect_recorded(&db, 80);
    let net = builtin_value_v106();
    for st in &states {
        let vcb = vocab(st);
        for me in [PlayerId::A, PlayerId::B] {
            for clip in [0.0f32, 5.0] {
                let from_state = net.value_state(st, me, &vcb, &db, clip).unwrap();
                let obs = encode_with_vocab(st, me, &vcb, EncodingVersion::V3, Some(&db));
                let from_obs = net.value_clipped(&obs, clip);
                assert_eq!(
                    from_state.to_bits(),
                    from_obs.to_bits(),
                    "value_state vs value_clipped clip={clip}"
                );
            }
        }
    }
}

#[test]
fn h_sabotage_each_fails() {
    let db = load_db();
    let mut st = started(&db, 21);
    skip_to_player_turn(&db, &mut st, PlayerId::A, 1);
    let slot = put_field(&db, &mut st, PlayerId::A, "10001210");
    {
        let c = st.field_inst_mut(PlayerId::A, slot).unwrap();
        c.kind = arena_engine::CardKind::Amulet;
        c.countdown = Some(3);
    }
    let vcb = vocab(&st);
    let net = builtin_value_v106();
    let honest = net.value_state(&st, PlayerId::A, &vcb, &db, 5.0).unwrap();

    let skip = net
        .value_state_sabotage(&st, PlayerId::A, &vcb, &db, 5.0, SABOTAGE_SKIP_AMULET)
        .unwrap();
    assert!(
        (skip - honest).abs() > 1e-6,
        "amulet countdown left out must fail"
    );

    let empty = net
        .value_state_sabotage(&st, PlayerId::A, &vcb, &db, 5.0, SABOTAGE_EMPTY_OCCUPIED)
        .unwrap();
    assert!(
        (empty - honest).abs() > 1e-6,
        "empty slot counted occupied must fail honest={honest} empty={empty}"
    );

    let decks = load_pinned_corpus_decks(&db);
    let other = new_game(
        &db,
        GameConfig {
            seed: 8,
            deck_a: decks[0].clone(),
            deck_b: decks[1].clone(),
            first: First::A,
            opening_hands: None,
        },
    )
    .expect("other");
    let v_other = vocab(&other);
    let honest_other = net
        .value_state(&other, PlayerId::A, &v_other, &db, 5.0)
        .unwrap();
    // Bind the first game's table, then refuse to rebuild.
    let _ = net.value_state(&st, PlayerId::A, &vcb, &db, 5.0);
    let stale = net
        .value_state_sabotage(&other, PlayerId::A, &v_other, &db, 5.0, SABOTAGE_NO_REBUILD)
        .unwrap();
    assert!(
        (stale - honest_other).abs() > 1e-6,
        "vocab table not rebuilt must fail"
    );
}

#[test]
fn sparse_feats_match_dense_nonzero() {
    let db = load_recorded_db();
    let states = collect_recorded(&db, 80);
    let mut table = arena_engine::VocabTable::new();
    let mut obs = arena_engine::SparseObs::new();
    for st in &states {
        for p in &st.players {
            let cards = p
                .hand
                .iter()
                .chain(p.deck.iter())
                .chain(p.cemetery.iter())
                .chain(p.field.iter().filter_map(|s| s.as_ref()));
            for c in cards {
                let Ok(card) = db.card(c.card) else { continue };
                assert_eq!(
                    c.statics.printed_cost,
                    card.cost(),
                    "printed cost {}",
                    c.card.0
                );
                assert_eq!(
                    c.statics.printed_attack,
                    card.attack(),
                    "printed attack {}",
                    c.card.0
                );
                assert_eq!(
                    c.statics.printed_defense,
                    card.defense(),
                    "printed defense {}",
                    c.card.0
                );
            }
        }
        let vcb = vocab(st);
        table.bind(&vcb);
        for me in [PlayerId::A, PlayerId::B] {
            arena_engine::encode_sparse(st, me, &table, &db, &mut obs);
            let dense = encode_with_vocab(st, me, &vcb, EncodingVersion::V3, Some(&db));
            let mut seen = BTreeSet::new();
            for &(i, v) in &obs.feats {
                seen.insert(i);
                let d = dense.features[i as usize];
                assert_eq!(d.to_bits(), v.to_bits(), "feat {i}");
            }
            for (i, &v) in dense.features.iter().enumerate() {
                if v != 0.0 {
                    assert!(seen.contains(&(i as u16)), "dense nonzero {i} missing");
                }
            }
        }
    }

    let mut clue = started_decks(&db, 17, &["90001210", "90031210"], &["90001210"]);
    let a0 = put_field(&db, &mut clue, PlayerId::A, "90001210");
    let a1 = put_field(&db, &mut clue, PlayerId::A, "90001210");
    let cd = put_field(&db, &mut clue, PlayerId::A, "90031210");
    clue.player_mut(PlayerId::A).field[a0 as usize]
        .as_mut()
        .unwrap()
        .clue_count = 1;
    clue.player_mut(PlayerId::A).field[a1 as usize]
        .as_mut()
        .unwrap()
        .clue_count = 3;
    clue.player_mut(PlayerId::A).field[cd as usize]
        .as_mut()
        .unwrap()
        .countdown = Some(2);
    put_field(&db, &mut clue, PlayerId::B, "90001210");
    clue.player_mut(PlayerId::B).field[0]
        .as_mut()
        .unwrap()
        .clue_count = 3;
    let vcb = vocab(&clue);
    table.bind(&vcb);
    for me in [PlayerId::A, PlayerId::B] {
        arena_engine::encode_sparse(&clue, me, &table, &db, &mut obs);
        let dense = encode_with_vocab(&clue, me, &vcb, EncodingVersion::V3, Some(&db));
        let mut seen = BTreeSet::new();
        for &(i, v) in &obs.feats {
            seen.insert(i);
            let d = dense.features[i as usize];
            assert_eq!(d.to_bits(), v.to_bits(), "clue feat {i} me={me:?}");
        }
        for (i, &v) in dense.features.iter().enumerate() {
            if v != 0.0 {
                assert!(
                    seen.contains(&(i as u16)),
                    "clue dense nonzero {i} missing me={me:?}"
                );
            }
        }
    }
}

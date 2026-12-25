//! Policy network load / rows / search (`pnet=`).

use std::fs;
use std::path::PathBuf;

use arena_engine::{
    acting_player, apply, apply_known_legal, legal_actions, play_quick_turn, policy_rng,
    random_policy_json, random_policy_json_with_vocab, to_neutral, vocab, Action, AnyPolicy,
    AttackTarget, CardId, ChoiceNode, ChoosePath, First, GameConfig, PendingKind, Phase, PlayerId,
    Policy, PolicyNet, Slot, State, TargetOpt, BUILTIN_POLICY_NAME, H0,
};

mod common;
use common::*;

fn tiny_json() -> String {
    random_policy_json(1, 16, 8, 12, 10, 6, 32, 4)
}

fn write_tiny() -> PathBuf {
    let dir = std::env::temp_dir().join(format!("arena-pnet-{}", std::process::id()));
    let _ = fs::create_dir_all(&dir);
    let path = dir.join("tiny.json");
    fs::write(&path, tiny_json()).expect("write tiny");
    path
}

fn pnet_spec(path: &str, pk: u32) -> String {
    format!("h0:k=1,pnet={path},endpts=h0-endpts-quick-v3,pk={pk},tkill=0")
}

fn parse_h0(spec: &str) -> H0 {
    match AnyPolicy::parse_spec(spec).unwrap_or_else(|e| panic!("{spec}: {e}")) {
        AnyPolicy::H0(h) => h,
        other => panic!("{spec} parsed as {other:?}"),
    }
}

fn skip_mull(db: &arena_engine::CardDb, st: &mut State) {
    while matches!(st.phase, Phase::Mulligan { .. }) {
        let legal = legal_actions(db, st);
        if legal.is_empty() {
            break;
        }
        let _ = apply(db, st, legal[0].clone());
    }
}

fn meta_deck(stem: &str) -> Vec<arena_engine::CardId> {
    load_deck_file(repo_root().join(format!("oracle/decks/{stem}.json")))
}

fn midgame(db: &arena_engine::CardDb, seed: u64) -> State {
    let a = meta_deck("meta-rune-test-subject");
    let b = meta_deck("meta-sword-rally");
    let mut st = arena_engine::new_game(
        db,
        GameConfig {
            seed,
            deck_a: a,
            deck_b: b,
            first: First::A,
            opening_hands: None,
        },
    )
    .expect("new_game");
    skip_mull(db, &mut st);
    let mut rng = policy_rng(seed.wrapping_mul(3) + 11);
    let mut n = 0u32;
    while st.winner.is_none() && n < 40 {
        let legal = legal_actions(db, &st);
        if legal.len() >= 5 && matches!(st.phase, Phase::Main | Phase::Combat) && n >= 8 {
            break;
        }
        if legal.is_empty() {
            break;
        }
        let i = (rng.next_u64() as usize) % legal.len();
        if apply(db, &mut st, legal[i].clone()).is_err() {
            break;
        }
        n += 1;
    }
    st
}

#[test]
fn load_errors_wrong_version_shape_missing() {
    let good: serde_json::Value = serde_json::from_str(&tiny_json()).unwrap();

    let mut bad = good.clone();
    bad["version"] = serde_json::json!("nope");
    let err = PolicyNet::from_json(&bad.to_string()).unwrap_err();
    assert!(err.contains("version"), "{err}");

    let mut bad = good.clone();
    bad["arrays"]["f"]["shape"] = serde_json::json!([10, 16]);
    let err = PolicyNet::from_json(&bad.to_string()).unwrap_err();
    assert!(err.contains("shape") || err.contains("'f'"), "{err}");

    let mut bad = good.clone();
    bad["arrays"].as_object_mut().unwrap().remove("actw");
    let err = PolicyNet::from_json(&bad.to_string()).unwrap_err();
    assert!(err.contains("actw") || err.contains("missing"), "{err}");

    let err = PolicyNet::load_named(BUILTIN_POLICY_NAME).unwrap_err();
    assert!(err.contains(BUILTIN_POLICY_NAME), "{err}");
}

#[test]
fn rows_cover_every_kind() {
    let db = load_db();
    let net = PolicyNet::from_json(&tiny_json()).expect("tiny");
    let mut st = started(&db, 7);
    let me = PlayerId::A;
    let opp = PlayerId::B;
    put_hand(&db, &mut st, me, "88001110");
    put_hand(&db, &mut st, me, "88001110");
    put_field(&db, &mut st, me, "88001110");
    put_field(&db, &mut st, opp, "88001110");
    give_pp(&mut st, me, 5, 5);

    let kind = |st: &State, a: &Action, last: u32| net.row_of(&db, st, me, last, a).kind;

    assert_eq!(kind(&st, &Action::Play { hand: 0 }, 0), 0);
    assert_eq!(
        kind(
            &st,
            &Action::Attack {
                attacker: Slot(0),
                target: AttackTarget::Slot(Slot(0)),
            },
            0
        ),
        1
    );
    assert_eq!(
        kind(
            &st,
            &Action::Attack {
                attacker: Slot(0),
                target: AttackTarget::Leader,
            },
            0
        ),
        2
    );
    assert_eq!(
        kind(
            &st,
            &Action::Evolve {
                slot: Slot(0),
                super_evolve: false,
            },
            0
        ),
        3
    );
    assert_eq!(
        kind(
            &st,
            &Action::Evolve {
                slot: Slot(0),
                super_evolve: true,
            },
            0
        ),
        4
    );
    assert_eq!(kind(&st, &Action::Engage { slot: Slot(0) }, 0), 5);
    assert_eq!(kind(&st, &Action::Fuse { host: 0 }, 0), 6);
    assert_eq!(kind(&st, &Action::BonusPp, 0), 7);
    assert_eq!(kind(&st, &Action::EndTurn, 0), 14);
    assert_eq!(kind(&st, &Action::Confirm, 3), 13);
    let confirm = net.row_of(&db, &st, me, 3, &Action::Confirm);
    assert_eq!(confirm.c1, 3);

    let pending = arena_engine::state::PendingChoice {
        kind: PendingKind::EffectSelect,
        remaining: 1,
    };
    st.phase = Phase::Choice {
        player: me,
        node: ChoiceNode::Targets {
            options: vec![
                TargetOpt::Leader { player: opp },
                TargetOpt::Slot {
                    player: me,
                    slot: 0,
                },
                TargetOpt::Slot {
                    player: opp,
                    slot: 0,
                },
                TargetOpt::Card(CardId(88001110)),
                TargetOpt::Mode(2),
            ],
            pending,
        },
    };
    assert_eq!(kind(&st, &Action::Choose(0), 0), 12); // face
    assert_eq!(kind(&st, &Action::Choose(1), 0), 8); // own
    assert_eq!(kind(&st, &Action::Choose(2), 0), 9); // opp
    assert_eq!(kind(&st, &Action::Choose(3), 0), 10); // card
    assert_eq!(kind(&st, &Action::Choose(4), 0), 11); // mode
    let mode = net.row_of(&db, &st, me, 0, &Action::Choose(4));
    assert!((mode.x[17] - (2.0 / 4.0 + 0.1)).abs() < 1e-6);
}

#[test]
fn two_copies_count_once() {
    let db = load_db();
    let net = PolicyNet::from_json(&tiny_json()).expect("tiny");
    let mut st = started(&db, 9);
    let me = PlayerId::A;
    st.player_mut(me).hand.clear();
    put_hand(&db, &mut st, me, "88001110");
    put_hand(&db, &mut st, me, "88001110");
    give_pp(&mut st, me, 5, 5);
    let legal = legal_actions(&db, &st);
    let plays: Vec<_> = legal
        .iter()
        .filter(|a| matches!(a, Action::Play { .. }))
        .cloned()
        .collect();
    assert!(
        plays.len() >= 2,
        "need two play copies, got {}",
        plays.len()
    );
    let (_logits, rows, _, _) = net.unique_rows(&db, &st, me, 0, &plays);
    assert_eq!(rows.len(), 1, "two copies of a card share a row: {rows:?}");
}

fn unique_turn_count(
    net: &PolicyNet,
    db: &arena_engine::CardDb,
    state: &State,
    me: PlayerId,
    last: u32,
    depth: u32,
) -> usize {
    if depth >= 60 || state.winner.is_some() || !arena_engine::bot_turn_still_active(state, me) {
        return 1;
    }
    let legal = legal_actions(db, state);
    if legal.is_empty() {
        return 1;
    }
    let (_logits, _rows, _ix, acts) = net.unique_rows(db, state, me, last, &legal);
    if acts.is_empty() {
        return 1;
    }
    let mut n = 0usize;
    for a in &acts {
        let next_last = net.acted(state, me, a, last);
        let mut next = state.clone();
        if apply_known_legal(db, &mut next, a.clone()).is_err() {
            n += 1;
            continue;
        }
        n += unique_turn_count(net, db, &next, me, next_last, depth + 1);
        if n > 400 {
            break;
        }
    }
    n.max(1)
}

#[test]
fn pk1_greedy_and_exhaust_and_hidden_and_win() {
    let db = load_db();
    let path = write_tiny();
    let path_s = path.display().to_string();

    // pk=1: greedy, same seed ⇒ same line.
    let st = midgame(&db, 21);
    let legal = legal_actions(&db, &st);
    if legal.len() >= 2 && matches!(st.phase, Phase::Main | Phase::Combat | Phase::Choice { .. }) {
        let mut a = parse_h0(&pnet_spec(&path_s, 1));
        let mut b = parse_h0(&pnet_spec(&path_s, 1));
        a.arm_explain();
        b.arm_explain();
        let ia = a.choose(&db, &st, &legal, &mut policy_rng(77));
        let ib = b.choose(&db, &st, &legal, &mut policy_rng(77));
        assert_eq!(ia, ib, "pk=1 greedy must be deterministic");
        assert_eq!(a.last_line, b.last_line);
        let rec = a.take_explain().expect("explain");
        assert_eq!(rec.path, ChoosePath::Drawn);
        let d = rec.drawn.expect("drawn");
        assert_eq!(d.n, 1);
        assert!(d.positions >= 1);
        assert!(!d.line.is_empty() || legal.len() <= 1);
    }

    // Exhaust unique turns when pk is larger than the tree.
    let mut small = started(&db, 3);
    let me = acting_player(&small);
    small.player_mut(me).hand.clear();
    give_pp(&mut small, me, 0, 1);
    // EndTurn plus maybe nothing else.
    let legal = legal_actions(&db, &small);
    let net = PolicyNet::from_json(&tiny_json()).expect("tiny");
    let n_turns = unique_turn_count(&net, &db, &small, me, 0, 0);
    let mut h = parse_h0(&pnet_spec(&path_s, 256));
    h.arm_explain();
    let _ = h.choose(&db, &small, &legal, &mut policy_rng(1));
    let rec = h.take_explain().expect("explain");
    if let Some(d) = rec.drawn {
        assert!(
            d.n as usize <= n_turns.max(1),
            "drew {} turns, only {n_turns} unique",
            d.n
        );
        // Mass exhausted: n_drawn < pk.
        assert!(d.n < 256, "search should stop when the tree is empty");
    }

    // Hidden cards do not matter (info=open, same seed).
    let st = midgame(&db, 33);
    let legal = legal_actions(&db, &st);
    if legal.len() >= 2 {
        let me = acting_player(&st);
        let opp = me.opponent();
        let mut shuffled = st.clone();
        {
            let p = shuffled.player_mut(opp);
            p.hand.reverse();
            p.deck.reverse();
        }
        {
            let p = shuffled.player_mut(me);
            p.deck.reverse();
        }
        let mut ha = parse_h0(&pnet_spec(&path_s, 8));
        let mut hb = parse_h0(&pnet_spec(&path_s, 8));
        let ia = ha.choose(&db, &st, &legal, &mut policy_rng(101));
        let ib = hb.choose(
            &db,
            &shuffled,
            &legal_actions(&db, &shuffled),
            &mut policy_rng(101),
        );
        assert_eq!(
            to_neutral(&st, &legal[ia]),
            to_neutral(&shuffled, &legal_actions(&db, &shuffled)[ib]),
            "hidden cards must not change the choice"
        );
    }

    // A drawn winning turn is played.
    let mut win = started(&db, 4);
    let me = PlayerId::A;
    let opp = PlayerId::B;
    win.player_mut(me).hand.clear();
    put_field(&db, &mut win, me, "88001110");
    win.player_mut(opp).leader_defense = 1;
    give_pp(&mut win, me, 0, 1);
    let legal = legal_actions(&db, &win);
    assert!(
        legal.iter().any(|a| matches!(
            a,
            Action::Attack {
                target: AttackTarget::Leader,
                ..
            }
        )),
        "need a leader attack, got {legal:?}"
    );
    let mut h = parse_h0(&pnet_spec(&path_s, 64));
    let idx = h.choose(&db, &win, &legal, &mut policy_rng(2));
    assert!(
        matches!(
            legal[idx],
            Action::Attack {
                target: AttackTarget::Leader,
                ..
            }
        ),
        "winning attack must be chosen, got {:?}",
        legal[idx]
    );
    assert!(
        h.last_value.unwrap_or(0.0).is_infinite() && h.last_value.unwrap() > 0.0,
        "value {:?}",
        h.last_value
    );
}

#[test]
fn play_quick_turn_roundline_researches_after_draw() {
    let db = load_db();
    let path = write_tiny();
    let spec = pnet_spec(&path.display().to_string(), 8);
    let mut bot = parse_h0(&spec);
    bot.keep_line = true;
    let a = meta_deck("meta-rune-test-subject");
    let b = meta_deck("meta-sword-rally");
    let mut saw_multi = false;
    let mut saw_follow = false;
    for seed in 1u64..40 {
        let Ok(mut st) = arena_engine::new_game(
            &db,
            GameConfig {
                seed,
                deck_a: a.clone(),
                deck_b: b.clone(),
                first: First::A,
                opening_hands: None,
            },
        ) else {
            continue;
        };
        skip_mull(&db, &mut st);
        if st.winner.is_some() {
            continue;
        }
        let mut q = bot.clone();
        let (searches, played) = play_quick_turn(&db, &mut st, &mut q, 9);
        if searches >= 2 {
            saw_multi = true;
        }
        if searches == 1 && played.len() > 1 {
            saw_follow = true;
        }
        if saw_multi && saw_follow {
            break;
        }
    }
    assert!(
        saw_follow || saw_multi,
        "roundline pnet should follow a line or re-search after a draw"
    );
}

#[test]
fn without_pnet_spec_omits_keys() {
    let p = AnyPolicy::parse_spec("h0:k=1,nodes=40").unwrap();
    let s = p.spec();
    assert!(!s.contains("pnet="), "{s}");
    assert!(!s.contains("pk="), "{s}");
    assert!(!s.contains("ptemp="), "{s}");
}

#[test]
fn roundbot_file_accepts_pnet_spec() {
    let path = write_tiny();
    let spec = pnet_spec(&path.display().to_string(), 4);
    let dir = std::env::temp_dir().join(format!("arena-pnet-bot-{}", std::process::id()));
    let _ = fs::create_dir_all(&dir);
    let bot = dir.join("quick.txt");
    fs::write(&bot, &spec).unwrap();
    let parent = format!("h0:roundbot={}", bot.display());
    let h = parse_h0(&parent);
    assert!(h.roundbot_path.is_some());
}

fn midgame_model_vocab(st: &State, vlen: usize) -> Vec<u32> {
    let mut ids: Vec<u32> = std::iter::once(0)
        .chain(vocab(st).into_iter().map(|c| c.0).filter(|&id| id != 0))
        .collect();
    ids.truncate(vlen);
    let mut next = ids.last().copied().unwrap_or(0).saturating_add(1);
    while ids.len() < vlen {
        ids.push(next);
        next = next.saturating_add(1);
    }
    ids
}

/// The reference fills count-zone names from the encode vocab. Without that fill,
/// a random model on a mid-game position disagrees (deck / pool / entered / cemetery
/// all add to card 0).
#[test]
fn count_zone_vocab_changes_logits() {
    let db = load_db();
    let st = midgame(&db, 5);
    let who = acting_player(&st);
    let legal = legal_actions(&db, &st);
    assert!(!legal.is_empty(), "midgame should have legal actions");
    let ids = midgame_model_vocab(&st, vocab(&st).len().max(8));
    let net = PolicyNet::from_json(&random_policy_json_with_vocab(
        1, 256, 32, 128, 96, 48, 16, &ids,
    ))
    .expect("real-size");
    let mut with = Vec::new();
    let mut without = Vec::new();
    net.logits(&db, &st, who, 0, &legal, &mut with);
    net.logits_without_count_vocab(&db, &st, who, 0, &legal, &mut without);
    let max = with
        .iter()
        .zip(&without)
        .map(|(a, b)| (a - b).abs())
        .fold(0.0f32, f32::max);
    assert!(
        max > 1e-3,
        "count-zone names should change logits on a mid-game position (max |Δ|={max}); with={with:?} without={without:?}"
    );
}

#[test]
fn logits_are_finite_on_a_real_position() {
    let db = load_db();
    let net = PolicyNet::from_json(&tiny_json()).expect("tiny");
    let st = midgame(&db, 5);
    let who = acting_player(&st);
    let legal = legal_actions(&db, &st);
    let mut out = Vec::new();
    net.logits(&db, &st, who, 0, &legal, &mut out);
    assert_eq!(out.len(), legal.len());
    assert!(out.iter().all(|x| x.is_finite()), "{out:?}");
}

fn forest_rune(db: &arena_engine::CardDb, seed: u64) -> State {
    let a = load_deck_file(repo_root().join("oracle/decks/basic-forest.json"));
    let b = load_deck_file(repo_root().join("oracle/decks/basic-rune.json"));
    let mut st = arena_engine::new_game(
        db,
        GameConfig {
            seed,
            deck_a: a,
            deck_b: b,
            first: First::A,
            opening_hands: None,
        },
    )
    .expect("new_game");
    skip_mull(db, &mut st);
    st
}

/// Stable native choice for the wasm same-seed check (tiny model seed 1, pk=4).
#[test]
fn native_choose_matches_wasm_pin() {
    let db = load_db();
    let net = PolicyNet::from_json(&tiny_json()).expect("tiny");
    let st = forest_rune(&db, 1);
    let legal = legal_actions(&db, &st);
    let mut h = parse_h0("h0:k=1,endpts=h0-endpts-quick-v3,tkill=0");
    h.pnet = Some(net);
    h.pnet_path = Some("<json>".into());
    h.pk = 4;
    let idx = h.choose(&db, &st, &legal, &mut policy_rng(7));
    let neu = to_neutral(&st, &legal[idx]);
    let got = serde_json::to_string(&neu).expect("json");
    // Keep in lockstep with wasm/tests/policy.test.mjs.
    let want = r#"{"end_turn":{"player":"a"}}"#;
    assert_eq!(
        got, want,
        "native pin drifted; update wasm/tests/policy.test.mjs"
    );
}

#[test]
fn same_seed_same_choice_twice() {
    let db = load_db();
    let path = write_tiny();
    let spec = pnet_spec(&path.display().to_string(), 8);
    let st = midgame(&db, 12);
    let legal = legal_actions(&db, &st);
    if legal.len() < 2 {
        return;
    }
    let mut a = parse_h0(&spec);
    let mut b = parse_h0(&spec);
    let ia = a.choose(&db, &st, &legal, &mut policy_rng(42));
    let ib = b.choose(&db, &st, &legal, &mut policy_rng(42));
    assert_eq!(ia, ib);
    assert_eq!(a.last_line, b.last_line);
}

/// One-thread timings for the PR (network / search / play_quick_turn).
#[test]
fn policy_net_times() {
    use std::time::Instant;
    let db = load_db();
    let path = write_tiny();
    let path_s = path.display().to_string();
    let net = PolicyNet::from_json(&tiny_json()).expect("tiny");
    let st = midgame(&db, 21);
    let who = acting_player(&st);
    let legal = legal_actions(&db, &st);
    let mut out = Vec::new();
    net.logits(&db, &st, who, 0, &legal, &mut out);
    let n = 200u32;
    let t0 = Instant::now();
    for _ in 0..n {
        net.logits(&db, &st, who, 0, &legal, &mut out);
    }
    let us = t0.elapsed().as_secs_f64() * 1e6 / f64::from(n);
    eprintln!(
        "pnet forward: {us:.1} µs  (legal={}, hidden=16)",
        legal.len()
    );

    for pk in [8u32, 24, 64] {
        let spec = pnet_spec(&path_s, pk);
        let mut h = parse_h0(&spec);
        let t0 = Instant::now();
        let n = 8u32;
        for i in 0..n {
            let _ = h.choose(&db, &st, &legal, &mut policy_rng(1000 + u64::from(i)));
        }
        let ms = t0.elapsed().as_secs_f64() * 1e3 / f64::from(n);
        eprintln!("pnet search pk={pk}: {ms:.2} ms");
    }

    let real =
        PolicyNet::from_json(&random_policy_json(2, 256, 32, 128, 96, 48, 64, 16)).expect("real");
    let t0 = Instant::now();
    for _ in 0..n {
        real.logits(&db, &st, who, 0, &legal, &mut out);
    }
    let us = t0.elapsed().as_secs_f64() * 1e6 / f64::from(n);
    eprintln!(
        "pnet forward real (h=256,e=32): {us:.1} µs  (legal={})",
        legal.len()
    );

    for pk in [8u32, 24, 64] {
        let mut h = parse_h0("h0:k=1,endpts=h0-endpts-quick-v3,tkill=0");
        h.pnet = Some(real.clone());
        h.pnet_path = Some("<json>".into());
        h.pk = pk;
        let t0 = Instant::now();
        let n = 8u32;
        for i in 0..n {
            let _ = h.choose(&db, &st, &legal, &mut policy_rng(1000 + u64::from(i)));
        }
        let ms = t0.elapsed().as_secs_f64() * 1e3 / f64::from(n);
        eprintln!("pnet search real pk={pk}: {ms:.2} ms");
    }

    let mut pnet_bot = parse_h0(&pnet_spec(&path_s, 24));
    pnet_bot.keep_line = true;
    let t0 = Instant::now();
    let n = 6u32;
    for i in 0..n {
        let mut pos = st.clone();
        let _ = play_quick_turn(&db, &mut pos, &mut pnet_bot, 50 + u64::from(i));
    }
    let ms = t0.elapsed().as_secs_f64() * 1e3 / f64::from(n);
    eprintln!("play_quick_turn pnet pk=24: {ms:.2} ms");

    let mut quick = arena_engine::builtin_quick_v4();
    let t0 = Instant::now();
    for i in 0..n {
        let mut pos = st.clone();
        let _ = play_quick_turn(&db, &mut pos, &mut quick, 50 + u64::from(i));
    }
    let ms = t0.elapsed().as_secs_f64() * 1e3 / f64::from(n);
    eprintln!("play_quick_turn h0-quick-v4: {ms:.2} ms");

    let n = 400u32;
    let t0 = Instant::now();
    for _ in 0..n {
        let _ = st.clone();
    }
    eprintln!(
        "State clone: {:.2} µs",
        t0.elapsed().as_secs_f64() * 1e6 / f64::from(n)
    );
    let t0 = Instant::now();
    for _ in 0..n {
        let _ = legal_actions(&db, &st);
    }
    eprintln!(
        "legal_actions: {:.2} µs",
        t0.elapsed().as_secs_f64() * 1e6 / f64::from(n)
    );
}
